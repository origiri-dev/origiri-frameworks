//! Panes that float over the others in the main window.
//!
//! What floats is a window of its own ([`WindowPanes`]) that is drawn in the main
//! one instead of by the system: a pane, tabs or a split, with all that can be done
//! to those. So the main window has the cells of several layouts. The ids in one
//! that floats begin at `slot * IDS` there, which is how an event finds back.
//!
//! - A drag of all that floats moves it; any other drag goes into a layout, that of
//!   the main window or of what floats at the point. With Shift it is the other way
//!   round: the one goes into a layout, the other begins to float.
//! - Folded it is as large as its name's icon and its menu's button.
//! - A pane alone whose view is as large as its content is as high as that is at the
//!   width the user gives it.
//! - The one pressed last is over the others.

use super::*;

/// How many ids each of the floating layouts has.
const IDS: i32 = 1_000_000;
/// The least that what floats is large.
pub const FLOAT_MIN: (f32, f32) = (120.0, 80.0);
/// How far from the pointer the corner is of what begins to float under it.
const GRAB: (f32, f32) = (40.0, 16.0);
/// How far what begins to float is from where it was.
const NUDGE: f32 = 24.0;
/// The layer of the contents of the panes; of a folded one shown over them; and of
/// the lowest that floats, with how far each is over the one below it. What an app
/// draws of its own for a cell goes on its layer, and the bars and frames of what
/// floats just below that.
const CONTENT: i32 = 20;
const OVERLAY: i32 = 30;
const FLOATS: i32 = 50;
const EACH: i32 = 10;

/// What a window is that floats in the main one. Its `area` is where it is there.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Float {
    /// Not zero, which is the main window's own layout.
    slot: i32,
    folded: bool,
    /// The highest is over the others.
    rank: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedFloat {
    x: f32,
    y: f32,
    folded: bool,
}

/// What floats, for its frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Floating {
    /// [`Cell::float`] of its cells.
    pub slot: i32,
    pub rect: Rect,
    /// That of its frame and bars: see [`Cell::layer`].
    pub layer: i32,
    pub folded: bool,
    /// Its height is that of what it shows: only its width is the user's.
    pub fitted: bool,
}

/// What is dragged, and what happens where it is let go.
pub(super) struct PaneDrag {
    /// The window it is from.
    window: WindowId,
    node: i32,
    group: Option<i32>,
    source: DragSource,
    /// The window it is dragged in.
    host: WindowId,
    title: String,
    at: (f32, f32),
    /// Where the pointer took hold of what floats, and where that was.
    held: Option<((f32, f32), Rect)>,
    landing: Option<Landing>,
}

enum Landing {
    /// What floats is there already.
    Moved,
    Floats(Rect),
    In(WindowId, DropTarget, DropMark),
}

impl WindowPanes {
    pub(super) fn slot(&self) -> i32 {
        self.float.as_ref().map_or(0, |f| f.slot)
    }

    fn is_folded(&self) -> bool {
        self.float.as_ref().is_some_and(|f| f.folded)
    }

    /// All of its layout is the node `id`.
    fn is_whole(&self, id: i32) -> bool {
        self.tree.root.as_ref().and_then(PaneNode::id) == Some(id)
    }

    /// Folds or unfolds all of it, if the node `id` is that.
    pub(super) fn fold_float(&mut self, id: i32) -> bool {
        let stays_open = |n: &PaneNode| n.bar().is_none_or(|bar| bar.stays_open);
        if !self.is_whole(id) || self.find(id).is_none_or(stays_open) {
            return false;
        }
        self.float.as_mut().is_some_and(|float| {
            float.folded = !float.folded;
            true
        })
    }

    /// Shows what a tab or a name stands for that is folded, as there is nothing in
    /// what floats that could show over the rest of it. True when that was so.
    pub(super) fn unfold_float(&mut self, leaf: i32) -> bool {
        let Some(float) = &mut self.float else {
            return false;
        };
        let was_folded = std::mem::take(&mut float.folded);
        let unfold = |bar: &mut PaneBar| std::mem::take(&mut bar.folded);
        self.tree.bar_mut(leaf).is_some_and(unfold) || was_folded
    }

    /// How high it is where that is up to what it shows: a pane alone
    /// ([`ViewDef::as_large_as_content`]).
    fn fitted_height(&self, metrics: &LayoutMetrics) -> Option<f32> {
        let Some(PaneNode::Pane {
            id, view_type, bar, ..
        }) = &self.tree.root
        else {
            return None;
        };
        let (view, (_, content)) = self.contents.get(id)?;
        if view != view_type || self.is_folded() {
            return None;
        }
        // Its bar is there always: above it, or beside it with room for its buttons.
        let around = metrics.group_content_margin() * 2.0 + metrics.split_gap();
        Some(if bar.left {
            (content + around).max(metrics.bar_size() * 4.0)
        } else {
            content + around + metrics.bar_size()
        })
    }

    /// Where it is in a main window of this size: all of it is inside.
    fn float_rect(&self, (w, h): (f32, f32), metrics: &LayoutMetrics) -> Rect {
        let (width, height) = if self.is_folded() {
            let bar = metrics.bar_size();
            // A tab that opens the list of them has a mark for that.
            let tabs = self.tree.root.as_ref().and_then(PaneNode::group_len);
            let mark = if tabs.unwrap_or(1) > 1 {
                bar / 2.0
            } else {
                0.0
            };
            let gap = metrics.split_gap();
            (bar * 2.0 + mark + gap, bar + gap)
        } else {
            let height = self.fitted_height(metrics).unwrap_or(self.area.h);
            (self.area.w.min(w), height.min(h))
        };
        Rect::new(
            self.area.x.min(w - width).max(0.0),
            self.area.y.min(h - height).max(0.0),
            width,
            height,
        )
    }

    /// Only its bar, which has no room for more than an icon and the menu.
    pub(super) fn folded_rects(
        &self,
        area: Rect,
        metrics: &LayoutMetrics,
        view: LayoutView,
    ) -> Option<Vec<PaneRect>> {
        if !self.is_folded() {
            return None;
        }
        let mut root = self.tree.root.clone()?;
        let bar = root.bar_mut()?;
        (bar.left, bar.hidden, bar.labels) = (false, false, BarLabels::Icons);
        let mut rects = layout_tree(&root, area, metrics, view);
        rects.retain(|r| {
            use CellKind::{Bar, BarMenu, Leaf, PaneName, TabLabel, TabMenu};
            matches!(r.kind, Leaf | Bar | PaneName | TabLabel | TabMenu | BarMenu)
        });
        rects.iter_mut().for_each(|r| r.folded = true);
        Some(rects)
    }
}

impl PaneEvent {
    /// The ids in it, all of which are of one layout.
    fn ids(&mut self) -> [Option<&mut i32>; 2] {
        match self {
            Self::SelectTab { group: id, .. }
            | Self::CloseTabs { group: id }
            | Self::CloseGroup { group: id }
            | Self::ToggleFold { leaf: id }
            | Self::ToggleBar { leaf: id }
            | Self::ToggleBarSide { leaf: id }
            | Self::ToggleFoldable { leaf: id }
            | Self::SetBarLabels { leaf: id, .. }
            | Self::ContentSize { pane: id, .. }
            | Self::ResizeOverlay { leaf: id, .. }
            | Self::ToggleMaximize { leaf: id }
            | Self::SetToolbarSize { toolbar: id, .. }
            | Self::SetToolbarLines { toolbar: id, .. }
            | Self::Activate { leaf: id }
            | Self::SwitchView { pane: id, .. }
            | Self::AddTab { leaf: id, .. }
            | Self::Split { leaf: id, .. }
            | Self::InsertView { split: id, .. }
            | Self::InsertToolbar { split: id, .. }
            | Self::PointDivider { split: id, .. }
            | Self::DividerStart { split: id, .. }
            | Self::DividerMove { split: id, .. } => [Some(id), None],
            Self::ClosePane { pane: id, group }
            | Self::MoveToWindow { pane: id, group }
            | Self::ToggleFloat { pane: id, group }
            | Self::DragMove {
                node: id, group, ..
            } => [Some(id), group.as_mut()],
            Self::Resized { .. }
            | Self::Measured { .. }
            | Self::CloseOverlay
            | Self::PlaceFloat { .. }
            | Self::DividerEnd
            | Self::DragEnd
            | Self::DragCancel => [None, None],
        }
    }
}

impl Panes {
    fn size(&self) -> (f32, f32) {
        (self.windows[0].area.w, self.windows[0].area.h)
    }

    /// Where a window's layout is in the window it is drawn in.
    pub(super) fn frame(&self, window: &WindowPanes) -> Rect {
        if window.float.is_some() {
            window.float_rect(self.size(), &self.metrics)
        } else {
            Rect::new(0.0, 0.0, window.area.w, window.area.h)
        }
    }

    fn floats(&self) -> impl Iterator<Item = (usize, &WindowPanes, &Float)> {
        let all = self.windows.iter().enumerate();
        all.filter_map(|(at, w)| Some((at, w, w.float.as_ref()?)))
    }

    /// How many float under it.
    fn height(&self, float: &Float) -> i32 {
        self.floats().filter(|(.., f)| f.rank < float.rank).count() as i32
    }

    /// What floats in the main window. The order stays while they come to the front.
    pub fn floating(&self) -> Vec<Floating> {
        let mut all: Vec<_> = self
            .floats()
            .map(|(_, w, float)| Floating {
                slot: float.slot,
                rect: round(self.frame(w)),
                layer: FLOATS + EACH * self.height(float),
                folded: float.folded,
                fitted: w.fitted_height(&self.metrics).is_some(),
            })
            .collect();
        all.sort_by_key(|f| f.slot);
        all
    }

    /// The layouts drawn in a window, its own first.
    pub(super) fn drawn_in(&self, window: WindowId) -> Vec<&WindowPanes> {
        let mut all: Vec<_> = self.window(window).into_iter().collect();
        if window == MAIN {
            let mut floats: Vec<_> = self.floats().map(|(_, w, _)| w).collect();
            floats.sort_by_key(|w| w.slot());
            all.extend(floats);
        }
        all
    }

    pub(super) fn layer(&self, window: &WindowPanes, overlay: bool) -> i32 {
        match &window.float {
            Some(float) => FLOATS + EACH * self.height(float) + 2,
            None if overlay => OVERLAY,
            None => CONTENT,
        }
    }

    /// The id in the window a layout is drawn in.
    pub(super) fn id_in_host(window: &WindowPanes, id: i32) -> i32 {
        if id < 0 { id } else { id + window.slot() * IDS }
    }

    /// Which layout an event of a window is about, and the event as it is there.
    pub(super) fn locate(&self, window: WindowId, mut event: PaneEvent) -> (WindowId, PaneEvent) {
        let ids = event.ids();
        let Some(slot) = ids[0]
            .as_deref()
            .map(|id| *id / IDS)
            .filter(|slot| *slot > 0)
        else {
            return (window, event);
        };
        for id in ids.into_iter().flatten() {
            *id %= IDS;
        }
        let float = self.windows.iter().find(|w| w.slot() == slot);
        if let (Some(float), PaneEvent::PointDivider { x, y, .. }) = (float, &mut event) {
            let frame = self.frame(float);
            (*x, *y) = (*x - frame.x, *y - frame.y);
        }
        // It may be gone already.
        (float.map_or(WindowId::MIN, |w| w.id), event)
    }

    /// The highest of what floats at a point of the main window, but for one.
    fn float_at(&self, (x, y): (f32, f32), but: Option<WindowId>) -> Option<usize> {
        let there = self
            .floats()
            .filter(|(_, w, _)| Some(w.id) != but && self.frame(w).contains(x, y));
        there.max_by_key(|(.., f)| f.rank).map(|(at, ..)| at)
    }

    /// Whether something floats at a point of the main window, given in the window's
    /// coordinates: what is below is not reached there.
    pub fn is_covered(&self, x: f32, y: f32) -> bool {
        let area = self.windows[0].area;
        self.float_at((x - area.x, y - area.y), None).is_some()
    }

    /// Brings what floats over the others. Whether that changed.
    fn raise(&mut self, at: usize) -> bool {
        let highest = self.floats().map(|(.., f)| f.rank).max().unwrap_or(0);
        match &mut self.windows[at].float {
            Some(float) if float.rank < highest => {
                float.rank = highest + 1;
                true
            }
            _ => false,
        }
    }

    /// The pane the user is in is one of all that are drawn in a window. A pinned
    /// view has no mark: it is what the app is about.
    pub(super) fn enter(&mut self, at: usize, leaf: i32) -> bool {
        let before: Vec<_> = self.windows.iter().map(|w| w.active).collect();
        let in_main = |w: &WindowPanes| w.id == MAIN || w.float.is_some();
        if in_main(&self.windows[at]) {
            let others = self.windows.iter_mut().filter(|w| in_main(w));
            others.for_each(|w| w.active = None);
        }
        self.windows[at].active = Some(leaf);
        self.unmark_pinned(at);
        let raised = self.raise(at);
        raised || self.windows.iter().map(|w| w.active).ne(before)
    }

    /// The layout at a point of a window, and the point in it.
    pub(super) fn layout_at(
        &self,
        window: WindowId,
        (x, y): (f32, f32),
    ) -> Option<(usize, (f32, f32))> {
        let own = self.windows.iter().position(|w| w.id == window)?;
        let float = (window == MAIN)
            .then(|| self.float_at((x, y), None))
            .flatten();
        let at = float.unwrap_or(own);
        let frame = self.frame(&self.windows[at]);
        Some((at, (x - frame.x, y - frame.y)))
    }

    fn new_float(&self) -> Float {
        let is_free = |slot: &i32| self.floats().all(|(.., f)| f.slot != *slot);
        Float {
            slot: (1..).find(is_free).unwrap_or(1),
            folded: false,
            rank: self.floats().map(|(.., f)| f.rank).max().unwrap_or(0) + 1,
        }
    }

    pub(super) fn add_float(&mut self, node: PaneNode, rect: Rect, home: Option<Home>) {
        let mut window = WindowPanes::new(self.next_window, node, (rect.w, rect.h), home);
        window.area = rect;
        window.float = Some(self.new_float());
        window.settle();
        self.next_window += 1;
        self.windows.push(window);
    }

    pub(super) fn saved_float(&self, window: &WindowPanes) -> Option<SavedFloat> {
        let float = window.float.as_ref()?;
        let Rect { x, y, .. } = window.area;
        let folded = float.folded;
        Some(SavedFloat { x, y, folded })
    }

    /// In the order they were saved, the lowest first.
    pub(super) fn load_float(&mut self, at: usize, saved: SavedFloat) {
        let float = self.new_float();
        let window = &mut self.windows[at];
        (window.area.x, window.area.y) = (saved.x, saved.y);
        window.float = Some(Float {
            folded: saved.folded,
            ..float
        });
    }

    /// The lowest first; what does not float is before that.
    pub(super) fn rank(window: &WindowPanes) -> i32 {
        window.float.as_ref().map_or(0, |f| f.rank)
    }

    /// Where a pane begins to float: as large as it was, but not so large that it
    /// hides the window, and a little off its place.
    fn float_size(&self, at: usize, leaf: i32) -> Rect {
        let (w, h) = self.size();
        let mut rects = self.rects(&self.windows[at]).into_iter();
        let leaf = rects.find(|r| r.kind == CellKind::Leaf && r.id == leaf);
        let was = leaf.map_or(Rect::new(0.0, 0.0, 280.0, 320.0), |r| r.rect);
        let size = |was: f32, room: f32, least: f32| was.min(room).max(least);
        Rect::new(
            was.x + NUDGE,
            was.y + NUDGE,
            size(was.w, w * 0.4, FLOAT_MIN.0 + 60.0),
            size(was.h, h * 0.6, FLOAT_MIN.1 + 60.0),
        )
    }

    /// Whether a pane can go somewhere else from the layout it is in.
    fn can_leave(&self, at: usize, node: i32, group: Option<i32>) -> bool {
        let w = &self.windows[at];
        let is_all = w.tree.root.as_ref().is_some_and(|root| root.is_all(node));
        !self.is_pinned(at, node)
            && !w.find(node).is_some_and(PaneNode::is_toolbar)
            && (at > 0 || group.is_some() || !is_all)
    }

    /// Takes a pane out of its layout, which is gone with its last one, but for that
    /// of the main window.
    fn leave(&mut self, at: usize, node: i32, group: Option<i32>) -> Option<(PaneNode, Home)> {
        let w = &mut self.windows[at];
        let last = w.tree.root.as_ref().is_some_and(|r| r.pane_count() == 1);
        if at > 0 && (w.is_whole(node) || last) {
            let node = w.find(node)?.clone();
            let window = self.windows.remove(at);
            return Some((node, window.home.unwrap_or_default()));
        }
        let home = w.home.clone();
        let (node, was) = w.take(node, group)?;
        // It is from the main window: there it goes back.
        Some((node, home.unwrap_or(was)))
    }

    /// Lets a pane or group float, or puts it back into the main layout.
    pub(super) fn toggle_float(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        if !self.can_leave(at, pane, group) {
            return false;
        }
        if self.windows[at].float.is_some() {
            let Some((node, home)) = self.leave(at, pane, group) else {
                return false;
            };
            self.main().put(node, &home);
            return true;
        }
        let mut rect = self.float_size(at, group.unwrap_or(pane));
        if at > 0 {
            // From a window of the system, which is not where this one is.
            let (w, h) = self.size();
            (rect.x, rect.y) = ((w - rect.w) / 2.0, (h - rect.h) / 2.0);
        }
        self.float_out(at, pane, group, rect)
    }

    fn float_out(&mut self, at: usize, pane: i32, group: Option<i32>, rect: Rect) -> bool {
        let Some((node, home)) = self.leave(at, pane, group) else {
            return false;
        };
        self.add_float(node, rect, Some(home));
        true
    }

    /// Of what floats: a pane, or all of it, gets a window of the system.
    pub(super) fn float_to_window(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        let size = (self.windows[at].area.w, self.windows[at].area.h);
        let Some((node, home)) = self.leave(at, pane, group) else {
            return false;
        };
        let window = WindowPanes::new(self.next_window, node, size, Some(home));
        self.next_window += 1;
        self.windows.push(window);
        true
    }

    /// Puts what floats at `rect`.
    pub(super) fn place_float(&mut self, slot: i32, rect: Rect) {
        let window = self
            .windows
            .iter_mut()
            .find(|w| w.float.is_some() && w.slot() == slot);
        if let Some(window) = window {
            window.area = Rect::new(
                rect.x,
                rect.y,
                rect.w.max(FLOAT_MIN.0),
                rect.h.max(FLOAT_MIN.1),
            );
        }
    }

    /// `ground`, `float`: see [`PaneEvent::DragMove`].
    pub(super) fn drag_move(
        &mut self,
        window: WindowId,
        node: i32,
        group: Option<i32>,
        (ground, float): (bool, bool),
        point: (f32, f32),
    ) {
        let last = self.drag.take();
        let Some(at) = self.windows.iter().position(|w| w.id == window) else {
            return;
        };
        let w = &self.windows[at];
        let whole = w.float.is_some() && group.is_none() && (ground || w.is_whole(node));
        let all = w.tree.root.as_ref().and_then(PaneNode::id);
        let node = all.filter(|_| whole).unwrap_or(node);
        let last = last.filter(|d| (d.window, d.node, d.group) == (window, node, group));
        let (Some(source), Some(dragged)) = (w.source(node, group), w.find(node).cloned()) else {
            return;
        };
        let host = if w.float.is_some() { MAIN } else { window };
        let frame = self.frame(w);
        let held = whole.then(|| {
            let grab = (point.0 - frame.x, point.1 - frame.y);
            last.and_then(|d| d.held).unwrap_or((grab, frame))
        });
        let title = match &dragged {
            PaneNode::Tabs { .. } | PaneNode::Split { .. } => "Tabs".to_string(),
            node => names_in(node)
                .pop()
                .map_or_else(String::new, |(_, title)| title),
        };
        let can_leave = self.can_leave(at, node, group);
        let landing = if whole != float {
            match held {
                Some((grab, _)) => {
                    let area = &mut self.windows[at].area;
                    (area.x, area.y) = (point.0 - grab.0, point.1 - grab.1);
                    // So that it follows at once when the pointer comes back.
                    let inside = self.frame(&self.windows[at]);
                    let area = &mut self.windows[at].area;
                    (area.x, area.y) = (inside.x, inside.y);
                    Some(Landing::Moved)
                }
                // Only the main window has room for what floats.
                None if can_leave && host == MAIN => {
                    let size = self.float_size(at, group.unwrap_or(node));
                    let (x, y) = (point.0 - GRAB.0, point.1 - GRAB.1);
                    Some(Landing::Floats(Rect { x, y, ..size }))
                }
                None => None,
            }
        } else {
            self.landing((at, host), &source, &dragged, whole, can_leave, point)
        };
        self.drag = Some(PaneDrag {
            window,
            node,
            group,
            source,
            host,
            title,
            at: point,
            held,
            landing,
        });
    }

    /// Which layout it goes into at a point, and where there.
    fn landing(
        &self,
        (from, host): (usize, WindowId),
        source: &DragSource,
        dragged: &PaneNode,
        whole: bool,
        can_leave: bool,
        point: (f32, f32),
    ) -> Option<Landing> {
        let own = self.windows.iter().position(|w| w.id == host)?;
        let but = whole.then(|| self.windows[from].id);
        let over = (host == MAIN).then(|| self.float_at(point, but)).flatten();
        let to = &self.windows[over.unwrap_or(own)];
        if to.is_folded() {
            return None;
        }
        let source = if to.id == self.windows[from].id {
            source.clone()
        } else if can_leave {
            DragSource::New {
                node: dragged.clone(),
            }
        } else {
            return None;
        };
        let frame = self.frame(to);
        let (x, y) = (point.0 - frame.x, point.1 - frame.y);
        let view = (&self.metrics, &self.titles);
        let (target, mark) =
            to.target_at(view, &self.registry, &source, (frame.w, frame.h), x, y)?;
        // Among tabs there are only panes.
        if matches!(dragged, PaneNode::Split { .. }) && mark.kind != DropKind::Beside {
            return None;
        }
        let rect = moved(mark.rect, frame);
        Some(Landing::In(to.id, target, DropMark { rect, ..mark }))
    }

    pub(super) fn drag_end(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let find = |panes: &Self, id| panes.windows.iter().position(|w| w.id == id);
        let Some(at) = find(self, drag.window) else {
            return false;
        };
        let changed = match drag.landing {
            None => false,
            Some(Landing::Moved) => true,
            Some(Landing::Floats(rect)) => self.float_out(at, drag.node, drag.group, rect),
            Some(Landing::In(window, target, _)) => {
                let Some(to) = find(self, window) else {
                    return false;
                };
                let source = if to == at {
                    drag.source
                } else {
                    match self.windows[at].find(drag.node) {
                        Some(node) => DragSource::New { node: node.clone() },
                        None => return false,
                    }
                };
                let landed = self.windows[to].land(&self.registry, source, target);
                if landed && to != at {
                    self.leave(at, drag.node, drag.group);
                }
                landed
            }
        };
        self.keep_pinned_open();
        changed
    }

    /// Nothing changes: what floats is back where it was.
    pub(super) fn drag_cancel(&mut self) {
        if let Some(drag) = self.drag.take()
            && let Some((_, was)) = drag.held
            && let Some(window) = self.windows.iter_mut().find(|w| w.id == drag.window)
        {
            (window.area.x, window.area.y) = (was.x, was.y);
        }
    }

    /// Where the pane dragged in a window would land.
    pub fn drop_mark(&self, window: WindowId) -> Option<DropMark> {
        let drag = self.drag.as_ref().filter(|d| d.host == window)?;
        match &drag.landing {
            Some(Landing::In(_, _, mark)) => Some(*mark),
            Some(Landing::Floats(rect)) => Some(DropMark {
                rect: *rect,
                kind: DropKind::Floats,
            }),
            Some(Landing::Moved) | None => None,
        }
    }

    /// What is dragged in a window is called, and where the pointer is. Nothing where
    /// what floats goes along with it.
    pub fn dragged(&self, window: WindowId) -> Option<(&str, (f32, f32))> {
        let drag = self.drag.as_ref().filter(|d| d.host == window)?;
        let moves = matches!(drag.landing, Some(Landing::Moved));
        (!moves).then_some((drag.title.as_str(), drag.at))
    }
}

pub(super) fn moved(rect: Rect, by: Rect) -> Rect {
    Rect {
        x: rect.x + by.x,
        y: rect.y + by.y,
        ..rect
    }
}

/// On whole pixels.
pub(super) fn round(r: Rect) -> Rect {
    let (x, y) = (r.x.round(), r.y.round());
    Rect::new(x, y, (r.x + r.w).round() - x, (r.y + r.h).round() - y)
}
