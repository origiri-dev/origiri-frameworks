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
//! back to where it came from. A view the app opens that is nowhere in the
//! layout ([`Panes::open_view`]) has such a window as well, which leaves
//! nothing behind.

pub mod map;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::drop::{
    DragSource, DropZone, apply_drop, apply_index_drop, compute_zone, find_tab_strip_target,
    find_target_leaf, landing_rect, tab_insertion_line_rect, toolbar_zone,
};
use crate::edit::DividerDragBaseline;
use crate::layout::{CellKind, LayoutMetrics, LayoutView, PaneRect, Rect, layout_tree};
use crate::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use crate::registry::{ViewDef, ViewRegistry, ViewRole};
use crate::toolbar::{
    ToolbarDirection, ToolbarMetrics, ToolbarSize, fair_share, is_column, pair, settle,
};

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
    /// The part of the window the panes fill, in the window's coordinates, and
    /// how thick toolbars are there.
    Resized {
        area: Rect,
        toolbars: ToolbarMetrics,
    },
    /// In a folded drawer it shows the pane over the others, and puts it away
    /// when it is the one shown.
    SelectTab {
        group: i32,
        index: usize,
    },
    ClosePane {
        pane: i32,
        group: Option<i32>,
    },
    ToggleDrawer {
        drawer: i32,
    },
    /// Tabs to a drawer, or back.
    ConvertGroup {
        group: i32,
    },
    /// A drawer's rail from a column to a row, or back.
    TurnRail {
        drawer: i32,
    },
    /// Closes all that is in a group; the group stays.
    CloseTabs {
        group: i32,
    },
    CloseGroup {
        group: i32,
    },
    /// Puts away a folded drawer's pane that is shown over the others.
    CloseOverlay,
    /// How far that pane reaches out. `done` once the user lets go.
    ResizeOverlay {
        drawer: i32,
        size: f32,
        done: bool,
    },
    /// Shows only this pane or group, or all of them again.
    ToggleMaximize {
        leaf: i32,
    },
    /// Hides the header of a pane, or shows it again.
    ToggleHeader {
        pane: i32,
    },
    SetToolbarSize {
        toolbar: i32,
        size: ToolbarSize,
    },
    SetToolbarLines {
        toolbar: i32,
        lines: u8,
    },
    Activate {
        leaf: i32,
    },
    /// To a window of its own; from there, back to the main window.
    MoveToWindow {
        pane: i32,
        group: Option<i32>,
    },
    /// Shows another view in a pane.
    SwitchView {
        pane: i32,
        view: String,
    },
    AddTab {
        group: i32,
        view: String,
    },
    /// Puts a toolbar at a divider: the one after child `index` of a split.
    InsertToolbar {
        split: i32,
        index: usize,
        view: String,
    },
    DividerStart {
        split: i32,
        index: usize,
    },
    /// How far the pointer is from where the drag started. `pair` is the
    /// extent of the two panes beside the divider.
    DividerMove {
        split: i32,
        pair: f32,
        delta: f32,
    },
    DividerEnd,
    /// A pane, tab or drawer is dragged over a point (in the coordinates of
    /// the cells).
    DragMove {
        node: i32,
        group: Option<i32>,
        x: f32,
        y: f32,
    },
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
    /// The parts of a toolbar: how it is set, and in how many lines it may be.
    pub size: ToolbarSize,
    pub lines: u8,
    pub max_lines: u8,
}

/// What of the layout is fixed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaneLock {
    #[default]
    None,
    /// Where the panes are. Tabs are chosen and added, drawers folded, panes
    /// maximized and their views switched all the same.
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
                | Self::InsertToolbar { .. }
                | Self::DragMove { .. }
                | Self::DragEnd
        )
    }

    fn changes_sizes(&self) -> bool {
        matches!(
            self,
            Self::DividerStart { .. }
                | Self::DividerMove { .. }
                | Self::ResizeOverlay { .. }
                | Self::SetToolbarSize { .. }
                | Self::SetToolbarLines { .. }
        )
    }
}

/// Where a dragged pane would land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropMark {
    /// The part of the layout it would take, or the line between two tabs.
    pub rect: Rect,
    pub kind: DropKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropKind {
    /// Beside the pane under it, or beside all of them.
    Beside,
    /// It joins the tabs of the pane under it.
    Joins,
    /// It goes between two tabs.
    Inserts,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DropTarget {
    Tab {
        group: i32,
        index: usize,
    },
    Zone {
        leaf: i32,
        zone: DropZone,
        is_root: bool,
    },
}

#[derive(Debug, Clone)]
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
    /// Where what it shows came from; `None` if it is from no layout.
    home: Option<Home>,
}

impl WindowPanes {
    fn new(id: WindowId, root: PaneNode, size: (f32, f32), home: Option<Home>) -> Self {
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
            let view = LayoutView {
                active_leaf: self.active,
                maximized_leaf: self.maximized,
                overlay: self.overlay,
                editable,
            };
            layout_tree(root, area, metrics, view)
        })
    }

    /// Forgets what is no longer in the layout, with the groups a change left
    /// empty: those not among `empty`, the ones that were so before.
    fn tidy(&mut self, empty: &[i32]) {
        self.tree.prune_empty_groups(empty);
        self.settle();
        self.maximized = self.maximized.filter(|id| self.find(*id).is_some());
        self.active = self.active.filter(|id| self.find(*id).is_some());
        self.overlay = self.overlay.filter(|id| {
            matches!(self.find(*id), Some(PaneNode::Drawer { expanded: false, children, .. }) if !children.is_empty())
        });
    }

    fn settle(&mut self) {
        if let Some(root) = &mut self.tree.root {
            settle(root);
        }
        self.tree.assign_missing_ids();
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
            Some(PaneNode::Drawer {
                expanded: false,
                current_index,
                ..
            }) => Some(*current_index),
            _ => None,
        };
        if let Some(current) = folded {
            let shown = self.overlay == Some(group) && current == index;
            self.overlay = (!shown).then_some(group);
        }
        self.tree.set_current_tab(group, index)
    }

    /// Applies a drop to a copy: what the layout would become, if it changes
    /// and every toolbar may lie as it does then.
    fn dropped(
        &self,
        registry: &ViewRegistry,
        mut source: DragSource,
        target: DropTarget,
    ) -> Option<PaneTree> {
        let mut tree = PaneTree::new(self.tree.root.clone());
        if let DragSource::New { node } = &mut source {
            renumber(node, &mut tree);
        }
        let applied = match target {
            DropTarget::Tab { group, index } => apply_index_drop(&mut tree, source, group, index),
            DropTarget::Zone {
                leaf,
                zone,
                is_root,
            } => apply_drop(&mut tree, source, leaf, zone, is_root),
        };
        tree.prune_empty_groups(&self.empty_groups());
        let root = tree.root.as_mut()?;
        settle(root);
        let fits = root.toolbars_fit(&|view, column| registry.toolbar_fits(view, column));
        tree.assign_missing_ids();
        (applied && fits && tree.root != self.tree.root).then_some(tree)
    }

    /// Where on a leaf a dragged node goes. Beside a toolbar there is only the
    /// one way it lies across; a toolbar itself goes along an edge, into none.
    fn zone(
        &self,
        registry: &ViewRegistry,
        node: &PaneNode,
        (leaf, rect): (i32, Rect),
        (w, h): (f32, f32),
        (x, y): (f32, f32),
    ) -> (DropZone, bool) {
        let (zone, is_root) = compute_zone(rect, w, h, x, y);
        let direction = match node {
            PaneNode::Toolbar { view_type, .. } => match registry.get(view_type).map(|v| v.role) {
                Some(ViewRole::Toolbar(direction)) => Some(direction),
                _ => None,
            },
            _ => None,
        };
        let goes = |column| direction.is_none_or(|d| d.allows(column));
        if is_root && goes(zone.is_column()) {
            return (zone, true);
        }
        match (
            self.tree
                .root
                .as_ref()
                .and_then(|root| root.toolbar_column(leaf)),
            direction,
        ) {
            (Some(true), _) => (toolbar_zone(rect, ToolbarDirection::Column, x, y), false),
            (Some(false), _) => (toolbar_zone(rect, ToolbarDirection::Row, x, y), false),
            (None, Some(direction)) => (toolbar_zone(rect, direction, x, y), false),
            (None, None) => (zone, is_root),
        }
    }

    /// What is taken when a node is dragged: it is among the tabs of `group`,
    /// or by itself.
    fn source(&self, node: i32, group: Option<i32>) -> Option<DragSource> {
        Some(match group {
            Some(group_id) => DragSource::Group {
                group_id,
                index: self.tree.root.as_ref()?.tab_index(group_id, node)?,
            },
            None => DragSource::Standalone { node_id: node },
        })
    }

    /// Where a drop at a point lands, if it changes anything. The layout lies
    /// in `size` as `lay` lays a tree out.
    fn aim(
        &self,
        registry: &ViewRegistry,
        source: &DragSource,
        size: (f32, f32),
        (x, y): (f32, f32),
        lay: impl Fn(&PaneNode) -> Vec<PaneRect>,
    ) -> Option<(DropTarget, DropMark)> {
        let root = self.tree.root.as_ref()?;
        let node = match source {
            DragSource::Group { group_id, index } => root.find(*group_id)?.group_child(*index)?,
            DragSource::Standalone { node_id } => root.find(*node_id)?,
            DragSource::New { node } => node,
        };
        let rects = lay(root);
        let strip = find_tab_strip_target(&rects, x, y).filter(|_| !node.is_toolbar());
        if let Some((group, index)) = strip {
            let target = DropTarget::Tab { group, index };
            self.dropped(registry, source.clone(), target)?;
            let rect = tab_insertion_line_rect(&rects, group, index)?;
            let kind = DropKind::Inserts;
            return Some((target, DropMark { rect, kind }));
        }
        let (leaf, rect) = find_target_leaf(&rects, x, y)?;
        let (zone, is_root) = self.zone(registry, node, (leaf, rect), size, (x, y));
        let target = DropTarget::Zone {
            leaf,
            zone,
            is_root,
        };
        let after = self.dropped(registry, source.clone(), target)?;
        // Beside a pane it takes half of that. What else it takes room from is
        // only known once it is there.
        let landed = || {
            let after = after.root.as_ref()?;
            let id = match (source, node) {
                (
                    DragSource::New { .. },
                    PaneNode::Pane { view_type, .. } | PaneNode::Toolbar { view_type, .. },
                ) => find_view(after, view_type, None)?.0,
                _ => node.id()?,
            };
            let rects = lay(after);
            let mut leaves = rects.iter().filter(|r| r.kind == CellKind::Leaf);
            leaves.find(|r| r.id == id).map(|r| r.rect)
        };
        let along = |r: Rect| if zone.is_column() { r.w } else { r.h };
        let rect = if is_root || root.toolbar_column(leaf).is_some() {
            landed()?
        } else if node.is_toolbar() {
            landing_rect(zone, rect, along(landed()?))
        } else {
            landing_rect(zone, rect, along(rect) / 2.0)
        };
        let kind = if zone == DropZone::Center {
            DropKind::Joins
        } else {
            DropKind::Beside
        };
        Some((target, DropMark { rect, kind }))
    }

    fn drag_to(
        &mut self,
        metrics: &LayoutMetrics,
        registry: &ViewRegistry,
        node: i32,
        group: Option<i32>,
        x: f32,
        y: f32,
    ) {
        let Some(source) = self.source(node, group) else {
            self.drag = None;
            return;
        };
        // On the margin around the panes it is at the edge of the nearest one.
        let window = Rect::new(0.0, 0.0, self.area.w, self.area.h);
        let panes = metrics.pane_area(window);
        let at = if window.contains(x, y) {
            (
                x.max(panes.x).min(panes.x + panes.w),
                y.max(panes.y).min(panes.y + panes.h),
            )
        } else {
            (x, y)
        };
        let view = LayoutView {
            active_leaf: self.active,
            maximized_leaf: self.maximized,
            overlay: self.overlay,
            editable: true,
        };
        let target = self.aim(registry, &source, (window.w, window.h), at, |root| {
            layout_tree(root, window, metrics, view)
        });
        self.drag = Some(Drag { source, target });
    }

    /// Lands `source` at `target`. False when that changes nothing.
    fn land(&mut self, registry: &ViewRegistry, source: DragSource, target: DropTarget) -> bool {
        let empty = self.empty_groups();
        let Some(tree) = self.dropped(registry, source, target) else {
            return false;
        };
        self.tree = tree;
        self.overlay = None;
        self.tidy(&empty);
        true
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
            Some(group) if root.is_all(group) && root.find(group)?.group_len() == Some(1) => false,
            None if root.is_all(pane) => false,
            Some(group) => self.tree.close_tab(group, pane),
            None => self.tree.remove_standalone(pane),
        };
        self.tidy(&empty);
        taken.then_some((node, home))
    }

    /// Takes the views that are not pinned out of a group.
    fn clear_group(&mut self, group: i32, is_pinned: impl Fn(&PaneNode) -> bool) -> bool {
        let Some(
            PaneNode::Tabs {
                children,
                current_index,
                ..
            }
            | PaneNode::Drawer {
                children,
                current_index,
                ..
            },
        ) = self
            .tree
            .root
            .as_mut()
            .and_then(|root| root.find_node_mut(group))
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
                PaneNode::Tabs {
                    children,
                    current_index,
                    ..
                }
                | PaneNode::Drawer {
                    children,
                    current_index,
                    ..
                },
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
        // Beside a toolbar only as long as that lies as it did.
        let stands = |b: &Beside| match root.toolbar_column(b.neighbor) {
            Some(column) => column == is_column(&b.orientation),
            None => root.find(b.neighbor).is_some(),
        };
        let place = home
            .beside
            .clone()
            .filter(stands)
            .or_else(|| at_the_right(root));
        if let Some(place) = place {
            insert_beside(root, &place, &mut Some(node));
        }
        self.settle();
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
    lock: PaneLock,
}

/// The saved form of [`Panes`].
#[derive(Serialize, Deserialize)]
struct Saved {
    main: PaneNode,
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
            windows: vec![WindowPanes::new(
                MAIN,
                default.clone(),
                (1280.0, 720.0),
                None,
            )],
            default,
            next_window: MAIN + 1,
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
        Some(self.window(window)?.drag.as_ref()?.target?.1)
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
                    rect: Rect::new(
                        x,
                        y,
                        (r.rect.x + r.rect.w).round() - x,
                        (r.rect.y + r.rect.h).round() - y,
                    ),
                    z: r.z,
                    id: r.id,
                    child_id: r.child_id,
                    index: r.index,
                    extra: r.extra,
                    locked: self.registry.is_locked(&r.view_type),
                    size: r.size,
                    lines: r.lines,
                    max_lines: self.registry.get(&r.view_type).map_or(1, |v| v.max_lines),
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
        Some(Rect::new(
            area.x + cell.rect.x,
            area.y + cell.rect.y,
            cell.rect.w,
            cell.rect.h,
        ))
    }

    /// The toolbars no window has.
    pub fn absent_toolbars(&self) -> impl Iterator<Item = &ViewDef> {
        let is_toolbar = |v: &&ViewDef| matches!(v.role, ViewRole::Toolbar(_));
        self.registry
            .views()
            .iter()
            .filter(is_toolbar)
            .filter(|v| !self.has_view(&v.id))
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
        if let PaneEvent::InsertToolbar { split, index, view } = event {
            return self.insert_toolbar(window, split, index, &view);
        }
        if let PaneEvent::Resized { toolbars, .. } = event {
            self.metrics.toolbars = toolbars;
        }
        let metrics = self.metrics;
        let Some(at) = self.windows.iter().position(|w| w.id == window) else {
            return false;
        };
        let w = &mut self.windows[at];
        match event {
            // Above.
            PaneEvent::InsertToolbar { .. } => false,
            PaneEvent::Resized { area, .. } => {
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
                if let Some(PaneNode::Drawer { overlay_size, .. }) = w
                    .tree
                    .root
                    .as_mut()
                    .and_then(|root| root.find_node_mut(drawer))
                {
                    *overlay_size = Some(size);
                }
                done
            }
            PaneEvent::ConvertGroup { group } => w.tree.convert_group(group),
            PaneEvent::ToggleMaximize { leaf } => {
                w.maximized = if w.maximized == Some(leaf) {
                    None
                } else {
                    Some(leaf)
                };
                false
            }
            PaneEvent::ToggleHeader { pane } => {
                let node = w
                    .tree
                    .root
                    .as_mut()
                    .and_then(|root| root.find_node_mut(pane));
                let Some(PaneNode::Pane { header_hidden, .. }) = node else {
                    return false;
                };
                *header_hidden = !*header_hidden;
                true
            }
            PaneEvent::SetToolbarSize { toolbar, size: new } => {
                let node = w
                    .tree
                    .root
                    .as_mut()
                    .and_then(|root| root.find_node_mut(toolbar));
                let Some(PaneNode::Toolbar { size, .. }) = node else {
                    return false;
                };
                *size = new;
                true
            }
            PaneEvent::SetToolbarLines {
                toolbar,
                lines: new,
            } => {
                let node = w
                    .tree
                    .root
                    .as_mut()
                    .and_then(|root| root.find_node_mut(toolbar));
                let Some(PaneNode::Toolbar {
                    lines, view_type, ..
                }) = node
                else {
                    return false;
                };
                let most = self.registry.get(view_type).map_or(1, |v| v.max_lines);
                *lines = new.clamp(1, most);
                true
            }
            PaneEvent::Activate { leaf } => {
                w.active = Some(leaf);
                false
            }
            PaneEvent::MoveToWindow { pane, group } => return self.move_to_window(at, pane, group),
            PaneEvent::SwitchView { pane, view } => {
                self.registry.switch_pane_view(&mut w.tree, pane, &view)
            }
            PaneEvent::AddTab { group, view } => {
                match self.registry.get(&view).filter(|v| v.is_switchable()) {
                    Some(view) => w.tree.add_tab(group, &view.id, &view.title).is_some(),
                    None => false,
                }
            }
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
                w.drag_to(&metrics, &self.registry, node, group, x, y);
                false
            }
            PaneEvent::DragEnd => {
                let landing = w.drag.take().and_then(|d| Some((d.source, d.target?.0)));
                landing.is_some_and(|(source, target)| w.land(&self.registry, source, target))
            }
            PaneEvent::DragCancel => {
                w.drag = None;
                false
            }
        }
    }

    fn is_pinned(&self, at: usize, pane: i32) -> bool {
        match self.windows[at].find(pane) {
            Some(PaneNode::Pane { view_type, .. } | PaneNode::Toolbar { view_type, .. }) => {
                self.registry.is_locked(view_type)
            }
            _ => true,
        }
    }

    fn insert_toolbar(&mut self, window: WindowId, split: i32, index: usize, view: &str) -> bool {
        let Some(title) = self
            .absent_toolbars()
            .find(|v| v.id == view)
            .map(|v| v.title.clone())
        else {
            return false;
        };
        let registry = &self.registry;
        let Some(w) = self.windows.iter_mut().find(|w| w.id == window) else {
            return false;
        };
        let id = w.tree.gen_id();
        let Some(PaneNode::Split {
            orientation,
            children,
            ..
        }) = w
            .tree
            .root
            .as_mut()
            .and_then(|root| root.find_node_mut(split))
        else {
            return false;
        };
        if index >= children.len() || !registry.toolbar_fits(view, is_column(orientation)) {
            return false;
        }
        let node = PaneNode::toolbar(id, title, view);
        children.insert(index + 1, SplitChild { size: 0.0, node });
        true
    }

    fn close(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        if self.is_pinned(at, pane) {
            return false;
        }
        let last = |w: &WindowPanes| {
            w.tree.root.as_ref().is_some_and(|r| r.pane_count() == 1)
                && !w.find(pane).is_some_and(PaneNode::is_toolbar)
        };
        if at > 0 && last(&self.windows[at]) {
            self.windows.remove(at);
            return true;
        }
        self.windows[at].take(pane, group).is_some()
    }

    /// Closes a group with all in it, unless a pinned view is.
    fn close_group(&mut self, at: usize, group: i32) -> bool {
        let w = &mut self.windows[at];
        if w.find(group)
            .is_none_or(|node| holds_pinned(&self.registry, node))
        {
            return false;
        }
        let empty = w.empty_groups();
        let all = w.tree.root.as_ref().is_some_and(|root| root.is_all(group));
        let closed = !all && w.tree.remove_standalone(group);
        w.tidy(&empty);
        if !closed && at > 0 {
            // All the window had.
            self.windows.remove(at);
            return true;
        }
        closed
    }

    fn move_to_window(&mut self, at: usize, pane: i32, group: Option<i32>) -> bool {
        if self.is_pinned(at, pane)
            || self.windows[at]
                .find(pane)
                .is_some_and(PaneNode::is_toolbar)
        {
            return false;
        }
        if at > 0 {
            if self.windows[at]
                .tree
                .root
                .as_ref()
                .is_some_and(|r| r.pane_count() == 1)
            {
                return self.dock(self.windows[at].id);
            }
            let home = self.windows[at].home.clone().unwrap_or_default();
            let Some((node, _)) = self.windows[at].take(pane, group) else {
                return false;
            };
            self.main().put(node, &home);
            return true;
        }
        let Some((node, home)) = self.main().take(pane, group) else {
            return false;
        };
        self.windows.push(WindowPanes::new(
            self.next_window,
            node,
            NEW_WINDOW,
            Some(home),
        ));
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
            self.main().put(root, &window.home.unwrap_or_default());
        }
        true
    }

    /// The user closed a window: what it shows goes back into the main one, if
    /// it is from there.
    pub fn close_window(&mut self, window: WindowId) -> bool {
        if self.is_transient(window) {
            self.windows.retain(|w| w.id != window);
            return true;
        }
        self.dock(window)
    }

    /// Whether a window was opened for a view that is from no layout: closing
    /// it leaves nothing behind.
    pub fn is_transient(&self, window: WindowId) -> bool {
        window != MAIN && self.window(window).is_some_and(|w| w.home.is_none())
    }

    /// Restores the default layout, all of it in the main window.
    pub fn reset(&mut self) {
        let area = self.windows[0].area;
        self.windows = vec![WindowPanes::new(
            MAIN,
            self.default.clone(),
            (area.w, area.h),
            None,
        )];
        self.windows[0].area = area;
    }

    /// Brings up `view` and says in which window: where the layout has it, or
    /// else in one of its own, `size` large. That is not saved, and gone when
    /// it is closed, unless the user moves the view into the main window.
    pub fn open_view(&mut self, view: &str, size: (f32, f32)) -> WindowId {
        for w in &mut self.windows {
            let Some((id, group)) = w
                .tree
                .root
                .as_ref()
                .and_then(|root| find_view(root, view, None))
            else {
                continue;
            };
            let shown = group.map_or(id, |(group, index)| {
                w.tree.set_current_tab(group, index);
                if let Some(PaneNode::Drawer {
                    expanded: false, ..
                }) = w.find(group)
                {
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
        let title = self
            .registry
            .get(view)
            .map_or(view, |v| &v.title)
            .to_string();
        let node = PaneNode::pane(1, title, view);
        let id = self.next_window;
        self.next_window += 1;
        self.windows.push(WindowPanes::new(id, node, size, None));
        id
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
                        .filter(|v| v.is_pinned())
                        .all(|v| find_view(&saved.main, &v.id, None).is_some())
            });
        if let Some(saved) = saved {
            self.windows[0].tree = PaneTree::new(Some(saved.main));
            self.lock = saved.lock;
            for w in saved.windows {
                self.windows.push(WindowPanes::new(
                    self.next_window,
                    w.panes,
                    (w.width, w.height),
                    Some(w.home),
                ));
                self.next_window += 1;
            }
        }
        self
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let Some(main) = self.windows[0].tree.root.clone() else {
            return Ok(());
        };
        let windows = self.windows[1..]
            .iter()
            .filter_map(|w| {
                Some(SavedWindow {
                    panes: w.tree.root.clone()?,
                    width: w.area.w,
                    height: w.area.h,
                    home: w.home.clone()?,
                })
            })
            .collect();
        let json = serde_json::to_string_pretty(&Saved {
            main,
            lock: self.lock,
            windows,
        })
        .map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, json)
    }
}

fn empty_groups(node: &PaneNode, empty: &mut Vec<i32>) {
    match node {
        PaneNode::Split { children, .. } => {
            children.iter().for_each(|c| empty_groups(&c.node, empty))
        }
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => {
            if children.is_empty() {
                empty.push(*id);
            }
            children.iter().for_each(|c| empty_groups(&c.node, empty));
        }
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => {}
    }
}

fn holds_pinned(registry: &ViewRegistry, node: &PaneNode) -> bool {
    let mut pinned = registry.views().iter().filter(|v| v.is_pinned());
    pinned.any(|v| find_view(node, &v.id, None).is_some())
}

/// The first pane or toolbar that shows `view`: its id, and the group it is in with its
/// place there.
fn find_view(
    node: &PaneNode,
    view: &str,
    group: Option<(i32, usize)>,
) -> Option<(i32, Option<(i32, usize)>)> {
    match node {
        PaneNode::Pane { id, view_type, .. } | PaneNode::Toolbar { id, view_type, .. } => {
            (view_type == view).then_some((*id, group))
        }
        PaneNode::Split { children, .. } => {
            children.iter().find_map(|c| find_view(&c.node, view, None))
        }
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => children
            .iter()
            .enumerate()
            .find_map(|(i, c)| find_view(&c.node, view, Some((*id, i)))),
    }
}

/// Where `id` is in its split.
fn beside(node: &PaneNode, id: i32) -> Option<Beside> {
    let PaneNode::Split {
        orientation,
        children,
        ..
    } = node
    else {
        return None;
    };
    let Some(at) = children.iter().position(|c| c.node.id() == Some(id)) else {
        return children.iter().find_map(|c| beside(&c.node, id));
    };
    let after = at + 1..children.len();
    let mut around = after.chain((0..at).rev());
    // A toolbar gives no room: only where there is nothing else.
    let neighbor = around
        .clone()
        .find(|i| !children[*i].node.is_toolbar())
        .or_else(|| around.next())?;
    let (own, other) = (children[at].size, children[neighbor].size);
    Some(Beside {
        neighbor: children[neighbor].node.id()?,
        orientation: orientation.clone(),
        first: at < neighbor,
        share: if own + other > 0.0 {
            own / (own + other)
        } else {
            0.5
        },
        part: (children.iter().filter(|c| !c.node.is_toolbar()).count() > 2)
            .then(|| own / children.iter().map(|c| c.size).sum::<f64>()),
    })
}

/// At the right of all panes, inside of the toolbars around them.
fn at_the_right(root: &PaneNode) -> Option<Beside> {
    let area = root.work_area();
    let (neighbor, part) = match area {
        PaneNode::Split {
            orientation,
            children,
            ..
        } if is_column(orientation) => {
            let mut panes = children.iter().filter(|c| !c.node.is_toolbar());
            let count = panes.clone().count();
            (&panes.next_back()?.node, Some(1.0 / (count as f64 + 1.0)))
        }
        _ => (area, None),
    };
    Some(Beside {
        neighbor: neighbor.id()?,
        orientation: "horizontal".into(),
        first: false,
        share: 0.25,
        part,
    })
}

/// Puts `new` beside the neighbor `place` names: in the same split when that
/// goes the right way, or else in one of their own. The neighbor gives it the
/// room; all in the split do if they shared it before.
fn insert_beside(node: &mut PaneNode, place: &Beside, new: &mut Option<PaneNode>) -> bool {
    if let PaneNode::Split {
        orientation,
        children,
        ..
    } = node
    {
        if *orientation == place.orientation
            && let Some(at) = children
                .iter()
                .position(|c| c.node.id() == Some(place.neighbor))
            && let Some(node) = new.take()
        {
            let size = if let Some(part) = place.part {
                children.iter_mut().for_each(|c| c.size *= 1.0 - part);
                part
            } else if children[at].node.is_toolbar() {
                fair_share(children)
            } else {
                let size = children[at].size * place.share;
                children[at].size -= size;
                size
            };
            children.insert(
                if place.first { at } else { at + 1 },
                SplitChild { size, node },
            );
            return true;
        }
        if children
            .iter_mut()
            .any(|c| insert_beside(&mut c.node, place, new))
        {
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
        *children = if place.first {
            pair(new, old, place.share)
        } else {
            pair(old, new, 1.0 - place.share)
        };
    }
    true
}

/// Gives a pane from another tree ids of its own in this one.
fn renumber(node: &mut PaneNode, tree: &mut PaneTree) {
    match node {
        PaneNode::Split { id, children, .. } => {
            *id = Some(tree.gen_id());
            children
                .iter_mut()
                .for_each(|c| renumber(&mut c.node, tree));
        }
        PaneNode::Tabs { id, children, .. } | PaneNode::Drawer { id, children, .. } => {
            *id = tree.gen_id();
            children
                .iter_mut()
                .for_each(|c| renumber(&mut c.node, tree));
        }
        PaneNode::Pane { id, .. } | PaneNode::Toolbar { id, .. } => *id = tree.gen_id(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ViewDef;

    fn pane(id: i32, view: &str) -> PaneNode {
        PaneNode::pane(id, view, view)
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
        let split =
            |id, orientation: &str, a: (f64, PaneNode), b: (f64, PaneNode)| PaneNode::Split {
                id: Some(id),
                orientation: orientation.into(),
                children: vec![
                    SplitChild {
                        size: a.0,
                        node: a.1,
                    },
                    SplitChild {
                        size: b.0,
                        node: b.1,
                    },
                ],
            };
        let tabs = PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![
                GroupChild {
                    node: pane(3, "colors"),
                },
                GroupChild {
                    node: pane(4, "brushes"),
                },
            ],
        };
        let column = split(1, "vertical", (0.4, tabs), (0.6, pane(5, "layers")));
        let mut panes = Panes::new(
            registry.unwrap(),
            split(0, "horizontal", (0.7, pane(2, "canvas")), (0.3, column)),
        );
        panes.apply(
            MAIN,
            PaneEvent::Resized {
                toolbars: ToolbarMetrics {
                    medium: 36.0,
                    step: 4.0,
                },
                area: Rect::new(0.0, 0.0, 1000.0, 800.0),
            },
        );
        panes
    }

    fn views(panes: &Panes, window: WindowId) -> Vec<String> {
        let cells = panes.cells(window);
        cells
            .into_iter()
            .filter(|c| c.kind == CellKind::Content)
            .map(|c| c.view_type)
            .collect()
    }

    fn cell(panes: &Panes, kind: CellKind, view: &str) -> Cell {
        let mut cells = panes.cells(MAIN).into_iter();
        cells
            .find(|c| c.kind == kind && (c.view_type == view || c.title == view))
            .unwrap()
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
                cells
                    .into_iter()
                    .filter(|c| c.kind == CellKind::TabLabel)
                    .map(|c| (c.title, c.rect))
                    .collect()
            };
            assert_eq!(place(panes.cells(MAIN)), place(before));
            let layers = cell(&panes, CellKind::Content, "layers").rect;
            assert!((layers.y - 320.0).abs() < 60.0, "{layers:?}");
        }
    }

    #[test]
    fn a_pane_from_among_several_gets_its_room_back() {
        let registry =
            ViewRegistry::new(["a", "b", "c"].map(|v| ViewDef::new(v, v)).to_vec()).unwrap();
        let column = [
            (0.48, pane(2, "a")),
            (0.17, pane(3, "b")),
            (0.35, pane(4, "c")),
        ];
        let mut panes = Panes::new(
            registry,
            PaneNode::Split {
                id: Some(1),
                orientation: "vertical".into(),
                children: column
                    .map(|(size, node)| SplitChild { size, node })
                    .to_vec(),
            },
        );
        let rects = |panes: &Panes| -> Vec<_> {
            panes.cells(MAIN).iter().map(|c| (c.kind, c.rect)).collect()
        };
        let before = rects(&panes);
        for id in [2, 3, 4] {
            let pane = panes
                .cells(MAIN)
                .iter()
                .filter(|c| c.kind == CellKind::Content)
                .nth(id - 2)
                .unwrap()
                .id;
            panes.apply(MAIN, PaneEvent::MoveToWindow { pane, group: None });
            let window = panes.detached().next().unwrap();
            panes.dock(window);
            assert_eq!(rects(&panes), before, "{id}");
        }
    }

    #[test]
    fn the_pinned_view_stays() {
        let mut panes = panes();
        assert!(!panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 2,
                group: None
            }
        ));
        assert!(!panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 2,
                group: None
            }
        ));
        assert!(!panes.apply(
            MAIN,
            PaneEvent::SwitchView {
                pane: 2,
                view: "layers".into()
            }
        ));
        assert!(views(&panes, MAIN).contains(&"canvas".into()));
    }

    #[test]
    fn closing_the_last_pane_of_a_window_closes_it() {
        let mut panes = panes();
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None,
            },
        );
        let window = panes.detached().next().unwrap();
        assert!(panes.apply(
            window,
            PaneEvent::ClosePane {
                pane: 5,
                group: None
            }
        ));
        assert_eq!(panes.detached().count(), 0);
        assert!(!views(&panes, MAIN).contains(&"layers".into()));
    }

    #[test]
    fn a_drag_shows_where_it_lands_and_lands_there() {
        let mut panes = panes();
        // Over itself: nowhere.
        let own = cell(&panes, CellKind::Content, "layers").rect;
        panes.apply(
            MAIN,
            PaneEvent::DragMove {
                node: 5,
                group: None,
                x: own.x + 50.0,
                y: own.y + 100.0,
            },
        );
        assert_eq!(panes.drop_mark(MAIN), None);
        assert!(!panes.apply(MAIN, PaneEvent::DragEnd));

        // On the left part of the canvas: beside it.
        panes.apply(
            MAIN,
            PaneEvent::DragMove {
                node: 5,
                group: None,
                x: 60.0,
                y: 400.0,
            },
        );
        let mark = panes.drop_mark(MAIN).unwrap();
        assert_eq!(mark.kind, DropKind::Beside);
        let canvas = cell(&panes, CellKind::GroupFrame, "").rect;
        assert_eq!((mark.rect.x, mark.rect.h), (canvas.x, canvas.h));
        assert!((mark.rect.w - canvas.w / 2.0).abs() < 1.0, "{mark:?}");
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
    fn a_drag_to_the_very_edge_of_the_window_lands_there() {
        for (node, x, y) in [
            (5, 0.0, 400.0),
            (2, 1000.0, 400.0),
            (5, 500.0, 0.0),
            (5, 500.0, 800.0),
        ] {
            let mut panes = panes();
            panes.apply(
                MAIN,
                PaneEvent::DragMove {
                    node,
                    group: None,
                    x,
                    y,
                },
            );
            assert!(panes.drop_mark(MAIN).is_some(), "at {x}, {y}");
        }
    }

    #[test]
    fn a_drop_marked_as_beside_makes_no_group() {
        // The canvas, dragged down the column of tabs over layers.
        let count = |panes: &Panes| {
            let cells = panes.cells(MAIN);
            cells
                .iter()
                .filter(|c| matches!(c.kind, CellKind::TabLabel | CellKind::RailTab))
                .count()
        };
        for y in 0..=800 {
            let mut panes = panes();
            let before = count(&panes);
            panes.apply(
                MAIN,
                PaneEvent::DragMove {
                    node: 2,
                    group: None,
                    x: 850.0,
                    y: y as f32,
                },
            );
            let Some(mark) = panes.drop_mark(MAIN) else {
                continue;
            };
            assert!(panes.apply(MAIN, PaneEvent::DragEnd));
            let joined = count(&panes) > before;
            assert_eq!(joined, mark.kind != DropKind::Beside, "at {y}: {mark:?}");
        }
    }

    #[test]
    fn at_an_edge_of_the_window_the_mark_is_what_it_takes() {
        let mut panes = panes();
        panes.apply(
            MAIN,
            PaneEvent::DragMove {
                node: 5,
                group: None,
                x: 5.0,
                y: 400.0,
            },
        );
        let mark = panes.drop_mark(MAIN).unwrap().rect;
        panes.apply(MAIN, PaneEvent::DragEnd);
        let cells = panes.cells(MAIN);
        let mut frames = cells.iter().filter(|c| c.kind == CellKind::GroupFrame);
        let landed = frames.find(|c| c.id == 5).unwrap().rect;
        assert!((landed.w - mark.w).abs() < 1.0, "{landed:?} {mark:?}");
    }

    #[test]
    fn dragging_the_last_tab_out_leaves_no_empty_group() {
        let mut panes = panes();
        assert!(drag(&mut panes, 3, Some(10), 60.0, 400.0));
        assert!(drag(&mut panes, 4, Some(10), 60.0, 400.0));
        assert!(
            panes
                .cells(MAIN)
                .iter()
                .all(|c| c.kind != CellKind::TabLabel)
        );
        assert_eq!(views(&panes, MAIN).len(), 4);
    }

    #[test]
    fn a_view_from_no_layout_opens_in_a_window_and_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("origiri-panes-opened-{}", std::process::id()));
        let path = dir.join("workspace.json");
        let mut panes = panes();
        let before = panes.cells(MAIN);
        let window = panes.open_view("settings", (900.0, 600.0));
        assert!(window != MAIN && panes.is_transient(window));
        assert_eq!(
            (views(&panes, window), panes.area(window).unwrap().w),
            (vec!["settings".to_string()], 900.0)
        );
        assert_eq!(panes.cells(MAIN), before);
        panes.save(&path).unwrap();
        assert_eq!(self::panes().load(&path).detached().count(), 0);

        // Asked for again it is the same one; closed, it is gone.
        assert_eq!(panes.open_view("settings", (900.0, 600.0)), window);
        assert!(panes.close_window(window));
        assert_eq!((panes.detached().count(), panes.cells(MAIN)), (0, before));

        // Moved into the layout it stays there, and is saved.
        let window = panes.open_view("settings", (900.0, 600.0));
        let pane = panes
            .cells(window)
            .into_iter()
            .find(|c| c.kind == CellKind::Header)
            .unwrap()
            .id;
        assert!(panes.apply(window, PaneEvent::MoveToWindow { pane, group: None }));
        assert_eq!(panes.open_view("settings", (900.0, 600.0)), MAIN);
        panes.save(&path).unwrap();
        assert!(views(&self::panes().load(&path), MAIN).contains(&"settings".into()));

        // A pane that is from the layout goes back when its window closes.
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None,
            },
        );
        let window = panes.detached().next().unwrap();
        assert!(!panes.is_transient(window));
        panes.close_window(window);
        assert!(views(&panes, MAIN).contains(&"layers".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn windows_are_saved_and_loaded() {
        let dir =
            std::env::temp_dir().join(format!("origiri-panes-windows-{}", std::process::id()));
        let path = dir.join("workspace.json");
        let mut panes = panes();
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None,
            },
        );
        let window = panes.detached().next().unwrap();
        panes.apply(
            window,
            PaneEvent::Resized {
                toolbars: ToolbarMetrics {
                    medium: 36.0,
                    step: 4.0,
                },
                area: Rect::new(0.0, 0.0, 300.0, 500.0),
            },
        );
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
        std::fs::write(
            &path,
            r#"{"main":{"type":"pane","id":1,"title":"L","viewType":"layers"},"windows":[]}"#,
        )
        .unwrap();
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

        panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 1,
            },
        );
        let over: Vec<_> = panes
            .cells(MAIN)
            .into_iter()
            .filter(|c| c.overlay)
            .collect();
        let content = over.iter().find(|c| c.kind == CellKind::Content).unwrap();
        assert_eq!(content.view_type, "brushes");
        assert!(
            folded
                .iter()
                .filter(|c| c.kind != CellKind::RailTab)
                .all(|c| panes.cells(MAIN).contains(c))
        );
        assert_eq!(
            panes.view_area("canvas"),
            None,
            "a pen must not draw under it"
        );
        // Its rail stays reachable.
        let rail = panes
            .cells(MAIN)
            .into_iter()
            .find(|c| c.kind == CellKind::DrawerRail)
            .unwrap()
            .rect;
        assert!(over.iter().all(|c| {
            !c.rect
                .contains(rail.x + rail.w / 2.0, rail.y + rail.h / 2.0)
        }));

        // The same tab again puts it away; so does a press beside it.
        panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 1,
            },
        );
        assert!(panes.cells(MAIN).iter().all(|c| !c.overlay));
        panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 0,
            },
        );
        panes.apply(MAIN, PaneEvent::CloseOverlay);
        assert!(panes.cells(MAIN).iter().all(|c| !c.overlay));
    }

    #[test]
    fn a_group_is_emptied_closed_and_moved_as_a_whole() {
        let mut panes = panes();
        assert!(panes.apply(MAIN, PaneEvent::CloseTabs { group: 10 }));
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::Empty));
        // What happens elsewhere leaves the empty group alone.
        assert!(panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 5,
                group: None
            }
        ));
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::Empty));
        assert!(panes.apply(MAIN, PaneEvent::CloseGroup { group: 10 }));
        assert_eq!(views(&panes, MAIN), ["canvas"]);

        // Dropped on a pane, a group brings its tabs.
        let mut panes = self::panes();
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(drag(
            &mut panes,
            10,
            None,
            layers.x + layers.w / 2.0,
            layers.y + layers.h / 2.0
        ));
        let tabs = panes
            .cells(MAIN)
            .into_iter()
            .filter(|c| c.kind == CellKind::TabLabel)
            .map(|c| c.title);
        assert_eq!(tabs.collect::<Vec<_>>(), ["layers", "colors", "brushes"]);
    }

    #[test]
    fn a_lock_keeps_the_layout_and_then_its_sizes() {
        let mut panes = panes();
        let split = |panes: &Panes| {
            panes
                .cells(MAIN)
                .into_iter()
                .find(|c| c.kind == CellKind::Divider)
                .unwrap()
        };
        let resize = |panes: &mut Panes| {
            let divider = split(panes);
            panes.apply(
                MAIN,
                PaneEvent::DividerStart {
                    split: divider.id,
                    index: 0,
                },
            );
            panes.apply(
                MAIN,
                PaneEvent::DividerMove {
                    split: divider.id,
                    pair: divider.extra,
                    delta: 40.0,
                },
            );
            panes.apply(MAIN, PaneEvent::DividerEnd);
            split(panes) != divider
        };
        let grips = |panes: &Panes| {
            panes
                .cells(MAIN)
                .iter()
                .any(|c| c.kind == CellKind::GroupGrip)
        };
        assert!(grips(&panes));

        panes.set_lock(PaneLock::Layout);
        assert!(!grips(&panes));
        assert!(!panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 5,
                group: None
            }
        ));
        assert!(!panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None
            }
        ));
        assert!(!drag(&mut panes, 5, None, 60.0, 400.0));
        assert!(panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 1
            }
        ));
        // A tab more is no other layout: there is still a "+".
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::TabAdd));
        assert!(panes.apply(
            MAIN,
            PaneEvent::AddTab {
                group: 10,
                view: "colors".into()
            }
        ));
        assert!(resize(&mut panes));
        panes.set_lock(PaneLock::LayoutAndSize);
        assert!(!resize(&mut panes));
        panes.set_lock(PaneLock::None);
        assert!(panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 5,
                group: None
            }
        ));
    }

    #[test]
    fn reset_brings_everything_back() {
        let mut panes = panes();
        let before = panes.cells(MAIN);
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None,
            },
        );
        panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 3,
                group: Some(10),
            },
        );
        panes.reset();
        assert_eq!(panes.detached().count(), 0);
        assert_eq!(panes.cells(MAIN), before);
    }

    /// Under the options (20): the tools (21) beside the canvas (2), and that
    /// beside the colors (3) over the layers (5).
    fn with_toolbars() -> Panes {
        let registry = ViewRegistry::new(vec![
            ViewDef::fixed("canvas", "Canvas"),
            ViewDef::new("colors", "Colors"),
            ViewDef::new("layers", "Layers"),
            ViewDef::new("settings", "Settings"),
            ViewDef::toolbar("options", "Options", ToolbarDirection::Row),
            ViewDef::toolbar("tools", "Tools", ToolbarDirection::Both).with_lines(2),
        ]);
        let bar = |id, view: &str| (0.0, PaneNode::toolbar(id, view, view));
        let split = |id, orientation: &str, children: Vec<(f64, PaneNode)>| PaneNode::Split {
            id: Some(id),
            orientation: orientation.into(),
            children: children
                .into_iter()
                .map(|(size, node)| SplitChild { size, node })
                .collect(),
        };
        let column = split(
            1,
            "vertical",
            vec![(0.5, pane(3, "colors")), (0.5, pane(5, "layers"))],
        );
        let row = split(
            0,
            "horizontal",
            vec![bar(21, "tools"), (0.7, pane(2, "canvas")), (0.3, column)],
        );
        let root = split(9, "vertical", vec![bar(20, "options"), (1.0, row)]);
        let registry = registry.unwrap();
        registry.validate_tree(&root).unwrap();
        let mut panes = Panes::new(registry, root);
        panes.apply(
            MAIN,
            PaneEvent::Resized {
                toolbars: ToolbarMetrics {
                    medium: 40.0,
                    step: 4.0,
                },
                area: Rect::new(0.0, 0.0, 1000.0, 800.0),
            },
        );
        panes
    }

    fn bar(panes: &Panes, view: &str) -> (Rect, bool) {
        let cell = cell(panes, CellKind::Toolbar, view);
        (cell.rect, cell.extra > 0.0)
    }

    #[test]
    fn toolbars_lie_across_their_split_and_take_no_share_of_it() {
        let mut panes = with_toolbars();
        assert_eq!(
            bar(&panes, "options"),
            (Rect::new(2.0, 2.0, 996.0, 40.0), false)
        );
        let (tools, column) = bar(&panes, "tools");
        assert!(column && tools.w == 32.0 && tools.y == 46.0, "{tools:?}");
        let sizes =
            |panes: &Panes| ["canvas", "colors"].map(|v| cell(panes, CellKind::Content, v).rect.w);
        let [canvas, colors] = sizes(&panes);
        assert!(
            (canvas / colors - 7.0 / 3.0).abs() < 0.1,
            "{canvas} {colors}"
        );

        assert!(panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 21,
                group: None
            }
        ));
        let [wider, colors] = sizes(&panes);
        assert!(
            wider > canvas && (wider / colors - 7.0 / 3.0).abs() < 0.1,
            "{wider} {colors}"
        );
        assert_eq!(
            panes
                .absent_toolbars()
                .map(|v| v.id.as_str())
                .collect::<Vec<_>>(),
            ["tools"]
        );

        // Back in, between the canvas and the column: it does not keep the two
        // from being resized.
        assert!(panes.apply(
            MAIN,
            PaneEvent::InsertToolbar {
                split: 0,
                index: 0,
                view: "tools".into()
            }
        ));
        assert!(!panes.apply(
            MAIN,
            PaneEvent::InsertToolbar {
                split: 0,
                index: 0,
                view: "tools".into()
            }
        ));
        assert!(bar(&panes, "tools").0.x > 500.0);
        let dividers: Vec<_> = panes
            .cells(MAIN)
            .into_iter()
            .filter(|c| c.kind == CellKind::Divider && c.id == 0)
            .collect();
        assert_eq!(dividers.len(), 2);
        for divider in dividers {
            assert!(divider.active);
            let [before, _] = sizes(&panes);
            panes.apply(
                MAIN,
                PaneEvent::DividerStart {
                    split: 0,
                    index: divider.index as usize,
                },
            );
            panes.apply(
                MAIN,
                PaneEvent::DividerMove {
                    split: 0,
                    pair: divider.extra,
                    delta: -50.0,
                },
            );
            panes.apply(MAIN, PaneEvent::DividerEnd);
            assert!((before - sizes(&panes)[0] - 50.0).abs() < 2.0);
        }
    }

    #[test]
    fn a_toolbar_goes_only_where_it_may_lie() {
        let mut panes = with_toolbars();
        // A row's options do not go beside a column.
        assert!(!panes.apply(
            MAIN,
            PaneEvent::InsertToolbar {
                split: 0,
                index: 0,
                view: "options".into()
            }
        ));
        // Anywhere on a pane it goes to the nearer of the edges it may lie along.
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(drag(
            &mut panes,
            20,
            None,
            layers.x + 40.0,
            layers.y + layers.h * 0.9
        ));
        let (options, column) = bar(&panes, "options");
        assert!(
            !column && options.y > layers.y + layers.h / 2.0,
            "{options:?}"
        );
        assert_eq!(
            options.w,
            cell(&panes, CellKind::GroupFrame, "").rect.w.min(options.w)
        );
        // The tools turn to lie across the split they come to.
        assert!(drag(&mut panes, 21, None, layers.x + layers.w / 2.0, 30.0));
        assert!(!bar(&panes, "tools").1);
        // A pane beside them goes along them, wherever it is dropped.
        let (tools, _) = bar(&panes, "tools");
        assert!(drag(
            &mut panes,
            5,
            None,
            tools.x + 100.0,
            tools.y + tools.h - 1.0
        ));
        assert!(!bar(&panes, "tools").1);
        // It is never a tab, nor in a window of its own.
        assert!(!panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 21,
                group: None
            }
        ));
    }

    #[test]
    fn toolbars_stay_while_a_pane_is_maximized() {
        let mut panes = with_toolbars();
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 5 });
        assert_eq!(views(&panes, MAIN), ["options", "tools", "layers"]);
        assert!(
            panes
                .cells(MAIN)
                .iter()
                .all(|c| c.kind != CellKind::Divider)
        );
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(layers.w > 940.0 && layers.h > 700.0, "{layers:?}");
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 5 });
    }

    #[test]
    fn toolbars_without_panes_go_to_the_ones_next_to_them() {
        let mut panes = with_toolbars();
        // A column beside the layers, which then close.
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(drag(
            &mut panes,
            21,
            None,
            layers.x + 2.0,
            layers.y + layers.h / 2.0
        ));
        assert!(panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 5,
                group: None
            }
        ));
        let (tools, column) = bar(&panes, "tools");
        let colors = cell(&panes, CellKind::Content, "colors").rect;
        assert!(
            column && tools.x < colors.x && tools.x > 500.0,
            "{tools:?} {colors:?}"
        );
    }

    #[test]
    fn a_pane_moved_out_comes_back_beside_a_toolbar() {
        let mut panes = with_toolbars();
        let before = panes.cells(MAIN);
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: 5,
                group: None,
            },
        );
        let window = panes.detached().next().unwrap();
        panes.dock(window);
        let rects = |cells: Vec<Cell>| cells.into_iter().map(|c| c.rect).collect::<Vec<_>>();
        assert_eq!(rects(panes.cells(MAIN)), rects(before));
    }

    #[test]
    fn a_locked_layout_keeps_its_toolbars() {
        let mut panes = with_toolbars();
        panes.set_lock(PaneLock::Layout);
        assert!(!panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: 21,
                group: None
            }
        ));
        assert!(!drag(&mut panes, 21, None, 500.0, 780.0));
        let grips = panes
            .cells(MAIN)
            .into_iter()
            .filter(|c| c.kind == CellKind::ToolbarGrip)
            .count();
        assert_eq!(grips, 0);
        let menu = cell(&panes, CellKind::ToolbarMenu, "tools").rect;
        assert_eq!((menu.y, menu.h), (bar(&panes, "tools").0.y, 24.0));
    }

    #[test]
    fn a_layout_with_a_view_in_the_wrong_place_is_not_valid() {
        let panes = with_toolbars();
        let bar = PaneNode::toolbar(1, String::new(), "options");
        let split = |orientation: &str, node| PaneNode::Split {
            id: None,
            orientation: orientation.into(),
            children: vec![
                SplitChild { size: 0.0, node },
                SplitChild {
                    size: 1.0,
                    node: pane(2, "canvas"),
                },
            ],
        };
        let valid = |node: &PaneNode| panes.registry().validate_tree(node).is_ok();
        assert!(valid(&split("vertical", bar.clone())));
        assert!(!valid(&split("horizontal", bar.clone())));
        assert!(!valid(&bar));
        assert!(!valid(&pane(1, "options")));
    }

    #[test]
    fn a_toolbar_has_a_size_and_lines() {
        let mut panes = with_toolbars();
        let width = |panes: &Panes| bar(panes, "tools").0.w;
        let set = |size| PaneEvent::SetToolbarSize { toolbar: 21, size };
        assert!(panes.apply(MAIN, set(ToolbarSize::Small)));
        assert_eq!(width(&panes), 28.0);
        assert!(panes.apply(MAIN, set(ToolbarSize::Large)));
        assert_eq!(width(&panes), 40.0);
        // Two columns of large controls, and no third one.
        panes.apply(
            MAIN,
            PaneEvent::SetToolbarLines {
                toolbar: 21,
                lines: 3,
            },
        );
        assert_eq!(
            (
                width(&panes),
                cell(&panes, CellKind::Content, "tools").lines
            ),
            (76.0, 2)
        );
        panes.apply(
            MAIN,
            PaneEvent::SetToolbarLines {
                toolbar: 20,
                lines: 2,
            },
        );
        assert_eq!(bar(&panes, "options").0.h, 40.0);

        // It is the sizes that are locked, not only the layout.
        panes.set_lock(PaneLock::Layout);
        assert!(panes.apply(MAIN, set(ToolbarSize::Medium)));
        panes.set_lock(PaneLock::LayoutAndSize);
        assert!(!panes.apply(MAIN, set(ToolbarSize::Small)));
    }

    #[test]
    fn a_hidden_header_leaves_its_room_and_a_mark() {
        let mut panes = panes();
        let before = cell(&panes, CellKind::Content, "layers").rect;
        assert!(panes.apply(MAIN, PaneEvent::ToggleHeader { pane: 5 }));
        let after = cell(&panes, CellKind::Content, "layers").rect;
        assert_eq!((after.y, after.h), (before.y - 32.0, before.h + 32.0));
        let mark = cell(&panes, CellKind::HeaderMark, "layers");
        assert_eq!(
            (mark.rect.x + mark.rect.w, mark.rect.y),
            (after.x + after.w, after.y)
        );
        // Of the panes of a group only this one's; their tabs stay.
        panes.apply(MAIN, PaneEvent::ToggleHeader { pane: 3 });
        let kinds =
            |panes: &Panes, kind| panes.cells(MAIN).iter().filter(|c| c.kind == kind).count();
        assert_eq!(
            (
                kinds(&panes, CellKind::Header),
                kinds(&panes, CellKind::TabLabel)
            ),
            (1, 2)
        );
        panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 1,
            },
        );
        assert_eq!(kinds(&panes, CellKind::Header), 2);

        panes.apply(MAIN, PaneEvent::ToggleHeader { pane: 5 });
        assert_eq!(cell(&panes, CellKind::Content, "layers").rect, before);

        // Shown over the others it has its header all the same.
        panes.apply(MAIN, PaneEvent::ConvertGroup { group: 10 });
        panes.apply(MAIN, PaneEvent::ToggleDrawer { drawer: 10 });
        panes.apply(
            MAIN,
            PaneEvent::SelectTab {
                group: 10,
                index: 0,
            },
        );
        assert!(
            panes
                .cells(MAIN)
                .iter()
                .any(|c| c.kind == CellKind::Header && c.overlay)
        );
    }
}
