// Flattens a `pane_tree::PaneNode` tree into a flat list of absolute
// on-screen rectangles, replacing what origiri's QML does declaratively
// and recursively via nested Loader-dispatched components
// (qml/pane/groups/PaneSplit.qml, qml/pane/core/PaneNode.qml). A Slint consumer's `for` loop renders this flat list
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
// growing a field per interaction; `CellKind` says what they are for each.

use std::collections::HashMap;

use crate::bar::{BarLabels, PaneBar};
use crate::edit::{is_fixed, resized_by};
use crate::pane_tree::{PaneNode, SplitChild};
use crate::toolbar::{ToolbarMetrics, ToolbarSize, is_column};

pub const DEFAULT_GRID_UNIT: f32 = 20.0;

#[derive(Debug, Clone, Copy)]
pub struct LayoutMetrics {
    pub grid_unit: f32,
    pub toolbars: ToolbarMetrics,
    /// When true, split siblings meet seamlessly with no gap; dividers remain
    /// interactive via an expanded pointer hit area in the host UI.
    pub seamless: bool,
}

impl LayoutMetrics {
    pub fn new(grid_unit: f32) -> Self {
        Self {
            grid_unit,
            toolbars: ToolbarMetrics {
                medium: (grid_unit * 1.8).round(),
                step: (grid_unit / 5.0).round(),
            },
            seamless: false,
        }
    }

    /// Enables or disables seamless (zero-gap) split boundaries.
    pub fn with_seamless(mut self, seamless: bool) -> Self {
        self.seamless = seamless;
        self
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
        if self.seamless {
            0.0
        } else {
            (self.grid_unit * 0.2).round().max(4.0)
        }
    }

    /// Where in `viewport` the panes lie: half a [`split_gap`](Self::split_gap)
    /// is left on every side, as each pane leaves on the sides it shares.
    pub fn pane_area(&self, viewport: Rect) -> Rect {
        let margin = self.split_gap() / 2.0;
        viewport.inset(margin, margin, margin, margin)
    }

    /// How thick the bar of a pane is, and how long a button on it.
    pub fn bar_size(&self) -> f32 {
        (self.grid_unit * 1.6).round()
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
    /// What a pane shows. `id` = the pane, `extra` = 1 where it is a column as
    /// wide as that.
    Content,
    /// The bar of a pane or group, and what all of it is dragged by. `id` = the
    /// pane or group, `extra` = 1 for a column, 0 for a row, also for what is on
    /// it. `active` = the user is in that pane, `mark` = where the current tab is.
    Bar,
    /// The name of a pane on its bar, like the one tab of a group. `active` as
    /// for a tab.
    PaneName,
    /// A tab. `id` = the group, `child_id` = the pane, `index` = its place.
    /// `active` = it is the current one, and shows.
    TabLabel,
    /// In place of the tabs where not even their icons have room beside each
    /// other: the current one, which opens the list of all. As a `TabLabel`.
    TabMenu,
    /// Adds a tab, to a group or beside a pane.
    TabAdd,
    /// Folds and unfolds. `active` = it is unfolded, `index` = 1 where it folds
    /// sideways.
    BarFold,
    /// In its place while the pane is maximized: the way back.
    BarRestore,
    /// Opens the menu with everything that is done to a pane or group. `index` = 0,
    /// or where the bar has room for nothing else, 1 + the place of the current
    /// tab: then the menu has the tabs.
    BarMenu,
    /// The body of a tabs group without tabs.
    Empty,
    /// The frame of a folded pane's content shown over the others. `id` = the
    /// pane or group, `index` = 1 when it is on the near side of the bar,
    /// `extra` = 1 where it reaches out sideways.
    OverlayFrame,
    /// Around that and its bar: a press there closes it.
    OverlayDismiss,
    /// The boundary between two children of a split. `id` = the split, `index` =
    /// the child before it.
    Divider,
    /// The frame of a toolbar; its view is a `Content` over the rest of it.
    /// `extra` = 1 for a column, 0 for a row, in both.
    Toolbar,
    /// The bar of a toolbar, which it is dragged by, and on it what opens the menu
    /// with all that is done to it. `extra` as for `Toolbar`.
    ToolbarBar,
    ToolbarMenu,
    /// Opens the settings of its controls. `extra` as for `Toolbar`.
    ToolbarSettings,
    /// Around the content of a pane or group. `active` as for `Bar`.
    GroupFrame,
    /// All that a pane, group or toolbar takes up: not drawn, but what a drop
    /// beside it is aimed at.
    Leaf,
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
    pub view_type: String,
    pub title: String,
    /// See [`CellKind`]. Divider: it can be dragged.
    pub active: bool,
    /// What is on a bar: it is a group's, and that is folded.
    pub group: bool,
    pub folded: bool,
    pub labels: BarLabels,
    /// It belongs to the pane shown over the others.
    pub overlay: bool,
    /// The parts of a toolbar: how it is set.
    pub size: ToolbarSize,
    pub lines: u8,
    /// See [`CellKind::Bar`].
    pub mark: Option<Rect>,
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
            group: false,
            folded: false,
            labels: BarLabels::default(),
            overlay: false,
            size: ToolbarSize::default(),
            lines: 1,
            mark: None,
        }
    }
}

/// What a window shows of its layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutView<'a> {
    pub active_leaf: Option<i32>,
    /// The pane or group that is all there is to see.
    pub maximized_leaf: Option<i32>,
    /// The folded pane or group whose content is shown over the others.
    pub overlay: Option<i32>,
    /// How long the titles are, as far as that was measured.
    pub titles: Option<&'a TitleLengths>,
    /// How large what the panes show is, for those that are as large as that.
    pub contents: Option<&'a ContentSizes>,
    /// The views that keep the pane they are in: there is nothing to add there.
    pub pinned: &'a [String],
    /// All of it can be folded, though nothing beside it takes its room: it floats.
    pub floats: bool,
}

/// How long titles are where they are drawn.
pub type TitleLengths = HashMap<String, f32>;

/// The panes that are as large as what they show: their view, how wide that is
/// as a column, and how high at the width it has.
pub type ContentSizes = HashMap<i32, (String, (f32, f32))>;

/// How large what the children of a split show is along it, for those that take
/// that instead of a share: panes, as long as another there takes the rest.
pub fn content_sizes(
    children: &[SplitChild],
    orientation: &str,
    contents: &ContentSizes,
) -> Vec<Option<f32>> {
    let size = |node: &PaneNode| match node {
        PaneNode::Pane { id, view_type, .. } if !is_fixed(node) => contents
            .get(id)
            .filter(|(view, _)| view == view_type)
            .map(|(_, (width, height))| {
                if is_column(orientation) {
                    *width
                } else {
                    *height
                }
            }),
        _ => None,
    };
    let fitted: Vec<_> = children.iter().map(|c| size(&c.node)).collect();
    let mut all = children.iter().zip(&fitted);
    if all.any(|(c, size)| size.is_none() && !is_fixed(&c.node)) {
        fitted
    } else {
        vec![None; children.len()]
    }
}

impl Default for LayoutView<'_> {
    fn default() -> Self {
        Self {
            active_leaf: None,
            maximized_leaf: None,
            overlay: None,
            titles: None,
            contents: None,
            pinned: &[],
            floats: false,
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
        PaneNode::Tabs { children, .. } => {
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
    let only = maximized.is_some() || root.leaf_count() < 2;
    layout_node(
        maximized.as_ref().unwrap_or(root),
        area,
        Place {
            metrics,
            view,
            only,
            parent: None,
            foldable: false,
            strip: false,
        },
        &mut out,
    );
    if maximized.is_some() {
        // Not the boundaries they are in the layout.
        out.retain(|r| r.kind != CellKind::Divider);
    }
    if let Some(folded) = view.overlay {
        layout_overlay(root, folded, viewport, metrics, &mut out);
    }
    out
}

/// How far a folded pane's content reaches out, and at least does.
const OVERLAY_SIZE: f32 = 320.0;
const OVERLAY_MIN_SIZE: f32 = 200.0;

/// The content of a folded pane or group, over the others beside its bar. On
/// the near side of the bar where there is no room on the far one.
fn layout_overlay(
    root: &PaneNode,
    folded: i32,
    viewport: Rect,
    metrics: &LayoutMetrics,
    out: &mut Vec<PaneRect>,
) {
    let Some(node) = find_node(root, folded) else {
        return;
    };
    let bar = out
        .iter()
        .find(|r| r.kind == CellKind::Bar && r.id == folded && r.folded);
    let (Some(bar), Some(set)) = (bar, node.bar()) else {
        return;
    };
    let (bar, column) = (bar.rect, bar.extra > 0.0);
    let gap = metrics.large_spacing();
    let area = metrics.pane_area(viewport);
    // Along the axis it reaches out on.
    let (bar_start, bar_size, origin, length) = if column {
        (bar.x, bar.w, area.x, area.w)
    } else {
        (bar.y, bar.h, area.y, area.h)
    };
    let end = origin + length;
    let room = (length - bar_size - gap * 2.0).max(0.0);
    let size = set
        .overlay_size
        .unwrap_or(OVERLAY_SIZE)
        .max(OVERLAY_MIN_SIZE)
        .min(room);
    let far = bar_start + bar_size + gap;
    let flipped = far + size > end && bar_start - gap - size >= origin;
    let start = if flipped {
        bar_start - gap - size
    } else {
        far.min(end - size)
    };
    let frame = if column {
        Rect::new(start, bar.y + gap, size, (bar.h - gap * 2.0).max(0.0))
    } else {
        Rect::new(bar.x + gap, start, (bar.w - gap * 2.0).max(0.0), size)
    };

    let first = out.len();
    for around in [
        Rect::new(0.0, 0.0, viewport.w, bar.y),
        Rect::new(0.0, bar.y + bar.h, viewport.w, viewport.h - bar.y - bar.h),
        Rect::new(0.0, bar.y, bar.x, bar.h),
        Rect::new(bar.x + bar.w, bar.y, viewport.w - bar.x - bar.w, bar.h),
    ] {
        if around.w > 0.0 && around.h > 0.0 {
            out.push(PaneRect::new(folded, around, 0, CellKind::OverlayDismiss));
        }
    }
    let mut cell = PaneRect::new(folded, frame, 0, CellKind::OverlayFrame);
    cell.index = i32::from(flipped);
    cell.extra = f32::from(column);
    out.push(cell);
    layout_content(node, frame, metrics, out);
    for cell in &mut out[first..] {
        cell.overlay = true;
    }
}

/// What a pane, or the current one of a group, shows in its frame.
fn layout_content(leaf: &PaneNode, frame: Rect, metrics: &LayoutMetrics, out: &mut Vec<PaneRect>) {
    let shown = match leaf {
        PaneNode::Tabs {
            children,
            current_index,
            ..
        } => children.get(*current_index).map(|c| &c.node),
        node => Some(node),
    };
    let Some(PaneNode::Pane {
        id,
        title,
        view_type,
        ..
    }) = shown
    else {
        out.push(PaneRect::new(
            leaf.id().unwrap_or(-1),
            frame,
            0,
            CellKind::Empty,
        ));
        return;
    };
    let margin = metrics.group_content_margin();
    let body = frame.inset(margin, margin, margin, margin);
    let mut cell = PaneRect::new(*id, body, 0, CellKind::Content);
    cell.view_type = view_type.clone();
    cell.title = title.clone();
    cell.active = true;
    out.push(cell);
}

/// What a node is laid out with.
#[derive(Clone, Copy)]
struct Place<'a> {
    metrics: &'a LayoutMetrics,
    view: LayoutView<'a>,
    /// There is no other pane or group to see.
    only: bool,
    /// The orientation of the split it is in.
    parent: Option<&'a str>,
    /// Another pane or group in that split can take its room.
    foldable: bool,
    /// It is a column as wide as what it shows.
    strip: bool,
}

fn layout_node(node: &PaneNode, rect: Rect, place: Place, out: &mut Vec<PaneRect>) {
    match node {
        PaneNode::Split {
            id,
            orientation,
            children,
        } => layout_split(*id, orientation, children, rect, place, out),
        PaneNode::Tabs { id, bar, .. } | PaneNode::Pane { id, bar, .. } => {
            layout_leaf(node, *id, bar, rect, place, out);
        }
        PaneNode::Toolbar {
            id,
            title,
            view_type,
            size,
            lines,
            bar_hidden,
        } => {
            let column = place.parent.is_some_and(is_column);
            let place_metrics = place.metrics;
            let mut place = |kind, rect, z| {
                let mut cell = PaneRect::new(*id, rect, z, kind);
                cell.extra = f32::from(column);
                cell.title = title.clone();
                cell.view_type = view_type.clone();
                (cell.size, cell.lines) = (*size, *lines);
                out.push(cell);
            };
            place(CellKind::Leaf, rect, 0);
            // Its first `length`, and the rest of it.
            let cut = |rect: Rect, length: f32| {
                if column {
                    let h = length.min(rect.h);
                    (Rect { h, ..rect }, rect.inset(0.0, h, 0.0, 0.0))
                } else {
                    let w = length.min(rect.w);
                    (Rect { w, ..rect }, rect.inset(w, 0.0, 0.0, 0.0))
                }
            };
            let mut frame = rect;
            if !bar_hidden {
                let bar;
                (bar, frame) = cut(rect, place_metrics.bar_size());
                place(CellKind::ToolbarBar, bar, 1);
                place(CellKind::ToolbarMenu, bar, 2);
            }
            place(CellKind::Toolbar, frame, 0);
            // A square as wide as a line of it: as much is left around the button on
            // every side.
            let line = place_metrics.toolbars.thickness(*size, 1, column);
            let (settings, rest) = cut(frame, line);
            place(CellKind::ToolbarSettings, settings, 2);
            place(CellKind::Content, rest, 0);
        }
    }
}

/// What a child of a split that takes no share of it has instead, else 0. In a
/// split of columns, toolbars are some (`column`).
fn fixed_size_px(node: &PaneNode, metrics: &LayoutMetrics, column: bool, foldable: bool) -> f32 {
    match node {
        PaneNode::Toolbar { size, lines, .. } => metrics.toolbars.thickness(*size, *lines, column),
        node if foldable && node.bar().is_some_and(|bar| bar.is_folded()) => metrics.bar_size(),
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
    place: Place,
    out: &mut Vec<PaneRect>,
) {
    let metrics = place.metrics;
    let foldable = children.iter().filter(|c| !c.node.is_toolbar()).count() > 1;
    let horizontal = orientation == "horizontal";
    let total = if horizontal { rect.w } else { rect.h };
    let gap = metrics.split_gap();
    let last = children.len().saturating_sub(1);
    let none = ContentSizes::new();
    let contents = place.view.contents.unwrap_or(&none);
    let fitted = content_sizes(children, orientation, contents);
    // Never more than half of all: the rest scrolls. A column under its bar is at
    // least as wide as the menu's button there.
    let with_frame = |node: &PaneNode, content: f32| {
        let bar = node.bar().filter(|bar| !bar.hidden);
        let framed = metrics.group_content_margin() * 2.0 + content;
        let size = match bar {
            Some(bar) if bar.left == horizontal => framed + metrics.bar_size(),
            Some(_) if horizontal => framed.max(metrics.bar_size()),
            _ => framed,
        };
        size.min(total / 2.0)
    };
    let fixed: Vec<f32> = (children.iter().enumerate())
        .map(|(i, c)| {
            let size = match fitted[i] {
                Some(content) => with_frame(&c.node, content),
                None => fixed_size_px(&c.node, metrics, is_column(orientation), foldable),
            };
            // It has its thickness for itself, beside the gaps.
            let gaps = f32::from(u8::from(i > 0) + u8::from(i < last)) * gap / 2.0;
            if size > 0.0 { size + gaps } else { size }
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
        let place = Place {
            parent: Some(orientation),
            foldable,
            strip: horizontal && fitted[i].is_some(),
            ..place
        };
        layout_node(&child.node, child_rect, place, out);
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
        let resized = resized_by(children, orientation, i, contents);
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

/// What is left free on a bar beside its tabs, to drag all of them by.
const BAR_ROOM: f32 = 24.0;
/// The mark of a tab that opens the list of all.
const TITLE_MARK: f32 = 16.0;
/// Around a title in its tab, with the line around that; an icon, with the room before the title; and how
/// long a letter of a title is that was not measured yet.
const TITLE_MARGIN: f32 = 9.0;
const TITLE_ICON: f32 = 20.0;
const LETTER: f32 = 8.0;

/// A pane or group: its bar, and its frame with what it shows.
fn layout_leaf(
    node: &PaneNode,
    id: i32,
    bar: &PaneBar,
    rect: Rect,
    place: Place,
    out: &mut Vec<PaneRect>,
) {
    let Place {
        metrics,
        view,
        only,
        ..
    } = place;
    let alone = only && view.floats;
    let can_fold = (alone || place.foldable && !only) && !bar.stays_open;
    let folded = !alone && can_fold && bar.folded;
    let column = if folded {
        place.parent.is_some_and(is_column)
    } else {
        bar.left
    };
    out.push(PaneRect::new(id, rect, 0, CellKind::Leaf));

    let mut frame = rect;
    if folded || only || !bar.hidden {
        let size = metrics.bar_size();
        let rect = if column {
            frame = rect.inset(size, 0.0, 0.0, 0.0);
            Rect {
                w: size.min(rect.w),
                ..rect
            }
        } else {
            frame = rect.inset(0.0, size, 0.0, 0.0);
            Rect {
                h: size.min(rect.h),
                ..rect
            }
        };
        let state = BarState {
            column,
            folded,
            can_fold,
            sideways: place.parent.is_some_and(is_column),
        };
        layout_bar(node, id, bar, rect, state, place, out);
    }
    if !folded {
        let mut cell = PaneRect::new(id, frame, 0, CellKind::GroupFrame);
        cell.active = view.active_leaf == Some(id);
        out.push(cell);
        let content = out.len();
        layout_content(node, frame, metrics, out);
        out[content].extra = f32::from(place.strip);
    }
}

struct BarState {
    column: bool,
    folded: bool,
    can_fold: bool,
    sideways: bool,
}

/// The name or the tabs from the start of the bar, the buttons at its end, and
/// between them room to drag it by. On a column the menu's button is before the
/// tabs: at the top, as on all other bars.
fn layout_bar(
    node: &PaneNode,
    id: i32,
    bar: &PaneBar,
    rect: Rect,
    state: BarState,
    Place { metrics, view, .. }: Place,
    out: &mut Vec<PaneRect>,
) {
    let BarState {
        column,
        folded,
        can_fold,
        sideways,
    } = state;
    let group = node.is_group();
    let part = |at: f32, length: f32| {
        if column {
            Rect::new(rect.x, rect.y + at, rect.w, length)
        } else {
            Rect::new(rect.x + at, rect.y, length, rect.h)
        }
    };
    let cell = |kind, rect, z| {
        let mut cell = PaneRect::new(id, rect, z, kind);
        cell.child_id = -1;
        cell.extra = f32::from(column);
        cell.group = group;
        cell.folded = folded;
        cell.labels = bar.labels;
        cell
    };
    let named = |mut cell: PaneRect, node: &PaneNode| {
        if let PaneNode::Pane {
            title, view_type, ..
        } = node
        {
            cell.title = title.clone();
            cell.view_type = view_type.clone();
        }
        cell
    };
    let current = match node {
        PaneNode::Tabs {
            children,
            current_index,
            ..
        } => children.get(*current_index).map(|c| &c.node),
        node => Some(node),
    };
    let on_show = !folded || view.overlay == Some(id);

    let on_ground = out.len();
    let mut whole = cell(CellKind::Bar, rect, 1);
    whole.active = view.active_leaf == Some(id);
    out.push(current.map_or(whole.clone(), |node| named(whole, node)));

    let button = metrics.bar_size();
    let extent = if column { rect.h } else { rect.w };
    let count = node.group_len().unwrap_or(1).max(1) as f32;
    let current_index = match node {
        PaneNode::Tabs { current_index, .. } => *current_index,
        _ => 0,
    };
    // Less and less, as the bar gets shorter: the tabs beside each other, one that
    // opens the list of them, and only the menu, which has them too.
    let as_menu = count > 1.0 && extent < button * (count + 1.0);
    let least = if as_menu {
        button + TITLE_MARK
    } else {
        button * count
    };
    if extent < least + button {
        let mut menu = cell(CellKind::BarMenu, rect, 2);
        menu.active = !folded;
        menu.index = current_index as i32 + 1;
        out.push(current.map_or(menu.clone(), |node| named(menu, node)));
        return;
    }
    let mut buttons = Vec::new();
    let is_pinned = |node: &PaneNode| matches!(node, PaneNode::Pane { view_type, .. } if view.pinned.contains(view_type));
    if !is_pinned(node) {
        buttons.push(CellKind::TabAdd);
    }
    if view.maximized_leaf == Some(id) {
        buttons.push(CellKind::BarRestore);
    } else if can_fold {
        buttons.push(CellKind::BarFold);
    }
    buttons.push(CellKind::BarMenu);
    // The tabs come first: what gives way to them is in the menu as well.
    while buttons.len() > 1 && extent < button * buttons.len() as f32 + least {
        buttons.remove(buttons.len() - 2);
    }
    let mut at = (extent - button * buttons.len() as f32).max(0.0);
    let room = (at - BAR_ROOM).max(at.min(least));
    let start = if column { button } else { 0.0 };
    at += start;
    for kind in buttons {
        let place = if column && kind == CellKind::BarMenu {
            0.0
        } else {
            at
        };
        let mut cell = cell(kind, part(place, button), 2);
        cell.active = !folded;
        cell.index = i32::from(sideways && kind == CellKind::BarFold);
        out.push(current.map_or(cell.clone(), |node| named(cell, node)));
        at += button;
    }

    let length = |labels: BarLabels, title: &str, is_current: bool| {
        let icon = match labels {
            BarLabels::Labels => 0.0,
            BarLabels::All => TITLE_ICON,
            BarLabels::Current if is_current => TITLE_ICON,
            _ => return button,
        };
        let measured = view.titles.and_then(|titles| titles.get(title)).copied();
        let title = measured.unwrap_or(title.chars().count() as f32 * LETTER);
        (title + icon + TITLE_MARGIN * 2.0).ceil()
    };
    if let Some(tab) = current.filter(|_| as_menu) {
        let shown = match bar.labels {
            BarLabels::Current => BarLabels::All,
            labels => labels,
        };
        let wide = length(shown, &pane_title(tab), true) + TITLE_MARK;
        let (labels, length) = if wide <= room {
            (shown, wide)
        } else {
            (BarLabels::Icons, least)
        };
        let mut label = named(cell(CellKind::TabMenu, part(start, length), 2), tab);
        label.child_id = tab.id().unwrap_or(-1);
        label.index = current_index as i32;
        label.active = on_show;
        label.labels = labels;
        out[on_ground].mark = on_show.then_some(label.rect);
        out.push(label);
        return;
    }
    let tabs: Vec<&PaneNode> = match node {
        PaneNode::Tabs { children, .. } => children.iter().map(|c| &c.node).collect(),
        node => vec![node],
    };
    let lengths = |labels| -> Vec<f32> {
        let titles = tabs.iter().map(|tab| pane_title(tab)).enumerate();
        titles
            .map(|(i, title)| length(labels, &title, i == current_index))
            .collect()
    };
    // Where the names have no room beside each other, an icon says more than a
    // few letters.
    let less = match bar.labels {
        BarLabels::All => &[BarLabels::All, BarLabels::Current][..],
        BarLabels::Labels => &[BarLabels::Labels, BarLabels::Current],
        BarLabels::Current => &[BarLabels::Current],
        BarLabels::Icons => &[],
    };
    let fits = |labels: &BarLabels| lengths(*labels).iter().sum::<f32>() <= room;
    let labels = less.iter().copied().find(fits).unwrap_or(BarLabels::Icons);
    let mut at = start;
    for (i, (tab, length)) in tabs.iter().zip(fitted(lengths(labels), room)).enumerate() {
        let kind = if group {
            CellKind::TabLabel
        } else {
            CellKind::PaneName
        };
        let mut label = named(cell(kind, part(at, length), 2), tab);
        if group {
            label.child_id = tab.id().unwrap_or(-1);
        }
        label.index = i as i32;
        label.active = i == current_index && on_show;
        label.labels = labels;
        if label.active {
            out[on_ground].mark = Some(label.rect);
        }
        out.push(label);
        at += length;
    }
}

/// Lengths that are no longer than `room` together: the longest give way first.
fn fitted(lengths: Vec<f32>, room: f32) -> Vec<f32> {
    if lengths.iter().sum::<f32>() <= room {
        return lengths;
    }
    let mut sorted = lengths.clone();
    sorted.sort_by(f32::total_cmp);
    let mut left = room;
    let mut most = 0.0;
    for (i, length) in sorted.iter().enumerate() {
        most = left / (sorted.len() - i) as f32;
        if *length > most {
            break;
        }
        left -= length;
    }
    lengths.into_iter().map(|l| l.min(most).floor()).collect()
}

fn pane_title(node: &PaneNode) -> String {
    match node {
        PaneNode::Pane { title, .. } | PaneNode::Toolbar { title, .. } => title.clone(),
        PaneNode::Tabs { .. } | PaneNode::Split { .. } => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane_tree::GroupChild;

    #[test]
    fn metrics_derive_from_grid_unit() {
        let m = LayoutMetrics::new(20.0);
        assert_eq!(m.small_spacing(), 5.0);
        assert_eq!(m.large_spacing(), 10.0);
        assert_eq!(m.group_content_margin(), 2.0);
        assert_eq!(m.bar_size(), 32.0);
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
        // Below each pane's own bar of 32px, inside its frame's 2px margin. Each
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
    fn a_folded_group_is_its_bar_and_no_body() {
        let node = PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![GroupChild {
                node: pane(1, "table"),
            }],
            bar: PaneBar {
                folded: true,
                ..PaneBar::default()
            },
        };
        let tree = PaneNode::Split {
            id: None,
            orientation: "horizontal".into(),
            children: vec![
                SplitChild { size: 0.5, node },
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
        let of = |kind, id| rects.iter().find(|r| r.kind == kind && r.id == id);
        let bar = of(CellKind::Bar, 10).unwrap();
        assert_eq!(bar.rect, Rect::new(0.0, 0.0, 32.0, 100.0));
        assert!(bar.folded && bar.extra > 0.0);
        assert!(of(CellKind::GroupFrame, 10).is_none() && of(CellKind::Content, 1).is_none());
        // The other pane has all that is left but the gap.
        let content = of(CellKind::Content, 2).unwrap();
        assert_eq!(content.rect, Rect::new(38.0, 34.0, 160.0, 64.0));
    }

    #[test]
    fn the_bar_of_a_pane_is_outside_its_frame() {
        let rects = |bar: PaneBar| {
            let mut tree = pane(1, "board");
            *tree.bar_mut().unwrap() = bar;
            let view = LayoutView {
                active_leaf: Some(1),
                ..Default::default()
            };
            layout_tree(&tree, around(100.0, 100.0), &LayoutMetrics::default(), view)
        };
        let of = |rects: &[PaneRect], kind| rects.iter().find(|r| r.kind == kind).unwrap().clone();
        let above = rects(PaneBar::default());
        let bar = of(&above, CellKind::Bar);
        assert_eq!(bar.rect, Rect::new(0.0, 0.0, 100.0, 32.0));
        assert!(bar.active && !bar.group);
        let frame = of(&above, CellKind::GroupFrame);
        assert_eq!(frame.rect, Rect::new(0.0, 32.0, 100.0, 68.0));
        let content = of(&above, CellKind::Content);
        assert_eq!(content.rect, Rect::new(2.0, 34.0, 96.0, 64.0));

        let left = rects(PaneBar {
            left: true,
            // All there is: it has its bar.
            hidden: true,
            folded: true,
            ..PaneBar::default()
        });
        let bar = of(&left, CellKind::Bar);
        assert_eq!(bar.rect, Rect::new(0.0, 0.0, 32.0, 100.0));
        let frame = of(&left, CellKind::GroupFrame);
        assert_eq!(frame.rect, Rect::new(32.0, 0.0, 68.0, 100.0));
        // The menu is at its top, the name below it.
        let menu = of(&left, CellKind::BarMenu);
        assert_eq!(menu.rect, Rect::new(0.0, 0.0, 32.0, 32.0));
        assert_eq!(of(&left, CellKind::PaneName).rect.y, 32.0);
    }

    #[test]
    fn on_a_short_bar_the_tabs_and_the_menu_stay() {
        let tabs = |length: f32| {
            let child = |id| GroupChild {
                node: pane(id, "color-palette"),
            };
            let tree = PaneNode::Split {
                id: Some(0),
                orientation: "horizontal".into(),
                children: [
                    PaneNode::Tabs {
                        id: 5,
                        current_index: 0,
                        children: vec![child(1), child(2)],
                        bar: PaneBar::default(),
                    },
                    pane(3, "canvas"),
                ]
                .map(|node| SplitChild { size: 0.5, node })
                .to_vec(),
            };
            let window = around(length * 2.0 + 4.0, 100.0);
            let rects = layout_tree(
                &tree,
                window,
                &LayoutMetrics::default(),
                LayoutView::default(),
            );
            let on_bar = rects.into_iter().filter(|r| r.id == 5 && r.z == 2);
            on_bar.map(|r| (r.kind, r.rect.w)).collect::<Vec<_>>()
        };
        use CellKind::{BarFold, BarMenu, TabAdd, TabLabel, TabMenu};
        let kinds = |length| tabs(length).iter().map(|t| t.0).collect::<Vec<_>>();
        assert_eq!(kinds(300.0), [TabAdd, BarFold, BarMenu, TabLabel, TabLabel]);
        assert_eq!(kinds(130.0), [TabAdd, BarMenu, TabLabel, TabLabel]);
        assert_eq!(kinds(100.0), [BarMenu, TabLabel, TabLabel]);
        assert!(tabs(100.0).iter().all(|t| t.1 >= 32.0), "{:?}", tabs(100.0));
        // One in place of both, and then the menu alone.
        assert_eq!(tabs(90.0), [(BarMenu, 32.0), (TabMenu, 48.0)]);
        assert_eq!(tabs(70.0), [(BarMenu, 70.0)]);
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
                    .find(|r| r.kind == CellKind::Leaf && r.id == id)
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
    fn pane_inside_a_group_gets_no_frame_of_its_own() {
        let tree = PaneNode::Tabs {
            bar: PaneBar::default(),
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
            bar: PaneBar::default(),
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
