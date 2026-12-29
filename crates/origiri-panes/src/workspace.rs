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

mod floats;
pub mod map;

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bar::{BarLabels, PaneBar};
use crate::drop::{
    DragSource, DropZone, apply_drop, apply_index_drop, compute_zone, find_pane_bar,
    find_tab_strip_target, find_target_leaf, landing_rect, tab_insertion_line_rect, toolbar_zone,
};
use crate::edit::{DividerDragBaseline, resized_by};
use crate::layout::{
    CellKind, ContentSizes, LayoutMetrics, LayoutView, PaneRect, Rect, TitleLengths, layout_tree,
};
use crate::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use crate::registry::{ViewDef, ViewRegistry, ViewRole};
use crate::toolbar::{
    ToolbarDirection, ToolbarMetrics, ToolbarSize, fair_share, is_column, pair, settle,
};

pub use floats::{FLOAT_MIN, Floating};
use floats::{Float, PaneDrag, SavedFloat, moved, round};

/// A window: [`MAIN`], or one a pane was moved to.
pub type WindowId = i32;

/// The main window.
pub const MAIN: WindowId = 0;

/// Metadata of a live pane instance in any window (or floating panel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneRef<'a> {
    pub window: WindowId,
    pub id: i32,
    pub view_type: &'a str,
    pub title: &'a str,
    pub props: &'a Value,
}

/// The size of a window made for a pane.
const NEW_WINDOW: (f32, f32) = (480.0, 640.0);

/// What the user does to the panes of a window. Ids are those of its
/// [`cells`](Panes::cells); a `group` is the tabs a pane is in.
#[derive(Debug, Clone, PartialEq)]
pub enum PaneEvent {
    /// The part of the window the panes fill, in the window's coordinates, and
    /// how thick toolbars are there.
    Resized {
        area: Rect,
        toolbars: ToolbarMetrics,
    },
    /// In a folded group it shows the pane over the others, and puts it away
    /// when it is the one shown; so it does with a folded pane, as `group`.
    SelectTab {
        group: i32,
        index: usize,
    },
    ClosePane {
        pane: i32,
        group: Option<i32>,
    },
    /// Folds a pane or group to its bar, or unfolds it.
    ToggleFold {
        leaf: i32,
    },
    /// Leaves out the bar of a pane or group, or brings it back.
    ToggleBar {
        leaf: i32,
    },
    /// Puts it at the left, or back above.
    ToggleBarSide {
        leaf: i32,
    },
    /// Whether a pane or group can be folded.
    ToggleFoldable {
        leaf: i32,
    },
    SetBarLabels {
        leaf: i32,
        labels: BarLabels,
    },
    /// How long titles are where they are drawn.
    Measured {
        titles: Vec<(String, f32)>,
    },
    /// How large what a pane shows is ([`ViewDef::as_large_as_content`]): how wide
    /// as a column, and how high at the width it has.
    ContentSize {
        pane: i32,
        width: f32,
        height: f32,
    },
    /// Closes all that is in a group; the group stays.
    CloseTabs {
        group: i32,
    },
    CloseGroup {
        group: i32,
    },
    /// Puts away a folded pane's content that is shown over the others.
    CloseOverlay,
    /// How far that reaches out. `done` once the user lets go.
    ResizeOverlay {
        leaf: i32,
        size: f32,
        done: bool,
    },
    /// Shows only this pane or group, or all of them again.
    ToggleMaximize {
        leaf: i32,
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
    /// Lets a pane or group float over the others in the main window, or puts it
    /// back.
    ToggleFloat {
        pane: i32,
        group: Option<i32>,
    },
    /// Moves or resizes what floats ([`Floating::slot`]). `done` once the user lets go.
    PlaceFloat {
        slot: i32,
        rect: Rect,
        done: bool,
    },
    /// Shows another view in a pane.
    SwitchView {
        pane: i32,
        view: String,
    },
    /// To a group, or to a pane, which that makes tabs.
    AddTab {
        leaf: i32,
        view: String,
    },
    /// Makes an empty place beside a pane or group, of half its room.
    Split {
        leaf: i32,
        zone: DropZone,
    },
    /// Puts a view at a divider, as `InsertToolbar` does a toolbar.
    InsertView {
        split: i32,
        index: usize,
        view: String,
    },
    /// The menu of a divider is asked for at a point: what is
    /// [there](Panes::pointed_divider).
    PointDivider {
        split: i32,
        index: usize,
        x: f32,
        y: f32,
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
    /// A pane, tab or group is dragged over a point (in the coordinates of
    /// the cells).
    DragMove {
        node: i32,
        group: Option<i32>,
        x: f32,
        y: f32,
        /// It is taken by the ground of its bar, or the menu's button there: all of
        /// what floats goes along.
        ground: bool,
        /// Shift is held: it begins to float, or what floats goes into a layout.
        float: bool,
    },
    /// Dropped where it was dragged to last.
    DragEnd,
    DragCancel,
}

/// The divider the user points at, and what is beside it there.
#[derive(Debug, Clone, PartialEq)]
pub struct PointedDivider {
    /// It is between columns.
    pub column: bool,
    /// The panes and groups on both sides whose bar can be left out: not what is
    /// folded, which is only that.
    pub sides: Vec<DividerSide>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DividerSide {
    pub leaf: i32,
    /// It is at the left of the divider, or above it.
    pub first: bool,
    /// What it shows.
    pub title: String,
    pub has_bar: bool,
    /// All it takes up.
    pub rect: Rect,
}

/// A laid-out part of a window: a pane's bar or content, a tab, a divider...
/// On whole pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub kind: CellKind,
    pub rect: Rect,
    pub z: i32,
    /// What it is a part of: 0 for the window's own layout, else what floats over
    /// that ([`Floating::slot`]).
    pub float: i32,
    /// What a content is drawn at, among all that is drawn in the window.
    pub layer: i32,
    pub id: i32,
    pub child_id: i32,
    pub index: i32,
    pub extra: f32,
    pub view_type: String,
    pub title: String,
    pub active: bool,
    /// Its view, or one in the group, is pinned: it stays where it is.
    pub locked: bool,
    /// What is on a bar: it is a group's, of so many tabs, and folded; and how
    /// the bar is set.
    pub group: bool,
    pub tabs: usize,
    pub folded: bool,
    pub bar: PaneBar,
    /// What has the tabs in its menu: the view and the title of each, or of the
    /// pane.
    pub names: Vec<(String, String)>,
    /// A bar: where the current tab is along it, and how long.
    pub mark: Option<(f32, f32)>,
    /// What a tab shows: less than its bar is set to where that has no room.
    pub labels: BarLabels,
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
    /// Where the panes are. Tabs are chosen, added and closed, panes folded and
    /// maximized, their bars left out and their views switched all the same.
    Layout,
    /// Their sizes too.
    LayoutAndSize,
}

impl PaneEvent {
    fn changes_layout(&self) -> bool {
        matches!(
            self,
            Self::ClosePane { group: None, .. }
                | Self::ToggleBarSide { .. }
                | Self::ToggleFoldable { .. }
                | Self::CloseGroup { .. }
                | Self::MoveToWindow { .. }
                | Self::ToggleFloat { .. }
                | Self::InsertToolbar { .. }
                | Self::InsertView { .. }
                | Self::Split { .. }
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
                | Self::PlaceFloat { .. }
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
    /// It floats there.
    Floats,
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
    /// The folded pane or group whose content is shown over the others.
    overlay: Option<i32>,
    divider: Option<DividerDragBaseline>,
    /// The panes that are as large as what they show.
    contents: ContentSizes,
    /// The divider the user pointed at last: its split and index, and where.
    pointed: Option<(i32, usize, (f32, f32))>,
    /// Where what it shows came from; `None` if it is from no layout.
    home: Option<Home>,
    /// It is drawn in the main window, over the others.
    float: Option<Float>,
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
            contents: ContentSizes::new(),
            pointed: None,
            home,
            float: None,
        }
    }

    fn find(&self, id: i32) -> Option<&PaneNode> {
        self.tree.root.as_ref()?.find(id)
    }

    fn rects(
        &self,
        metrics: &LayoutMetrics,
        titles: &TitleLengths,
        pinned: &[String],
        (w, h): (f32, f32),
    ) -> Vec<PaneRect> {
        let area = Rect::new(0.0, 0.0, w, h);
        self.tree.root.as_ref().map_or_else(Vec::new, |root| {
            let view = LayoutView {
                active_leaf: self.active,
                maximized_leaf: self.maximized,
                overlay: self.overlay,
                titles: Some(titles),
                contents: Some(&self.contents),
                pinned,
                floats: self.float.is_some(),
            };
            let folded = self.folded_rects(area, metrics, view);
            folded.unwrap_or_else(|| layout_tree(root, area, metrics, view))
        })
    }

    /// Forgets what is no longer in the layout.
    fn tidy(&mut self) {
        self.settle();
        self.maximized = self.maximized.filter(|id| self.find(*id).is_some());
        self.active = self.active.filter(|id| self.find(*id).is_some());
        self.overlay = self.overlay.filter(|id| {
            let node = self.find(*id);
            node.is_some_and(|n| {
                n.bar().is_some_and(PaneBar::is_folded) && n.group_len() != Some(0)
            })
        });
    }

    fn settle(&mut self) {
        if let Some(root) = &mut self.tree.root {
            settle(root);
        }
        self.tree.assign_missing_ids();
    }

    /// Changes the bar of a pane or group. False when there is none, or `set`
    /// says that nothing is worth saving.
    fn set_bar(&mut self, leaf: i32, set: impl FnOnce(&mut PaneBar) -> bool) -> bool {
        self.tree.bar_mut(leaf).is_some_and(set)
    }

    /// The tab of a group was pressed, or the name of a folded pane.
    fn select_tab(&mut self, group: i32, index: usize) -> bool {
        self.active = Some(group);
        if self.unfold_float(group) {
            self.tree.set_current_tab(group, index);
            return true;
        }
        let current = match self.find(group) {
            Some(node) if node.bar().is_some_and(PaneBar::is_folded) => match node {
                PaneNode::Tabs { current_index, .. } => Some(*current_index),
                _ => Some(index),
            },
            _ => None,
        };
        if let Some(current) = current {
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
        let on_bar = find_pane_bar(&rects, x, y).filter(|_| !node.is_toolbar());
        let (leaf, rect) = on_bar.or_else(|| find_target_leaf(&rects, x, y))?;
        let (zone, is_root) = if on_bar.is_some() {
            (DropZone::Center, false)
        } else {
            self.zone(registry, node, (leaf, rect), size, (x, y))
        };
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
                (DragSource::New { .. }, PaneNode::Toolbar { view_type, .. }) => {
                    find_view(after, view_type, None)?.0
                }
                (DragSource::New { .. }, node) => {
                    let (view, _) = names_in(node).into_iter().next()?;
                    let (id, group) = find_view(after, &view, None)?;
                    group.map_or(id, |(group, _)| group)
                }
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

    /// Where what is dragged lands at a point, if that changes anything. The layout is
    /// drawn as large as `size`.
    fn target_at(
        &self,
        (metrics, titles): (&LayoutMetrics, &TitleLengths),
        registry: &ViewRegistry,
        source: &DragSource,
        size: (f32, f32),
        x: f32,
        y: f32,
    ) -> Option<(DropTarget, DropMark)> {
        // On the margin around the panes it is at the edge of the nearest one.
        let window = Rect::new(0.0, 0.0, size.0, size.1);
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
            titles: Some(titles),
            contents: Some(&self.contents),
            pinned: &[],
            floats: self.float.is_some(),
        };
        self.aim(registry, source, size, at, |root| {
            layout_tree(root, window, metrics, view)
        })
    }

    /// Lands `source` at `target`. False when that changes nothing.
    fn land(&mut self, registry: &ViewRegistry, source: DragSource, target: DropTarget) -> bool {
        let Some(tree) = self.dropped(registry, source, target) else {
            return false;
        };
        self.tree = tree;
        self.overlay = None;
        self.tidy();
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
        let taken = match group {
            None if root.is_all(pane) => false,
            Some(group) => self.tree.close_tab(group, pane),
            None => self.tree.remove_standalone(pane),
        };
        self.tidy();
        taken.then_some((node, home))
    }

    /// Takes the views that are not pinned out of a group.
    fn clear_group(&mut self, group: i32, is_pinned: impl Fn(&PaneNode) -> bool) -> bool {
        let Some(PaneNode::Tabs {
            children,
            current_index,
            ..
        }) = self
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
        self.tidy();
        changed
    }

    /// Puts tabs without any beside a pane or group: they have half its room.
    fn split(&mut self, leaf: i32, zone: DropZone) -> bool {
        let empty = PaneNode::Tabs {
            id: self.tree.gen_id(),
            children: Vec::new(),
            current_index: 0,
            bar: PaneBar::default(),
        };
        let place = Beside {
            neighbor: leaf,
            orientation: if zone.is_column() {
                "horizontal".into()
            } else {
                "vertical".into()
            },
            first: matches!(zone, DropZone::Left | DropZone::Top),
            share: 0.5,
            part: None,
        };
        let is_leaf = self.find(leaf).is_some_and(|node| node.bar().is_some());
        let Some(root) = self.tree.root.as_mut() else {
            return false;
        };
        let split =
            is_leaf && zone != DropZone::Center && insert_beside(root, &place, &mut Some(empty));
        self.tidy();
        split
    }

    /// Puts `node` back to `home`, or at the right edge if that is gone.
    fn put(&mut self, mut node: PaneNode, home: &Home) {
        renumber(&mut node, &mut self.tree);
        let Some(root) = self.tree.root.as_mut() else {
            self.tree.root = Some(node);
            return;
        };
        if let Some((group, index)) = home.tab
            && let Some(PaneNode::Tabs {
                children,
                current_index,
                ..
            }) = root.find_node_mut(group)
            && !matches!(node, PaneNode::Split { .. })
        {
            let panes = match node {
                PaneNode::Tabs { children, .. } => children,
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
    titles: TitleLengths,
    default: PaneNode,
    /// The main window first.
    windows: Vec<WindowPanes>,
    next_window: WindowId,
    lock: PaneLock,
    drag: Option<PaneDrag>,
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
    /// It floats in the main window. Those are in their order, the lowest first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    float: Option<SavedFloat>,
}

impl Panes {
    /// The panes of an app whose views are those of `registry`, laid out as
    /// `default` until the user changes it.
    pub fn new(registry: ViewRegistry, default: PaneNode) -> Self {
        let mut panes = Self {
            registry,
            metrics: LayoutMetrics::default(),
            titles: TitleLengths::new(),
            windows: vec![WindowPanes::new(
                MAIN,
                default.clone(),
                (1280.0, 720.0),
                None,
            )],
            default,
            next_window: MAIN + 1,
            lock: PaneLock::None,
            drag: None,
        };
        panes.keep_pinned_open();
        panes
    }

    pub fn with_metrics(mut self, metrics: LayoutMetrics) -> Self {
        self.metrics = metrics;
        self
    }

    pub fn set_metrics(&mut self, metrics: LayoutMetrics) {
        self.metrics = metrics;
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
        let own = self.windows[1..].iter().filter(|w| w.float.is_none());
        own.map(|w| w.id)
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

    fn rects(&self, window: &WindowPanes) -> Vec<PaneRect> {
        let views = self.registry.views().iter();
        let pinned: Vec<_> = views
            .filter(|v| v.is_pinned())
            .map(|v| v.id.clone())
            .collect();
        let frame = self.frame(window);
        window.rects(&self.metrics, &self.titles, &pinned, (frame.w, frame.h))
    }

    /// What there is to draw in a window.
    pub fn cells(&self, window: WindowId) -> Vec<Cell> {
        let drawn = self.drawn_in(window).into_iter();
        drawn.flat_map(|layout| self.cells_of(layout)).collect()
    }

    fn cells_of(&self, window: &WindowPanes) -> Vec<Cell> {
        let frame = self.frame(window);
        self.rects(window)
            .into_iter()
            .filter(|r| r.kind != CellKind::Leaf)
            .map(|mut r| {
                r.rect = moved(r.rect, frame);
                r.mark = r.mark.map(|mark| moved(mark, frame));
                let rect = round(r.rect);
                let (x, y) = (rect.x, rect.y);
                let on_bar = matches!(
                    r.kind,
                    CellKind::Bar | CellKind::PaneName | CellKind::BarMenu | CellKind::TabMenu
                );
                let leaf = window.find(r.id).filter(|_| on_bar);
                let has_names =
                    r.kind == CellKind::TabMenu || r.kind == CellKind::BarMenu && r.index > 0;
                let names = leaf.filter(|_| has_names).map(names_in);
                Cell {
                    kind: r.kind,
                    rect,
                    z: r.z,
                    float: window.slot(),
                    layer: self.layer(window, r.overlay),
                    id: Self::id_in_host(window, r.id),
                    child_id: Self::id_in_host(window, r.child_id),
                    index: r.index,
                    extra: r.extra,
                    locked: match leaf.filter(|_| r.kind != CellKind::TabMenu) {
                        Some(leaf) => holds_pinned(&self.registry, leaf),
                        None => self.registry.is_locked(&r.view_type),
                    },
                    group: r.group,
                    tabs: leaf.and_then(PaneNode::group_len).unwrap_or(0),
                    folded: r.folded,
                    bar: leaf.and_then(PaneNode::bar).cloned().unwrap_or_default(),
                    names: names.unwrap_or_default(),
                    mark: r.mark.map(|mark| {
                        let (start, at, length) = if r.extra > 0.0 {
                            (y, mark.y, mark.h)
                        } else {
                            (x, mark.x, mark.w)
                        };
                        (at.round() - start, (at + length).round() - at.round())
                    }),
                    labels: r.labels,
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

    /// The user pressed the button at a point of a window: the pane there is the one
    /// they are in from now on. None is while they are in a pinned view, what the
    /// app is about: it needs no mark. Whether that changed.
    pub fn press(&mut self, window: WindowId, x: f32, y: f32) -> bool {
        let Some(area) = self.area(window) else {
            return false;
        };
        let Some((at, (x, y))) = self.layout_at(window, (x - area.x, y - area.y)) else {
            return false;
        };
        let rects = self.rects(&self.windows[at]);
        let is_there = |r: &&PaneRect, kind| r.kind == kind && r.rect.contains(x, y);
        let over = rects.iter().find(|r| is_there(r, CellKind::OverlayFrame));
        let pressed = over.or_else(|| rects.iter().find(|r| is_there(r, CellKind::GroupFrame)));
        // What floats comes to the front by its bar as well.
        let floats = self.windows[at].float.is_some();
        let pressed = pressed.or_else(|| {
            let mut leaves = rects.iter().filter(|_| floats);
            leaves.find(|r| is_there(r, CellKind::Leaf))
        });
        let leaf = pressed.map(|r| r.id);
        leaf.is_some_and(|leaf| self.enter(at, leaf))
    }

    /// See [`Self::press`].
    fn unmark_pinned(&mut self, at: usize) {
        let w = &self.windows[at];
        let active = w.active.and_then(|id| w.find(id));
        if active.is_some_and(|leaf| holds_pinned(&self.registry, leaf)) {
            self.windows[at].active = None;
        }
    }

    /// The divider the user pointed at last in a window, as long as it is there.
    pub fn pointed_divider(&self, window: WindowId) -> Option<PointedDivider> {
        let mut drawn = self.drawn_in(window).into_iter();
        let window = drawn.find(|w| w.pointed.is_some())?;
        let frame = self.frame(window);
        let (split, index, (x, y)) = window.pointed?;
        let rects = self.rects(window);
        let divider = rects
            .iter()
            .find(|r| r.kind == CellKind::Divider && r.id == split && r.index == index as i32)?;
        let divider = divider.rect;
        let column = divider.w < divider.h;
        // Along the divider: how far the point is from a pane, and across it.
        let away = |r: Rect| {
            let (start, length, at) = if column { (r.y, r.h, y) } else { (r.x, r.w, x) };
            (start - at).max(at - start - length).max(0.0)
        };
        let ends_there = |r: Rect, first: bool| {
            let (end, edge) = match (column, first) {
                (true, true) => (r.x + r.w, divider.x),
                (true, false) => (r.x, divider.x + divider.w),
                (false, true) => (r.y + r.h, divider.y),
                (false, false) => (r.y, divider.y + divider.h),
            };
            (end - edge).abs() < 1.0
        };
        let side = |first: bool| {
            let beside = |r: &&PaneRect| r.kind == CellKind::Leaf && ends_there(r.rect, first);
            let leaf = (rects.iter().filter(beside))
                .min_by(|a, b| away(a.rect).total_cmp(&away(b.rect)))?;
            let title = match window.find(leaf.id)? {
                PaneNode::Pane { title, .. } | PaneNode::Toolbar { title, .. } => title,
                PaneNode::Tabs {
                    children,
                    current_index,
                    ..
                } => match children.get(*current_index).map(|c| &c.node) {
                    Some(PaneNode::Pane { title, .. }) => title,
                    _ => "Empty Tabs",
                },
                PaneNode::Split { .. } => return None,
            };
            let is_bar = |r: &&PaneRect| matches!(r.kind, CellKind::Bar | CellKind::ToolbarBar);
            let mut bars = rects.iter().filter(is_bar);
            let bar = bars.find(|r| r.id == leaf.id);
            (!bar.is_some_and(|bar| bar.folded)).then(|| DividerSide {
                leaf: Self::id_in_host(window, leaf.id),
                first,
                title: title.to_string(),
                has_bar: bar.is_some(),
                rect: moved(leaf.rect, frame),
            })
        };
        Some(PointedDivider {
            column,
            sides: [true, false].into_iter().filter_map(side).collect(),
        })
    }

    /// Where the main window shows `view`, in the window's coordinates. Nowhere
    /// while a folded pane's content is over the others: it has the pointer.
    pub fn view_area(&self, view: &str) -> Option<Rect> {
        self.view_area_in(MAIN, view)
    }

    /// The same for any window.
    pub fn view_area_in(&self, window: WindowId, view: &str) -> Option<Rect> {
        let shown = self.window(window).filter(|w| w.overlay.is_none())?;
        let area = shown.area;
        let cell = self
            .cells(window)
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
        let (window, event) = self.locate(window, event);
        match event {
            PaneEvent::DragMove {
                node,
                group,
                x,
                y,
                ground,
                float,
            } => {
                self.drag_move(window, node, group, (ground, float), (x, y));
                return false;
            }
            PaneEvent::DragEnd => return self.drag_end(),
            PaneEvent::DragCancel => {
                self.drag_cancel();
                return false;
            }
            PaneEvent::PlaceFloat { slot, rect, done } => {
                self.place_float(slot, rect);
                return done;
            }
            // The divider dragged is in one of the layouts there.
            PaneEvent::DividerEnd => {
                let ended = self.windows.iter_mut().map(|w| w.divider.take());
                return ended.flatten().count() > 0;
            }
            PaneEvent::PointDivider { .. } => {
                self.windows.iter_mut().for_each(|w| w.pointed = None);
            }
            _ => {}
        }
        if let PaneEvent::InsertToolbar { split, index, view } = event {
            return self.insert_toolbar(window, split, index, &view);
        }
        if let PaneEvent::InsertView { split, index, view } = event {
            return self.insert_view(window, split, index, &view);
        }
        if let PaneEvent::Resized { toolbars, .. } = event {
            self.metrics.toolbars = toolbars;
        }
        let Some(at) = self.windows.iter().position(|w| w.id == window) else {
            return false;
        };
        let w = &mut self.windows[at];
        match event {
            // Above.
            PaneEvent::InsertToolbar { .. }
            | PaneEvent::InsertView { .. }
            | PaneEvent::DragMove { .. }
            | PaneEvent::DragEnd
            | PaneEvent::DragCancel
            | PaneEvent::DividerEnd
            | PaneEvent::PlaceFloat { .. } => false,
            PaneEvent::Resized { area, .. } => {
                w.area = area;
                false
            }
            PaneEvent::SelectTab { group, index } => w.select_tab(group, index),
            PaneEvent::ClosePane { pane, group } => return self.close(at, pane, group),
            PaneEvent::ToggleFold { leaf } if w.fold_float(leaf) => true,
            PaneEvent::ToggleFold { leaf } => {
                w.overlay = None;
                // What takes up the room there is does not fold.
                w.set_bar(leaf, |bar| {
                    let can = !bar.stays_open;
                    bar.folded = can && !bar.folded;
                    can
                })
            }
            PaneEvent::ToggleBar { leaf } => {
                let mut root = w.tree.root.as_mut();
                let node = root.as_mut().and_then(|root| root.find_node_mut(leaf));
                let hidden = match node {
                    Some(PaneNode::Toolbar { bar_hidden, .. }) => bar_hidden,
                    Some(node) => match node.bar_mut() {
                        Some(bar) => &mut bar.hidden,
                        None => return false,
                    },
                    None => return false,
                };
                *hidden = !*hidden;
                true
            }
            PaneEvent::ToggleBarSide { leaf } => w.set_bar(leaf, |bar| {
                bar.left = !bar.left;
                true
            }),
            PaneEvent::ToggleFoldable { leaf } => {
                w.overlay = None;
                w.set_bar(leaf, |bar| {
                    bar.stays_open = !bar.stays_open;
                    bar.folded = false;
                    true
                });
                self.keep_pinned_open();
                true
            }
            PaneEvent::SetBarLabels { leaf, labels } => w.set_bar(leaf, |bar| {
                let changed = bar.labels != labels;
                bar.labels = labels;
                changed
            }),
            PaneEvent::Measured { titles } => {
                self.titles.extend(titles);
                false
            }
            PaneEvent::CloseTabs { group } => {
                let registry = &self.registry;
                w.clear_group(group, |node| holds_pinned(registry, node))
            }
            PaneEvent::CloseGroup { group } => return self.close_group(at, group),
            PaneEvent::CloseOverlay => {
                w.overlay = None;
                false
            }
            PaneEvent::ResizeOverlay { leaf, size, done } => w.set_bar(leaf, |bar| {
                bar.overlay_size = Some(size);
                done
            }),
            PaneEvent::ContentSize {
                pane,
                width,
                height,
            } => {
                let view = w.find(pane).and_then(|node| match node {
                    PaneNode::Pane { view_type, .. } => self.registry.get(view_type),
                    _ => None,
                });
                if let Some(view) = view.filter(|v| v.content_size) {
                    w.contents.insert(pane, (view.id.clone(), (width, height)));
                }
                false
            }
            PaneEvent::ToggleMaximize { leaf } => {
                w.maximized = if w.maximized == Some(leaf) {
                    None
                } else {
                    Some(leaf)
                };
                false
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
                self.enter(at, leaf);
                false
            }
            PaneEvent::MoveToWindow { pane, group } => return self.move_to_window(at, pane, group),
            PaneEvent::ToggleFloat { pane, group } => return self.toggle_float(at, pane, group),
            PaneEvent::SwitchView { pane, view } => {
                self.registry.switch_pane_view(&mut w.tree, pane, &view)
            }
            PaneEvent::AddTab { leaf, view } => {
                let Some(view) = self.registry.get(&view).filter(|v| v.is_switchable()) else {
                    return false;
                };
                let group = match w.find(leaf) {
                    Some(PaneNode::Tabs { .. }) => leaf,
                    Some(node) if !holds_pinned(&self.registry, node) => {
                        let Some(group) = w.tree.make_tabs(leaf) else {
                            return false;
                        };
                        // What was the pane is the group now.
                        for shown in [&mut w.active, &mut w.maximized, &mut w.overlay] {
                            if *shown == Some(leaf) {
                                *shown = Some(group);
                            }
                        }
                        group
                    }
                    _ => return false,
                };
                w.tree.add_tab(group, &view.id, &view.title).is_some()
            }
            PaneEvent::Split { leaf, zone } => return w.split(leaf, zone),
            PaneEvent::PointDivider { split, index, x, y } => {
                w.pointed = Some((split, index, (x, y)));
                false
            }
            PaneEvent::DividerStart { split, index } => {
                w.divider = w.tree.divider_baseline(split, index, &w.contents);
                false
            }
            PaneEvent::DividerMove { split, pair, delta } => {
                if let Some(baseline) = w.divider.filter(|b| b.split_id == split) {
                    w.tree.resize_pair(baseline, pair, delta);
                }
                false
            }
        }
    }

    /// A view that stays where it is stays open as well: it is what the app is
    /// about, and takes the room the others leave.
    fn keep_pinned_open(&mut self) {
        fn open(node: &mut PaneNode, registry: &ViewRegistry) {
            if let PaneNode::Split { children, .. } = node {
                children
                    .iter_mut()
                    .for_each(|c| open(&mut c.node, registry));
            } else if holds_pinned(registry, node)
                && let Some(bar) = node.bar_mut()
            {
                bar.stays_open = true;
                bar.folded = false;
            }
        }
        for w in &mut self.windows {
            if let Some(root) = &mut w.tree.root {
                open(root, &self.registry);
            }
        }
    }

    fn is_pinned(&self, at: usize, node: i32) -> bool {
        self.windows[at]
            .find(node)
            .is_none_or(|node| holds_pinned(&self.registry, node))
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

    /// Puts a view between two children of a split. It has a third of what the two
    /// that a drag there resizes had.
    fn insert_view(&mut self, window: WindowId, split: i32, index: usize, view: &str) -> bool {
        let Some(view) = self.registry.get(view).filter(|v| v.is_switchable()) else {
            return false;
        };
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
        if index + 1 >= children.len() {
            return false;
        }
        let size = match resized_by(children, orientation, index, &w.contents) {
            Some((a, b)) => {
                let size = (children[a].size + children[b].size) / 3.0;
                children[a].size *= 2.0 / 3.0;
                children[b].size *= 2.0 / 3.0;
                size
            }
            None => fair_share(children),
        };
        let node = PaneNode::pane(id, &view.title, &view.id);
        children.insert(index + 1, SplitChild { size, node });
        w.active = Some(id);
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
        let all = w.tree.root.as_ref().is_some_and(|root| root.is_all(group));
        let closed = !all && w.tree.remove_standalone(group);
        w.tidy();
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
        if self.windows[at].float.is_some() {
            return self.float_to_window(at, pane, group);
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
        // What is shown again where it was says nothing new.
        let contents = std::mem::take(&mut self.windows[0].contents);
        self.windows = vec![WindowPanes::new(
            MAIN,
            self.default.clone(),
            (area.w, area.h),
            None,
        )];
        self.windows[0].area = area;
        self.windows[0].contents = contents;
        self.drag = None;
        self.keep_pinned_open();
    }

    /// Brings up `view` and says in which window: where the layout has it, or
    /// else in one of its own, `size` large. That is not saved, and gone when
    /// it is closed, unless the user moves the view into the main window.
    pub fn open_view(&mut self, view: &str, size: (f32, f32)) -> WindowId {
        for at in 0..self.windows.len() {
            let w = &mut self.windows[at];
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
                group
            });
            let folded = |n: &PaneNode| n.bar().is_some_and(PaneBar::is_folded);
            if !w.unfold_float(shown) && w.find(shown).is_some_and(folded) {
                w.overlay = Some(shown);
            }
            if w.maximized != Some(shown) {
                w.maximized = None;
            }
            self.enter(at, shown);
            return self.windows[at].id;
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

    /// The id of the node pressed last in `window` (a pane, or a tab group).
    pub fn active(&self, window: WindowId) -> Option<i32> {
        self.windows
            .iter()
            .find(|w| w.id == window)
            .and_then(|w| w.active)
    }

    /// The id of the active [`PaneNode::Pane`] in `window`: if `active` is a
    /// tab group, returns its currently selected tab's pane id.
    pub fn active_pane(&self, window: WindowId) -> Option<i32> {
        let w = self.windows.iter().find(|w| w.id == window)?;
        let active_id = w.active?;
        match w.find(active_id)? {
            PaneNode::Pane { id, .. } => Some(*id),
            PaneNode::Tabs {
                children,
                current_index,
                ..
            } => children
                .get(*current_index)
                .and_then(|c| match &c.node {
                    PaneNode::Pane { id, .. } => Some(*id),
                    _ => None,
                }),
            _ => None,
        }
    }

    /// Finds a [`PaneNode::Pane`] across all windows and floating panes.
    pub fn pane(&self, id: i32) -> Option<PaneRef<'_>> {
        for w in &self.windows {
            if let Some(PaneNode::Pane {
                id,
                title,
                view_type,
                props,
                ..
            }) = w.find(id)
            {
                return Some(PaneRef {
                    window: w.id,
                    id: *id,
                    view_type,
                    title,
                    props,
                });
            }
        }
        None
    }

    /// Collects the ids of every [`PaneNode::Pane`] across all windows and floats.
    pub fn pane_ids(&self) -> Vec<i32> {
        fn collect(node: &PaneNode, out: &mut Vec<i32>) {
            match node {
                PaneNode::Pane { id, .. } => out.push(*id),
                PaneNode::Split { children, .. } => {
                    for child in children {
                        collect(&child.node, out);
                    }
                }
                PaneNode::Tabs { children, .. } => {
                    for child in children {
                        collect(&child.node, out);
                    }
                }
                PaneNode::Toolbar { .. } => {}
            }
        }
        let mut ids = Vec::new();
        for w in &self.windows {
            if let Some(root) = &w.tree.root {
                collect(root, &mut ids);
            }
        }
        ids
    }

    /// Updates the title of an existing pane instance.
    pub fn set_pane_title(&mut self, id: i32, new_title: impl Into<String>) -> bool {
        let new_title = new_title.into();
        for w in &mut self.windows {
            if let Some(PaneNode::Pane { title, .. }) =
                w.tree.root.as_mut().and_then(|r| r.find_node_mut(id))
            {
                *title = new_title;
                return true;
            }
        }
        false
    }

    /// Updates the props of an existing pane instance.
    pub fn set_pane_props(&mut self, id: i32, new_props: Value) -> bool {
        for w in &mut self.windows {
            if let Some(PaneNode::Pane { props, .. }) =
                w.tree.root.as_mut().and_then(|r| r.find_node_mut(id))
            {
                *props = new_props;
                return true;
            }
        }
        false
    }

    /// Splits `target` (a pane, group, or split in any window) and places a new
    /// instance of `view` beside it. Returns the new pane's id.
    pub fn split_with_view(
        &mut self,
        target: i32,
        orientation: &str,
        view: &str,
        title: impl Into<String>,
        props: Value,
    ) -> Option<i32> {
        let def = self.registry.get(view).filter(|v| v.is_switchable())?;
        let view_id = def.id.clone();
        let title = title.into();
        let w = self
            .windows
            .iter_mut()
            .find(|w| w.find(target).is_some())?;
        let new_id = w
            .tree
            .split_pane_with_props(target, orientation, &view_id, &title, props)?;
        w.active = Some(new_id);
        w.tidy();
        Some(new_id)
    }

    /// Adds a new instance of `view` as a tab in `target`: if `target` is a
    /// standalone pane, wraps it in a tab group first. Returns the new pane's id.
    pub fn add_tab_with_view(
        &mut self,
        target: i32,
        view: &str,
        title: impl Into<String>,
        props: Value,
    ) -> Option<i32> {
        let def = self.registry.get(view).filter(|v| v.is_switchable())?;
        let view_id = def.id.clone();
        let title = title.into();
        let w = self
            .windows
            .iter_mut()
            .find(|w| w.find(target).is_some())?;
        let group_id = match w.find(target)? {
            PaneNode::Tabs { .. } => target,
            PaneNode::Pane { .. } => w.tree.make_tabs(target)?,
            _ => return None,
        };
        let new_id = w
            .tree
            .add_tab_with_props(group_id, &view_id, &title, props)?;
        w.active = Some(group_id);
        w.tidy();
        Some(new_id)
    }

    /// Closes a pane by id across any window or tab group.
    pub fn close_pane(&mut self, id: i32) -> bool {
        fn find_parent_group(node: &PaneNode, target: i32) -> Option<i32> {
            match node {
                PaneNode::Tabs { id, children, .. } => {
                    if children.iter().any(|c| c.node.id() == Some(target)) {
                        return Some(*id);
                    }
                    for c in children {
                        if let Some(found) = find_parent_group(&c.node, target) {
                            return Some(found);
                        }
                    }
                    None
                }
                PaneNode::Split { children, .. } => children
                    .iter()
                    .find_map(|c| find_parent_group(&c.node, target)),
                PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => None,
            }
        }
        let Some(at) = self.windows.iter().position(|w| w.find(id).is_some()) else {
            return false;
        };
        let group = self.windows[at]
            .tree
            .root
            .as_ref()
            .and_then(|root| find_parent_group(root, id));
        self.close(at, id, group)
    }

    /// The panes as last saved at `path`; as the app starts with them when there
    /// are none or they are not a valid layout of its views (every pinned view in
    /// the main window).
    pub fn load(mut self, path: &Path) -> Self {
        self.open(path);
        self
    }

    /// Shows the panes saved at `path` in place of these, as [`Self::load`]. The
    /// windows of views that are from no layout stay.
    pub fn open(&mut self, path: &Path) {
        self.lock = PaneLock::None;
        let transient: Vec<_> = self
            .windows
            .drain(1..)
            .filter(|w| w.home.is_none())
            .collect();
        self.reset();
        self.windows.extend(transient);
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
            // A view that has a window of its own may be in this layout.
            self.windows.retain(|w| {
                let shown = w.tree.root.as_ref().map(names_in).unwrap_or_default();
                let is_there = |view: &str| find_view(&saved.main, view, None).is_some();
                w.id == MAIN || !shown.iter().any(|(view, _)| is_there(view))
            });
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
                if let Some(float) = w.float {
                    self.load_float(self.windows.len() - 1, float);
                }
            }
            self.keep_pinned_open();
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let Some(main) = self.windows[0].tree.root.clone() else {
            return Ok(());
        };
        let mut windows: Vec<_> = self.windows[1..].iter().collect();
        windows.sort_by_key(|w| Self::rank(w));
        let windows = windows
            .into_iter()
            .filter_map(|w| {
                Some(SavedWindow {
                    panes: w.tree.root.clone()?,
                    width: w.area.w,
                    height: w.area.h,
                    home: w.home.clone()?,
                    float: self.saved_float(w),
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

/// The view and the title of a pane, or of each in a group.
fn names_in(leaf: &PaneNode) -> Vec<(String, String)> {
    match leaf {
        PaneNode::Tabs { children, .. } => {
            children.iter().flat_map(|c| names_in(&c.node)).collect()
        }
        PaneNode::Pane {
            view_type, title, ..
        } => vec![(view_type.clone(), title.clone())],
        PaneNode::Split { .. } | PaneNode::Toolbar { .. } => Vec::new(),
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
        PaneNode::Tabs { id, children, .. } => children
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
        PaneNode::Tabs { id, children, .. } => {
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
            bar: PaneBar::default(),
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
        panes.apply(
            MAIN,
            PaneEvent::DragMove {
                node,
                group,
                x,
                y,
                ground: false,
                float: false,
            },
        );
        panes.apply(MAIN, PaneEvent::DragEnd)
    }

    #[test]
    fn a_pane_moves_to_a_window_and_back_to_where_it_was() {
        for (id, group) in [(5, None), (3, Some(10)), (4, Some(10))] {
            let mut panes = panes();
            let labels = BarLabels::Icons;
            panes.apply(MAIN, PaneEvent::SetBarLabels { leaf: 10, labels });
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
                ground: false,
                float: false,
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
                ground: false,
                float: false,
            },
        );
        let mark = panes.drop_mark(MAIN).unwrap();
        assert_eq!(mark.kind, DropKind::Beside);
        let canvas = cell(&panes, CellKind::GroupFrame, "").rect;
        // Its bar goes along.
        assert_eq!((mark.rect.x, mark.rect.h), (canvas.x, canvas.h + 32.0));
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
                    ground: false,
                    float: false,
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
                .filter(|c| c.kind == CellKind::TabLabel)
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
                    ground: false,
                    float: false,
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
                ground: false,
                float: false,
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
    fn tabs_stay_when_the_last_one_is_gone() {
        let mut panes = panes();
        assert!(drag(&mut panes, 3, Some(10), 60.0, 400.0));
        let place = |panes: &Panes| {
            panes
                .cells(MAIN)
                .into_iter()
                .find(|c| c.kind == CellKind::Bar && c.id == 10)
        };
        assert!(drag(&mut panes, 4, Some(10), 60.0, 400.0));
        assert!(place(&panes).is_some());
        assert!(panes.cells(MAIN).iter().any(|c| c.kind == CellKind::Empty));
        assert_eq!(views(&panes, MAIN).len(), 4);
        // Something can be put there again.
        let empty = place(&panes).unwrap().rect;
        assert!(drag(&mut panes, 5, None, empty.x + 5.0, empty.y + 5.0));
        assert_eq!(cell(&panes, CellKind::TabLabel, "layers").index, 0);
        // And closing it is what removes it.
        assert!(panes.apply(MAIN, PaneEvent::CloseGroup { group: 10 }));
        assert!(place(&panes).is_none());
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
            .find(|c| c.kind == CellKind::PaneName)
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
    fn a_folded_group_shows_its_panes_over_the_others() {
        let mut panes = panes();
        let labels = BarLabels::Icons;
        panes.apply(MAIN, PaneEvent::SetBarLabels { leaf: 10, labels });
        panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 10 });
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
        // Nothing moves for it.
        let place = |c: &Cell| (c.kind, c.id, c.rect);
        let now: Vec<_> = panes.cells(MAIN).iter().map(place).collect();
        assert!(folded.iter().all(|c| now.contains(&place(c))));
        assert_eq!(
            panes.view_area("canvas"),
            None,
            "a pen must not draw under it"
        );
        // Its bar stays reachable.
        let rail = panes
            .cells(MAIN)
            .into_iter()
            .find(|c| c.kind == CellKind::Bar && c.id == 10)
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
        panes.set_lock(PaneLock::Layout);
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
                leaf: 10,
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
            (Rect::new(34.0, 2.0, 964.0, 40.0), false)
        );
        let (tools, column) = bar(&panes, "tools");
        assert!(column && tools.w == 32.0 && tools.y == 78.0, "{tools:?}");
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
        cell(&panes, CellKind::ToolbarMenu, "tools");
    }

    /// The floats of the main window, and the cell of a view with where it is.
    fn float_of(panes: &Panes, view: &str) -> (Floating, Cell) {
        let cell = cell(panes, CellKind::Content, view);
        let floating = panes.floating().into_iter().find(|f| f.slot == cell.float);
        (floating.expect("it floats"), cell)
    }

    fn take(
        panes: &mut Panes,
        (node, group): (i32, Option<i32>),
        ground: bool,
        float: bool,
        to: (f32, f32),
    ) {
        let (x, y) = to;
        let step = |x, y| PaneEvent::DragMove {
            node,
            group,
            x,
            y,
            ground,
            float,
        };
        panes.apply(MAIN, step(x, y));
    }

    #[test]
    fn a_pane_floats_and_goes_back() {
        let mut panes = with_toolbars();
        let before = panes.cells(MAIN);
        let float = |pane| PaneEvent::ToggleFloat { pane, group: None };
        assert!(panes.apply(MAIN, float(5)));
        let (floating, layers) = float_of(&panes, "layers");
        assert!(layers.layer > cell(&panes, CellKind::Content, "canvas").layer);
        assert!(floating.rect.contains(layers.rect.x, layers.rect.y));
        assert_eq!(panes.detached().count(), 0, "it has no window of its own");
        assert!(!panes.has_view("settings") && panes.has_view("layers"));
        // Its bar has nothing to fold beside it, and folds all the same.
        let id = cell(&panes, CellKind::PaneName, "layers").id;
        assert!(panes.apply(MAIN, PaneEvent::ToggleFold { leaf: id }));
        let folded = panes.floating()[0];
        assert!(
            folded.folded && folded.rect.w < 80.0 && folded.rect.h < 40.0,
            "{folded:?}"
        );
        assert!(
            !panes
                .cells(MAIN)
                .iter()
                .any(|c| c.kind == CellKind::Content && c.float > 0)
        );
        // Its name opens it again.
        let (group, index) = (id, 0);
        panes.apply(MAIN, PaneEvent::SelectTab { group, index });
        assert_eq!(panes.floating()[0], floating);

        assert!(panes.apply(MAIN, float(id)));
        let rects = |cells: Vec<Cell>| cells.into_iter().map(|c| c.rect).collect::<Vec<_>>();
        assert_eq!(rects(panes.cells(MAIN)), rects(before));
        // What the app is about stays, and a toolbar.
        assert!(!panes.apply(MAIN, float(2)) && !panes.apply(MAIN, float(21)));
        // None goes where the layout is locked.
        panes.set_lock(PaneLock::Layout);
        assert!(!panes.apply(MAIN, float(5)));
    }

    #[test]
    fn what_floats_is_dragged_about_and_with_shift_into_the_layout() {
        let mut panes = with_toolbars();
        // With Shift a pane of the layout begins to float where it is dropped.
        take(&mut panes, (5, None), true, true, (400.0, 300.0));
        assert_eq!(panes.drop_mark(MAIN).unwrap().kind, DropKind::Floats);
        assert_eq!(panes.dragged(MAIN).unwrap().0, "layers");
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        let (floating, _) = float_of(&panes, "layers");
        assert_eq!((floating.rect.x, floating.rect.y), (360.0, 284.0));

        // It goes along with the pointer, but not out of the window.
        let id = cell(&panes, CellKind::PaneName, "layers").id;
        take(&mut panes, (id, None), true, false, (400.0, 300.0));
        take(&mut panes, (id, None), true, false, (300.0, 200.0));
        assert_eq!((panes.drop_mark(MAIN), panes.dragged(MAIN)), (None, None));
        let at = |panes: &Panes| (panes.floating()[0].rect.x, panes.floating()[0].rect.y);
        assert_eq!(at(&panes), (260.0, 184.0));
        take(&mut panes, (id, None), true, false, (-500.0, 200.0));
        assert_eq!(at(&panes), (0.0, 184.0));
        panes.apply(MAIN, PaneEvent::DragCancel);
        assert_eq!(at(&panes), (360.0, 284.0));
        let slot = floating.slot;
        let rect = Rect::new(100.0, 90.0, 10.0, 300.0);
        assert!(panes.apply(
            MAIN,
            PaneEvent::PlaceFloat {
                slot,
                rect,
                done: true
            }
        ));
        assert_eq!(
            panes.floating()[0].rect,
            Rect::new(100.0, 90.0, FLOAT_MIN.0, 300.0)
        );

        // With Shift it goes beside the colors.
        let colors = cell(&panes, CellKind::Content, "colors").rect;
        let to = (colors.x + colors.w / 2.0, colors.y + colors.h - 60.0);
        take(&mut panes, (id, None), true, true, to);
        assert_eq!(panes.drop_mark(MAIN).unwrap().kind, DropKind::Beside);
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        assert!(panes.floating().is_empty());
        let layers = cell(&panes, CellKind::Content, "layers").rect;
        assert!(layers.x == colors.x && layers.y > colors.y, "{layers:?}");
    }

    #[test]
    fn what_floats_has_tabs_and_splits() {
        let mut panes = with_toolbars();
        panes.apply(
            MAIN,
            PaneEvent::ToggleFloat {
                pane: 5,
                group: None,
            },
        );
        let slot = panes.floating()[0].slot;
        let rect = Rect::new(100.0, 100.0, 300.0, 400.0);
        panes.apply(
            MAIN,
            PaneEvent::PlaceFloat {
                slot,
                rect,
                done: true,
            },
        );
        // A pane dropped on its bar joins it, one below is beside it.
        take(&mut panes, (3, None), true, false, (250.0, 115.0));
        assert_eq!(panes.drop_mark(MAIN).unwrap().kind, DropKind::Joins);
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        assert_eq!(
            views(&panes, MAIN),
            ["options", "tools", "canvas", "colors"]
        );
        let tab = |panes: &Panes, view| cell(panes, CellKind::TabLabel, view);
        let (colors, layers) = (tab(&panes, "colors"), tab(&panes, "layers"));
        assert!(colors.float == slot && colors.id == layers.id && colors.active);
        // The last pane but the canvas is gone from the layout: it is all there is.
        let canvas = cell(&panes, CellKind::Content, "canvas").rect;
        assert!(canvas.w > 900.0, "{canvas:?}");

        let (group, index) = (layers.id, layers.index as usize);
        assert!(panes.apply(MAIN, PaneEvent::SelectTab { group, index }));
        // A tab dragged to the lower edge splits it.
        take(
            &mut panes,
            (colors.child_id, Some(group)),
            false,
            false,
            (250.0, 495.0),
        );
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        let (_, above) = float_of(&panes, "layers");
        let (_, below) = float_of(&panes, "colors");
        assert!(above.float == slot && below.float == slot && below.rect.y > above.rect.y);
        let cells = panes.cells(MAIN);
        let divider = cells
            .iter()
            .find(|c| c.kind == CellKind::Divider && c.float == slot);
        let (split, index) = (divider.unwrap().id, 0);
        let (pair, delta) = (divider.unwrap().extra, 50.0);
        panes.apply(MAIN, PaneEvent::DividerStart { split, index });
        panes.apply(MAIN, PaneEvent::DividerMove { split, pair, delta });
        assert!(panes.apply(MAIN, PaneEvent::DividerEnd));
        assert_eq!(float_of(&panes, "colors").1.rect.y, below.rect.y + 50.0);

        // The ground of either bar takes both along; the name only that pane.
        let name = cell(&panes, CellKind::PaneName, "colors").id;
        take(&mut panes, (name, None), true, false, (200.0, 300.0));
        take(&mut panes, (name, None), true, false, (250.0, 340.0));
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        let place = panes.floating()[0].rect;
        assert_eq!((place.x, place.y), (150.0, 140.0));
        take(&mut panes, (name, None), false, false, (990.0, 400.0));
        assert!(panes.apply(MAIN, PaneEvent::DragEnd));
        assert_eq!(cell(&panes, CellKind::Content, "colors").float, 0);
        assert_eq!(float_of(&panes, "layers").0.slot, slot);
    }

    #[test]
    fn a_pane_as_high_as_its_content_is_so_where_it_floats() {
        let registry = ViewRegistry::new(vec![
            ViewDef::fixed("canvas", "Canvas"),
            ViewDef::new("palette", "Palette").as_large_as_content(),
            ViewDef::new("layers", "Layers"),
        ]);
        let split = PaneNode::Split {
            id: Some(1),
            orientation: "horizontal".into(),
            children: [(2, "canvas"), (3, "palette"), (4, "layers")]
                .map(|(id, view)| SplitChild {
                    size: 1.0,
                    node: pane(id, view),
                })
                .to_vec(),
        };
        let mut panes = Panes::new(registry.unwrap(), split);
        let float = |pane| PaneEvent::ToggleFloat { pane, group: None };
        panes.apply(MAIN, float(3));
        let slot = panes.floating()[0].slot;
        let place = |panes: &mut Panes, width| {
            let rect = Rect::new(100.0, 100.0, width, 400.0);
            panes.apply(
                MAIN,
                PaneEvent::PlaceFloat {
                    slot,
                    rect,
                    done: true,
                },
            );
        };
        place(&mut panes, 300.0);
        assert!(!panes.floating()[0].fitted, "until it says how high");
        let pane = cell(&panes, CellKind::Content, "palette").id;
        let content = |height| PaneEvent::ContentSize {
            pane,
            width: 48.0,
            height,
        };
        panes.apply(MAIN, content(90.0));
        let shown = |panes: &Panes| cell(panes, CellKind::Content, "palette").rect;
        assert!(panes.floating()[0].fitted);
        assert_eq!((shown(&panes).w, shown(&panes).h), (292.0, 90.0));
        // At another width it says another height.
        place(&mut panes, 200.0);
        panes.apply(MAIN, content(60.0));
        assert_eq!((shown(&panes).w, shown(&panes).h), (192.0, 60.0));
        // Its bar beside it takes nothing of that.
        panes.apply(MAIN, PaneEvent::ToggleBarSide { leaf: pane });
        panes.apply(MAIN, content(150.0));
        assert_eq!(shown(&panes).h, 150.0);
        // In tabs it has the size of those.
        let view = "layers".to_string();
        assert!(panes.apply(MAIN, PaneEvent::AddTab { leaf: pane, view }));
        assert!(!panes.floating()[0].fitted);
        assert_eq!(panes.floating()[0].rect.h, 400.0);
    }

    #[test]
    fn the_one_pressed_is_over_the_others() {
        let mut panes = with_toolbars();
        for pane in [3, 5] {
            panes.apply(MAIN, PaneEvent::ToggleFloat { pane, group: None });
        }
        let place = |panes: &mut Panes, slot, x| {
            let rect = Rect::new(x, 100.0, 300.0, 300.0);
            panes.apply(
                MAIN,
                PaneEvent::PlaceFloat {
                    slot,
                    rect,
                    done: true,
                },
            );
        };
        let slots: Vec<_> = panes.floating().iter().map(|f| f.slot).collect();
        place(&mut panes, slots[0], 100.0);
        place(&mut panes, slots[1], 200.0);
        let layer = |panes: &Panes, view| cell(panes, CellKind::Content, view).layer;
        assert!(layer(&panes, "layers") > layer(&panes, "colors"));
        let ids = |panes: &Panes| panes.cells(MAIN).iter().map(|c| c.id).collect::<Vec<_>>();
        let order = ids(&panes);
        // Where both are it is the upper one, beside it the other.
        assert!(panes.press(MAIN, 250.0, 250.0));
        assert!(layer(&panes, "layers") > layer(&panes, "colors"));
        assert!(panes.press(MAIN, 150.0, 250.0));
        assert!(layer(&panes, "colors") > layer(&panes, "layers"));
        assert_eq!(
            ids(&panes),
            order,
            "no cell becomes another under the pointer"
        );
        let framed = |panes: &Panes| {
            let cells = panes.cells(MAIN).into_iter();
            let framed = cells.filter(|c| c.kind == CellKind::GroupFrame && c.active);
            framed.map(|c| c.float).collect::<Vec<_>>()
        };
        assert_eq!(framed(&panes), [slots[0]]);
        assert!(panes.is_covered(150.0, 250.0) && !panes.is_covered(150.0, 450.0));
        // The canvas takes the mark, and they stay as they are.
        assert!(panes.press(MAIN, 600.0, 600.0));
        assert_eq!(framed(&panes), [0; 0]);

        // Saved, with their order.
        let path = std::env::temp_dir().join(format!("origiri-floats-{}.json", std::process::id()));
        panes.save(&path).unwrap();
        let loaded = with_toolbars().load(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(layer(&loaded, "colors") > layer(&loaded, "layers"));
        let rect = |panes: &Panes, view| float_of(panes, view).0.rect;
        for view in ["colors", "layers"] {
            assert_eq!(rect(&loaded, view), rect(&panes, view));
        }
        // One gets a window of the system, and floats again.
        let id = cell(&panes, CellKind::PaneName, "layers").id;
        panes.apply(
            MAIN,
            PaneEvent::MoveToWindow {
                pane: id,
                group: None,
            },
        );
        let window = panes.detached().next().expect("a window");
        assert_eq!(panes.floating().len(), 1);
        let pane = panes.root(window).unwrap().id().unwrap();
        assert!(panes.apply(window, PaneEvent::ToggleFloat { pane, group: None }));
        assert_eq!((panes.detached().count(), panes.floating().len()), (0, 2));
        // Closed, it is gone; and all of them with another layout.
        let id = cell(&panes, CellKind::PaneName, "layers").id;
        assert!(panes.apply(
            MAIN,
            PaneEvent::ClosePane {
                pane: id,
                group: None
            }
        ));
        assert!(!panes.has_view("layers"));
        panes.reset();
        assert!(panes.floating().is_empty());
    }

    #[test]
    fn another_layout_is_opened_in_place_of_this_one() {
        let dir = std::env::temp_dir().join(format!("origiri-layouts-{}", std::process::id()));
        let (one, two) = (dir.join("one.json"), dir.join("two.json"));
        let mut panes = with_toolbars();
        let first = panes.cells(MAIN);
        panes.save(&one).unwrap();
        let (pane, group) = (5, None);
        panes.apply(MAIN, PaneEvent::MoveToWindow { pane, group });
        panes.set_lock(PaneLock::Layout);
        panes.save(&two).unwrap();
        let settings = panes.open_view("settings", (300.0, 300.0));

        panes.open(&one);
        assert_eq!(panes.cells(MAIN), first);
        assert_eq!(panes.lock(), PaneLock::None);
        // Only the settings, which are from no layout, have a window still.
        assert_eq!(panes.detached().collect::<Vec<_>>(), [settings]);
        panes.open(&two);
        assert_eq!(panes.lock(), PaneLock::Layout);
        assert_eq!(panes.detached().count(), 2);
        assert!(!views(&panes, MAIN).contains(&"layers".to_string()));
        // What cannot be read is as the app starts.
        panes.open(&dir.join("none.json"));
        assert_eq!(panes.cells(MAIN), first);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_pane_pressed_is_the_one_the_user_is_in() {
        let mut panes = with_toolbars();
        let active = |panes: &Panes| {
            let cells = panes.cells(MAIN).into_iter();
            let framed = cells.filter(|c| c.kind == CellKind::GroupFrame && c.active);
            framed.map(|c| c.id).collect::<Vec<_>>()
        };
        let middle = |panes: &Panes, view| {
            let r = cell(panes, CellKind::Content, view).rect;
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        let (x, y) = middle(&panes, "layers");
        assert!(panes.press(MAIN, x, y));
        assert_eq!(active(&panes), [5]);
        assert!(!panes.press(MAIN, x, y), "it is already");
        // A toolbar is not a pane.
        let (x, y) = middle(&panes, "options");
        assert!(!panes.press(MAIN, x, y));
        assert_eq!(active(&panes), [5]);
        // What the app is about needs no mark, by its bar neither.
        let (x, y) = middle(&panes, "canvas");
        assert!(panes.press(MAIN, x, y));
        assert_eq!(active(&panes), [0; 0]);
        panes.apply(MAIN, PaneEvent::Activate { leaf: 2 });
        assert_eq!(active(&panes), [0; 0]);
    }

    #[test]
    fn a_toolbar_has_its_bar_outside_of_its_frame() {
        let mut panes = with_toolbars();
        let rect = |panes: &Panes, kind, view| cell(panes, kind, view).rect;
        // Above a column, as high as the bar of a pane; its settings in its frame.
        let menu = rect(&panes, CellKind::ToolbarMenu, "tools");
        let frame = rect(&panes, CellKind::Toolbar, "tools");
        let settings = rect(&panes, CellKind::ToolbarSettings, "tools");
        assert_eq!((menu.y, menu.h), (46.0, 32.0));
        assert_eq!((frame.y, settings.y, settings.h), (78.0, 78.0, 32.0));
        let canvas = rect(&panes, CellKind::Content, "canvas");
        assert_eq!(frame.y, canvas.y - 2.0, "level with the frame beside it");
        // At the left of a row.
        let menu = rect(&panes, CellKind::ToolbarMenu, "options");
        let frame = rect(&panes, CellKind::Toolbar, "options");
        assert_eq!((menu.x, menu.w, menu.h), (2.0, 32.0, 40.0));
        assert_eq!((frame.x, frame.h), (34.0, 40.0));

        // Left out, it is brought back at the divider beside it.
        assert!(panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 21 }));
        assert_eq!(bar(&panes, "tools").0.y, 46.0);
        let mut cells = panes.cells(MAIN).into_iter();
        let divider = cells
            .find(|c| c.kind == CellKind::Divider && c.rect.h > c.rect.w)
            .unwrap();
        let (split, index) = (divider.id, divider.index as usize);
        let (x, y) = (divider.rect.x + 1.0, divider.rect.y + 100.0);
        panes.apply(MAIN, PaneEvent::PointDivider { split, index, x, y });
        let side = &panes.pointed_divider(MAIN).unwrap().sides[0];
        assert_eq!(
            (side.leaf, side.title.as_str(), side.has_bar),
            (21, "tools", false)
        );
        assert!(panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 21 }));
        assert_eq!(bar(&panes, "tools").0.y, 78.0);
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

    fn bar_of(panes: &Panes, leaf: i32) -> Option<Cell> {
        let mut cells = panes.cells(MAIN).into_iter();
        cells.find(|c| c.kind == CellKind::Bar && c.id == leaf)
    }

    #[test]
    fn a_bar_is_left_out_and_brought_back_at_a_divider() {
        let mut panes = panes();
        let frame = |panes: &Panes| {
            let mut cells = panes.cells(MAIN).into_iter();
            cells
                .find(|c| c.kind == CellKind::GroupFrame && c.id == 5)
                .unwrap()
                .rect
        };
        let before = frame(&panes);
        // It is outside of the frame.
        let bar = bar_of(&panes, 5).unwrap().rect;
        assert_eq!((bar.y + bar.h, bar.h), (before.y, 32.0));
        assert!(panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 5 }));
        assert!(bar_of(&panes, 5).is_none());
        assert_eq!(frame(&panes).y, before.y - 32.0);

        // A divider names what is beside it at the pointer, by its side.
        let at = |panes: &mut Panes, column: bool, x: f32, y: f32| {
            let mut cells = panes.cells(MAIN).into_iter();
            let divider = cells
                .find(|c| c.kind == CellKind::Divider && (c.rect.h > c.rect.w) == column)
                .unwrap();
            let (split, index) = (divider.id, divider.index as usize);
            panes.apply(MAIN, PaneEvent::PointDivider { split, index, x, y });
            let pointed = panes.pointed_divider(MAIN).unwrap();
            assert_eq!(pointed.column, column);
            let sides = pointed.sides.into_iter();
            sides
                .map(|s| (s.first, s.leaf, s.has_bar))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            at(&mut panes, false, 900.0, 320.0),
            [(true, 10, true), (false, 5, false)]
        );
        assert_eq!(
            at(&mut panes, true, 700.0, 100.0),
            [(true, 2, true), (false, 10, true)]
        );
        assert_eq!(
            at(&mut panes, true, 700.0, 700.0),
            [(true, 2, true), (false, 5, false)]
        );
        // What is folded is nothing but its bar.
        panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 10 });
        assert_eq!(at(&mut panes, false, 900.0, 320.0), [(false, 5, false)]);
        panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 10 });
        // A lock does not keep it from coming back.
        panes.set_lock(PaneLock::LayoutAndSize);
        assert!(panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 5 }));
        assert_eq!(frame(&panes), before);
    }

    #[test]
    fn where_nothing_else_operates_a_pane_its_bar_is_there() {
        let mut panes = panes();
        panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 5 });
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 5 });
        assert!(bar_of(&panes, 5).is_some());
        assert!(
            panes
                .cells(MAIN)
                .iter()
                .any(|c| c.kind == CellKind::BarRestore)
        );
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 5 });
        assert!(bar_of(&panes, 5).is_none());

        // So it is in a window of its own.
        let (pane, group) = (5, None);
        panes.apply(MAIN, PaneEvent::MoveToWindow { pane, group });
        let window = panes.detached().next().unwrap();
        let cells = panes.cells(window);
        assert!(cells.iter().any(|c| c.kind == CellKind::Bar));
        assert!(cells.iter().all(|c| c.kind != CellKind::BarFold));
    }

    #[test]
    fn a_folded_pane_is_a_bar_across_its_split() {
        let mut panes = panes();
        let canvas = cell(&panes, CellKind::Content, "canvas").rect;
        // Over the others in a column: a row. It cannot leave out its bar.
        panes.apply(MAIN, PaneEvent::ToggleBar { leaf: 5 });
        assert!(panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 5 }));
        let bar = bar_of(&panes, 5).unwrap();
        assert!(bar.folded && bar.extra == 0.0 && bar.rect.h == 32.0);
        assert!(!views(&panes, MAIN).contains(&"layers".into()));
        // Its name shows the content over the others.
        let (group, index) = (5, 0);
        panes.apply(MAIN, PaneEvent::SelectTab { group, index });
        assert!(cell(&panes, CellKind::Content, "layers").overlay);
        panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 5 });
        assert!(!cell(&panes, CellKind::Content, "layers").overlay);

        // Beside the canvas: a column, wherever its bar is while it is open.
        assert!(panes.apply(MAIN, PaneEvent::CloseGroup { group: 10 }));
        assert!(panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 5 }));
        let bar = bar_of(&panes, 5).unwrap();
        assert!(bar.extra > 0.0 && bar.rect.w == 32.0 && bar.rect.h > 700.0);
        assert!(cell(&panes, CellKind::Content, "canvas").rect.w > canvas.w);

        // The canvas takes the room; it does not fold.
        assert!(!panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 2 }));
        panes.apply(MAIN, PaneEvent::ToggleFoldable { leaf: 2 });
        assert!(!panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 2 }));
        // Nor does what the user says stays open.
        assert!(panes.apply(MAIN, PaneEvent::ToggleFoldable { leaf: 5 }));
        assert!(!panes.apply(MAIN, PaneEvent::ToggleFold { leaf: 5 }));
        assert!(!bar_of(&panes, 5).is_some_and(|b| b.folded));
    }

    #[test]
    fn a_drop_on_the_bar_of_a_pane_joins_it() {
        let mut panes = panes();
        let bar = bar_of(&panes, 5).unwrap().rect;
        assert!(drag(&mut panes, 3, Some(10), bar.x + 40.0, bar.y + 3.0));
        assert_eq!(cell(&panes, CellKind::TabLabel, "colors").index, 1);
        assert_eq!(cell(&panes, CellKind::TabLabel, "layers").index, 0);
    }

    #[test]
    fn tabs_are_as_long_as_their_titles_and_give_way_to_the_buttons() {
        let mut panes = panes();
        let titles = vec![("colors".into(), 40.0), ("brushes".into(), 51.0)];
        panes.apply(MAIN, PaneEvent::Measured { titles });
        let length = |panes: &Panes, title| cell(panes, CellKind::TabLabel, title).rect.w;
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (78.0, 89.0)
        );
        let labels = |labels| PaneEvent::SetBarLabels { leaf: 10, labels };
        assert!(panes.apply(MAIN, labels(BarLabels::Labels)));
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (58.0, 69.0)
        );
        assert!(panes.apply(MAIN, labels(BarLabels::Icons)));
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (32.0, 32.0)
        );
        assert!(panes.apply(MAIN, labels(BarLabels::Current)));
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (78.0, 32.0)
        );

        assert!(panes.apply(MAIN, labels(BarLabels::All)));
        // Too long together: the others are icons.
        let titles = vec![("brushes".into(), 5000.0)];
        panes.apply(MAIN, PaneEvent::Measured { titles });
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (78.0, 32.0)
        );
        // And where not even that one has room, it is one as well.
        let (group, index) = (10, 1);
        panes.apply(MAIN, PaneEvent::SelectTab { group, index });
        assert_eq!(
            (length(&panes, "colors"), length(&panes, "brushes")),
            (32.0, 32.0)
        );
    }

    #[test]
    fn tabs_without_room_are_in_a_menu() {
        let mut panes = panes();
        let area = |width| PaneEvent::Resized {
            area: Rect::new(0.0, 0.0, width, 800.0),
            toolbars: ToolbarMetrics {
                medium: 36.0,
                step: 4.0,
            },
        };
        let of = |panes: &Panes, kind| {
            let cells = panes.cells(MAIN);
            cells.into_iter().find(|c| c.kind == kind && c.id == 10)
        };
        let (group, index) = (10, 1);
        panes.apply(MAIN, PaneEvent::SelectTab { group, index });
        let names = |c: &Cell| c.names.iter().map(|n| n.1.clone()).collect::<Vec<_>>();
        let width = |panes: &Panes| of(panes, CellKind::Bar).unwrap().rect.w;
        // As wide a window as gives its bar so much.
        let narrow = |panes: &mut Panes, bar: f32| {
            let mut window = 2000.0;
            panes.apply(MAIN, area(window));
            while width(panes) > bar {
                window -= 1.0;
                panes.apply(MAIN, area(window));
            }
        };

        narrow(&mut panes, 90.0);
        let tab = of(&panes, CellKind::TabMenu).unwrap();
        assert!(of(&panes, CellKind::TabLabel).is_none());
        assert_eq!((tab.title.as_str(), tab.index), ("brushes", 1));
        assert_eq!(names(&tab), ["colors", "brushes"]);
        assert_eq!(of(&panes, CellKind::BarMenu).unwrap().index, 0);

        narrow(&mut panes, 70.0);
        assert!(of(&panes, CellKind::TabMenu).is_none());
        let menu = of(&panes, CellKind::BarMenu).unwrap();
        assert_eq!((menu.index, names(&menu)), (2, names(&tab)));
        // What is dropped there goes behind the current tab.
        let rects = panes.rects(panes.window(MAIN).unwrap());
        let (x, y) = (menu.rect.x + 5.0, menu.rect.y + 5.0);
        assert_eq!(find_tab_strip_target(&rects, x, y), Some((10, 2)));
    }

    #[test]
    fn a_tab_is_added_to_a_pane() {
        let mut panes = panes();
        let add = |leaf| {
            let view = "settings".into();
            PaneEvent::AddTab { leaf, view }
        };
        let adds = |panes: &Panes, leaf| {
            let mut cells = panes.cells(MAIN).into_iter();
            cells.any(|c| c.kind == CellKind::TabAdd && c.id == leaf)
        };
        assert!(adds(&panes, 5) && !adds(&panes, 2));
        assert!(!panes.apply(MAIN, add(2)), "the pinned view keeps its pane");
        // Also with a locked layout: the panes stay where they are.
        panes.set_lock(PaneLock::LayoutAndSize);
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 5 });
        assert!(panes.apply(MAIN, add(5)));
        let tabs = cell(&panes, CellKind::TabLabel, "layers");
        assert_eq!((tabs.child_id, tabs.active), (5, false));
        assert!(cell(&panes, CellKind::TabLabel, "Settings").active);
        assert_eq!(panes.maximized(MAIN), Some(tabs.id));
    }

    #[test]
    fn a_split_makes_an_empty_place() {
        for (leaf, zone) in [
            (2, DropZone::Bottom),
            (5, DropZone::Left),
            (10, DropZone::Top),
            (5, DropZone::Bottom),
        ] {
            let mut panes = panes();
            let leaf_rect = |panes: &Panes, id: i32| {
                let window = &panes.windows[0];
                let mut rects = panes.rects(window).into_iter();
                let leaf = rects.find(|r| r.kind == CellKind::Leaf && r.id == id);
                leaf.unwrap().rect
            };
            let before = leaf_rect(&panes, leaf);
            assert!(panes.apply(MAIN, PaneEvent::Split { leaf, zone }));
            let mut cells = panes.cells(MAIN).into_iter();
            let empty = cells.find(|c| c.kind == CellKind::Empty).unwrap().id;
            let (empty, after) = (leaf_rect(&panes, empty), leaf_rect(&panes, leaf));
            let (half, first) = if zone.is_column() {
                (after.w / before.w, empty.x < after.x)
            } else {
                (after.h / before.h, empty.y < after.y)
            };
            assert!((half - 0.5).abs() < 0.02, "{zone:?} {half}");
            assert_eq!(first, matches!(zone, DropZone::Left | DropZone::Top));

            panes.set_lock(PaneLock::Layout);
            assert!(!panes.apply(MAIN, PaneEvent::Split { leaf, zone }));
        }
    }

    #[test]
    fn a_view_is_put_in_at_a_divider() {
        let mut panes = panes();
        let insert = |split, index| {
            let view = "settings".into();
            PaneEvent::InsertView { split, index, view }
        };
        assert!(!panes.apply(MAIN, insert(1, 1)), "there is no such divider");
        assert!(panes.apply(MAIN, insert(1, 0)));
        let y = |view| cell(&panes, CellKind::Content, view).rect.y;
        assert!(y("colors") < y("settings") && y("settings") < y("layers"));
        let height = cell(&panes, CellKind::Content, "settings").rect.h;
        assert!((height - 800.0 / 3.0 + 38.0).abs() < 4.0, "{height}");
    }

    #[test]
    fn a_pane_is_as_large_as_what_it_shows() {
        let registry = ViewRegistry::new(vec![
            ViewDef::new("a", "a"),
            ViewDef::new("palette", "palette").as_large_as_content(),
            ViewDef::new("b", "b"),
        ]);
        let split = |orientation: &str| PaneNode::Split {
            id: Some(1),
            orientation: orientation.into(),
            children: [(2, "a"), (3, "palette"), (4, "b")]
                .map(|(id, view)| SplitChild {
                    size: 1.0,
                    node: pane(id, view),
                })
                .to_vec(),
        };
        let with = |root| Panes::new(registry.clone().unwrap(), root);
        let height = |pane, height| PaneEvent::ContentSize {
            pane,
            width: 40.0,
            height,
        };
        let shown = |panes: &Panes| cell(panes, CellKind::Content, "palette").rect;

        let mut panes = with(split("vertical"));
        assert!(shown(&panes).h > 150.0, "a share, until it says");
        panes.apply(MAIN, height(3, 90.0));
        assert_eq!(shown(&panes).h, 90.0);
        // Another pane has no say.
        let others = cell(&panes, CellKind::Content, "a").rect.h;
        panes.apply(MAIN, height(2, 10.0));
        assert_eq!(cell(&panes, CellKind::Content, "a").rect.h, others);
        // With its bar at the left it is still as high.
        panes.apply(MAIN, PaneEvent::ToggleBarSide { leaf: 3 });
        assert_eq!(shown(&panes).h, 90.0);
        // The dividers on both sides resize the two around it.
        for index in [0, 1] {
            let before = cell(&panes, CellKind::Content, "a").rect.h;
            let cells = panes.cells(MAIN);
            let mut dividers = cells.iter().filter(|c| c.kind == CellKind::Divider);
            let pair = dividers.nth(index).unwrap().extra;
            let (split, delta) = (1, 30.0);
            panes.apply(MAIN, PaneEvent::DividerStart { split, index });
            panes.apply(MAIN, PaneEvent::DividerMove { split, pair, delta });
            assert!(panes.apply(MAIN, PaneEvent::DividerEnd));
            let after = cell(&panes, CellKind::Content, "a").rect.h;
            assert!((after - before - 30.0).abs() < 2.0);
            assert_eq!(shown(&panes).h, 90.0);
        }
        // Never more than half; and all there is where nothing else takes room.
        panes.apply(MAIN, height(3, 5000.0));
        assert!((shown(&panes).h - 360.0).abs() < 10.0);
        panes.apply(MAIN, height(3, 90.0));
        for leaf in [2, 4] {
            panes.apply(MAIN, PaneEvent::ToggleFold { leaf });
        }
        assert!(shown(&panes).h > 500.0);

        // Beside others it is a column as wide as that, and has their height.
        let column = |panes: &Panes| cell(panes, CellKind::Content, "palette").extra;
        assert_eq!(column(&panes), 0.0);
        let mut panes = with(split("horizontal"));
        assert_eq!(column(&panes), 0.0);
        panes.apply(MAIN, height(3, 90.0));
        assert!(shown(&panes).h > 500.0);
        assert_eq!((shown(&panes).w, column(&panes)), (40.0, 1.0));
        let leaf = |kind| {
            panes
                .cells(MAIN)
                .into_iter()
                .find(|c| c.kind == kind && c.id == 3)
        };
        // It has room for nothing but the menu, which says what it is.
        assert!(leaf(CellKind::PaneName).is_none());
        let menu = leaf(CellKind::BarMenu).unwrap();
        assert_eq!((menu.rect.w, menu.index), (44.0, 1));
        assert_eq!(menu.names, [("palette".into(), "palette".into())]);
        panes.apply(MAIN, PaneEvent::ToggleBarSide { leaf: 3 });
        assert_eq!(shown(&panes).w, 40.0, "its bar is beside it");
        // Alone it is not one.
        panes.apply(MAIN, PaneEvent::ToggleMaximize { leaf: 3 });
        assert_eq!(column(&panes), 0.0);
        assert!(shown(&panes).w > 500.0);
    }

    #[test]
    fn multiple_instances_split_tab_update_and_close() {
        let reg = ViewRegistry::new(vec![ViewDef::new("a", "A")]).unwrap();
        let mut panes = Panes::new(reg, PaneNode::pane(1, "Tab 1", "a"));
        assert_eq!(panes.pane_ids(), vec![1]);

        // Split pane 1 with another instance of view "a" carrying props.
        let p2 = panes
            .split_with_view(
                1,
                "horizontal",
                "a",
                "Tab 2",
                serde_json::json!({ "tabId": 42 }),
            )
            .expect("split_with_view");
        assert_ne!(p2, 1);
        assert_eq!(panes.active_pane(MAIN), Some(p2));
        assert_eq!(panes.pane_ids(), vec![1, p2]);
        let info = panes.pane(p2).expect("pane info");
        assert_eq!(info.view_type, "a");
        assert_eq!(info.title, "Tab 2");
        assert_eq!(info.props, &serde_json::json!({ "tabId": 42 }));

        // Update title and props of an individual instance.
        assert!(panes.set_pane_title(p2, "Renamed Tab 2"));
        assert!(panes.set_pane_props(p2, serde_json::json!({ "tabId": 99 })));
        let updated = panes.pane(p2).expect("updated pane");
        assert_eq!(updated.title, "Renamed Tab 2");
        assert_eq!(updated.props, &serde_json::json!({ "tabId": 99 }));

        // Wrap standalone pane 1 into tabs and add a third instance of "a".
        let p3 = panes
            .add_tab_with_view(1, "a", "Tab 3", serde_json::json!({ "tabId": 100 }))
            .expect("add_tab_with_view");
        assert_eq!(panes.active_pane(MAIN), Some(p3));
        assert_eq!(panes.pane_ids().len(), 3);

        // Close p2 and p3 cleanly.
        assert!(panes.close_pane(p2));
        assert!(panes.close_pane(p3));
        assert_eq!(panes.pane_ids(), vec![1]);
    }
}
