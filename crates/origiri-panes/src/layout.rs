// Flattens a `pane_tree::PaneNode` tree into a flat list of absolute
// on-screen rectangles, replacing what origiri's QML does declaratively
// and recursively via nested Loader-dispatched components
// (qml/pane/groups/PaneSplit.qml, PaneDrawer.qml, qml/pane/core/
// PaneNode.qml). A Slint consumer's `for` loop renders this flat list
// directly -- there is no recursive component nesting on the Slint side,
// which sidesteps both of Slint's current gaps for this use case: it
// doesn't support recursive/self-referencing components, and it can't
// reparent a live component instance to a new position in the tree the way
// QML's `PaneView.materialize()` does.
//
// Formulas below are ported from the real QML sources (cited per
// function) rather than re-derived. One deliberate simplification: the
// real app's base unit (`gridUnit`) is derived from live font metrics x a
// user scale setting (ayame's `Units` singleton); callers instead pass in
// whatever `LayoutMetrics` they've resolved (`DEFAULT_GRID_UNIT` is only a
// placeholder default for callers with no such resolution of their own).
//
// `id`/`child_id`/`index`/`extra` are reused across cell kinds rather than
// growing a field per interaction, mirroring how little state each
// interaction actually needs:
//   - Content:    id = pane id.
//   - TabLabel:   id = owning group id, child_id = this tab's pane id,
//                 index = this tab's position in the group (for
//                 set_current_tab/move_tab).
//   - TabAdd:     id = owning group id.
//   - DrawerRail: id = owning drawer id.
//   - Divider:    id = owning split id (-1 if the split has no id, which
//                 disables drag-resize for it -- see `layout_split`),
//                 index = the left/top neighbor's index in the split,
//                 extra = the combined effective px size of the two
//                 children it resizes at this layout pass (needed to convert a
//                 drag's pixel delta back into a `size` ratio delta).

use crate::edit::resized_by;
use crate::pane_tree::{GroupChild, PaneNode, SplitChild};
use crate::toolbar::{ToolbarMetrics, ToolbarSize, is_column};

pub const DEFAULT_GRID_UNIT: f32 = 20.0;

#[derive(Debug, Clone, Copy)]
pub struct LayoutMetrics {
    pub grid_unit: f32,
    pub toolbars: ToolbarMetrics,
}

impl LayoutMetrics {
    pub fn new(grid_unit: f32) -> Self {
        Self {
            grid_unit,
            toolbars: ToolbarMetrics {
                medium: (grid_unit * 1.8).round(),
                step: (grid_unit / 5.0).round(),
            },
        }
    }

    pub fn small_spacing(&self) -> f32 {
        (self.grid_unit / 4.0).floor().max(2.0)
    }

    pub fn large_spacing(&self) -> f32 {
        self.small_spacing() * 2.0
    }

    pub fn group_content_margin(&self) -> f32 {
        (self.small_spacing() / 2.0).floor().max(1.0)
    }

    /// Space between two siblings of a split, in which the divider sits.
    /// Each sibling's rect is pulled back by half of it on the shared edge,
    /// so neighbouring frames do not touch.
    ///
    /// Scales with `grid_unit` like the rest of this struct's spacing, but
    /// floored at 4px (a 1px margin, a 2px dot/hover-line, a 1px margin)
    /// so the divider never shrinks below a grabbable, visible size at a
    /// small `grid_unit`. 4px is also exactly what this resolves to at
    /// `DEFAULT_GRID_UNIT`, so the floor is the normal case, not an edge
    /// case: the divider only grows past it when the UI is scaled up.
    pub fn split_gap(&self) -> f32 {
        (self.grid_unit * 0.2).round().max(4.0)
    }

    /// Where in `viewport` the panes lie: half a [`split_gap`](Self::split_gap)
    /// is left on every side, as each pane leaves on the sides it shares.
    pub fn pane_area(&self, viewport: Rect) -> Rect {
        let margin = self.split_gap() / 2.0;
        viewport.inset(margin, margin, margin, margin)
    }

    // PaneDrawer.qml: `railSize: StyleKit.Units.collapsedDrawerSize`, and
    // `Units.qml`: `collapsedDrawerSize = gridUnit * 1.8`.
    pub fn collapsed_drawer_size(&self) -> f32 {
        self.grid_unit * 1.8
    }

    // PaneTabBar.qml: `height: StyleKit.Units.gridUnit * 1.6`.
    pub fn tab_bar_height(&self) -> f32 {
        self.grid_unit * 1.6
    }

    // PaneHeader.qml doesn't specify its own fixed height in the research
    // pass's findings -- reusing tab_bar_height matches the precedent
    // already established for PaneMaximizeBar ("same height as the tab
    // strip row, so no chrome jump").
    pub fn header_height(&self) -> f32 {
        self.tab_bar_height()
    }
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        Self::new(DEFAULT_GRID_UNIT)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub(crate) fn inset(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect {
            x: self.x + left,
            y: self.y + top,
            w: (self.w - left - right).max(0.0),
            h: (self.h - top - bottom).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Content,
    TabLabel,
    TabAdd,
    /// What the whole tabs or drawer group is dragged by. `id` = the group.
    GroupGrip,
    /// Opens the menu of a group. `id` = the group, `index` = 1 for a drawer,
    /// `extra` = 1 where the user may turn a drawer's rail, `active` = it has
    /// children.
    GroupMenu,
    /// The body of a tabs group without tabs.
    Empty,
    /// `extra` = 1 for a column, 0 for a row.
    DrawerRail,
    /// Folds and unfolds a drawer. `active` = it is unfolded.
    RailToggle,
    /// A drawer's child on its rail; like `TabLabel`, with its view, and
    /// `extra` as for `DrawerRail`.
    RailTab,
    /// The frame of a folded drawer's pane shown over the others. `id` = the
    /// drawer, `index` = 1 when it is on the near side of the rail, `extra` as
    /// for `DrawerRail`.
    OverlayFrame,
    /// Around that pane and its drawer's rail: a press there closes it.
    OverlayDismiss,
    /// The boundary between two children of a split. `id` = the split, `index` =
    /// the child before it.
    Divider,
    /// The ground of a toolbar; its view is a `Content` over the rest of it.
    /// `extra` = 1 for a column, 0 for a row, in both.
    Toolbar,
    /// What a toolbar is dragged by. `extra` as for `Toolbar`.
    ToolbarGrip,
    /// Opens the menu of a toolbar. `extra` as for `Toolbar`.
    ToolbarMenu,
    /// What a hidden header leaves in the corner of its pane; as `Header`.
    HeaderMark,
    GroupFrame,
    // Not rendered by a plain flat cell loop (no "leaf" kind branch, so it
    // paints as an invisible positioned rect if a consumer iterates blindly)
    // -- one per Tabs/Drawer/bare-Pane node, `rect` = that node's *full*
    // allocated area (tab strip + body, or the whole rect for a bare pane),
    // used only for edge-zone drop-to-split hit-testing in `drop.rs`.
    // Mirrors origiri's `PaneDropOverlay` being sized to the whole
    // `PaneLeaf`, not just its body.
    Leaf,
    // PaneHeader.qml's chrome row: grip + title, present above content on
    // every leaf (below the tab strip for Tabs/Drawer, or directly at the
    // top for a bare Pane -- there's no tab strip to sit under). `id` =
    // the leaf's currently-draggable pane (the active child for a group,
    // or the pane itself if bare), `child_id` = the owning group's id, or
    // -1 for a bare pane (a drag handler uses this to distinguish
    // `drop::DragSource::Group` from `::Standalone`), `index` = that
    // pane's position within the owning group (unused/0 if bare),
    // `active` = whether this leaf is the focused one (renders the accent
    // line).
    Header,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaneRect {
    pub id: i32,
    pub child_id: i32,
    pub index: i32,
    pub extra: f32,
    pub rect: Rect,
    pub z: i32,
    pub kind: CellKind,
    pub view_type: String, // only meaningful for CellKind::Content
    pub title: String,     // tab label / drawer rail label / pane title
    /// TabLabel, RailTab: it is the current one. RailToggle: unfolded. Divider:
    /// it can be dragged. GroupMenu: the group has children.
    pub active: bool,
    /// It belongs to the pane shown over the others.
    pub overlay: bool,
    /// The parts of a toolbar: how it is set.
    pub size: ToolbarSize,
    pub lines: u8,
}

impl PaneRect {
    pub(crate) fn new(id: i32, rect: Rect, z: i32, kind: CellKind) -> Self {
        Self {
            id,
            child_id: 0,
            index: 0,
            extra: 0.0,
            rect,
            z,
            kind,
            view_type: String::new(),
            title: String::new(),
            active: false,
            overlay: false,
            size: ToolbarSize::default(),
            lines: 1,
        }
    }
}

/// What a window shows of its layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutView {
    pub active_leaf: Option<i32>,
    /// The pane or group that is all there is to see.
    pub maximized_leaf: Option<i32>,
    /// The folded drawer whose current pane is shown over the others.
    pub overlay: Option<i32>,
    /// The user may change the layout: groups have their grip and menu.
    pub editable: bool,
}

impl Default for LayoutView {
    fn default() -> Self {
        Self {
            active_leaf: None,
            maximized_leaf: None,
            overlay: None,
            editable: true,
        }
    }
}

fn find_node(node: &PaneNode, target_id: i32) -> Option<&PaneNode> {
    if node.id() == Some(target_id) {
        return Some(node);
    }
    match node {
        PaneNode::Split { children, .. } => {
            children.iter().find_map(|c| find_node(&c.node, target_id))
        }
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => {
            children.iter().find_map(|c| find_node(&c.node, target_id))
        }
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => None,
    }
}

pub fn layout_tree(
    root: &PaneNode,
    viewport: Rect,
    metrics: &LayoutMetrics,
    view: LayoutView,
) -> Vec<PaneRect> {
    let mut out = Vec::new();
    let area = metrics.pane_area(viewport);
    // The layout itself stays as it is, so there is nothing to undo; all of it
    // shows when what was maximized is gone.
    let maximized = view.maximized_leaf.and_then(|id| root.maximized(id));
    layout_node(
        maximized.as_ref().unwrap_or(root),
        area,
        metrics,
        None,
        view,
        false,
        &mut out,
    );
    if maximized.is_some() {
        // Not the boundaries they are in the layout.
        out.retain(|r| r.kind != CellKind::Divider);
    }
    if let Some(drawer) = view.overlay {
        layout_overlay(root, drawer, viewport, metrics, view, &mut out);
    }
    out
}

/// How far a folded drawer's pane reaches out, and at least does.
const OVERLAY_SIZE: f32 = 320.0;
const OVERLAY_MIN_SIZE: f32 = 200.0;

/// The current pane of a folded drawer, over the others beside its rail. On the
/// near side of the rail where there is no room on the far one.
fn layout_overlay(
    root: &PaneNode,
    drawer: i32,
    viewport: Rect,
    metrics: &LayoutMetrics,
    view: LayoutView,
    out: &mut Vec<PaneRect>,
) {
    let Some(PaneNode::Drawer {
        children,
        current_index,
        expanded: false,
        overlay_size,
        ..
    }) = find_node(root, drawer)
    else {
        return;
    };
    let rail = out
        .iter()
        .find(|r| r.kind == CellKind::DrawerRail && r.id == drawer);
    let (Some(rail), Some(current)) = (rail, children.get(*current_index)) else {
        return;
    };
    let (rail, column) = (rail.rect, rail.extra > 0.0);
    let gap = metrics.large_spacing();
    let area = metrics.pane_area(viewport);
    // Along the axis it reaches out on.
    let (rail_start, rail_size, origin, length) = if column {
        (rail.x, rail.w, area.x, area.w)
    } else {
        (rail.y, rail.h, area.y, area.h)
    };
    let end = origin + length;
    let room = (length - rail_size - gap * 2.0).max(0.0);
    let size = overlay_size
        .unwrap_or(OVERLAY_SIZE)
        .max(OVERLAY_MIN_SIZE)
        .min(room);
    let far = rail_start + rail_size + gap;
    let flipped = far + size > end && rail_start - gap - size >= origin;
    let start = if flipped {
        rail_start - gap - size
    } else {
        far.min(end - size)
    };
    let frame = if column {
        Rect::new(start, rail.y + gap, size, (rail.h - gap * 2.0).max(0.0))
    } else {
        Rect::new(rail.x + gap, start, (rail.w - gap * 2.0).max(0.0), size)
    };

    let first = out.len();
    for around in [
        Rect::new(0.0, 0.0, viewport.w, rail.y),
        Rect::new(
            0.0,
            rail.y + rail.h,
            viewport.w,
            viewport.h - rail.y - rail.h,
        ),
        Rect::new(0.0, rail.y, rail.x, rail.h),
        Rect::new(
            rail.x + rail.w,
            rail.y,
            viewport.w - rail.x - rail.w,
            rail.h,
        ),
    ] {
        if around.w > 0.0 && around.h > 0.0 {
            out.push(PaneRect::new(drawer, around, 0, CellKind::OverlayDismiss));
        }
    }
    let mut cell = PaneRect::new(drawer, frame, 0, CellKind::OverlayFrame);
    cell.index = i32::from(flipped);
    cell.extra = f32::from(column);
    out.push(cell);
    layout_child(
        drawer,
        *current_index,
        &current.node,
        frame,
        metrics,
        view,
        true,
        out,
    );
    for cell in &mut out[first..] {
        cell.overlay = true;
    }
}

/// How large the mark of a hidden header is.
const HEADER_MARK: f32 = 24.0;

fn header_hidden(node: &PaneNode) -> bool {
    matches!(
        node,
        PaneNode::Pane {
            header_hidden: true,
            ..
        }
    )
}

/// A pane's header at the top of `body`, or its mark in the corner.
fn header_cell(id: i32, body: Rect, hidden: bool, metrics: &LayoutMetrics) -> PaneRect {
    if hidden {
        let (w, h) = (HEADER_MARK.min(body.w), HEADER_MARK.min(body.h));
        return PaneRect::new(
            id,
            Rect::new(body.x + body.w - w, body.y, w, h),
            2,
            CellKind::HeaderMark,
        );
    }
    let h = metrics.header_height().min(body.h);
    PaneRect::new(
        id,
        Rect::new(body.x, body.y, body.w, h),
        1,
        CellKind::Header,
    )
}

/// The current child of a group in the group's frame: its header, and below it
/// what it shows.
#[allow(clippy::too_many_arguments)]
fn layout_child(
    group: i32,
    index: usize,
    child: &PaneNode,
    frame: Rect,
    metrics: &LayoutMetrics,
    view: LayoutView,
    // Over the others: its header is all it is handled by, and stays.
    shown_over: bool,
    out: &mut Vec<PaneRect>,
) {
    let margin = metrics.group_content_margin();
    let body = frame.inset(margin, margin, margin, margin);
    let hidden = !shown_over && header_hidden(child);
    let header_h = if hidden {
        0.0
    } else {
        metrics.header_height().min(body.h)
    };
    let mut header = header_cell(child.id().unwrap_or(-1), body, hidden, metrics);
    header.child_id = group;
    header.index = index as i32;
    header.title = pane_title(child);
    header.view_type = pane_view_type(child);
    header.active = view.active_leaf == Some(group);
    out.push(header);
    let content = Rect::new(
        body.x,
        body.y + header_h,
        body.w,
        (body.h - header_h).max(0.0),
    );
    layout_node(child, content, metrics, None, view, true, out);
}

// `is_group_content` is true only when laying out a Tabs/Drawer's *active
// child* -- that slot's chrome (Leaf + PaneHeader) is already provided by
// the enclosing group itself (see `layout_tabs`/`layout_drawer`), so a
// bare Pane found there must NOT push its own on top (that produced a
// literal duplicate Header cell before this flag existed -- caught by
// `tabs_header_tracks_active_child_and_owning_group`'s own header-count
// assertion). Split/Tabs/Drawer children are always genuine independent
// leaves regardless of this flag -- only the bare-`Pane` case cares.
#[allow(clippy::too_many_arguments)]
fn layout_node(
    node: &PaneNode,
    rect: Rect,
    metrics: &LayoutMetrics,
    parent_split_orientation: Option<&str>,
    view: LayoutView,
    is_group_content: bool,
    out: &mut Vec<PaneRect>,
) {
    match node {
        PaneNode::Split {
            id,
            orientation,
            children,
        } => layout_split(*id, orientation, children, rect, metrics, view, out),
        PaneNode::Tabs {
            id,
            children,
            current_index,
        } => layout_tabs(*id, children, *current_index, rect, metrics, view, out),
        PaneNode::Drawer {
            id,
            children,
            current_index,
            expanded,
            horizontal,
            ..
        } => layout_drawer(
            *id,
            children,
            *current_index,
            *expanded,
            *horizontal,
            rect,
            metrics,
            parent_split_orientation,
            view,
            out,
        ),
        PaneNode::Pane {
            id,
            title,
            view_type,
            header_hidden,
            ..
        } => {
            let content_rect = if is_group_content {
                rect
            } else {
                out.push(PaneRect::new(*id, rect, 0, CellKind::Leaf));
                // Framed like a tabs/drawer body, so a standalone pane and a
                // group sit side by side with the same border and rounding.
                // Unlike a group there is no tab strip above the frame, so
                // the frame wraps the whole rect and the header sits inside.
                out.push(PaneRect::new(*id, rect, 0, CellKind::GroupFrame));
                let margin = metrics.group_content_margin();
                let inner = rect.inset(margin, margin, margin, margin);

                let header_h = if *header_hidden {
                    0.0
                } else {
                    metrics.header_height().min(inner.h)
                };
                let mut header = header_cell(*id, inner, *header_hidden, metrics);
                header.child_id = -1; // no owning group -- a bare standalone pane
                header.title = title.clone();
                header.view_type = view_type.clone();
                header.active = view.active_leaf == Some(*id);
                out.push(header);

                Rect::new(
                    inner.x,
                    inner.y + header_h,
                    inner.w,
                    (inner.h - header_h).max(0.0),
                )
            };

            let mut r = PaneRect::new(*id, content_rect, 0, CellKind::Content);
            r.view_type = view_type.clone();
            r.title = title.clone();
            r.active = true;
            out.push(r);
        }
        PaneNode::Toolbar {
            id,
            title,
            view_type,
            size,
            lines,
        } => {
            let column = parent_split_orientation.is_some_and(is_column);
            let mut place = |kind, rect, z| {
                let mut cell = PaneRect::new(*id, rect, z, kind);
                cell.extra = f32::from(column);
                cell.title = title.clone();
                cell.view_type = view_type.clone();
                (cell.size, cell.lines) = (*size, *lines);
                out.push(cell);
            };
            place(CellKind::Leaf, rect, 0);
            place(CellKind::Toolbar, rect, 0);
            // At its head what it is dragged by, and its menu.
            let mut rest = rect;
            let mut head = |kind| {
                let part = if column {
                    Rect {
                        h: GROUP_GRIP.min(rest.h),
                        ..rest
                    }
                } else {
                    Rect {
                        w: GROUP_GRIP.min(rest.w),
                        ..rest
                    }
                };
                rest = if column {
                    rest.inset(0.0, part.h, 0.0, 0.0)
                } else {
                    rest.inset(part.w, 0.0, 0.0, 0.0)
                };
                place(kind, part, 2);
            };
            if view.editable {
                head(CellKind::ToolbarGrip);
            }
            head(CellKind::ToolbarMenu);
            place(CellKind::Content, rest, 0);
        }
    }
}

/// What a child of a split that takes no share of it has instead, else 0. In a
/// split of columns, toolbars are some (`column`).
fn fixed_size_px(node: &PaneNode, metrics: &LayoutMetrics, column: bool) -> f32 {
    match node {
        PaneNode::Drawer {
            expanded: false, ..
        } => metrics.collapsed_drawer_size(),
        PaneNode::Toolbar { size, lines, .. } => {
            metrics.toolbars.thickness(*size, *lines, column)
        }
        _ => 0.0,
    }
}

// PaneSplit.qml's `effectiveSizes`: fixed children get their own px; the
// remainder is split among proportional children by their `size` ratio,
// normalized against each other (not against the full 1.0 budget, which
// may include fixed children's now-irrelevant shares).
fn effective_sizes(children: &[SplitChild], fixed: &[f32], total: f32) -> Vec<f32> {
    let fixed_total: f32 = fixed.iter().sum();
    let remaining = (total - fixed_total).max(0.0);
    let expanded_sum: f64 = children
        .iter()
        .zip(fixed)
        .filter(|(_, f)| **f == 0.0)
        .map(|(c, _)| c.size)
        .sum();
    let expanded_count = children
        .iter()
        .zip(fixed)
        .filter(|(_, f)| **f == 0.0)
        .count()
        .max(1);

    children
        .iter()
        .zip(fixed)
        .map(|(c, f)| {
            if *f > 0.0 {
                *f
            } else if expanded_sum > 0.0 {
                ((c.size / expanded_sum) as f32) * remaining
            } else {
                remaining / expanded_count as f32
            }
        })
        .collect()
}

fn layout_split(
    split_id: Option<i32>,
    orientation: &str,
    children: &[SplitChild],
    rect: Rect,
    metrics: &LayoutMetrics,
    view: LayoutView,
    out: &mut Vec<PaneRect>,
) {
    let horizontal = orientation == "horizontal";
    let total = if horizontal { rect.w } else { rect.h };
    let gap = metrics.split_gap();
    let last = children.len().saturating_sub(1);
    let fixed: Vec<f32> = (children.iter().enumerate())
        .map(|(i, c)| {
            let size = fixed_size_px(&c.node, metrics, is_column(orientation));
            // A toolbar has its thickness for itself, beside the gaps.
            let gaps = f32::from(u8::from(i > 0) + u8::from(i < last)) * gap / 2.0;
            if c.node.is_toolbar() {
                size + gaps
            } else {
                size
            }
        })
        .collect();
    let sizes = effective_sizes(children, &fixed, total);

    let mut offset = 0.0f32;
    for (i, (child, size)) in children.iter().zip(&sizes).enumerate() {
        // Pull back by half the gap on each edge shared with a sibling. This
        // only shapes the child's rect: `sizes` (and so `Divider::extra`
        // and the resize math) still measure boundary to boundary.
        let lead = if i > 0 { gap / 2.0 } else { 0.0 };
        let trail = if i < last { gap / 2.0 } else { 0.0 };
        let child_rect = if horizontal {
            Rect::new(
                rect.x + offset + lead,
                rect.y,
                (*size - lead - trail).max(0.0),
                rect.h,
            )
        } else {
            Rect::new(
                rect.x,
                rect.y + offset + lead,
                rect.w,
                (*size - lead - trail).max(0.0),
            )
        };
        layout_node(
            &child.node,
            child_rect,
            metrics,
            Some(orientation),
            view,
            false,
            out,
        );
        offset += size;
    }

    // Drag-resizable dividers, one per boundary, filling the gap between
    // the siblings. A split with no id (e.g. one created ad hoc and never
    // assigned one) still renders its divider but with id=-1, which the
    // resize-divider handler treats as "not resizable" (find_node_mut(-1)
    // never matches a real node).
    let mut offset = 0.0f32;
    for i in 0..sizes.len().saturating_sub(1) {
        offset += sizes[i];
        let resized = resized_by(children, i);
        let d = if horizontal {
            Rect::new(rect.x + offset - gap / 2.0, rect.y, gap, rect.h)
        } else {
            Rect::new(rect.x, rect.y + offset - gap / 2.0, rect.w, gap)
        };
        let mut r = PaneRect::new(split_id.unwrap_or(-1), d, 1, CellKind::Divider);
        r.index = i as i32;
        r.extra = resized.map_or(0.0, |(a, b)| sizes[a] + sizes[b]);
        r.active = resized.is_some();
        out.push(r);
    }
}

fn pane_title(node: &PaneNode) -> String {
    match node {
        PaneNode::Pane { title, .. } | PaneNode::Toolbar { title, .. } => title.clone(),
        PaneNode::Tabs { .. } => "Tabs".into(),
        PaneNode::Drawer { .. } => "Drawer".into(),
        PaneNode::Split { .. } => "Split".into(),
    }
}

fn pane_view_type(node: &PaneNode) -> String {
    match node {
        PaneNode::Pane { view_type, .. } => view_type.clone(),
        _ => String::new(),
    }
}

/// How much of a strip or rail a group's grip takes.
const GROUP_GRIP: f32 = 24.0;

/// A tab strip above a body that shows only `current_index`'s child: the
/// group's grip, its tabs, and at the right end "+" and the group's menu.
/// Framing (border, radius, margin) is the body's; the margin on top keeps the
/// header clear of the frame's top border.
#[allow(clippy::too_many_arguments)]
fn layout_tabs(
    id: i32,
    children: &[GroupChild],
    current_index: usize,
    rect: Rect,
    metrics: &LayoutMetrics,
    view: LayoutView,
    out: &mut Vec<PaneRect>,
) {
    out.push(PaneRect::new(id, rect, 0, CellKind::Leaf));

    let bar_h = metrics.tab_bar_height();
    let (lead, trail) = if view.editable {
        (GROUP_GRIP, bar_h * 2.0)
    } else {
        (0.0, bar_h)
    };
    let end = rect.x + rect.w;
    let add = Rect::new(end - trail, rect.y, bar_h, bar_h);
    out.push(PaneRect::new(id, add, 2, CellKind::TabAdd));
    if view.editable {
        let grip = Rect::new(rect.x, rect.y, lead, bar_h);
        out.push(PaneRect::new(id, grip, 2, CellKind::GroupGrip));
        let menu = Rect::new(end - bar_h, rect.y, bar_h, bar_h);
        let mut menu = PaneRect::new(id, menu, 2, CellKind::GroupMenu);
        menu.active = !children.is_empty();
        out.push(menu);
    }
    let labels_w = (rect.w - lead - trail).max(0.0);
    let tab_w = labels_w / children.len().max(1) as f32;
    for (i, child) in children.iter().enumerate() {
        let r_rect = Rect::new(rect.x + lead + tab_w * i as f32, rect.y, tab_w, bar_h);
        let mut r = PaneRect::new(id, r_rect, 2, CellKind::TabLabel);
        r.child_id = child.node.id().unwrap_or(-1);
        r.index = i as i32;
        r.title = pane_title(&child.node);
        r.view_type = pane_view_type(&child.node);
        r.active = i == current_index;
        out.push(r);
    }

    let body = Rect::new(rect.x, rect.y + bar_h, rect.w, (rect.h - bar_h).max(0.0));
    out.push(PaneRect::new(id, body, 0, CellKind::GroupFrame));
    match children.get(current_index) {
        Some(current) => layout_child(
            id,
            current_index,
            &current.node,
            body,
            metrics,
            view,
            false,
            out,
        ),
        None => out.push(PaneRect::new(id, body, 0, CellKind::Empty)),
    }
}

/// A rail that always shows, with the drawer's grip, its fold, its menu and its
/// children as icons; and beside it the current child, while unfolded. A
/// drawer in a split has its rail across the split's direction, any other the
/// way the user chose.
#[allow(clippy::too_many_arguments)]
fn layout_drawer(
    id: i32,
    children: &[GroupChild],
    current_index: usize,
    expanded: bool,
    horizontal: bool,
    rect: Rect,
    metrics: &LayoutMetrics,
    parent_split_orientation: Option<&str>,
    view: LayoutView,
    out: &mut Vec<PaneRect>,
) {
    out.push(PaneRect::new(id, rect, 0, CellKind::Leaf));

    let rail = metrics.collapsed_drawer_size();
    let column = match parent_split_orientation {
        Some(orientation) => orientation != "vertical",
        None => !horizontal,
    };
    let (rail_rect, body) = if column {
        (
            Rect::new(rect.x, rect.y, rail, rect.h),
            Rect::new(rect.x + rail, rect.y, (rect.w - rail).max(0.0), rect.h),
        )
    } else {
        (
            Rect::new(rect.x, rect.y, rect.w, rail),
            Rect::new(rect.x, rect.y + rail, rect.w, (rect.h - rail).max(0.0)),
        )
    };
    let mut rail_cell = PaneRect::new(id, rail_rect, 1, CellKind::DrawerRail);
    rail_cell.extra = f32::from(column);
    out.push(rail_cell);

    let mut offset = 0.0;
    let mut place = |kind, length: f32| {
        let at = if column {
            Rect::new(rect.x, rect.y + offset, rail, length)
        } else {
            Rect::new(rect.x + offset, rect.y, length, rail)
        };
        offset += length;
        PaneRect::new(id, at, 2, kind)
    };
    let item = metrics.tab_bar_height();
    if view.editable {
        let mut grip = place(CellKind::GroupGrip, GROUP_GRIP);
        grip.index = 1;
        out.push(grip);
    }
    let mut toggle = place(CellKind::RailToggle, item);
    toggle.active = expanded;
    toggle.extra = f32::from(column);
    out.push(toggle);
    if view.editable {
        let mut menu = place(CellKind::GroupMenu, item);
        menu.index = 1;
        menu.active = !children.is_empty();
        menu.extra = f32::from(parent_split_orientation.is_none());
        out.push(menu);
    }
    for (i, child) in children.iter().enumerate() {
        let mut tab = place(CellKind::RailTab, item);
        tab.child_id = child.node.id().unwrap_or(-1);
        tab.index = i as i32;
        tab.extra = f32::from(column);
        tab.title = pane_title(&child.node);
        tab.view_type = pane_view_type(&child.node);
        tab.active = i == current_index && (expanded || view.overlay == Some(id));
        out.push(tab);
    }

    if expanded {
        out.push(PaneRect::new(id, body, 0, CellKind::GroupFrame));
        match children.get(current_index) {
            Some(current) => layout_child(
                id,
                current_index,
                &current.node,
                body,
                metrics,
                view,
                false,
                out,
            ),
            None => out.push(PaneRect::new(id, body, 0, CellKind::Empty)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_derive_from_grid_unit() {
        let m = LayoutMetrics::new(20.0);
        assert_eq!(m.small_spacing(), 5.0);
        assert_eq!(m.large_spacing(), 10.0);
        assert_eq!(m.group_content_margin(), 2.0);
        assert_eq!(m.collapsed_drawer_size(), 36.0);
        assert_eq!(m.tab_bar_height(), 32.0);
        // 4px at the default grid unit -- the floor, not an edge case.
        assert_eq!(m.split_gap(), 4.0);
    }

    #[test]
    fn split_gap_grows_with_grid_unit_but_never_below_4px() {
        assert_eq!(LayoutMetrics::new(20.0).split_gap(), 4.0);
        assert_eq!(LayoutMetrics::new(40.0).split_gap(), 8.0);
        // Below the default grid unit, the formula alone would go under
        // 4px; the floor keeps the divider grabbable and visible.
        assert_eq!(LayoutMetrics::new(10.0).split_gap(), 4.0);
    }

    /// The viewport whose panes fill `w` by `h` from the origin.
    fn around(w: f32, h: f32) -> Rect {
        let margin = LayoutMetrics::default().split_gap() / 2.0;
        Rect::new(-margin, -margin, w + margin * 2.0, h + margin * 2.0)
    }

    #[test]
    fn half_a_gap_is_left_around_the_panes() {
        for grid_unit in [20.0, 40.0] {
            let metrics = LayoutMetrics::new(grid_unit);
            let half = metrics.split_gap() / 2.0;
            let rects = layout_tree(
                &pane(1, "a"),
                Rect::new(0.0, 0.0, 200.0, 100.0),
                &metrics,
                LayoutView::default(),
            );
            let leaf = rects
                .iter()
                .find(|r| r.kind == CellKind::Leaf)
                .unwrap()
                .rect;
            assert_eq!(
                leaf,
                Rect::new(half, half, 200.0 - half * 2.0, 100.0 - half * 2.0)
            );
        }
    }

    fn pane(id: i32, view_type: &str) -> PaneNode {
        PaneNode::pane(id, view_type.to_string(), view_type.to_string())
    }

    #[test]
    fn horizontal_split_50_50() {
        let tree = PaneNode::Split {
            id: Some(9),
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: pane(1, "board"),
                },
                SplitChild {
                    size: 0.5,
                    node: pane(2, "table"),
                },
            ],
        };
        let rects = layout_tree(
            &tree,
            around(200.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView::default(),
        );

        let content: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Content)
            .collect();
        assert_eq!(content.len(), 2);
        // Below each bare pane's own 32px PaneHeader row (see
        // `metrics.header_height()`), inside its frame's 2px margin. Each
        // pane is also pulled back 2px (half the 4px split gap) from the
        // boundary at x=100.
        assert_eq!(content[0].rect, Rect::new(2.0, 34.0, 94.0, 64.0));
        assert_eq!(content[1].rect, Rect::new(104.0, 34.0, 94.0, 64.0));

        let dividers: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Divider)
            .collect();
        assert_eq!(dividers.len(), 1);
        // The divider fills the 4px gap centered on the boundary at x=100.
        assert_eq!(dividers[0].rect, Rect::new(98.0, 0.0, 4.0, 100.0));
        assert_eq!(dividers[0].id, 9);
        assert_eq!(dividers[0].index, 0);
        assert!((dividers[0].extra - 200.0).abs() < 1e-6);
    }

    #[test]
    fn collapsed_drawer_gets_fixed_rail_and_no_body() {
        let tree = PaneNode::Split {
            id: None,
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: PaneNode::Drawer {
                        id: 10,
                        current_index: 0,
                        expanded: false,
                        children: vec![GroupChild {
                            node: pane(1, "table"),
                        }],
                        horizontal: false,
                        overlay_size: None,
                    },
                },
                SplitChild {
                    size: 0.5,
                    node: pane(2, "board"),
                },
            ],
        };
        let rects = layout_tree(
            &tree,
            around(200.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView::default(),
        );

        let rail: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::DrawerRail)
            .collect();
        assert_eq!(rail.len(), 1);
        assert_eq!(rail[0].rect, Rect::new(0.0, 0.0, 36.0, 100.0));

        // Collapsed drawer emits no body/frame/content for its child.
        assert!(rects.iter().all(|r| r.id != 1));

        let content: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Content)
            .collect();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].id, 2);
        // The rail is 36px; the pane pulls back 2px (half the 4px split gap)
        // from it, then insets by its own 2px frame margin.
        assert_eq!(content[0].rect, Rect::new(40.0, 34.0, 158.0, 64.0));
    }

    #[test]
    fn bare_pane_header_carries_no_owning_group() {
        let tree = pane(1, "board");
        let rects = layout_tree(
            &tree,
            around(100.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView {
                active_leaf: Some(1),
                ..Default::default()
            },
        );

        let headers: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Header)
            .collect();
        assert_eq!(headers.len(), 1);
        assert_eq!(headers[0].id, 1);
        assert_eq!(headers[0].child_id, -1);
        assert!(headers[0].active); // matches the passed-in active_leaf_id
        // Inset by the 2px frame margin on every side, so the header stays
        // clear of the frame's border.
        assert_eq!(headers[0].rect, Rect::new(2.0, 2.0, 96.0, 32.0));
    }

    #[test]
    fn sibling_frames_leave_exactly_the_dividers_gap_between_them() {
        for orientation in ["horizontal", "vertical"] {
            let tree = PaneNode::Split {
                id: Some(9),
                orientation: orientation.to_string(),
                children: vec![
                    SplitChild {
                        size: 0.5,
                        node: pane(1, "a"),
                    },
                    SplitChild {
                        size: 0.5,
                        node: pane(2, "b"),
                    },
                ],
            };
            let rects = layout_tree(
                &tree,
                around(200.0, 200.0),
                &LayoutMetrics::default(),
                LayoutView::default(),
            );
            let frame = |id: i32| {
                rects
                    .iter()
                    .find(|r| r.kind == CellKind::GroupFrame && r.id == id)
                    .unwrap()
                    .rect
            };
            let div = rects
                .iter()
                .find(|r| r.kind == CellKind::Divider)
                .unwrap()
                .rect;
            let (a, b) = (frame(1), frame(2));
            if orientation == "horizontal" {
                assert_eq!(b.x - (a.x + a.w), 4.0, "gap between frames");
                assert_eq!((div.x, div.w), (a.x + a.w, 4.0), "divider fills the gap");
            } else {
                assert_eq!(b.y - (a.y + a.h), 4.0, "gap between frames");
                assert_eq!((div.y, div.h), (a.y + a.h, 4.0), "divider fills the gap");
            }
            // The outer edges are the pane area's.
            assert_eq!((a.x, a.y), (0.0, 0.0));
        }
    }

    #[test]
    fn bare_pane_is_framed_like_a_group_body() {
        let tree = pane(1, "board");
        let rects = layout_tree(
            &tree,
            around(100.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView::default(),
        );

        let frames: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::GroupFrame)
            .collect();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id, 1);
        assert_eq!(frames[0].rect, Rect::new(0.0, 0.0, 100.0, 100.0));

        let content: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Content)
            .collect();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].rect, Rect::new(2.0, 34.0, 96.0, 64.0));
    }

    #[test]
    fn pane_inside_a_group_gets_no_frame_of_its_own() {
        let tree = PaneNode::Tabs {
            id: 5,
            current_index: 0,
            children: vec![GroupChild {
                node: pane(1, "board"),
            }],
        };
        let rects = layout_tree(
            &tree,
            around(100.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView::default(),
        );
        assert_eq!(
            rects
                .iter()
                .filter(|r| r.kind == CellKind::GroupFrame)
                .count(),
            1,
            "only the group's frame"
        );
    }

    #[test]
    fn tabs_header_tracks_active_child_and_owning_group() {
        let tree = PaneNode::Tabs {
            id: 5,
            current_index: 1,
            children: vec![
                GroupChild {
                    node: pane(1, "board"),
                },
                GroupChild {
                    node: pane(2, "calendar"),
                },
            ],
        };
        let rects = layout_tree(
            &tree,
            around(200.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView {
                active_leaf: Some(5),
                ..Default::default()
            },
        );

        let headers: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Header)
            .collect();
        assert_eq!(headers.len(), 1);
        // The active child (index 1, pane 2) is what the header's grip
        // would drag -- not the inactive tab (pane 1).
        assert_eq!(headers[0].id, 2);
        assert_eq!(headers[0].child_id, 5);
        assert_eq!(headers[0].index, 1);
        assert!(headers[0].active); // active_leaf_id matches the *group* id
    }

    #[test]
    fn maximized_leaf_renders_alone_over_the_whole_pane_area() {
        let tree = PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: pane(1, "board"),
                },
                SplitChild {
                    size: 0.5,
                    node: pane(2, "table"),
                },
            ],
        };
        let rects = layout_tree(
            &tree,
            around(200.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView {
                maximized_leaf: Some(2),
                ..Default::default()
            },
        );

        // Only pane 2's own subtree renders -- pane 1 is entirely absent,
        // not just visually hidden.
        assert!(rects.iter().all(|r| r.id != 1));
        let content: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Content)
            .collect();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].id, 2);
        // All of the pane area's width (less the frame's 2px side margins), not its
        // original 100px half-share.
        assert_eq!(content[0].rect.w, 196.0);
    }

    #[test]
    fn unresolvable_maximized_id_falls_back_to_the_whole_tree() {
        let tree = pane(1, "board");
        let rects = layout_tree(
            &tree,
            around(100.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView {
                maximized_leaf: Some(999),
                ..Default::default()
            },
        );
        assert!(
            rects
                .iter()
                .any(|r| r.id == 1 && r.kind == CellKind::Content)
        );
    }

    #[test]
    fn tabs_render_strip_add_button_and_active_body() {
        let tree = PaneNode::Tabs {
            id: 5,
            current_index: 1,
            children: vec![
                GroupChild {
                    node: pane(1, "board"),
                },
                GroupChild {
                    node: pane(2, "calendar"),
                },
            ],
        };
        let rects = layout_tree(
            &tree,
            around(200.0, 100.0),
            &LayoutMetrics::default(),
            LayoutView::default(),
        );

        let labels: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::TabLabel)
            .collect();
        assert_eq!(labels.len(), 2);
        assert!(!labels[0].active);
        assert!(labels[1].active);
        assert_eq!(labels[0].child_id, 1);
        assert_eq!(labels[1].child_id, 2);
        assert_eq!(labels[1].index, 1);

        let add: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::TabAdd)
            .collect();
        assert_eq!(add.len(), 1);
        assert_eq!(add[0].id, 5);

        let frames: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::GroupFrame)
            .collect();
        assert_eq!(frames.len(), 1);

        let content: Vec<_> = rects
            .iter()
            .filter(|r| r.kind == CellKind::Content)
            .collect();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].id, 2);
    }
}
