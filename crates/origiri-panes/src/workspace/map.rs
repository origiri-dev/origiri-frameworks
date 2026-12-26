//! The layout of the main window as a small map, for a settings screen: every
//! pane, group, tab and toolbar at once, however small the window or folded
//! the drawer, and the same drops on it as in the window itself.
//!
//! [`LayoutMap`] is what such a screen keeps: how large its map is, what is
//! chosen on it and what is dragged. The layout stays in [`Panes`].

use super::{
    DragSource, DropMark, DropTarget, MAIN, PaneEvent, PaneLock, Panes, find_view, holds_pinned,
};
use crate::drop::DropZone;
use crate::layout::{CellKind, PaneRect, Rect};
use crate::pane_tree::{GroupChild, PaneNode};
use crate::registry::{ViewDef, ViewRole};
use crate::toolbar::is_column;

/// How thick a toolbar is on the map, and how high a tab at most: enough to
/// press, with the line that is left between the parts.
const BAR: f32 = 28.0;
/// What a group leaves around its tabs on the map, to be dropped at.
const GROUP_MARGIN: f32 = 10.0;

/// Something to choose on the map, to drag and to put elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// A pane, tab, group or toolbar of the layout.
    Node(i32),
    /// A view the layout does not have.
    View(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Pane,
    Tabs,
    Drawer,
    Toolbar,
    /// One of the panes in the tabs or drawer before it.
    Tab,
}

/// A part of the map. A group comes before its tabs, which lie on it.
#[derive(Debug, Clone, PartialEq)]
pub struct MapPart {
    pub kind: PartKind,
    pub rect: Rect,
    pub id: i32,
    /// None for a group.
    pub title: String,
    /// The tab its group shows.
    pub current: bool,
    /// A toolbar that is a column.
    pub column: bool,
}

/// Where the chosen piece can go: beside or into a pane or group, or to an
/// edge of the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    /// `None` for the window.
    leaf: Option<i32>,
    /// What the pane shows, or the panes in the group.
    pub titles: Vec<String>,
    /// The zones there are, and whether going there changes the layout.
    pub zones: Vec<(DropZone, bool)>,
}

/// What the user does on the map.
#[derive(Debug, Clone, PartialEq)]
pub enum MapEvent {
    Resized {
        width: f32,
        height: f32,
    },
    Select(Piece),
    /// A piece is dragged over a point of the map.
    Drag {
        piece: Piece,
        x: f32,
        y: f32,
    },
    /// Dropped where it was dragged to last.
    Drop,
    CancelDrag,
    /// Puts the chosen piece at a zone of one of the [`destinations`](LayoutMap::destinations).
    Place {
        destination: usize,
        zone: usize,
    },
    /// Makes the chosen tabs a drawer, or back.
    Convert,
    /// Closes what is chosen.
    Close,
    Lock(PaneLock),
    /// Back to the layout the app starts with.
    Reset,
}

#[derive(Debug, Clone, Default)]
pub struct LayoutMap {
    size: (f32, f32),
    selected: Option<Piece>,
    drag: Option<(DragSource, Piece, Option<(DropTarget, DropMark)>)>,
}

impl LayoutMap {
    /// Whether there is a map to draw.
    pub fn is_shown(&self) -> bool {
        self.size.0 > 0.0 && self.size.1 > 0.0
    }

    pub fn parts(&self, panes: &Panes) -> Vec<MapPart> {
        let Some(root) = panes.root(MAIN) else {
            return Vec::new();
        };
        let part = |r: PaneRect| {
            let (kind, id) = match r.kind {
                CellKind::Leaf => match root.find(r.id)? {
                    PaneNode::Tabs { .. } => (PartKind::Tabs, r.id),
                    PaneNode::Drawer { .. } => (PartKind::Drawer, r.id),
                    PaneNode::Toolbar { .. } => (PartKind::Toolbar, r.id),
                    _ => (PartKind::Pane, r.id),
                },
                CellKind::TabLabel => (PartKind::Tab, r.child_id),
                _ => return None,
            };
            Some(MapPart {
                kind,
                rect: r.rect,
                id,
                title: r.title,
                current: r.active,
                column: kind == PartKind::Toolbar && r.extra > 0.0,
            })
        };
        lay(root, self.size).into_iter().filter_map(part).collect()
    }

    /// Where the dragged piece would land.
    pub fn mark(&self) -> Option<DropMark> {
        Some(self.drag.as_ref()?.2?.1)
    }

    /// What is chosen, if it is still there.
    pub fn selected(&self, panes: &Panes) -> Option<Piece> {
        self.selected.clone().filter(|piece| match piece {
            Piece::Node(id) => panes.root(MAIN).is_some_and(|r| r.find(*id).is_some()),
            Piece::View(view) => panes.absent_views().any(|v| v.id == *view),
        })
    }

    /// Whether the chosen piece can be closed.
    pub fn can_close(&self, panes: &Panes) -> bool {
        self.edit(panes, |map, panes| map.close(panes))
    }

    /// Whether what is chosen is tabs that can be a drawer, or a drawer that
    /// can be tabs.
    pub fn can_convert(&self, panes: &Panes) -> bool {
        self.edit(panes, |map, panes| map.convert(panes))
    }

    /// Whether a change of the layout would do anything, tried on a copy.
    fn edit(&self, panes: &Panes, change: impl Fn(&Self, &mut Panes) -> bool) -> bool {
        let Some(root) = panes.root(MAIN) else {
            return false;
        };
        let mut copy = Panes::new(panes.registry.clone(), root.clone());
        copy.lock = panes.lock;
        change(self, &mut copy)
    }

    /// Where the chosen piece can go. The window comes first.
    pub fn destinations(&self, panes: &Panes) -> Vec<Destination> {
        let window = &panes.windows[0];
        let (Some(root), Some(piece)) = (panes.root(MAIN), self.selected(panes)) else {
            return Vec::new();
        };
        let Some(source) = source(panes, &piece) else {
            return Vec::new();
        };
        let around = [
            DropZone::Left,
            DropZone::Right,
            DropZone::Top,
            DropZone::Bottom,
        ];
        let goes = |leaf: Option<i32>, zone| {
            let target = target(root, leaf, zone);
            let lands = |t| window.dropped(&panes.registry, source.clone(), t);
            let free = panes.lock == PaneLock::None;
            (zone, free && target.and_then(lands).is_some())
        };
        let mut all = vec![Destination {
            leaf: None,
            titles: Vec::new(),
            zones: around.map(|zone| goes(None, zone)).to_vec(),
        }];
        let leaves = lay(root, (1.0, 1.0)).into_iter();
        for leaf in leaves.filter(|r| r.kind == CellKind::Leaf) {
            let Some(node) = root.find(leaf.id) else {
                continue;
            };
            if node.is_toolbar() || piece == Piece::Node(leaf.id) {
                continue;
            }
            let zones = around.into_iter().chain([DropZone::Center]);
            all.push(Destination {
                leaf: Some(leaf.id),
                titles: titles(node),
                zones: zones.map(|zone| goes(Some(leaf.id), zone)).collect(),
            });
        }
        all
    }

    /// Does what the user asked for. True when that is worth saving.
    pub fn apply(&mut self, panes: &mut Panes, event: MapEvent) -> bool {
        match event {
            MapEvent::Resized { width, height } => {
                self.size = (width, height);
                false
            }
            MapEvent::Select(piece) => {
                self.selected = Some(piece);
                false
            }
            MapEvent::Drag { piece, x, y } => {
                self.selected = Some(piece.clone());
                self.drag = self.drag_to(panes, piece, x, y);
                false
            }
            MapEvent::Drop => {
                let Some((source, piece, Some((target, _)))) = self.drag.take() else {
                    return false;
                };
                self.land(panes, source, piece, target)
            }
            MapEvent::CancelDrag => {
                self.drag = None;
                false
            }
            MapEvent::Place { destination, zone } => {
                let (Some(to), Some(piece)) = (
                    self.destinations(panes).into_iter().nth(destination),
                    self.selected(panes),
                ) else {
                    return false;
                };
                let zone = to.zones.get(zone).filter(|(_, goes)| *goes);
                let target = panes
                    .root(MAIN)
                    .and_then(|root| target(root, to.leaf, zone?.0));
                match (source(panes, &piece), target) {
                    (Some(source), Some(target)) => self.land(panes, source, piece, target),
                    _ => false,
                }
            }
            MapEvent::Convert => self.convert(panes),
            MapEvent::Close => self.close(panes),
            MapEvent::Lock(lock) => {
                let changed = panes.lock != lock;
                panes.set_lock(lock);
                changed
            }
            MapEvent::Reset => {
                panes.reset();
                true
            }
        }
    }

    fn drag_to(
        &self,
        panes: &Panes,
        piece: Piece,
        x: f32,
        y: f32,
    ) -> Option<(DragSource, Piece, Option<(DropTarget, DropMark)>)> {
        if panes.lock != PaneLock::None {
            return None;
        }
        let source = source(panes, &piece)?;
        let size = self.size;
        let aimed = panes.windows[0].aim(&panes.registry, &source, size, (x, y), |root| {
            lay(root, size)
        });
        Some((source, piece, aimed))
    }

    fn land(
        &mut self,
        panes: &mut Panes,
        source: DragSource,
        piece: Piece,
        target: DropTarget,
    ) -> bool {
        if panes.lock != PaneLock::None || !panes.windows[0].land(&panes.registry, source, target) {
            return false;
        }
        // It stays chosen, now as a part of the layout.
        self.selected = match piece {
            Piece::View(view) => panes
                .root(MAIN)
                .and_then(|root| find_view(root, &view, None))
                .map(|(id, _)| Piece::Node(id)),
            node => Some(node),
        };
        true
    }

    fn convert(&self, panes: &mut Panes) -> bool {
        match self.selected(panes) {
            Some(Piece::Node(group)) => panes.apply(MAIN, PaneEvent::ConvertGroup { group }),
            _ => false,
        }
    }

    fn close(&self, panes: &mut Panes) -> bool {
        let (Some(root), Some(Piece::Node(id))) = (panes.root(MAIN), self.selected(panes)) else {
            return false;
        };
        let Some(node) = root.find(id) else {
            return false;
        };
        if holds_pinned(&panes.registry, node) {
            return false;
        }
        let event = if node.is_group() {
            PaneEvent::CloseGroup { group: id }
        } else {
            PaneEvent::ClosePane {
                pane: id,
                group: group_of(root, id),
            }
        };
        panes.apply(MAIN, event)
    }
}

impl Panes {
    /// The views no window has.
    pub fn absent_views(&self) -> impl Iterator<Item = &ViewDef> {
        let views = self.registry.views().iter();
        views.filter(|v| !self.has_view(&v.id))
    }
}

/// What is taken out of the layout, or comes into it, with a piece.
fn source(panes: &Panes, piece: &Piece) -> Option<DragSource> {
    match piece {
        Piece::Node(id) => {
            let root = panes.root(MAIN)?;
            root.find(*id)?;
            panes.windows[0].source(*id, group_of(root, *id))
        }
        Piece::View(view) => {
            let view = panes.absent_views().find(|v| v.id == *view)?;
            let node = match view.role {
                ViewRole::Toolbar(_) => PaneNode::toolbar(0, &view.title, &view.id),
                _ => PaneNode::pane(0, &view.title, &view.id),
            };
            Some(DragSource::New { node })
        }
    }
}

fn target(root: &PaneNode, leaf: Option<i32>, zone: DropZone) -> Option<DropTarget> {
    Some(DropTarget::Zone {
        // At the window's edges the leaf does not matter.
        leaf: leaf.or_else(|| {
            let mut leaves = lay(root, (1.0, 1.0)).into_iter();
            leaves.find(|r| r.kind == CellKind::Leaf).map(|r| r.id)
        })?,
        zone,
        is_root: leaf.is_none(),
    })
}

/// The tabs or drawer a pane is in.
fn group_of(node: &PaneNode, id: i32) -> Option<i32> {
    match node {
        PaneNode::Split { children, .. } => children.iter().find_map(|c| group_of(&c.node, id)),
        PaneNode::Tabs { id: group, .. } | PaneNode::Drawer { id: group, .. } => {
            node.tab_index(*group, id).map(|_| *group)
        }
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => None,
    }
}

fn titles(node: &PaneNode) -> Vec<String> {
    match node {
        PaneNode::Pane { title, .. } | PaneNode::Toolbar { title, .. } => vec![title.clone()],
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => {
            children.iter().flat_map(|c| titles(&c.node)).collect()
        }
        PaneNode::Split { children, .. } => children.iter().flat_map(|c| titles(&c.node)).collect(),
    }
}

fn lay(root: &PaneNode, (width, height): (f32, f32)) -> Vec<PaneRect> {
    let mut rects = Vec::new();
    place(root, Rect::new(0.0, 0.0, width, height), false, &mut rects);
    rects
}

/// Lays a node out in `rect`. `column`: a toolbar is one there.
fn place(node: &PaneNode, rect: Rect, column: bool, out: &mut Vec<PaneRect>) {
    match node {
        PaneNode::Split {
            orientation,
            children,
            ..
        } => {
            let across = is_column(orientation);
            let extent = if across { rect.w } else { rect.h };
            let bars = children.iter().filter(|c| c.node.is_toolbar()).count();
            let bar = BAR.min(extent / children.len().max(1) as f32);
            let shares: f64 = children.iter().map(|c| c.size).sum();
            let rest = extent - bar * bars as f32;
            let mut at = 0.0;
            for child in children {
                let length = if child.node.is_toolbar() {
                    bar
                } else if shares > 0.0 {
                    rest * (child.size / shares) as f32
                } else {
                    0.0
                };
                let part = if across {
                    Rect::new(rect.x + at, rect.y, length, rect.h)
                } else {
                    Rect::new(rect.x, rect.y + at, rect.w, length)
                };
                place(&child.node, part, across, out);
                at += length;
            }
        }
        PaneNode::Tabs {
            id,
            children,
            current_index,
        }
        | PaneNode::Drawer {
            id,
            children,
            current_index,
            ..
        } => {
            out.push(PaneRect::new(*id, rect, 0, CellKind::Leaf));
            place_tabs(*id, children, *current_index, rect, out);
        }
        PaneNode::Pane {
            id,
            title,
            view_type,
            ..
        }
        | PaneNode::Toolbar {
            id,
            title,
            view_type,
            ..
        } => {
            let mut leaf = PaneRect::new(*id, rect, 0, CellKind::Leaf);
            leaf.title = title.clone();
            leaf.view_type = view_type.clone();
            leaf.extra = f32::from(node.is_toolbar() && column);
            out.push(leaf);
        }
    }
}

/// The tabs of a group, one below the other whatever way they lie in the
/// window, so that their names can be read.
fn place_tabs(
    group: i32,
    children: &[GroupChild],
    current: usize,
    rect: Rect,
    out: &mut Vec<PaneRect>,
) {
    let (mx, my) = (
        GROUP_MARGIN.min(rect.w / 4.0),
        GROUP_MARGIN.min(rect.h / 4.0),
    );
    let inner = rect.inset(mx, my, mx, my);
    if children.is_empty() {
        out.push(PaneRect::new(group, inner, 0, CellKind::TabAdd));
        return;
    }
    let height = BAR.min(inner.h / children.len() as f32);
    for (index, child) in children.iter().enumerate() {
        let row = Rect::new(inner.x, inner.y + height * index as f32, inner.w, height);
        let mut tab = PaneRect::new(group, row, 2, CellKind::TabLabel);
        tab.child_id = child.node.id().unwrap_or(-1);
        tab.index = index as i32;
        // One below the other.
        tab.extra = 1.0;
        tab.active = index == current;
        tab.title = titles(&child.node).join(", ");
        out.push(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane_tree::SplitChild;
    use crate::registry::ViewRegistry;
    use crate::toolbar::ToolbarDirection;
    use crate::workspace::DropKind;

    /// The canvas (2) beside a folded drawer (10: colors 3, brushes 4) over
    /// layers (5); history and the tools are nowhere.
    fn panes() -> Panes {
        let registry = ViewRegistry::new(vec![
            ViewDef::fixed("canvas", "Canvas"),
            ViewDef::new("colors", "Colors"),
            ViewDef::new("brushes", "Brushes"),
            ViewDef::new("layers", "Layers"),
            ViewDef::new("history", "History"),
            ViewDef::toolbar("tools", "Tools", ToolbarDirection::Column),
        ])
        .unwrap();
        let split = |id, orientation: &str, a: (f64, PaneNode), b: (f64, PaneNode)| {
            let children = [a, b].map(|(size, node)| SplitChild { size, node });
            PaneNode::Split {
                id: Some(id),
                orientation: orientation.into(),
                children: children.to_vec(),
            }
        };
        let child = |id, title: &str, view: &str| GroupChild {
            node: PaneNode::pane(id, title, view),
        };
        let drawer = PaneNode::Drawer {
            id: 10,
            children: vec![child(3, "Colors", "colors"), child(4, "Brushes", "brushes")],
            current_index: 0,
            expanded: false,
            horizontal: false,
            overlay_size: None,
        };
        let layers = PaneNode::pane(5, "Layers", "layers");
        let column = split(1, "vertical", (0.5, drawer), (0.5, layers));
        let canvas = PaneNode::pane(2, "Canvas", "canvas");
        Panes::new(
            registry,
            split(0, "horizontal", (0.6, canvas), (0.4, column)),
        )
    }

    fn map(panes: &mut Panes) -> LayoutMap {
        let mut map = LayoutMap::default();
        let (width, height) = (500.0, 300.0);
        map.apply(panes, MapEvent::Resized { width, height });
        map
    }

    fn part(map: &LayoutMap, panes: &Panes, id: i32) -> MapPart {
        let mut parts = map.parts(panes).into_iter();
        parts.find(|p| p.id == id).unwrap()
    }

    #[test]
    fn it_shows_everything_even_in_a_folded_drawer() {
        let mut panes = panes();
        let map = map(&mut panes);
        let parts = map.parts(&panes);
        let ids: Vec<_> = parts.iter().map(|p| (p.kind, p.id)).collect();
        use PartKind::{Drawer, Pane, Tab};
        assert_eq!(
            ids,
            [(Pane, 2), (Drawer, 10), (Tab, 3), (Tab, 4), (Pane, 5)]
        );
        assert_eq!(parts[0].rect, Rect::new(0.0, 0.0, 300.0, 300.0));
        assert_eq!(parts[4].rect, Rect::new(300.0, 150.0, 200.0, 150.0));
        assert!(parts[2].current && !parts[3].current);
        let absent: Vec<_> = panes.absent_views().map(|v| v.id.as_str()).collect();
        assert_eq!(absent, ["history", "tools"]);
    }

    #[test]
    fn a_tab_is_dragged_out_and_a_view_brought_in() {
        let mut panes = panes();
        let mut map = map(&mut panes);
        let canvas = part(&map, &panes, 2).rect;
        let drag = |piece, x, y| MapEvent::Drag { piece, x, y };
        assert!(!map.apply(&mut panes, drag(Piece::Node(4), 60.0, canvas.h / 2.0)));
        let mark = map.mark().unwrap();
        assert_eq!(mark.kind, DropKind::Beside);
        assert_eq!(mark.rect, Rect::new(0.0, 0.0, 150.0, 300.0));
        assert!(map.apply(&mut panes, MapEvent::Drop));
        assert_eq!(map.mark(), None);
        assert_eq!(part(&map, &panes, 4).kind, PartKind::Pane);

        // Into the drawer, after its only tab.
        let colors = part(&map, &panes, 3).rect;
        let history = Piece::View("history".into());
        map.apply(
            &mut panes,
            drag(history, colors.x + 20.0, colors.y + colors.h - 2.0),
        );
        assert_eq!(map.mark().unwrap().kind, DropKind::Inserts);
        assert!(map.apply(&mut panes, MapEvent::Drop));
        let parts = map.parts(&panes);
        let tabs: Vec<_> = parts
            .iter()
            .filter(|p| p.kind == PartKind::Tab)
            .map(|p| p.title.as_str())
            .collect();
        assert_eq!(tabs, ["Colors", "History"]);
        let Some(Piece::Node(id)) = map.selected(&panes) else {
            panic!("what was brought in stays chosen");
        };
        assert_eq!(part(&map, &panes, id).title, "History");
    }

    #[test]
    fn a_toolbar_goes_only_where_it_may_lie() {
        let mut panes = panes();
        let mut map = map(&mut panes);
        map.apply(&mut panes, MapEvent::Select(Piece::View("tools".into())));
        let destinations = map.destinations(&panes);
        for to in &destinations {
            for (zone, goes) in &to.zones {
                assert_eq!(*goes, zone.is_column(), "{zone:?} of {:?}", to.titles);
            }
        }
        let place = MapEvent::Place {
            destination: 0,
            zone: 0,
        };
        assert!(map.apply(&mut panes, place));
        let tools = &map.parts(&panes)[0];
        assert!(tools.kind == PartKind::Toolbar && tools.column);
        assert_eq!(tools.rect, Rect::new(0.0, 0.0, BAR, 300.0));
    }

    #[test]
    fn without_a_drag_it_is_put_beside_and_among_tabs() {
        let mut panes = panes();
        let mut map = map(&mut panes);
        map.apply(&mut panes, MapEvent::Select(Piece::Node(5)));
        let destinations = map.destinations(&panes);
        let names: Vec<_> = destinations.iter().map(|d| d.titles.join(", ")).collect();
        assert_eq!(names, ["", "Canvas", "Colors, Brushes"]);
        let place = |destination, zone| MapEvent::Place { destination, zone };
        assert!(map.apply(&mut panes, place(2, 4)));
        assert_eq!(part(&map, &panes, 5).kind, PartKind::Tab);
        // Out of its own group.
        assert!(map.apply(&mut panes, place(2, 0)));
        assert_eq!(part(&map, &panes, 5).kind, PartKind::Pane);
        assert!(!map.apply(&mut panes, place(9, 0)));
    }

    #[test]
    fn the_buttons_are_for_what_they_can_do() {
        let mut panes = panes();
        let mut map = map(&mut panes);
        let mut can = |id| {
            map.apply(&mut panes, MapEvent::Select(Piece::Node(id)));
            (map.can_convert(&panes), map.can_close(&panes))
        };
        assert_eq!(can(2), (false, false), "the canvas is pinned");
        assert_eq!(can(3), (false, true));
        assert_eq!(can(10), (true, true));
        assert!(map.apply(&mut panes, MapEvent::Convert));
        assert_eq!(part(&map, &panes, 10).kind, PartKind::Tabs);
        assert!(map.apply(&mut panes, MapEvent::Close));
        assert_eq!(map.selected(&panes), None);
        assert!(panes.absent_views().any(|v| v.id == "colors"));
    }

    #[test]
    fn a_lock_holds_here_too() {
        let mut panes = panes();
        let mut map = map(&mut panes);
        assert!(map.apply(&mut panes, MapEvent::Lock(PaneLock::Layout)));
        let piece = Piece::Node(5);
        map.apply(
            &mut panes,
            MapEvent::Drag {
                piece,
                x: 60.0,
                y: 150.0,
            },
        );
        assert_eq!(map.mark(), None);
        assert!(!map.apply(&mut panes, MapEvent::Drop));
        assert!(!map.can_close(&panes));
        let destinations = map.destinations(&panes);
        assert!(destinations.iter().flat_map(|d| &d.zones).all(|z| !z.1));
        assert!(map.apply(&mut panes, MapEvent::Reset));
    }
}
