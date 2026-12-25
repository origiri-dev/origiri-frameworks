//! The panes of an app: which windows there are, what each of them shows and
//! where, and what the user does to them.
//!
//! [`Panes`] is the one place this lives in. A front end draws the
//! [`cells`](Panes::cells) of each window and hands every [`PaneEvent`] to
//! [`apply`](Panes::apply); it keeps no pane state of its own, so there is
//! nothing an app could forget to connect.
//!
//! The main window has the layout. The user can move a pane to a window of its
//! own, which has a layout too; when that window closes, what it shows goes
//! back to where it came from.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::drop::{
    DragSource, DropZone, apply_drop, apply_index_drop, compute_zone, find_tab_strip_target,
    find_target_leaf, highlight_rect, tab_insertion_line_rect,
};
use crate::edit::DividerDragBaseline;
use crate::layout::{CellKind, LayoutMetrics, LayoutView, PaneRect, Rect, layout_tree};
use crate::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use crate::registry::ViewRegistry;

/// A window: [`MAIN`], or one a pane was moved to.
pub type WindowId = i32;

/// The main window.
pub const MAIN: WindowId = 0;

/// The size of a window made for a pane.
const NEW_WINDOW: (f32, f32) = (480.0, 640.0);

/// What the user does to the panes of a window. Ids are those of its
/// [`cells`](Panes::cells); a `group` is the tabs or drawer a pane is in.
#[derive(Debug, Clone, PartialEq)]
pub enum PaneEvent {
    /// The part of the window the panes fill, in the window's coordinates.
    Resized(Rect),
    /// In a folded drawer it shows the pane over the others, and puts it away
    /// when it is the one shown.
    SelectTab { group: i32, index: usize },
    ClosePane { pane: i32, group: Option<i32> },
    ToggleDrawer { drawer: i32 },
    /// Tabs to a drawer, or back.
    ConvertGroup { group: i32 },
    /// A drawer's rail from a column to a row, or back.
    TurnRail { drawer: i32 },
    /// Closes all that is in a group; the group stays.
    CloseTabs { group: i32 },
    CloseGroup { group: i32 },
    /// Puts away a folded drawer's pane that is shown over the others.
    CloseOverlay,
    /// How far that pane reaches out. `done` once the user lets go.
    ResizeOverlay { drawer: i32, size: f32, done: bool },
    /// Shows only this pane or group, or all of them again.
    ToggleMaximize { leaf: i32 },
    Activate { leaf: i32 },
    /// To a window of its own; from there, back to the main window.
    MoveToWindow { pane: i32, group: Option<i32> },
    /// Shows another view in a pane.
    SwitchView { pane: i32, view: String },
    AddTab { group: i32, view: String },
    DividerStart { split: i32, index: usize },
    /// How far the pointer is from where the drag started. `pair` is the
    /// extent of the two panes beside the divider.
    DividerMove { split: i32, pair: f32, delta: f32 },
    DividerEnd,
    /// A pane, tab or drawer is dragged over a point (in the coordinates of
    /// the cells).
    DragMove { node: i32, group: Option<i32>, x: f32, y: f32 },
    /// Dropped where it was dragged to last.
    DragEnd,
    DragCancel,
}

/// A laid-out part of a window: a pane's header or content, a tab, a divider...
/// On whole pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub kind: CellKind,
    pub rect: Rect,
    pub z: i32,
    pub id: i32,
    pub child_id: i32,
    pub index: i32,
    pub extra: f32,
    pub view_type: String,
    pub title: String,
    pub active: bool,
    /// Its view is pinned: it stays where it is.
    pub locked: bool,
    /// It belongs to the pane shown over the others.
    pub overlay: bool,
}

/// What of the layout is fixed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaneLock {
    #[default]
    None,
    /// Where the panes are. Tabs are chosen, drawers folded, panes maximized
    /// and their views switched all the same.
    Layout,
    /// Their sizes too.
    LayoutAndSize,
}

impl PaneEvent {
    fn changes_layout(&self) -> bool {
        matches!(
            self,
            Self::ClosePane { .. }
                | Self::ConvertGroup { .. }
                | Self::TurnRail { .. }
                | Self::CloseTabs { .. }
                | Self::CloseGroup { .. }
                | Self::MoveToWindow { .. }
                | Self::AddTab { .. }
                | Self::DragMove { .. }
                | Self::DragEnd
        )
    }

    fn changes_sizes(&self) -> bool {
        matches!(
            self,
            Self::DividerStart { .. } | Self::DividerMove { .. } | Self::ResizeOverlay { .. }
        )
    }
}

/// Where a dragged pane would land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropMark {
    pub rect: Rect,
    /// It joins the tabs of the pane under it, rather than going beside it.
    pub joins: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DropTarget {
    Tab { group: i32, index: usize },
    Zone { leaf: i32, zone: DropZone, is_root: bool },
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    source: DragSource,
    target: Option<(DropTarget, DropMark)>,
}

/// Where a pane was, to put it back there: in a group, and beside a neighbor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Home {
    tab: Option<(i32, usize)>,
    beside: Option<Beside>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Beside {
    neighbor: i32,
    orientation: String,
    /// It comes before the neighbor.
    first: bool,
    /// Its part of the two.
    share: f64,
    /// Its part of the split they were in, if there were more than the two.
    part: Option<f64>,
}

struct WindowPanes {
    id: WindowId,
    tree: PaneTree,
    area: Rect,
    maximized: Option<i32>,
    active: Option<i32>,
    /// The folded drawer whose pane is shown over the others.
    overlay: Option<i32>,
    divider: Option<DividerDragBaseline>,
    drag: Option<Drag>,
    home: Home,
}

impl WindowPanes {
    fn new(id: WindowId, root: PaneNode, size: (f32, f32), home: Home) -> Self {
        Self {
            id,
            tree: PaneTree::new(Some(root)),
            area: Rect::new(0.0, 0.0, size.0, size.1),
            maximized: None,
            active: None,
            overlay: None,
            divider: None,
            drag: None,
            home,
        }
    }

    fn find(&self, id: i32) -> Option<&PaneNode> {
        self.tree.root.as_ref()?.find(id)
    }

    fn rects(&self, metrics: &LayoutMetrics, editable: bool) -> Vec<PaneRect> {
        let area = Rect::new(0.0, 0.0, self.area.w, self.area.h);
        self.tree.root.as_ref().map_or_else(Vec::new, |root| {
            {
                let view = LayoutView {
                    active_leaf: self.active,
                    maximized_leaf: self.maximized,
                    overlay: self.overlay,
                    editable,
                };
                layout_tree(root, area, metrics, view)
            }
        })
    }

    /// Forgets what is no longer in the layout, with the groups a change left
    /// empty: those not among `empty`, the ones that were so before.
    fn tidy(&mut self, empty: &[i32]) {
        self.tree.prune_empty_groups(empty);
        self.maximized = self.maximized.filter(|id| self.find(*id).is_some());
        self.active = self.active.filter(|id| self.find(*id).is_some());
        self.overlay = self.overlay.filter(|id| {
            matches!(self.find(*id), Some(PaneNode::Drawer { expanded: false, children, .. }) if !children.is_empty())
        });
    }

    fn empty_groups(&self) -> Vec<i32> {
        let mut empty = Vec::new();
        if let Some(root) = &self.tree.root {
            empty_groups(root, &mut empty);
        }
        empty
    }

    /// The tab of a group was pressed.
    fn select_tab(&mut self, group: i32, index: usize) -> bool {
        self.active = Some(group);
        let folded = match self.find(group) {
            Some(PaneNode::Drawer { expanded: false, current_index, .. }) => Some(*current_index),
            _ => None,
        };
        if let Some(current) = folded {
            let shown = self.overlay == Some(group) && current == index;
            self.overlay = (!shown).then_some(group);
        }
        self.tree.set_current_tab(group, index)
    }

    /// Applies a drop to a copy: what the layout would become, if it changes.
    fn dropped(&self, source: DragSource, target: DropTarget) -> Option<PaneTree> {
        let mut tree = PaneTree::new(self.tree.root.clone());
        let applied = match target {
            DropTarget::Tab { group, index } => apply_index_drop(&mut tree, source, group, index),
            DropTarget::Zone { leaf, zone, is_root } => apply_drop(&mut tree, source, leaf, zone, is_root),
        };
        tree.prune_empty_groups(&self.empty_groups());
        (applied && tree.root != self.tree.root).then_some(tree)
    }

    fn drag_to(&mut self, metrics: &LayoutMetrics, node: i32, group: Option<i32>, x: f32, y: f32) {
        let source = match group {
            Some(group_id) => {
                let Some(index) = self.tree.root.as_ref().and_then(|r| r.tab_index(group_id, node)) else {
                    self.drag = None;
                    return;
                };
                DragSource::Group { group_id, index }
            }
            None => DragSource::Standalone { node_id: node },
        };
        let rects = self.rects(metrics, true);
        let target = if let Some((group, index)) = find_tab_strip_target(&rects, x, y) {
            tab_insertion_line_rect(&rects, group, index)
                .map(|rect| (DropTarget::Tab { group, index }, DropMark { rect, joins: false }))
        } else {
            find_target_leaf(&rects, x, y).map(|(leaf, rect)| {
                let (w, h) = (self.area.w, self.area.h);
                let (zone, is_root) = compute_zone(rect, w, h, x, y);
                let mark = DropMark {
                    rect: highlight_rect(zone, is_root, rect, w, h),
                    joins: zone == DropZone::Center,
                };
                (DropTarget::Zone { leaf, zone, is_root }, mark)
            })
        };
        self.drag = Some(Drag {
            source,
            target: target.filter(|(target, _)| self.dropped(source, *target).is_some()),
        });
    }

    /// Takes a pane out of the layout, with where it was. The last one stays.
    fn take(&mut self, pane: i32, group: Option<i32>) -> Option<(PaneNode, Home)> {
        let root = self.tree.root.as_ref()?;
        let node = root.find(pane)?.clone();
        let home = Home {
            tab: group.and_then(|group| Some((group, root.tab_index(group, pane)?))),
            beside: beside(root, group.unwrap_or(pane)),
        };
        let empty = self.empty_groups();
        let taken = match group {
            Some(group) if root.id() == Some(group) && root.group_len() == Some(1) => false,
            Some(group) => self.tree.close_tab(group, pane),
            None => self.tree.remove_standalone(pane),
        };
        self.tidy(&empty);
        taken.then_some((node, home))
    }

    /// Takes the views that are not pinned out of a group.
    fn clear_group(&mut self, group: i32, is_pinned: impl Fn(&PaneNode) -> bool) -> bool {
        let Some(
            PaneNode::Tabs { children, current_index, .. } | PaneNode::Drawer { children, current_index, .. },
        ) = self.tree.root.as_mut().and_then(|root| root.find_node_mut(group))
        else {
            return false;
        };
        let before = children.len();
        children.retain(|c| is_pinned(&c.node));
        *current_index = 0;
        let changed = children.len() != before;
        let empty = self.empty_groups();
        self.tidy(&empty);
        changed
    }

    /// Puts `node` back to `home`, or at the right edge if that is gone.
    fn put(&mut self, mut node: PaneNode, home: &Home) {
        renumber(&mut node, &mut self.tree);
        let Some(root) = self.tree.root.as_mut() else {
            self.tree.root = Some(node);
            return;
        };
        if let Some((group, index)) = home.tab
            && let Some(
                PaneNode::Tabs { children, current_index, .. } | PaneNode::Drawer { children, current_index, .. },
            ) = root.find_node_mut(group)
            && !matches!(node, PaneNode::Split { .. })
        {
            let panes = match node {
                PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => children,
                node => vec![GroupChild { node }],
            };
            let index = index.min(children.len());
            children.splice(index..index, panes);
            *current_index = index;
            return;
        }
        let place = home.beside.clone().filter(|b| root.find(b.neighbor).is_some());
        let place = place.or_else(|| {
            Some(Beside {
                neighbor: root.id()?,
                orientation: "horizontal".into(),
                first: false,
                share: 0.25,
                part: None,
            })
        });
        if let Some(place) = place {
            insert_beside(root, &place, &mut Some(node));
        }
        self.tree.assign_missing_ids();
    }
}

/// What the user sees of the panes: which windows there are and their layouts.
pub struct Panes {
    registry: ViewRegistry,
    metrics: LayoutMetrics,
    default: PaneNode,
    /// The main window first.
    windows: Vec<WindowPanes>,
    next_window: WindowId,
    /// A pane that fills the main window until it is closed or restored into
    /// the layout ([`open_view`](Self::open_view)). It is not saved.
    visit: Option<i32>,
    lock: PaneLock,
}

/// The saved form of [`Panes`].
#[derive(Serialize, Deserialize)]
struct Saved {
    main: PaneNode,
    #[serde(default)]
    lock: PaneLock,
    windows: Vec<SavedWindow>,
}

#[derive(Serialize, Deserialize)]
struct SavedWindow {
    panes: PaneNode,
    width: f32,
    height: f32,
    home: Home,
}

impl Panes {
    /// The panes of an app whose views are those of `registry`, laid out as
    /// `default` until the user changes it.
    pub fn new(registry: ViewRegistry, default: PaneNode) -> Self {
        Self {
            registry,
            metrics: LayoutMetrics::default(),
            windows: vec![WindowPanes::new(MAIN, default.clone(), (1280.0, 720.0), Home::default())],
            default,
            next_window: MAIN + 1,
            visit: None,
            lock: PaneLock::None,
        }
    }

    pub fn registry(&self) -> &ViewRegistry {
        &self.registry
    }

    fn window(&self, id: WindowId) -> Option<&WindowPanes> {
        self.windows.iter().find(|w| w.id == id)
    }

    fn main(&mut self) -> &mut WindowPanes {
        &mut self.windows[0]
    }

    /// The windows panes were moved to.
    pub fn detached(&self) -> impl Iterator<Item = WindowId> + '_ {
        self.windows[1..].iter().map(|w| w.id)
    }

    /// The part of a window its panes fill.
    pub fn area(&self, window: WindowId) -> Option<Rect> {
        Some(self.window(window)?.area)
    }

    /// The layout of a window.
    pub fn root(&self, window: WindowId) -> Option<&PaneNode> {
        self.window(window)?.tree.root.as_ref()
    }

    /// The pane or group that is all the window shows.
    pub fn maximized(&self, window: WindowId) -> Option<i32> {
        self.window(window)?.maximized
    }

    pub fn lock(&self) -> PaneLock {
        self.lock
    }

    /// Fixes the layout of every window, or frees it.
    pub fn set_lock(&mut self, lock: PaneLock) {
        self.lock = lock;
    }

    /// Where the pane dragged in a window would land.
    pub fn drop_mark(&self, window: WindowId) -> Option<DropMark> {
        Some(self.window(window)?.drag?.target?.1)
    }

    /// What there is to draw in a window.
    pub fn cells(&self, window: WindowId) -> Vec<Cell> {
        let Some(window) = self.window(window) else {
            return Vec::new();
        };
        let rects = window.rects(&self.metrics, self.lock == PaneLock::None);
        rects
            .into_iter()
            .filter(|r| r.kind != CellKind::Leaf)
            .map(|r| {
                let (x, y) = (r.rect.x.round(), r.rect.y.round());
                Cell {
                    kind: r.kind,
                    rect: Rect::new(x, y, (r.rect.x + r.rect.w).round() - x, (r.rect.y + r.rect.h).round() - y),
                    z: r.z,
                    id: r.id,
                    child_id: r.child_id,
                    index: r.index,
                    extra: r.extra,
                    locked: self.registry.is_locked(&r.view_type),
                    view_type: r.view_type,
                    title: r.title,
                    active: r.active,
                    overlay: r.overlay,
                }
            })
            .collect()
    }

    /// Where the main window shows `view`, in the window's coordinates. Nowhere
    /// while a drawer's pane is over the others: it has the pointer.
    pub fn view_area(&self, view: &str) -> Option<Rect> {
        if self.windows[0].overlay.is_some() {
            return None;
        }
        let area = self.windows[0].area;
        let cell = self
            .cells(MAIN)
            .into_iter()
            .find(|c| c.kind == CellKind::Content && c.view_type == view)?;
        Some(Rect::new(area.x + cell.rect.x, area.y + cell.rect.y, cell.rect.w, cell.rect.h))
    }

    /// Whether some window's layout has `view`.
    pub fn has_view(&self, view: &str) -> bool {
        let mut roots = self.windows.iter().filter_map(|w| w.tree.root.as_ref());
        roots.any(|root| find_view(root, view, None).is_some())
    }

    /// Does what the user asked for. True when that is worth saving.
    pub fn apply(&mut self, window: WindowId, event: PaneEvent) -> bool {
        if (self.lock != PaneLock::None && event.changes_layout())
            || (self.lock == PaneLock::LayoutAndSize && event.changes_sizes())
        {
            return false;
        }
        let metrics = self.metrics;
        let Some(at) = self.windows.iter().position(|w| w.id == window) else {
            return false;
        };
        let w = &mut self.windows[at];
        match event {
            PaneEvent::Resized(area) => {
                w.area = area;
                false
            }
            PaneEvent::SelectTab { group, index } => w.select_tab(group, index),
            PaneEvent::ClosePane { pane, group } => return self.close(at, pane, group),
            PaneEvent::ToggleDrawer { drawer } => {
                w.overlay = None;
                w.tree.toggle_drawer_expanded(drawer)
            }
            PaneEvent::TurnRail { drawer } => w.tree.turn_drawer_rail(drawer),
            PaneEvent::CloseTabs { group } => {
                let registry = &self.registry;
                w.clear_group(group, |node| holds_pinned(registry, node))
            }
            PaneEvent::CloseGroup { group } => return self.close_group(at, group),
            PaneEvent::CloseOverlay => {
                w.overlay = None;
                false
            }
            PaneEvent::ResizeOverlay { drawer, size, done } => {
                if let Some(PaneNode::Drawer { overlay_size, .. }) =
                    w.tree.root.as_mut().and_then(|root| root.find_node_mut(drawer))
                {
                    *overlay_size = Some(size);
                }
                done
            }
            PaneEvent::ConvertGroup { group } => w.tree.convert_group(group),
            PaneEvent::ToggleMaximize { leaf } => {
                w.maximized = if w.maximized == Some(leaf) { None } else { Some(leaf) };
                // A visit restored into the layout stays in it.
                at == 0 && self.visit.take().is_some()
            }
            PaneEvent::Activate { leaf } => {
                w.active = Some(leaf);
                false
            }
            PaneEvent::MoveToWindow { pane, group } => return self.move_to_window(at, pane, group),
            PaneEvent::SwitchView { pane, view } => self.registry.switch_pane_view(&mut w.tree, pane, &view),
            PaneEvent::AddTab { group, view } => match self.registry.get(&view).filter(|v| v.switchable) {
                Some(view) => w.tree.add_tab(group, &view.id, &view.title).is_some(),
                None => false,
            },
            PaneEvent::DividerStart { split, index } => {
                w.divider = w.tree.divider_baseline(split, index);
                false
            }
            PaneEvent::DividerMove { split, pair, delta } => {
                if let Some(baseline) = w.divider.filter(|b| b.split_id == split) {
                    w.tree.resize_pair(baseline, pair, delta);
                }
                false
            }
            PaneEvent::DividerEnd => w.divider.take().is_some(),
            PaneEvent::DragMove { node, group, x, y } => {
                w.drag_to(&metrics, node, group, x, y);
                false
            }
            PaneEvent::DragEnd => {
                let drag = w.drag.take();
                let empty = w.empty_groups();
                let dropped = drag.and_then(|d| w.dropped(d.source, d.target?.0));
                let moved = dropped.is_some();
                if let Some(tree) = dropped {
                    w.tree = tree;
                    w.overlay = None;
                    w.tidy(&empty);
                }
                moved
            }
            PaneEvent::DragCancel => {
                w.drag = None;
                false
            }
        }
    }

    fn is_pinned(&self, at: usize, pane: i32) -> bool {
        match self.windows[at].find(pane) {
            Some(PaneNode::Pane { view_type, .. }) => self.registry.is_locked(view_type),
            _ => true,
        }
    }

    fn close(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        if self.is_pinned(at, pane) {
            return false;
        }
        if at > 0 && self.windows[at].tree.root.as_ref().is_some_and(|r| r.pane_count() == 1) {
            self.windows.remove(at);
            return true;
        }
        if self.windows[at].take(pane, group).is_none() {
            return false;
        }
        if at == 0 && self.visit == Some(pane) {
            self.visit = None;
        }
        true
    }

    /// Closes a group with all in it, unless a pinned view is.
    fn close_group(&mut self, at: usize, group: i32) -> bool {
        let w = &mut self.windows[at];
        if w.find(group).is_none_or(|node| holds_pinned(&self.registry, node)) {
            return false;
        }
        let empty = w.empty_groups();
        let closed = w.tree.remove_standalone(group);
        w.tidy(&empty);
        if !closed && at > 0 {
            // All the window had.
            self.windows.remove(at);
            return true;
        }
        closed
    }

    fn move_to_window(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        if self.is_pinned(at, pane) {
            return false;
        }
        if at > 0 {
            if self.windows[at].tree.root.as_ref().is_some_and(|r| r.pane_count() == 1) {
                return self.dock(self.windows[at].id);
            }
            let home = self.windows[at].home.clone();
            let Some((node, _)) = self.windows[at].take(pane, group) else {
                return false;
            };
            self.main().put(node, &home);
            return true;
        }
        let Some((node, home)) = self.main().take(pane, group) else {
            return false;
        };
        if self.visit == Some(pane) {
            self.visit = None;
        }
        self.windows.push(WindowPanes::new(self.next_window, node, NEW_WINDOW, home));
        self.next_window += 1;
        true
    }

    /// Puts everything a window shows back into the main window; the window is
    /// gone.
    pub fn dock(&mut self, window: WindowId) -> bool {
        let Some(at) = self.windows.iter().skip(1).position(|w| w.id == window) else {
            return false;
        };
        let window = self.windows.remove(at + 1);
        if let Some(root) = window.tree.root {
            self.main().put(root, &window.home);
        }
        true
    }

    /// Restores the default layout, all of it in the main window.
    pub fn reset(&mut self) {
        let area = self.windows[0].area;
        self.windows = vec![WindowPanes::new(MAIN, self.default.clone(), (area.w, area.h), Home::default())];
        self.windows[0].area = area;
        self.visit = None;
    }

    /// Brings up `view` and says in which window: where the layout has it, or
    /// else in a pane that fills the main window until it is closed or restored
    /// into the layout.
    pub fn open_view(&mut self, view: &str) -> WindowId {
        for w in &mut self.windows {
            let Some((id, group)) = w.tree.root.as_ref().and_then(|root| find_view(root, view, None)) else {
                continue;
            };
            let shown = group.map_or(id, |(group, index)| {
                w.tree.set_current_tab(group, index);
                if let Some(PaneNode::Drawer { expanded: false, .. }) = w.find(group) {
                    w.overlay = Some(group);
                }
                group
            });
            if w.maximized != Some(shown) {
                w.maximized = None;
            }
            w.active = Some(shown);
            return w.id;
        }
        let title = self.registry.get(view).map_or(view, |v| &v.title).to_string();
        let id = self.main().tree.split_root("horizontal", false, view, &title);
        self.main().maximized = id;
        self.visit = id;
        MAIN
    }

    /// The pane [`open_view`](Self::open_view) filled the main window with,
    /// while it does.
    pub fn visit(&self) -> Option<i32> {
        self.visit.filter(|_| self.windows[0].maximized == self.visit)
    }

    /// The panes as last saved at `path`; these ones as they are when there
    /// are none or they are not a valid layout of the app's views (every
    /// pinned view in the main window).
    pub fn load(mut self, path: &Path) -> Self {
        let saved = std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Saved>(&raw).ok())
            .filter(|saved| {
                let known = |root| self.registry.validate_tree(root).is_ok();
                known(&saved.main)
                    && saved.windows.iter().all(|w| known(&w.panes))
                    && (self.registry.views().iter())
                        .filter(|v| !v.switchable)
                        .all(|v| find_view(&saved.main, &v.id, None).is_some())
            });
        if let Some(saved) = saved {
            self.windows[0].tree = PaneTree::new(Some(saved.main));
            self.lock = saved.lock;
            for w in saved.windows {
                self.windows
                    .push(WindowPanes::new(self.next_window, w.panes, (w.width, w.height), w.home));
                self.next_window += 1;
            }
        }
        self
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut main = PaneTree::new(self.windows[0].tree.root.clone());
        if let Some(visit) = self.visit {
            main.remove_standalone(visit);
        }
        let Some(main) = main.root else {
            return Ok(());
        };
        let windows = self.windows[1..]
            .iter()
            .filter_map(|w| {
                Some(SavedWindow {
                    panes: w.tree.root.clone()?,
                    width: w.area.w,
                    height: w.area.h,
                    home: w.home.clone(),
                })
            })
            .collect();
        let json = serde_json::to_string_pretty(&Saved { main, lock: self.lock, windows }).map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, json)
    }
}

fn empty_groups(node: &PaneNode, empty: &mut Vec<i32>) {
    match node {
        PaneNode::Split { children, .. } => children.iter().for_each(|c| empty_groups(&c.node, empty)),
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => {
            if children.is_empty() {
                empty.push(*id);
            }
            children.iter().for_each(|c| empty_groups(&c.node, empty));
        }
        PaneNode::Pane { .. } => {}
    }
}

fn holds_pinned(registry: &ViewRegistry, node: &PaneNode) -> bool {
    let mut pinned = registry.views().iter().filter(|v| !v.switchable);
    pinned.any(|v| find_view(node, &v.id, None).is_some())
}

/// The first pane that shows `view`: its id, and the group it is in with its
/// place there.
fn find_view(node: &PaneNode, view: &str, group: Option<(i32, usize)>) -> Option<(i32, Option<(i32, usize)>)> {
    match node {
        PaneNode::Pane { id, view_type, .. } => (view_type == view).then_some((*id, group)),
        PaneNode::Split { children, .. } => children.iter().find_map(|c| find_view(&c.node, view, None)),
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => children
            .iter()
            .enumerate()
            .find_map(|(i, c)| find_view(&c.node, view, Some((*id, i)))),
    }
}

/// Where `id` is in its split.
fn beside(node: &PaneNode, id: i32) -> Option<Beside> {
    let PaneNode::Split { orientation, children, .. } = node else {
        return None;
    };
    let Some(at) = children.iter().position(|c| c.node.id() == Some(id)) else {
        return children.iter().find_map(|c| beside(&c.node, id));
    };
    let neighbor = if at + 1 < children.len() { at + 1 } else { at.checked_sub(1)? };
    let (own, other) = (children[at].size, children[neighbor].size);
    Some(Beside {
        neighbor: children[neighbor].node.id()?,
        orientation: orientation.clone(),
        first: at < neighbor,
        share: if own + other > 0.0 { own / (own + other) } else { 0.5 },
        part: (children.len() > 2).then(|| own / children.iter().map(|c| c.size).sum::<f64>()),
    })
}

/// Puts `new` beside the neighbor `place` names: in the same split when that
/// goes the right way, or else in one of their own. The neighbor gives it the
/// room; all in the split do if they shared it before.
fn insert_beside(node: &mut PaneNode, place: &Beside, new: &mut Option<PaneNode>) -> bool {
    if let PaneNode::Split { orientation, children, .. } = node {
        if *orientation == place.orientation
            && let Some(at) = children.iter().position(|c| c.node.id() == Some(place.neighbor))
            && let Some(node) = new.take()
        {
            let size = if let Some(part) = place.part {
                children.iter_mut().for_each(|c| c.size *= 1.0 - part);
                part
            } else {
                let size = children[at].size * place.share;
                children[at].size -= size;
                size
            };
            children.insert(if place.first { at } else { at + 1 }, SplitChild { size, node });
            return true;
        }
        if children.iter_mut().any(|c| insert_beside(&mut c.node, place, new)) {
            return true;
        }
    }
    if node.id() != Some(place.neighbor) {
        return false;
    }
    let Some(new) = new.take() else {
        return false;
    };
    let split = PaneNode::Split {
        id: None,
        orientation: place.orientation.clone(),
        children: Vec::new(),
    };
    let old = std::mem::replace(node, split);
    if let PaneNode::Split { children, .. } = node {
        children.push(SplitChild { size: 1.0 - place.share, node: old });
        children.insert(usize::from(!place.first), SplitChild { size: place.share, node: new });
    }
    true
}

/// Gives a pane from another tree ids of its own in this one.
fn renumber(node: &mut PaneNode, tree: &mut PaneTree) {
    match node {
        PaneNode::Split { id, children, .. } => {
            *id = Some(tree.gen_id());
            children.iter_mut().for_each(|c| renumber(&mut c.node, tree));
        }
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => {
            *id = tree.gen_id();
            children.iter_mut().for_each(|c| renumber(&mut c.node, tree));
        }
        PaneNode::Pane { id, .. } => *id = tree.gen_id(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ViewDef;
    use serde_json::json;

    fn pane(id: i32, view: &str) -> PaneNode {
        PaneNode::Pane { id, title: view.into(), view_type: view.into(), props: json!({}) }
    }

    /// The canvas (2) beside a column of tabs (10: colors 3, brushes 4) over
    /// layers (5).
    fn panes() -> Panes {
        let registry = ViewRegistry::new(vec![
            ViewDef::fixed("canvas", "Canvas"),
            ViewDef::new("colors", "Colors"),
            ViewDef::new("brushes", "Brushes"),
            ViewDef::new("layers", "Layers"),
            ViewDef::new("settings", "Settings"),
        ]);
        let split = |id, orientation: &str, a: (f64, PaneNode), b: (f64, PaneNode)| PaneNode::Split {
            id: Some(id),
            orientation: orientation.into(),
            children: vec![SplitChild { size: a.0, node: a.1 }, SplitChild { size: b.0, node: b.1 }],
        };
        let tabs = PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![GroupChild { node: pane(3, "colors") }, GroupChild { node: pane(4, "brushes") }],
        };
        let column = split(1, "vertical", (0.4, tabs), (0.6, pane(5, "layers")));
        let mut panes = Panes::new(registry.unwrap(), split(0, "horizontal", (0.7, pane(2, "canvas")), (0.3, column)));
        panes.apply(MAIN, PaneEvent::Resized(Rect::new(0.0, 0.0, 1000.0, 800.0)));
        panes
    }

    fn views(panes: &Panes, window: WindowId) -> Vec<String> {
        let cells = panes.cells(window);
        cells.into_iter().filter(|c| c.kind == CellKind::Content).map(|c| c.view_type).collect()
    }

    fn cell(panes: &Panes, kind: CellKind, view: &str) -> Cell {
        let mut cells = panes.cells(MAIN).into_iter();
        cells.find(|c| c.kind == kind && (c.view_type == view || c.title == view)).unwrap()
    }

    fn drag(panes: &mut Panes, node: i32, group: Option<i32>, x: f32, y: f32) -> bool {
        panes.apply(MAIN, PaneEvent::DragMove { node, group, x, y });
        panes.apply(MAIN, PaneEvent::DragEnd)
    }

    #[test]
    fn a_pane_moves_to_a_window_and_back_to_where_it_was() {
        for (id, group) in [(5, None), (3, Some(10)), (4, Some(10))] {
            let mut panes = panes();
            let before = panes.cells(MAIN);
            assert!(panes.apply(MAIN, PaneEvent::MoveToWindow { pane: id, group }));
            let window = panes.detached().next().expect("a window");
            assert_eq!(views(&panes, window).len(), 1);
            assert_ne!(panes.cells(MAIN), before);

            assert!(panes.dock(window));
            assert_eq!(panes.detached().count(), 0);
            let place = |cells: Vec<Cell>| -> Vec<_> {
                cells.into_iter().filter(|c| c.kind == CellKind::TabLabel).map(|c| (c.title, c.rect)).collect()
            };
            assert_eq!(place(panes.cells(MAIN)), place(before));
            let layers = cell(&panes, CellKind::Content, "layers").rect;
            assert!((layers.y - 320.0).abs() < 60.0, "{layers:?}");
        }
    }

    #[test]
    fn a_pane_from_among_several_gets_its_room_back() {
        let registry = ViewRegistry::new(["a", "b", "c"].map(|v| ViewDef::new(v, v)).to_vec()).unwrap();
        let column = [(0.48, pane(2, "a")), (0.17, pane(3, "b")), (0.35, pane(4, "c"))];
        let mut panes = Panes::new(registry, PaneNode::Split {
            id: Some(1),
            orientation: "vertical".into(),
            children: column.map(|(size, node)| SplitChild { size, node }).to_vec(),
        });
        let rects = |panes: &Panes| -> Vec<_> { panes.cells(MAIN).iter().map(|c| (c.kind, c.rect)).collect() };
        let before = rects(&panes);
        for id in [2, 3, 4] {
            let pane = panes.cells(MAIN).iter().filter(|c| c.kind == CellKind::Content).nth(id - 2).unwrap().id;
            panes.apply(MAIN, PaneEvent::MoveToWindow { pane, group: None });
            let window = panes.detached().next().unwrap();
            panes.dock(window);
            assert_eq!(rects(&panes), before, "{id}");
        }
    }

    #[test]
    fn the_pinned_view_stays() {
        let mut panes = panes();
        assert!(!panes.apply(MAIN, PaneEvent::MoveToWindow { pane: 2, group: None }));
        assert!(!panes.apply(MAIN, PaneEvent::ClosePane { pane: 2, group: None }));
        assert!(!panes.apply(MAIN, PaneEvent::SwitchView { pane: 2, view: "layers".into() }));
        assert!(views(&panes, MAIN).contains(&"canvas".into()));
    }

    #[test]
    fn closing_the_last_pane_of_a_window_closes_it() {
        let mut panes = panes();
        panes.apply(MAIN, PaneEvent::MoveToWindow { pane: 5, group: None });
        let window = panes.detached().next().unwrap();
        assert!(panes.apply(window, PaneEvent::ClosePane { pane: 5, group: None }));
        assert_eq!(panes.detached().count(), 0);
        assert!(!views(&panes, MAIN).contains(&"layers".into()));
    }

    #[test]
    fn a_drag_shows_where_it_lands_and_lands_there() {
        let mut panes = panes();
        // Over itself: nowhere.
        let own = cell(&panes, CellKind::Content, "layers").rect;
        panes.apply(MAIN, PaneEvent::DragMove { node: 5, group: None, x: own.x + 50.0, y: own.y + 100.0 });
        assert_eq!(panes.drop_mark(MAIN), None);
        assert!(!panes.apply(MAIN, PaneEvent::DragEnd));

        // On the left part of the canvas: beside it.
        panes.apply(MAIN, PaneEvent::DragMove { node: 5, group: None, x: 60.0, y: 400.0 });
        let mark = panes.drop_mark(MAIN).unwrap();
        assert!(!mark.joins && mark.rect.x < 1.0);
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        assert_eq!(panes.drop_mark(MAIN), None);
        let canvas = cell(&panes, CellKind::Content, "canvas").rect;
        assert!(cell(&panes, CellKind::Content, "layers").rect.x < canvas.x);

        // Onto the tabs: one of them.
        let tab = cell(&panes, CellKind::TabLabel, "brushes").rect;
        assert!(drag(&mut panes, 5, None, tab.x + tab.w - 5.0, tab.y + 5.0));
        assert_eq!(cell(&panes, CellKind::TabLabel, "layers").index, 2);
    }

    #[test]
    fn dragging_the_last_tab_out_leaves_no_empty_group() {
        let mut panes = panes();
        assert!(drag(&mut panes, 3, Some(10), 60.0, 400.0));
        assert!(drag(&mut panes, 4, Some(10), 60.0, 400.0));
        assert!(panes.cells(MAIN).iter().all(|c| c.kind != CellKind::TabLabel));
        assert_eq!(views(&panes, MAIN).len(), 4);
    }

    #[test]
    fn a_visit_fills_the_window_and_leaves_the_layout_as_it_was() {
        let dir = std::env::temp_dir().join(format!("origiri-panes-visit-{}", std::process::id()));
        let path = dir.join("workspace.json");
        let mut panes = panes();
        let before = panes.cells(MAIN);
        assert_eq!(panes.open_view("settings"), MAIN);
        assert_eq!(views(&panes, MAIN), ["settings"]);
        let id = panes.visit().expect("a visit");
        panes.save(&path).unwrap();
        let loaded = self::panes().load(&path);
        assert!(!views(&loaded, MAIN).contains(&"settings".into()));

        // Asked for again, nothing changes; closed, everything is back.
        panes.open_view("settings");
        assert_eq!(panes.visit(), Some(id));
        assert!(panes.apply(MAIN, PaneEvent::ClosePane { pane: id, group: None }));
        assert_eq!(panes.cells(MAIN), before);

        // Restored into the layout it stays, and is saved.
        panes.open_view("settings");
        let id = panes.visit().unwrap();
        assert!(panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: id }));
        assert_eq!(panes.visit(), None);
        panes.save(&path).unwrap();
        assert!(views(&self::panes().load(&path), MAIN).contains(&"settings".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn windows_are_saved_and_loaded() {
        let dir = std::env::temp_dir().join(format!("origiri-panes-windows-{}", std::process::id()));
        let path = dir.join("workspace.json");
        let mut panes = panes();
        panes.apply(MAIN, PaneEvent::MoveToWindow { pane: 5, group: None });
        let window = panes.detached().next().unwrap();
        panes.apply(window, PaneEvent::Resized(Rect::new(0.0, 0.0, 300.0, 500.0)));
        panes.save(&path).unwrap();

        let mut loaded = self::panes().load(&path);
        let window = loaded.detached().next().expect("the window");
        assert_eq!(views(&loaded, window), ["layers"]);
        assert_eq!(loaded.area(window).unwrap().w, 300.0);
        // It still knows where it came from: under the tabs.
        loaded.dock(window);
        let tabs = cell(&loaded, CellKind::TabLabel, "colors").rect;
        let layers = cell(&loaded, CellKind::Content, "layers").rect;
        assert!(layers.y > tabs.y && (layers.x - tabs.x).abs() < 30.0);

        // A layout without the pinned view is not one.
        std::fs::write(&path, r#"{"main":{"type":"pane","id":1,"title":"L","viewType":"layers"},"windows":[]}"#).unwrap();
        assert!(views(&self::panes().load(&path), MAIN).contains(&"canvas".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folded_drawer_shows_its_panes_over_the_others() {
        let mut panes = panes();
        panes.apply(MAIN, PaneEvent::ConvertGroup { group: 10 });
        panes.apply(MAIN, PaneEvent::ToggleDrawer { drawer: 10 });
        let folded = panes.cells(MAIN);
        assert!(!views(&panes, MAIN).contains(&"brushes".into()));
        assert!(panes.view_area("canvas").is_some());

        panes.apply(MAIN, PaneEvent::SelectTab { group: 10, index: 1 });
        let over: Vec<_> = panes.cells(MAIN).into_iter().filter(|c| c.overlay).collect();
        let content = over.iter().find(|c| c.kind == CellKind::Content).unwrap();
        assert_eq!(content.view_type, "brushes");
        assert!(folded.iter().filter(|c| c.kind != CellKind::RailTab).all(|c| panes.cells(MAIN).contains(c)));
        assert_eq!(panes.view_area("canvas"), None, "a pen must not draw under it");
        // Its rail stays reachable.
        let rail = panes.cells(MAIN).into_iter().find(|c| c.kind == CellKind::DrawerRail).unwrap().rect;
        assert!(over.iter().all(|c| !c.rect.contains(rail.x + rail.w / 2.0, rail.y + rail.h / 2.0)));

        // The same tab again puts it away; so does a press beside it.
        panes.apply(MAIN, PaneEvent::SelectTab { group: 10, index: 1 });
        assert!(panes.cells(MAIN).iter().all(|c| !c.overlay));
        panes.apply(MAIN, PaneEvent::SelectTab { group: 10, index: 0 });
        panes.apply(MAIN, PaneEvent::CloseOverlay);
        assert!(panes.cells(MAIN).iter().all(|c| !c.overlay));
    }

    #[test]
    fn a_group_is_emptied_closed_and_moved_as_a_whole() {
        let mut panes = panes();
        assert!(panes.apply(MAIN, PaneEvent::CloseTabs { group: 10 }));
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::Empty));
        // What happens elsewhere leaves the empty group alone.
        assert!(panes.apply(MAIN, PaneEvent::ClosePane { pane: 5, group: None }));
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::Empty));
        assert!(panes.apply(MAIN, PaneEvent::CloseGroup { group: 10 }));
        assert_eq!(views(&panes, MAIN), ["canvas"]);

        // Dropped on a pane, a group brings its tabs.
        let mut panes = self::panes();
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(drag(&mut panes, 10, None, layers.x + layers.w / 2.0, layers.y + layers.h / 2.0));
        let tabs = panes.cells(MAIN).into_iter().filter(|c| c.kind == CellKind::TabLabel).map(|c| c.title);
        assert_eq!(tabs.collect::<Vec<_>>(), ["layers", "colors", "brushes"]);
    }

    #[test]
    fn a_lock_keeps_the_layout_and_then_its_sizes() {
        let mut panes = panes();
        let split = |panes: &Panes| panes.cells(MAIN).into_iter().find(|c| c.kind == CellKind::Divider).unwrap();
        let resize = |panes: &mut Panes| {
            let divider = split(panes);
            panes.apply(MAIN, PaneEvent::DividerStart { split: divider.id, index: 0 });
            panes.apply(MAIN, PaneEvent::DividerMove { split: divider.id, pair: divider.extra, delta: 40.0 });
            panes.apply(MAIN, PaneEvent::DividerEnd);
            split(panes) != divider
        };
        let grips = |panes: &Panes| panes.cells(MAIN).iter().any(|c| c.kind == CellKind::GroupGrip);
        assert!(grips(&panes));

        panes.set_lock(PaneLock::Layout);
        assert!(!grips(&panes));
        assert!(!panes.apply(MAIN, PaneEvent::ClosePane { pane: 5, group: None }));
        assert!(!panes.apply(MAIN, PaneEvent::MoveToWindow { pane: 5, group: None }));
        assert!(!drag(&mut panes, 5, None, 60.0, 400.0));
        assert!(panes.apply(MAIN, PaneEvent::SelectTab { group: 10, index: 1 }));
        assert!(resize(&mut panes));
        panes.set_lock(PaneLock::LayoutAndSize);
        assert!(!resize(&mut panes));
        panes.set_lock(PaneLock::None);
        assert!(panes.apply(MAIN, PaneEvent::ClosePane { pane: 5, group: None }));
    }

    #[test]
    fn reset_brings_everything_back() {
        let mut panes = panes();
        let before = panes.cells(MAIN);
        panes.apply(MAIN, PaneEvent::MoveToWindow { pane: 5, group: None });
        panes.apply(MAIN, PaneEvent::ClosePane { pane: 3, group: Some(10) });
        panes.reset();
        assert_eq!(panes.detached().count(), 0);
        assert_eq!(panes.cells(MAIN), before);
    }
}
