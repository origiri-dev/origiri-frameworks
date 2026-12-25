//! The editor's state machine: what is selected and on screen, and what the
//! pointer is doing to the keys. Pure Rust, no UI toolkit.

use std::collections::HashSet;

use origiri_selection::Selection;
use origiri_timeline::TimeAxis;

use crate::key::{
    Group, Handle, HandleMode, Interpolation, Key, SAME_TIME, Track, TrackKind, fit_handle, settle,
};
use crate::value_axis::ValueAxis;

/// How near the pointer must be to a key or handle (pixels).
const REACH: f64 = 8.0;
/// A press becomes a drag once it moved this far.
const DRAG_THRESHOLD: f64 = 4.0;
const WHEEL_ZOOM: f64 = 1.0015;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Every track is a row with its keys on it.
    #[default]
    Sheet,
    /// The chosen tracks as curves of value over time.
    Curves,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Primary,
    /// Drags the view.
    Middle,
}

/// What an edit makes of one track: all its keys, in time order. A key that
/// is missing is deleted.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackEdit {
    pub track: String,
    pub keys: Vec<Key>,
}

/// What the user asked the application to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Make these tracks so. A drag sends this on every move, always as the
    /// whole result: requests with the same `gesture` are one undo step.
    Edit {
        gesture: u64,
        tracks: Vec<TrackEdit>,
    },
    /// Add a key at `time`, with the value the track has there.
    Insert { track: String, time: f64 },
    /// Move the playhead.
    Seek(f64),
}

/// What the selected keys have in common (`None`: they differ).
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedKeys {
    pub count: usize,
    pub time: Option<f64>,
    /// Only when every one is on a number track.
    pub value: Option<f64>,
    pub interpolation: Option<Interpolation>,
    pub handles: Option<HandleMode>,
    /// Whether any is on a number track, the only ones with handle modes.
    pub any_number: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row {
    /// Every key of every track.
    All,
    /// Every key of one group.
    Group(usize),
    Track(usize, usize),
}

/// What the pointer is dragging.
#[derive(Debug, Clone)]
enum Drag {
    Keys {
        /// The grabbed key's time before the drag; it lands on frames.
        anchor: f64,
        /// Pressed on a selected key: released in place, it selects only it.
        select_only: Option<Vec<String>>,
        base: Vec<Track>,
    },
    Handle {
        key: String,
        out: bool,
        base: Vec<Track>,
    },
    /// Stretching the selected keys between `pivot` and the dragged end.
    Stretch {
        pivot: f64,
        end: f64,
        base: Vec<Track>,
    },
    Marquee {
        additive: bool,
    },
    Scrub,
    View,
}

#[derive(Debug, Clone)]
struct Gesture {
    id: u64,
    drag: Drag,
    /// Where it was pressed: on screen, and as time, value and sheet y,
    /// which stay put when the view scrolls under the pointer.
    press: (f64, f64),
    press_time: f64,
    press_value: f64,
    press_sheet_y: f64,
    last: (f64, f64),
    moved: bool,
}

#[derive(Debug, Default)]
pub struct KeyframeEditor {
    pub(crate) mode: Mode,
    pub(crate) axis: TimeAxis,
    pub(crate) values: ValueAxis,
    pub(crate) groups: Vec<Group>,
    folded: HashSet<String>,
    pub(crate) keys: Selection,
    pub(crate) tracks: Selection,
    pub(crate) playhead: Option<f64>,
    pub(crate) height: f64,
    pub(crate) row_height: f64,
    pub(crate) scroll_y: f64,
    free_time: bool,
    gesture: Option<Gesture>,
    gestures: u64,
    /// The tracks the value axis was last fitted to.
    fitted_tracks: Vec<String>,
}

impl KeyframeEditor {
    pub fn new() -> Self {
        Self::default()
    }

    // ----- what is shown ---------------------------------------------------

    /// The application's tracks as they are now. Call it after every change
    /// to them, also after applying a [`Request`].
    pub fn set_groups(&mut self, groups: Vec<Group>) {
        self.groups = groups;
        let ids: HashSet<&str> = all_tracks(&self.groups)
            .flat_map(|t| t.keys.iter().map(|k| k.id.as_str()))
            .collect();
        self.keys.retain(|id| ids.contains(id));
        let ids: HashSet<&str> = all_tracks(&self.groups).map(|t| t.id.as_str()).collect();
        self.tracks.retain(|id| ids.contains(id));
        self.clamp_scroll();
        self.fit_new_curves();
    }

    /// The animation's length and frame rate.
    pub fn set_time(&mut self, duration: f64, fps: f64) {
        self.axis.set_content(duration, fps);
    }

    /// `None` hides the playhead.
    pub fn set_playhead(&mut self, time: Option<f64>) {
        self.playhead = time;
    }

    /// The size of the lanes (without headers and ruler) and of one row.
    pub fn set_size(&mut self, width: f64, height: f64, row_height: f64) {
        self.axis.set_width(width);
        let resized = height != self.height;
        self.height = height;
        self.row_height = row_height;
        self.clamp_scroll();
        if resized {
            self.fit_values();
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Going to the curves chooses the tracks of the selected keys too, so
    /// what is selected is on screen.
    pub fn set_mode(&mut self, mode: Mode) {
        if mode == Mode::Curves && self.mode != mode {
            let ids: Vec<String> = self.selected_tracks().into_iter().map(|t| t.id).collect();
            self.tracks.select_all(ids);
        }
        self.mode = mode;
        self.fit_new_curves();
    }

    /// Whether dragged times land on frames (they do at first). Alt inverts
    /// it during a drag.
    pub fn snaps(&self) -> bool {
        !self.free_time
    }

    pub fn set_snaps(&mut self, on: bool) {
        self.free_time = !on;
    }

    /// Shows the whole animation, and the whole of the shown curves.
    pub fn fit(&mut self) {
        self.axis.fit();
        self.fit_values();
    }

    /// Scrolls to the playhead when it is out of view (while playing).
    pub fn reveal_playhead(&mut self) {
        if let Some(time) = self.playhead {
            self.axis.reveal(time);
        }
    }

    pub fn set_range_bar(&mut self, start: f64, end: f64) {
        self.axis.set_range_bar(start, end);
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.groups.is_empty() {
            rows.push(Row::All);
        }
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(g));
            if !self.folded.contains(&group.id) {
                rows.extend((0..group.tracks.len()).map(|t| Row::Track(g, t)));
            }
        }
        rows
    }

    pub(crate) fn is_folded(&self, group: &str) -> bool {
        self.folded.contains(group)
    }

    pub(crate) fn tracks_of(&self, row: Row) -> &[Track] {
        match row {
            Row::All => &[],
            Row::Group(g) => &self.groups[g].tracks,
            Row::Track(g, t) => std::slice::from_ref(&self.groups[g].tracks[t]),
        }
    }

    /// The keys on a row.
    pub(crate) fn keys_of(&self, row: Row) -> impl Iterator<Item = (&Track, &Key)> {
        let everything = matches!(row, Row::All).then(|| all_tracks(&self.groups));
        everything
            .into_iter()
            .flatten()
            .chain(self.tracks_of(row))
            .flat_map(|t| t.keys.iter().map(move |k| (t, k)))
    }

    /// The tracks the curves show: the chosen ones, or all when none is.
    pub(crate) fn curve_tracks(&self) -> Vec<&Track> {
        let with_curves = || all_tracks(&self.groups).filter(|t| t.kind != TrackKind::Event);
        let chosen: Vec<&Track> = with_curves()
            .filter(|t| self.tracks.is_selected(&t.id))
            .collect();
        if chosen.is_empty() {
            with_curves().collect()
        } else {
            chosen
        }
    }

    // ----- rows ------------------------------------------------------------

    /// A click on row `index` (of all rows): chooses its tracks for the
    /// curves. Ctrl or Shift adds to the chosen ones.
    pub fn click_row(&mut self, index: usize, modifiers: Modifiers) {
        let Some(&row) = self.rows().get(index) else {
            return;
        };
        let ids: Vec<String> = match row {
            Row::All => all_tracks(&self.groups).map(|t| t.id.clone()).collect(),
            row => self.tracks_of(row).iter().map(|t| t.id.clone()).collect(),
        };
        if modifiers.ctrl && ids.iter().all(|id| self.tracks.is_selected(id)) {
            self.tracks.retain(|id| !ids.iter().any(|i| i == id));
        } else {
            if !modifiers.ctrl && !modifiers.shift {
                self.tracks.clear();
                self.keys.clear();
            }
            self.tracks.select_all(ids);
        }
        self.fit_new_curves();
    }

    /// Folds or unfolds group row `index` (of all rows).
    pub fn toggle_row(&mut self, index: usize) {
        if let Some(Row::Group(g)) = self.rows().get(index).copied() {
            let id = &self.groups[g].id;
            if !self.folded.remove(id) {
                self.folded.insert(id.clone());
            }
            self.clamp_scroll();
        }
    }

    // ----- selection -------------------------------------------------------

    /// The selected keys as `(track, key)`, in time order: what copying
    /// takes.
    pub fn selected_keys(&self) -> Vec<(&Track, &Key)> {
        let mut keys: Vec<_> = self
            .keys_of(Row::All)
            .filter(|(_, k)| self.keys.is_selected(&k.id))
            .collect();
        keys.sort_by(|a, b| a.1.time.total_cmp(&b.1.time));
        keys
    }

    pub fn select_keys(&mut self, ids: impl IntoIterator<Item = impl Into<String>>) {
        self.keys.clear();
        self.keys.select_all(ids);
    }

    pub fn select_all(&mut self) {
        let ids: Vec<String> = match self.mode {
            Mode::Sheet => self.keys_of(Row::All).map(|(_, k)| k.id.clone()).collect(),
            Mode::Curves => self
                .curve_tracks()
                .iter()
                .flat_map(|t| t.keys.iter().map(|k| k.id.clone()))
                .collect(),
        };
        self.keys.select_all(ids);
    }

    pub fn clear_selection(&mut self) {
        self.keys.clear();
    }

    /// `None` when no key is selected.
    pub fn selected(&self) -> Option<SelectedKeys> {
        let keys = self.selected_keys();
        fn common<T: PartialEq>(mut items: impl Iterator<Item = T>) -> Option<T> {
            let first = items.next()?;
            items.all(|i| i == first).then_some(first)
        }
        let numbers = || keys.iter().filter(|(t, _)| t.kind == TrackKind::Number);
        (!keys.is_empty()).then(|| SelectedKeys {
            count: keys.len(),
            time: common(keys.iter().map(|(_, k)| k.time)),
            value: if numbers().count() == keys.len() {
                common(numbers().map(|(_, k)| k.value))
            } else {
                None
            },
            interpolation: common(
                keys.iter()
                    .filter(|(t, _)| t.kind != TrackKind::Event)
                    .map(|(_, k)| k.interpolation),
            ),
            handles: common(numbers().map(|(_, k)| k.handles)),
            any_number: numbers().next().is_some(),
        })
    }

    // ----- commands on the selected keys -----------------------------------

    pub fn delete_selected(&mut self) -> Option<Request> {
        let selected = self.keys.clone();
        self.command(|track| track.keys.retain(|k| !selected.is_selected(&k.id)))
    }

    pub fn set_interpolation(&mut self, interpolation: Interpolation) -> Option<Request> {
        self.command_on_keys(|kind, key| {
            if kind != TrackKind::Event {
                key.interpolation = interpolation;
            }
        })
    }

    pub fn set_handles(&mut self, mode: HandleMode) -> Option<Request> {
        self.command_on_keys(|kind, key| {
            if kind == TrackKind::Number {
                key.handles = mode;
                if mode == HandleMode::Aligned {
                    align(key, true);
                }
            }
        })
    }

    pub fn set_value(&mut self, value: f64) -> Option<Request> {
        self.command_on_keys(|kind, key| {
            if kind == TrackKind::Number {
                key.value = value;
            }
        })
    }

    /// Moves the selected keys by whole frames.
    pub fn nudge(&mut self, frames: i32) -> Option<Request> {
        let first = self.selected_keys().first()?.1.time;
        let by = (f64::from(frames) / self.axis.fps()).max(-first);
        let base = self.selected_tracks();
        let tracks = self.moved(&base, by, 0.0);
        let gesture = self.next_gesture();
        Some(self.edit(gesture, self.without_collisions(tracks), &base))
    }

    fn command_on_keys(&mut self, change: impl Fn(TrackKind, &mut Key)) -> Option<Request> {
        let selected = self.keys.clone();
        self.command(|track| {
            let kind = track.kind;
            for key in track
                .keys
                .iter_mut()
                .filter(|k| selected.is_selected(&k.id))
            {
                change(kind, key);
            }
        })
    }

    /// One edit of the tracks with selected keys; `None` if it changes
    /// nothing.
    fn command(&mut self, change: impl Fn(&mut Track)) -> Option<Request> {
        let base = self.selected_tracks();
        let mut tracks = base.clone();
        for track in &mut tracks {
            change(track);
            let shape = track.clone();
            settle(track, &shape);
        }
        if tracks == base {
            return None;
        }
        let gesture = self.next_gesture();
        Some(self.edit(gesture, tracks.clone(), &tracks))
    }

    // ----- pointer: the lanes ----------------------------------------------

    pub fn press(&mut self, x: f64, y: f64, button: Button, modifiers: Modifiers) {
        if button == Button::Middle {
            self.begin(Drag::View, x, y);
            return;
        }
        if self.mode == Mode::Curves
            && let Some((key, out)) = self.handle_at(x, y)
        {
            let base = self.tracks_with(&|k: &Key| k.id == key);
            self.begin(Drag::Handle { key, out, base }, x, y);
            return;
        }
        let Some((ids, anchor)) = self.keys_at(x, y) else {
            let additive = modifiers.shift || modifiers.ctrl;
            self.keys.begin_marquee();
            self.begin(Drag::Marquee { additive }, x, y);
            return;
        };
        let was_selected = ids.iter().all(|id| self.keys.is_selected(id));
        if modifiers.ctrl && was_selected {
            self.keys.retain(|id| !ids.iter().any(|i| i == id));
            return;
        }
        if !was_selected {
            if !modifiers.ctrl && !modifiers.shift {
                self.keys.clear();
            }
            self.keys.select_all(ids.iter().cloned());
        }
        let base = self.selected_tracks();
        let drag = Drag::Keys {
            anchor,
            select_only: (was_selected && !modifiers.shift).then_some(ids),
            base,
        };
        self.begin(drag, x, y);
    }

    /// The pointer moved, on the lanes or the ruler, wherever it was pressed.
    pub fn drag(&mut self, x: f64, y: f64, modifiers: Modifiers) -> Option<Request> {
        let mut gesture = self.gesture.take()?;
        let (dx, dy) = (x - gesture.press.0, y - gesture.press.1);
        gesture.moved |= dx.hypot(dy) >= DRAG_THRESHOLD;
        let request = if gesture.moved || matches!(gesture.drag, Drag::Scrub) {
            self.follow(&gesture, x, y, modifiers)
        } else {
            None
        };
        gesture.last = (x, y);
        self.gesture = Some(gesture);
        request
    }

    pub fn release(&mut self) -> Option<Request> {
        let gesture = self.gesture.take()?;
        match gesture.drag {
            Drag::Keys {
                select_only: Some(ids),
                ..
            } if !gesture.moved => {
                self.select_keys(ids);
                None
            }
            Drag::Marquee { additive: false } if !gesture.moved => {
                self.keys.clear();
                None
            }
            // Dropped keys replace the ones they landed on.
            Drag::Keys { base, .. } | Drag::Stretch { base, .. } if gesture.moved => {
                let dropped = self.same_tracks(&base);
                let kept = self.without_collisions(dropped.clone());
                (kept != dropped).then(|| self.edit(gesture.id, kept, &dropped))
            }
            _ => None,
        }
    }

    /// Escape: a drag of keys or handles puts them back. True when there was
    /// something to cancel (with the request that undoes it).
    pub fn cancel(&mut self) -> (bool, Option<Request>) {
        let Some(gesture) = self.gesture.take() else {
            return (false, None);
        };
        let request = match gesture.drag {
            Drag::Keys { base, .. } | Drag::Handle { base, .. } | Drag::Stretch { base, .. }
                if gesture.moved =>
            {
                Some(self.edit(gesture.id, base.clone(), &base))
            }
            Drag::Marquee { .. } => {
                self.keys.union_with_marquee_base(HashSet::new());
                None
            }
            _ => None,
        };
        (true, request)
    }

    pub fn is_dragging(&self) -> bool {
        self.gesture.is_some()
    }

    /// A double click on a track's lane or curve adds a key there.
    pub fn double_click(&mut self, x: f64, y: f64) -> Option<Request> {
        if self.keys_at(x, y).is_some() {
            return None;
        }
        let track = match self.mode {
            Mode::Sheet => match self.row_at(y)? {
                Row::Track(g, t) => &self.groups[g].tracks[t],
                _ => return None,
            },
            Mode::Curves => self.curve_at(x, y)?,
        };
        let time = self
            .landing(self.axis.time_at(x), Modifiers::default())
            .max(0.0);
        Some(Request::Insert {
            track: track.id.clone(),
            time,
        })
    }

    /// The wheel scrolls (Shift: sideways), with Ctrl it zooms the time and
    /// with Ctrl and Shift the values. Positive `dy` is up.
    pub fn wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64, modifiers: Modifiers) {
        match (modifiers.ctrl, modifiers.shift) {
            (true, true) if self.mode == Mode::Curves => {
                self.values.zoom_at(y, WHEEL_ZOOM.powf(dx + dy));
            }
            (true, _) => self.axis.zoom_at(x, WHEEL_ZOOM.powf(dx + dy)),
            (false, true) => self.axis.scroll(-(dx + dy)),
            (false, false) => {
                if dx != 0.0 {
                    self.axis.scroll(-dx);
                }
                self.scroll_rows_or_values(-dy);
            }
        }
    }

    /// Scrolls the rows (the wheel over the headers).
    pub fn scroll_rows(&mut self, dy: f64) {
        self.scroll_y += dy;
        self.clamp_scroll();
    }

    // ----- pointer: the ruler ----------------------------------------------

    /// A press on the ruler moves the playhead, or on an end of the selected
    /// span stretches it.
    pub fn press_ruler(&mut self, x: f64, modifiers: Modifiers) -> Option<Request> {
        if let Some((start, end)) = self.selected_span() {
            let near = |time: f64| (self.axis.x_of(time) - x).abs() <= REACH;
            let ends = if near(end) {
                Some((start, end))
            } else if near(start) {
                Some((end, start))
            } else {
                None
            };
            if let Some((pivot, end)) = ends {
                let base = self.selected_tracks();
                self.begin(Drag::Stretch { pivot, end, base }, x, 0.0);
                return None;
            }
        }
        self.begin(Drag::Scrub, x, 0.0);
        self.drag(x, 0.0, modifiers)
    }

    /// The first and last selected time, when they differ.
    pub(crate) fn selected_span(&self) -> Option<(f64, f64)> {
        let keys = self.selected_keys();
        let (first, last) = (keys.first()?.1.time, keys.last()?.1.time);
        (last - first > SAME_TIME).then_some((first, last))
    }

    // ----- gestures --------------------------------------------------------

    fn next_gesture(&mut self) -> u64 {
        self.gestures += 1;
        self.gestures
    }

    fn begin(&mut self, drag: Drag, x: f64, y: f64) {
        let id = self.next_gesture();
        self.gesture = Some(Gesture {
            id,
            drag,
            press: (x, y),
            press_time: self.axis.time_at(x),
            press_value: self.values.value_at(y),
            press_sheet_y: y + self.scroll_y,
            last: (x, y),
            moved: false,
        });
    }

    fn follow(&mut self, g: &Gesture, x: f64, y: f64, modifiers: Modifiers) -> Option<Request> {
        let by_time = self.axis.time_at(x) - g.press_time;
        let by_value = self.values.value_at(y) - g.press_value;
        match &g.drag {
            Drag::Keys { anchor, base, .. } => {
                let first = base
                    .iter()
                    .flat_map(|t| &t.keys)
                    .filter(|k| self.keys.is_selected(&k.id))
                    .map(|k| k.time)
                    .fold(f64::MAX, f64::min);
                let mut by = self.landing(anchor + by_time, modifiers) - anchor;
                by = by.max(-first);
                let mut value = if self.mode == Mode::Curves {
                    by_value
                } else {
                    0.0
                };
                // Shift keeps to the direction dragged furthest.
                if modifiers.shift && self.mode == Mode::Curves {
                    if (x - g.press.0).abs() >= (y - g.press.1).abs() {
                        value = 0.0;
                    } else {
                        by = 0.0;
                    }
                }
                let tracks = self.moved(base, by, value);
                Some(self.edit(g.id, tracks, base))
            }
            Drag::Handle { key, out, base } => {
                let mut tracks = base.clone();
                for track in &mut tracks {
                    self.pull_handle(track, key, *out, x, y, modifiers);
                }
                let shape = tracks.clone();
                Some(self.edit(g.id, tracks, &shape))
            }
            Drag::Stretch { pivot, end, base } => {
                let to = self.landing(end + by_time, modifiers).max(0.0);
                let factor = ((to - pivot) / (end - pivot)).max(0.0);
                let mut tracks = base.clone();
                for track in &mut tracks {
                    for key in &mut track.keys {
                        if self.keys.is_selected(&key.id) {
                            let time = pivot + (key.time - pivot) * factor;
                            key.time = self.landing(time, modifiers).max(0.0);
                            key.handle_in.time *= factor;
                            key.handle_out.time *= factor;
                        }
                    }
                }
                Some(self.edit(g.id, tracks, base))
            }
            Drag::Marquee { additive } => {
                let ids = self.keys_in(g, x, y);
                if *additive {
                    self.keys.union_with_marquee_base(ids);
                } else {
                    self.keys.replace_with(ids);
                }
                None
            }
            Drag::Scrub => {
                let time = self.landing(self.axis.time_at(x), modifiers);
                Some(Request::Seek(time.clamp(0.0, self.axis.duration())))
            }
            Drag::View => {
                self.axis.scroll(g.last.0 - x);
                self.scroll_rows_or_values(g.last.1 - y);
                None
            }
        }
    }

    /// Where a dragged time ends up: on a frame, unless snapping is off.
    fn landing(&self, time: f64, modifiers: Modifiers) -> f64 {
        if self.snaps() != modifiers.alt {
            self.axis.snap(time)
        } else {
            time
        }
    }

    fn moved(&self, base: &[Track], by_time: f64, by_value: f64) -> Vec<Track> {
        let mut tracks = base.to_vec();
        for track in &mut tracks {
            let numbers = track.kind == TrackKind::Number;
            for key in &mut track.keys {
                if self.keys.is_selected(&key.id) {
                    key.time += by_time;
                    if numbers {
                        key.value += by_value;
                    }
                }
            }
        }
        tracks
    }

    fn pull_handle(&self, track: &mut Track, id: &str, out: bool, x: f64, y: f64, m: Modifiers) {
        let Some(n) = track.keys.iter().position(|k| k.id == id) else {
            return;
        };
        let neighbor = if out {
            n.checked_add(1)
        } else {
            n.checked_sub(1)
        };
        let Some(span) = neighbor
            .and_then(|i| track.keys.get(i))
            .map(|k| (k.time - track.keys[n].time).abs())
        else {
            return;
        };
        let number = track.kind == TrackKind::Number;
        let key = &mut track.keys[n];
        let reach = self.axis.time_at(x) - key.time;
        let handle = Handle {
            time: if out {
                reach.clamp(0.0, span)
            } else {
                reach.clamp(-span, 0.0)
            },
            value: self.values.value_at(y) - key.value,
        };
        if out {
            key.handle_out = handle;
        } else {
            key.handle_in = handle;
        }
        if m.alt || !number {
            key.handles = HandleMode::Free;
        } else if key.handles != HandleMode::Free {
            key.handles = HandleMode::Aligned;
            align(key, out);
        }
    }

    /// Takes `tracks` over and asks the application to do the same.
    fn edit(&mut self, gesture: u64, mut tracks: Vec<Track>, shape: &[Track]) -> Request {
        for track in &mut tracks {
            let shape = shape.iter().find(|s| s.id == track.id).cloned();
            let shape = shape.unwrap_or_else(|| track.clone());
            settle(track, &shape);
            if let Some(own) = all_tracks_mut(&mut self.groups).find(|t| t.id == track.id) {
                own.keys.clone_from(&track.keys);
            }
        }
        let groups = &self.groups;
        self.keys
            .retain(|id| all_tracks(groups).any(|t| t.keys.iter().any(|k| k.id == id)));
        Request::Edit {
            gesture,
            tracks: tracks
                .into_iter()
                .map(|t| TrackEdit {
                    track: t.id,
                    keys: t.keys,
                })
                .collect(),
        }
    }

    /// `tracks` without the keys that selected ones now cover, and with one
    /// key where several selected ones came together.
    fn without_collisions(&self, mut tracks: Vec<Track>) -> Vec<Track> {
        for track in &mut tracks {
            let mut kept: Vec<f64> = Vec::new();
            let covered =
                |times: &[f64], key: &Key| times.iter().any(|t| (t - key.time).abs() < SAME_TIME);
            let mut dropped = HashSet::new();
            for key in track.keys.iter().filter(|k| self.keys.is_selected(&k.id)) {
                if covered(&kept, key) {
                    dropped.insert(key.id.clone());
                } else {
                    kept.push(key.time);
                }
            }
            track.keys.retain(|k| {
                if self.keys.is_selected(&k.id) {
                    !dropped.contains(&k.id)
                } else {
                    !covered(&kept, k)
                }
            });
        }
        tracks
    }

    fn tracks_with(&self, wanted: &dyn Fn(&Key) -> bool) -> Vec<Track> {
        all_tracks(&self.groups)
            .filter(|t| t.keys.iter().any(wanted))
            .cloned()
            .collect()
    }

    fn selected_tracks(&self) -> Vec<Track> {
        self.tracks_with(&|k: &Key| self.keys.is_selected(&k.id))
    }

    /// The present state of the tracks in `base`.
    fn same_tracks(&self, base: &[Track]) -> Vec<Track> {
        all_tracks(&self.groups)
            .filter(|t| base.iter().any(|b| b.id == t.id))
            .cloned()
            .collect()
    }

    // ----- what is under the pointer ---------------------------------------

    fn row_at(&self, y: f64) -> Option<Row> {
        if self.row_height <= 0.0 || y + self.scroll_y < 0.0 {
            return None;
        }
        let index = ((y + self.scroll_y) / self.row_height) as usize;
        self.rows().get(index).copied()
    }

    /// The keys at a point and their time. A row that sums up several tracks
    /// has all their keys of that time.
    fn keys_at(&self, x: f64, y: f64) -> Option<(Vec<String>, f64)> {
        let nearest = |keys: &mut dyn Iterator<Item = (f64, &Key)>| {
            keys.filter(|(distance, _)| *distance <= REACH)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, key)| key.clone())
        };
        match self.mode {
            Mode::Sheet => {
                let row = self.row_at(y)?;
                let distance = |k: &Key| (self.axis.x_of(k.time) - x).abs();
                let hit = nearest(&mut self.keys_of(row).map(|(_, k)| (distance(k), k)))?;
                let ids = self
                    .keys_of(row)
                    .filter(|(_, k)| (k.time - hit.time).abs() < SAME_TIME)
                    .map(|(_, k)| k.id.clone())
                    .collect();
                Some((ids, hit.time))
            }
            Mode::Curves => {
                let tracks = self.curve_tracks();
                let hit = nearest(&mut tracks.iter().flat_map(|t| &t.keys).map(|k| {
                    let (dx, dy) = (self.axis.x_of(k.time) - x, self.values.y_of(k.value) - y);
                    (dx.hypot(dy), k)
                }))?;
                Some((vec![hit.id], hit.time))
            }
        }
    }

    fn keys_in(&self, g: &Gesture, x: f64, y: f64) -> HashSet<String> {
        let (from, to) = sorted(g.press_time, self.axis.time_at(x));
        let in_time = |k: &Key| k.time >= from && k.time <= to;
        match self.mode {
            Mode::Sheet => {
                let (top, bottom) = sorted(g.press_sheet_y, y + self.scroll_y);
                self.rows()
                    .into_iter()
                    .enumerate()
                    .filter(|(n, row)| {
                        // The middle of a summary row would take in keys of
                        // rows the box does not touch; only tracks count,
                        // and a folded group stands for its own.
                        let middle = (*n as f64 + 0.5) * self.row_height;
                        let stands = match row {
                            Row::All => false,
                            Row::Group(g) => self.is_folded(&self.groups[*g].id),
                            Row::Track(..) => true,
                        };
                        stands && middle >= top && middle <= bottom
                    })
                    .flat_map(|(_, row)| self.keys_of(row).map(|(_, k)| k))
                    .filter(|k| in_time(k))
                    .map(|k| k.id.clone())
                    .collect()
            }
            Mode::Curves => {
                let (low, high) = sorted(g.press_value, self.values.value_at(y));
                self.curve_tracks()
                    .iter()
                    .flat_map(|t| &t.keys)
                    .filter(|k| in_time(k) && k.value >= low && k.value <= high)
                    .map(|k| k.id.clone())
                    .collect()
            }
        }
    }

    /// The box being dragged, as `(x, y, width, height)`.
    pub(crate) fn marquee(&self) -> Option<(f64, f64, f64, f64)> {
        let g = self.gesture.as_ref()?;
        if !g.moved || !matches!(g.drag, Drag::Marquee { .. }) {
            return None;
        }
        let y = match self.mode {
            Mode::Sheet => g.press_sheet_y - self.scroll_y,
            Mode::Curves => self.values.y_of(g.press_value),
        };
        let (left, right) = sorted(self.axis.x_of(g.press_time), g.last.0);
        let (top, bottom) = sorted(y, g.last.1);
        Some((left, top, right - left, bottom - top))
    }

    /// The handles on screen: `(key, is the out handle, where)`. Only the
    /// selected keys show theirs, on the sides where a curve uses them.
    pub(crate) fn handles(&self) -> Vec<(&Key, bool, Handle)> {
        if self.mode != Mode::Curves {
            return Vec::new();
        }
        let mut handles = Vec::new();
        for track in self.curve_tracks() {
            for (n, key) in track.keys.iter().enumerate() {
                if !self.keys.is_selected(&key.id) {
                    continue;
                }
                let previous = n.checked_sub(1).map(|p| &track.keys[p]);
                if let Some(p) = previous.filter(|p| p.interpolation == Interpolation::Bezier) {
                    handles.push((key, false, fit_handle(key.handle_in, key.time - p.time)));
                }
                if let Some(next) = track.keys.get(n + 1)
                    && key.interpolation == Interpolation::Bezier
                {
                    handles.push((key, true, fit_handle(key.handle_out, next.time - key.time)));
                }
            }
        }
        handles
    }

    pub(crate) fn handle_position(&self, key: &Key, handle: Handle) -> (f64, f64) {
        (
            self.axis.x_of(key.time + handle.time),
            self.values.y_of(key.value + handle.value),
        )
    }

    fn handle_at(&self, x: f64, y: f64) -> Option<(String, bool)> {
        let distance = |(hx, hy): (f64, f64), x: f64, y: f64| (hx - x).hypot(hy - y);
        // On top of its own key, the key is what is grabbed.
        let hit = self
            .handles()
            .into_iter()
            .map(|(key, out, handle)| {
                let at = self.handle_position(key, handle);
                let own = self.handle_position(key, Handle::default());
                (distance(at, x, y), distance(own, x, y), key, out)
            })
            .filter(|(d, own, ..)| *d <= REACH && d < own)
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((hit.2.id.clone(), hit.3))
    }

    /// The curve at a point.
    fn curve_at(&self, x: f64, y: f64) -> Option<&Track> {
        self.curve_tracks()
            .into_iter()
            .map(|track| (self.curve_distance(track, x, y), track))
            .filter(|(d, _)| *d <= REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, track)| track)
    }

    // ----- scrolling and fitting -------------------------------------------

    fn scroll_rows_or_values(&mut self, dy: f64) {
        match self.mode {
            Mode::Sheet => self.scroll_rows(dy),
            Mode::Curves => self.values.scroll(dy),
        }
    }

    fn clamp_scroll(&mut self) {
        let content = self.rows().len() as f64 * self.row_height;
        self.scroll_y = self.scroll_y.clamp(0.0, (content - self.height).max(0.0));
    }

    /// Refits the values when other curves are shown than before. Never for
    /// a change of their keys: the curves would jump under the pointer.
    fn fit_new_curves(&mut self) {
        if self.mode == Mode::Curves && self.gesture.is_none() {
            let shown: Vec<String> = self.curve_tracks().iter().map(|t| t.id.clone()).collect();
            if shown != self.fitted_tracks {
                self.fit_values();
            }
        }
    }

    fn fit_values(&mut self) {
        let tracks = self.curve_tracks();
        let ids = tracks.iter().map(|t| t.id.clone()).collect();
        let mut range: Option<(f64, f64)> = None;
        for key in tracks.iter().flat_map(|t| &t.keys) {
            for value in [
                key.value,
                key.value + key.handle_in.value,
                key.value + key.handle_out.value,
            ] {
                let (low, high) = range.unwrap_or((value, value));
                range = Some((low.min(value), high.max(value)));
            }
        }
        if let Some((low, high)) = range
            && self.height > 0.0
        {
            self.values.fit(low, high, self.height);
            self.fitted_tracks = ids;
        }
    }
}

/// Turns the handle that was not moved so both are on one line, keeping how
/// far it reaches in time.
fn align(key: &mut Key, by_out: bool) {
    let (lead, other) = if by_out {
        (key.handle_out, &mut key.handle_in)
    } else {
        (key.handle_in, &mut key.handle_out)
    };
    // Straight up has no slope: the lead stays a hair off it.
    let least = 1e-3 * if by_out { 1.0 } else { -1.0 };
    let time = if lead.time.abs() < 1e-3 {
        least
    } else {
        lead.time
    };
    other.value = lead.value / time * other.time;
}

pub(crate) fn all_tracks(groups: &[Group]) -> impl Iterator<Item = &Track> {
    groups.iter().flat_map(|g| &g.tracks)
}

fn all_tracks_mut(groups: &mut [Group]) -> impl Iterator<Item = &mut Track> {
    groups.iter_mut().flat_map(|g| &mut g.tracks)
}

fn sorted(a: f64, b: f64) -> (f64, f64) {
    if a <= b { (a, b) } else { (b, a) }
}

#[cfg(test)]
mod tests;
