use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use origiri_explorer::{
    DirSource, Entry, FilePicker, Filter, Navigator, Outcome, PickerMode, Place, PlaceGroup,
    Reject, ViewMode, normalize,
};

/// An in-memory disk: `dir/` entries end in `/`.
struct MemFs {
    dirs: BTreeMap<PathBuf, Vec<Entry>>,
}

fn entry(dir: &str, name: &str, is_dir: bool) -> Entry {
    Entry {
        name: name.into(),
        path: Path::new(dir).join(name),
        is_dir,
        is_symlink: false,
        is_broken_link: false,
        size: 10,
        modified: None,
    }
}

impl MemFs {
    fn new(items: &[&str]) -> Rc<Self> {
        let mut dirs: BTreeMap<PathBuf, Vec<Entry>> = BTreeMap::new();
        dirs.entry("/".into()).or_default();
        for item in items {
            let is_dir = item.ends_with('/');
            let path = Path::new(item.trim_end_matches('/'));
            let parent = path.parent().unwrap();
            dirs.entry(parent.into()).or_default().push(entry(
                parent.to_str().unwrap(),
                path.file_name().unwrap().to_str().unwrap(),
                is_dir,
            ));
            if is_dir {
                dirs.entry(path.into()).or_default();
            }
        }
        Rc::new(Self { dirs })
    }
}

impl DirSource for MemFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.dirs
            .get(dir)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn exists(&self, path: &Path) -> bool {
        self.dirs.contains_key(path) || self.dirs.values().flatten().any(|e| e.path == path)
    }
    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains_key(path)
    }
    fn create_dir(&self, _path: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

fn disk() -> Rc<MemFs> {
    MemFs::new(&[
        "/home/",
        "/home/me/",
        "/home/me/b.txt",
        "/home/me/a10.png",
        "/home/me/a2.png",
        "/home/me/.hidden",
        "/home/me/notes.md",
        "/home/me/docs/",
        "/home/me/docs/x.png",
    ])
}

fn names(p: &mut FilePicker) -> Vec<String> {
    p.list().into_iter().map(|e| e.name).collect()
}

fn picker(mode: PickerMode, filters: Vec<Filter>) -> FilePicker {
    FilePicker::new(disk(), mode, "/home/me", filters)
}

#[test]
fn list_sorts_folders_first_naturally_and_hides_dotfiles() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    assert_eq!(
        names(&mut p),
        ["docs", "a2.png", "a10.png", "b.txt", "notes.md"]
    );
    p.set_show_hidden(true);
    assert!(names(&mut p).contains(&".hidden".to_string()));
}

#[test]
fn filter_keeps_folders_and_matching_files() {
    let mut p = picker(
        PickerMode::OpenFile,
        vec![Filter::new("Images", ["PNG"]), Filter::all()],
    );
    assert_eq!(names(&mut p), ["docs", "a2.png", "a10.png"]);
    p.set_filter(1);
    assert_eq!(names(&mut p).len(), 5);
}

#[test]
fn folder_mode_lists_only_folders() {
    let mut p = picker(PickerMode::PickFolder, vec![]);
    assert_eq!(names(&mut p), ["docs"]);
}

#[test]
fn open_file_selects_one_and_returns_it() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    p.click(Path::new("/home/me/b.txt"), true, false); // Ctrl ignored: single mode
    p.click(Path::new("/home/me/notes.md"), true, false);
    assert_eq!(p.selected(), [PathBuf::from("/home/me/notes.md")]);
    assert_eq!(p.file_name(), "notes.md");
    assert_eq!(p.confirm(), Outcome::Done(vec!["/home/me/notes.md".into()]));
}

#[test]
fn open_files_supports_ctrl_and_shift() {
    let mut p = picker(PickerMode::OpenFiles, vec![]);
    p.click(Path::new("/home/me/a2.png"), false, false);
    p.click(Path::new("/home/me/notes.md"), false, true);
    assert_eq!(p.selected().len(), 4); // a2, a10, b, notes
    p.click(Path::new("/home/me/a10.png"), true, false);
    assert_eq!(p.selected().len(), 3);
    assert!(matches!(p.confirm(), Outcome::Done(v) if v.len() == 3));
}

#[test]
fn confirm_on_a_selected_folder_opens_it() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    p.click(Path::new("/home/me/docs"), false, false);
    assert_eq!(p.confirm(), Outcome::Navigated);
    assert_eq!(p.current_dir(), Path::new("/home/me/docs"));
    assert_eq!(names(&mut p), ["x.png"]);
}

#[test]
fn activate_file_picks_it_and_folder_enters_it() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    assert_eq!(p.activate(Path::new("/home/me/docs")), Outcome::Navigated);
    p.up();
    assert_eq!(
        p.activate(Path::new("/home/me/b.txt")),
        Outcome::Done(vec!["/home/me/b.txt".into()])
    );
}

#[test]
fn nothing_selected_is_rejected() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    assert_eq!(p.confirm(), Outcome::Rejected(Reject::NothingSelected));
}

#[test]
fn typed_name_resolves_against_current_folder() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    p.set_file_name("../me/b.txt");
    assert_eq!(p.confirm(), Outcome::Done(vec!["/home/me/b.txt".into()]));
    p.set_file_name("missing.txt");
    assert_eq!(
        p.confirm(),
        Outcome::Rejected(Reject::NotFound("/home/me/missing.txt".into()))
    );
    p.set_file_name("/home");
    assert_eq!(p.confirm(), Outcome::Navigated);
    assert_eq!(p.current_dir(), Path::new("/home"));
}

#[test]
fn folder_mode_defaults_to_current_folder() {
    let mut p = picker(PickerMode::PickFolder, vec![]);
    assert_eq!(p.confirm(), Outcome::Done(vec!["/home/me".into()]));
    p.click(Path::new("/home/me/docs"), false, false);
    assert_eq!(p.confirm(), Outcome::Done(vec!["/home/me/docs".into()]));
    p.set_file_name("b.txt");
    assert_eq!(
        p.confirm(),
        Outcome::Rejected(Reject::NotAFolder("/home/me/b.txt".into()))
    );
}

#[test]
fn save_adds_default_extension_and_asks_before_overwriting() {
    let mut p = picker(PickerMode::Save, vec![Filter::new("Text", ["txt"])]);
    p.set_file_name("fresh");
    assert_eq!(
        p.confirm(),
        Outcome::Done(vec!["/home/me/fresh.txt".into()])
    );
    p.set_file_name("b.txt");
    assert_eq!(
        p.confirm(),
        Outcome::ConfirmOverwrite("/home/me/b.txt".into())
    );
    p.set_file_name("");
    assert_eq!(p.confirm(), Outcome::Rejected(Reject::NothingSelected));
}

#[test]
fn clicking_a_file_in_save_mode_fills_the_name() {
    let mut p = picker(PickerMode::Save, vec![]);
    p.click(Path::new("/home/me/b.txt"), false, false);
    assert_eq!(p.file_name(), "b.txt");
}

#[test]
fn history_and_tree_follow_navigation() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    // Rooted at current_dir (/home/me): shows its children (folders + files) at depth 0.
    let rows = p.tree_rows();
    assert!(rows.iter().all(|r| r.depth == 0));
    assert!(rows.iter().any(|r| r.name == "docs" && r.is_dir));
    assert!(rows.iter().any(|r| r.name == "b.txt" && !r.is_dir));

    p.navigate("/home/me/docs");
    assert!(p.can_back());
    assert_eq!(
        p.tree_rows()
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["x.png"]
    );
    p.back();
    assert_eq!(p.current_dir(), Path::new("/home/me"));
    assert!(p.can_forward());
    p.forward();
    p.up();
    p.up();
    assert_eq!(p.current_dir(), Path::new("/home"));
    let home_rows = p.tree_rows();
    assert_eq!(
        home_rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["me"]
    );
}

#[test]
fn tree_expand_collapse_and_keys() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    let docs = PathBuf::from("/home/me/docs");
    let x_png = PathBuf::from("/home/me/docs/x.png");

    // Right opens closed folder; does not navigate current_dir.
    p.tree_key_right(&docs);
    assert_eq!(p.current_dir(), Path::new("/home/me"));
    let rows = p.tree_rows();
    let x_row = rows
        .iter()
        .find(|r| r.path == x_png)
        .expect("expanded child visible");
    assert_eq!(x_row.depth, 1);

    // Right on already-open folder moves selection/cursor to its first child.
    p.tree_key_right(&docs);
    assert_eq!(p.cursor(), Some(x_png.as_path()));

    // Left on child moves selection/cursor back to its parent folder.
    p.tree_key_left(&x_png);
    assert_eq!(p.cursor(), Some(docs.as_path()));

    // Left on open folder collapses it.
    p.tree_key_left(&docs);
    assert!(!p.tree_rows().iter().any(|r| r.path == x_png));
}

#[test]
fn tree_and_grid_selection_modes() {
    let mut p = picker(PickerMode::OpenFiles, vec![]);
    p.tree_toggle(Path::new("/home/me/docs"));
    assert_eq!(p.view_mode(), ViewMode::Tree);
    // Range select across expanded tree rows (docs -> x.png -> a2.png).
    p.click(Path::new("/home/me/docs"), false, false);
    p.click(Path::new("/home/me/a2.png"), false, true);
    assert_eq!(p.selected().len(), 3);

    p.set_view_mode(ViewMode::Grid);
    p.select_all();
    // Grid select_all picks only direct files (a2, a10, b, notes), not x.png inside docs.
    assert_eq!(p.selected().len(), 4);
}

#[test]
fn places_and_bookmarks() {
    let mut p = picker(PickerMode::OpenFile, vec![]).with_places(vec![Place {
        name: "Home".into(),
        path: "/home/me".into(),
        group: PlaceGroup::Storage,
    }]);
    assert_eq!(p.places().len(), 1);
    assert!(!p.places()[0].can_remove());

    p.navigate("/home/me/docs");
    assert!(p.add_bookmark());
    assert!(!p.add_bookmark()); // duplicate ignored
    assert_eq!(p.places().len(), 2);
    assert_eq!(p.places()[1].group, PlaceGroup::Bookmark);
    assert!(p.places()[1].can_remove());

    // Storage places cannot be removed; bookmarks can.
    assert!(!p.remove_bookmark(Path::new("/home/me")));
    assert!(p.remove_bookmark(Path::new("/home/me/docs")));
    assert_eq!(p.places().len(), 1);
}

#[test]
fn navigator_segments_and_normalize() {
    let n = Navigator::new("/a/b");
    let labels: Vec<_> = n.segments().into_iter().map(|s| s.label).collect();
    assert_eq!(labels, ["/", "a", "b"]);
    assert_eq!(normalize(Path::new("/a/./b/../c")), PathBuf::from("/a/c"));
}

#[test]
fn filter_matching() {
    let f = Filter::new("Images", ["*.png", ".JPG"]);
    assert!(f.matches("a.PNG") && f.matches("b.jpg"));
    assert!(!f.matches("png") && !f.matches(".png") && !f.matches("a.txt"));
    assert_eq!(f.display_label(), "Images (*.png, *.jpg)");
}

#[test]
fn modified_and_size_text() {
    use std::time::{Duration, UNIX_EPOCH};
    let t = UNIX_EPOCH + Duration::from_secs(1_781_297_000);
    assert_eq!(
        origiri_explorer::format_modified(Some(t)),
        "2026-06-12 20:43"
    );
    assert_eq!(origiri_explorer::format_modified(None), "");
    assert_eq!(origiri_explorer::format_size(1_500_000), "1.4 MB");
    assert_eq!(origiri_explorer::format_size(12), "12 B");
}

#[test]
fn current_and_cursor_indexes() {
    let mut p = picker(PickerMode::OpenFile, vec![]);
    p.click(Path::new("/home/me/b.txt"), false, false);
    let rows = p.tree_rows();
    assert_eq!(
        p.tree_cursor_index(&rows),
        rows.iter().position(|r| r.name == "b.txt")
    );
    let list = p.list();
    assert_eq!(
        p.cursor_index(&list),
        list.iter().position(|e| e.name == "b.txt")
    );
}

#[test]
fn natural_order_edge_cases() {
    let disk = MemFs::new(&[
        "/d/File10",
        "/d/file2",
        "/d/file02",
        "/d/File1",
        "/d/z",
        "/d/Z1",
        "/d/007",
        "/d/7",
        "/d/a_b",
        "/d/a-b",
    ]);
    let mut p = FilePicker::new(disk, PickerMode::OpenFile, "/d", vec![]);
    let order = names(&mut p);
    // Digits compare by value, letters ignore case, and the order is total
    // (every name appears exactly once).
    assert!(order.iter().position(|n| n == "File1") < order.iter().position(|n| n == "file2"));
    assert!(order.iter().position(|n| n == "file2") < order.iter().position(|n| n == "File10"));
    assert_eq!(order.len(), 10);
}
