//! The file picker's state machine: what is shown, what is selected, and what
//! "OK" means in each mode. Pure Rust, no UI toolkit.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use origiri_selection::Selection;

use crate::filter::Filter;
use crate::fs::{DirSource, Entry, ListOptions, refine};
use crate::nav::{Navigator, Segment};
use crate::places::{Place, PlaceGroup, storage_places};
use crate::tree::{ExplorerTree, TreeRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerMode {
    OpenFile,
    OpenFiles,
    PickFolder,
    Save,
}

impl PickerMode {
    pub fn multi(self) -> bool {
        self == Self::OpenFiles
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Tree,
    Grid,
}

/// Why OK did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reject {
    NothingSelected,
    NotFound(PathBuf),
    NotAFolder(PathBuf),
    /// Saving into a folder that does not exist.
    ParentNotFound(PathBuf),
    /// Files and folders are selected together.
    MixedSelection,
}

/// What pressing OK (or opening an item) came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The picker is finished with these paths.
    Done(Vec<PathBuf>),
    /// It opened a folder instead; keep the picker up.
    Navigated,
    /// Saving over an existing file: ask first. If the user agrees, the answer is `Done(vec![path])`.
    ConfirmOverwrite(PathBuf),
    Rejected(Reject),
    /// The user gave up.
    Cancelled,
}

pub struct FilePicker {
    mode: PickerMode,
    view_mode: ViewMode,
    source: Rc<dyn DirSource>,
    nav: Navigator,
    tree: ExplorerTree,
    places: Vec<Place>,
    filters: Vec<Filter>,
    filter_index: usize,
    show_hidden: bool,
    selection: Selection,
    cursor: Option<PathBuf>,
    file_name: String,
    /// The user typed the name (as opposed to it following the selection).
    name_edited: bool,
    /// Raw listing of the current folder, or why it could not be read.
    listing: Option<Result<Vec<Entry>, String>>,
}

impl FilePicker {
    /// `filters` empty means "all files".
    pub fn new(
        source: Rc<dyn DirSource>,
        mode: PickerMode,
        start: impl Into<PathBuf>,
        filters: Vec<Filter>,
    ) -> Self {
        let start = start.into();
        let filters = if filters.is_empty() {
            vec![Filter::all()]
        } else {
            filters
        };
        let mut tree = ExplorerTree::new(source.clone(), &start);
        tree.filter = filters[0].clone();
        tree.dirs_only = mode == PickerMode::PickFolder;
        Self {
            mode,
            view_mode: ViewMode::Tree,
            source,
            nav: Navigator::new(start),
            tree,
            places: storage_places(),
            filters,
            filter_index: 0,
            show_hidden: false,
            selection: Selection::new(),
            cursor: None,
            file_name: String::new(),
            name_edited: false,
            listing: None,
        }
    }

    pub fn with_places(mut self, places: Vec<Place>) -> Self {
        self.places = places;
        self
    }

    pub fn mode(&self) -> PickerMode {
        self.mode
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view_mode
    }

    pub fn set_view_mode(&mut self, mode: ViewMode) {
        self.view_mode = mode;
    }

    // ----- places & bookmarks --------------------------------------------

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    pub fn add_bookmark(&mut self) -> bool {
        let cur = self.nav.current().to_path_buf();
        if self
            .places
            .iter()
            .any(|p| p.group == PlaceGroup::Bookmark && p.path == cur)
        {
            return false;
        }
        let name = cur
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cur.to_string_lossy().into_owned());
        self.places.push(Place {
            name,
            path: cur,
            group: PlaceGroup::Bookmark,
        });
        true
    }

    pub fn remove_bookmark(&mut self, path: &Path) -> bool {
        let before = self.places.len();
        self.places
            .retain(|p| !(p.group == PlaceGroup::Bookmark && p.path == path));
        self.places.len() != before
    }

    // ----- location ------------------------------------------------------

    pub fn current_dir(&self) -> &Path {
        self.nav.current()
    }

    pub fn segments(&self) -> Vec<Segment> {
        self.nav.segments()
    }

    pub fn can_back(&self) -> bool {
        self.nav.can_back()
    }

    pub fn can_forward(&self) -> bool {
        self.nav.can_forward()
    }

    pub fn can_up(&self) -> bool {
        self.nav.can_up()
    }

    fn moved(&mut self) {
        self.listing = None;
        self.selection.clear();
        self.cursor = None;
        if !self.name_edited {
            self.file_name.clear();
        }
        self.tree.set_root(self.nav.current());
    }

    /// Opens a folder (breadcrumb segment, bookmark, double-clicked folder, typed path).
    pub fn navigate(&mut self, path: impl Into<PathBuf>) {
        self.nav.go(normalize(&path.into()));
        self.moved();
    }

    pub fn back(&mut self) {
        if self.nav.back() {
            self.moved();
        }
    }

    pub fn forward(&mut self) {
        if self.nav.forward() {
            self.moved();
        }
    }

    pub fn up(&mut self) {
        if self.nav.up() {
            self.moved();
        }
    }

    /// Re-reads the disk.
    pub fn refresh(&mut self) {
        self.listing = None;
        self.tree.reload();
        let alive = self.visible_paths();
        self.selection.retain(|p| alive.iter().any(|a| a == p));
    }

    // ----- filters -------------------------------------------------------

    pub fn filters(&self) -> &[Filter] {
        &self.filters
    }

    pub fn filter_index(&self) -> usize {
        self.filter_index
    }

    pub fn set_filter(&mut self, index: usize) {
        if index < self.filters.len() {
            self.filter_index = index;
            self.tree.filter = self.filters[index].clone();
        }
    }

    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    pub fn set_show_hidden(&mut self, on: bool) {
        self.show_hidden = on;
        self.tree.show_hidden = on;
    }

    // ----- views ---------------------------------------------------------

    /// The expandable tree's visible rows (folders + filtered files under `current_dir`).
    pub fn tree_rows(&mut self) -> Vec<TreeRow> {
        self.tree.rows()
    }

    pub fn tree_toggle(&mut self, path: &Path) {
        self.tree.toggle(path);
    }

    pub fn tree_key_left(&mut self, path: &Path) {
        if let Some(parent) = self.tree.key_left(path) {
            self.click(&parent, false, false);
        }
    }

    pub fn tree_key_right(&mut self, path: &Path) {
        if let Some(child) = self.tree.key_right(path) {
            self.click(&child, false, false);
        }
    }

    fn read_listing(&mut self) -> &Result<Vec<Entry>, String> {
        if self.listing.is_none() {
            let dir = self.nav.current().to_path_buf();
            self.listing = Some(
                self.source
                    .list(&dir)
                    .map_err(|e| format!("Cannot read {}: {e}", dir.display())),
            );
        }
        self.listing.as_ref().expect("filled above")
    }

    /// Why the current folder could not be listed, if it could not.
    pub fn error(&mut self) -> Option<String> {
        self.read_listing().as_ref().err().cloned()
    }

    /// The current folder's direct entries (for Grid mode), folders first, after hidden / mode / extension filtering.
    pub fn list(&mut self) -> Vec<Entry> {
        let raw = match self.read_listing() {
            Ok(raw) => raw.clone(),
            Err(_) => Vec::new(),
        };
        refine(
            raw,
            ListOptions {
                show_hidden: self.show_hidden,
                dirs_only: self.mode == PickerMode::PickFolder,
                filter: &self.filters[self.filter_index],
            },
        )
    }

    /// Paths currently visible in the active view mode, in display order.
    pub fn visible_paths(&mut self) -> Vec<String> {
        match self.view_mode {
            ViewMode::Tree => self
                .tree_rows()
                .into_iter()
                .map(|r| r.path.to_string_lossy().into_owned())
                .collect(),
            ViewMode::Grid => self
                .list()
                .into_iter()
                .map(|e| e.path.to_string_lossy().into_owned())
                .collect(),
        }
    }

    /// Where the keyboard cursor sits among `rows` (from [`Self::tree_rows`]).
    pub fn tree_cursor_index(&self, rows: &[TreeRow]) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        rows.iter().position(|r| r.path == cursor)
    }

    /// Where the keyboard cursor sits among `entries` (from [`Self::list`]).
    pub fn cursor_index(&self, entries: &[Entry]) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        entries.iter().position(|e| e.path == cursor)
    }

    // ----- selection -----------------------------------------------------

    pub fn is_selected(&self, path: &Path) -> bool {
        self.selection.is_selected(&path.to_string_lossy())
    }

    pub fn selected(&self) -> Vec<PathBuf> {
        self.selection
            .paths()
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }

    pub fn cursor(&self) -> Option<&Path> {
        self.cursor.as_deref()
    }

    /// A click on a row or tile. `ctrl` toggles and `shift` extends (open-several mode only).
    pub fn click(&mut self, path: &Path, ctrl: bool, shift: bool) {
        let key = path.to_string_lossy().into_owned();
        if self.mode.multi() && shift {
            let ordered = self.visible_paths();
            self.selection.select_range(&ordered, &key, ctrl);
        } else if self.mode.multi() && ctrl {
            self.selection.toggle(&key);
        } else {
            self.selection.select_only(&key);
        }
        self.cursor = Some(path.to_path_buf());
        self.name_edited = false;
        self.sync_name();
    }

    /// Selects the `index`th visible item in the active view mode.
    pub fn select_index(&mut self, index: usize) {
        let path = self.visible_paths().get(index).map(PathBuf::from);
        if let Some(path) = path {
            self.click(&path, false, false);
        }
    }

    pub fn select_all(&mut self) {
        if !self.mode.multi() {
            return;
        }
        let files: Vec<String> = match self.view_mode {
            ViewMode::Tree => self
                .tree_rows()
                .into_iter()
                .filter(|r| !r.is_dir)
                .map(|r| r.path.to_string_lossy().into_owned())
                .collect(),
            ViewMode::Grid => self
                .list()
                .into_iter()
                .filter(|e| !e.is_dir)
                .map(|e| e.path.to_string_lossy().into_owned())
                .collect(),
        };
        self.selection.clear();
        self.selection.select_all(files);
        self.name_edited = false;
        self.sync_name();
    }

    /// The name field follows what is selected, unless the user typed.
    fn sync_name(&mut self) {
        if self.name_edited {
            return;
        }
        let sel = self.selected();
        self.file_name = match sel.as_slice() {
            [one] => one
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            [] => String::new(),
            many => many
                .iter()
                .filter_map(|p| p.file_name())
                .map(|n| format!("\"{}\"", n.to_string_lossy()))
                .collect::<Vec<_>>()
                .join(" "),
        };
    }

    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    pub fn set_file_name(&mut self, text: impl Into<String>) {
        self.file_name = text.into();
        self.name_edited = true;
    }

    // ----- confirming ----------------------------------------------------

    /// The Cancel button.
    pub fn cancel(&self) -> Outcome {
        Outcome::Cancelled
    }

    /// Makes a folder named `name` in the current folder and selects it.
    pub fn create_folder(&mut self, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(format!("\"{name}\" is not a valid folder name."));
        }
        let path = self.nav.current().join(name);
        if self.source.exists(&path) {
            return Err(format!("{} already exists.", path.display()));
        }
        self.source
            .create_dir(&path)
            .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
        self.refresh();
        self.selection.select_only(&path.to_string_lossy());
        self.cursor = Some(path.clone());
        self.file_name.clear();
        self.name_edited = false;
        Ok(path)
    }

    /// Double-click / Return on a row or tile: opens a folder, or picks a file.
    pub fn activate(&mut self, path: &Path) -> Outcome {
        if self.source.is_dir(path) {
            self.navigate(path);
            return Outcome::Navigated;
        }
        self.click(path, false, false);
        self.confirm()
    }

    /// The OK button.
    pub fn confirm(&mut self) -> Outcome {
        let typed = self.name_edited && !self.file_name.trim().is_empty();
        match self.mode {
            PickerMode::PickFolder => self.confirm_folder(typed),
            PickerMode::Save => self.confirm_save(typed),
            PickerMode::OpenFile | PickerMode::OpenFiles => self.confirm_open(typed),
        }
    }

    fn resolve(&self, text: &str) -> PathBuf {
        let p = Path::new(text.trim());
        if p.is_absolute() {
            normalize(p)
        } else {
            normalize(&self.nav.current().join(p))
        }
    }

    fn confirm_folder(&mut self, typed: bool) -> Outcome {
        let target = if typed {
            self.resolve(&self.file_name.clone())
        } else {
            self.selected()
                .into_iter()
                .next()
                .unwrap_or_else(|| self.nav.current().to_path_buf())
        };
        if !self.source.exists(&target) {
            Outcome::Rejected(Reject::NotFound(target))
        } else if !self.source.is_dir(&target) {
            Outcome::Rejected(Reject::NotAFolder(target))
        } else {
            Outcome::Done(vec![target])
        }
    }

    fn confirm_save(&mut self, typed: bool) -> Outcome {
        let mut target = if typed {
            self.resolve(&self.file_name.clone())
        } else {
            match self.selected().as_slice() {
                [one] => one.clone(),
                _ => return Outcome::Rejected(Reject::NothingSelected),
            }
        };
        if self.source.is_dir(&target) {
            self.name_edited = false;
            self.navigate(target);
            return Outcome::Navigated;
        }
        if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty())
            && !self.source.is_dir(parent)
        {
            return Outcome::Rejected(Reject::ParentNotFound(parent.to_path_buf()));
        }
        if target.extension().is_none()
            && let Some(ext) = self.filters[self.filter_index].default_extension()
        {
            target.set_extension(ext);
        }
        if self.source.exists(&target) {
            Outcome::ConfirmOverwrite(target)
        } else {
            Outcome::Done(vec![target])
        }
    }

    fn confirm_open(&mut self, typed: bool) -> Outcome {
        if typed {
            let target = self.resolve(&self.file_name.clone());
            return if self.source.is_dir(&target) {
                self.name_edited = false;
                self.navigate(target);
                Outcome::Navigated
            } else if self.source.exists(&target) {
                Outcome::Done(vec![target])
            } else {
                Outcome::Rejected(Reject::NotFound(target))
            };
        }
        let selected = self.selected();
        let (dirs, files): (Vec<_>, Vec<_>) =
            selected.into_iter().partition(|p| self.source.is_dir(p));
        if !files.is_empty() && !dirs.is_empty() {
            Outcome::Rejected(Reject::MixedSelection)
        } else if !files.is_empty() {
            Outcome::Done(files)
        } else if let [dir] = dirs.as_slice() {
            let dir = dir.clone();
            self.navigate(dir);
            Outcome::Navigated
        } else {
            Outcome::Rejected(Reject::NothingSelected)
        }
    }
}

/// Resolves `.` and `..` lexically (no disk access).
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

/// `1.4 MB`-style size text.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// `2026-12-12 20:43` (UTC), or an empty string for no date.
pub fn format_modified(time: Option<std::time::SystemTime>) -> String {
    let Some(secs) = time
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
    else {
        return String::new();
    };
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rem / 3_600,
        rem % 3_600 / 60
    )
}
