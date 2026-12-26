// Where a dragged pane lands, and landing there: a point on the layout is a
// place among the tabs of a group (`find_tab_strip_target`), or a zone of the
// pane or group under it (`compute_zone`), which joins it or splits it.

use crate::layout::{CellKind, PaneRect, Rect};
use crate::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use crate::toolbar::{ToolbarDirection, fair_share, pair};

/// How near the edge of the window a drop goes beside all there is.
const ROOT_EDGE: f32 = 24.0;
/// The part of a leaf, in its middle and in each direction, where a drop joins
/// its tabs.
const JOINING_PART: f32 = 1.0 / 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

impl DropZone {
    /// It goes to the left or right, so what lands there is a column.
    pub fn is_column(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Returns the drop zone for a point, plus whether it's a root-window-edge
/// zone (which applies at the whole tree's root, ignoring which leaf was
/// actually hovered) rather than a leaf-local one. On a leaf it is the middle,
/// or else the edge the point is nearest to for the leaf's shape.
pub fn compute_zone(
    leaf_rect: Rect,
    viewport_w: f32,
    viewport_h: f32,
    x: f32,
    y: f32,
) -> (DropZone, bool) {
    if x < ROOT_EDGE {
        return (DropZone::Left, true);
    }
    if x > viewport_w - ROOT_EDGE {
        return (DropZone::Right, true);
    }
    if y < ROOT_EDGE {
        return (DropZone::Top, true);
    }
    if y > viewport_h - ROOT_EDGE {
        return (DropZone::Bottom, true);
    }

    let across = (x - leaf_rect.x) / leaf_rect.w.max(1.0);
    let down = (y - leaf_rect.y) / leaf_rect.h.max(1.0);
    let in_middle = |part: f32| (part - 0.5).abs() < JOINING_PART / 2.0;
    if in_middle(across) && in_middle(down) {
        return (DropZone::Center, false);
    }
    let edges = [
        (DropZone::Left, across),
        (DropZone::Right, 1.0 - across),
        (DropZone::Top, down),
        (DropZone::Bottom, 1.0 - down),
    ];
    let nearest = edges.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
    (nearest.map_or(DropZone::Center, |(zone, _)| zone), false)
}

/// The zone of a leaf a dragged toolbar goes to: the nearest edge it may lie
/// along. The whole leaf counts, for a toolbar goes into none.
pub fn toolbar_zone(leaf: Rect, direction: ToolbarDirection, x: f32, y: f32) -> DropZone {
    let edges = [
        (DropZone::Left, true, x - leaf.x),
        (DropZone::Right, true, leaf.x + leaf.w - x),
        (DropZone::Top, false, y - leaf.y),
        (DropZone::Bottom, false, leaf.y + leaf.h - y),
    ];
    let nearest = (edges.into_iter())
        .filter(|(_, column, _)| direction.allows(*column))
        .min_by(|a, b| a.2.total_cmp(&b.2));
    nearest.map_or(DropZone::Center, |(zone, ..)| zone)
}

/// The part of a leaf a drop takes: all of it to join its tabs, or else a
/// strip along the edge of the zone, `thickness` wide.
pub fn landing_rect(zone: DropZone, leaf: Rect, thickness: f32) -> Rect {
    let (w, h) = (thickness.min(leaf.w), thickness.min(leaf.h));
    match zone {
        DropZone::Center => leaf,
        DropZone::Left => Rect { w, ..leaf },
        DropZone::Right => Rect::new(leaf.x + leaf.w - w, leaf.y, w, leaf.h),
        DropZone::Top => Rect { h, ..leaf },
        DropZone::Bottom => Rect::new(leaf.x, leaf.y + leaf.h - h, leaf.w, h),
    }
}

/// Finds the innermost `Leaf` cell containing `(x, y)` -- a Drawer's
/// expanded body can nest another leaf inside its own leaf rect, so the
/// smallest-area match wins rather than the first one found.
pub fn find_target_leaf(rects: &[PaneRect], x: f32, y: f32) -> Option<(i32, Rect)> {
    rects
        .iter()
        .filter(|r| r.kind == CellKind::Leaf && r.rect.contains(x, y))
        .min_by(|a, b| {
            let area_a = a.rect.w * a.rect.h;
            let area_b = b.rect.w * b.rect.h;
            area_a
                .partial_cmp(&area_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|r| (r.id, r.rect))
}

/// The place in a group's tab strip or drawer rail under a point. Dropping
/// there means "insert at this index" (a reorder, or an insert at a position),
/// not "wrap this leaf in a new split": it is to be asked before
/// `compute_zone`, whose top band covers the strip.
pub fn find_tab_strip_target(rects: &[PaneRect], x: f32, y: f32) -> Option<(i32, usize)> {
    let over = |r: &&PaneRect| r.rect.contains(x, y);
    let is_tab = |r: &PaneRect| matches!(r.kind, CellKind::TabLabel | CellKind::RailTab);
    if let Some(tab) = rects.iter().filter(|r| is_tab(r)).find(over) {
        let first_half = if tab.extra > 0.0 {
            y < tab.rect.y + tab.rect.h / 2.0
        } else {
            x < tab.rect.x + tab.rect.w / 2.0
        };
        let index = if first_half { tab.index } else { tab.index + 1 };
        return Some((tab.id, index.max(0) as usize));
    }
    // Before the tabs, or past them.
    let part = rects
        .iter()
        .find(|r| r.kind == CellKind::GroupGrip && r.rect.contains(x, y));
    if let Some(grip) = part {
        return Some((grip.id, 0));
    }
    let rest = |r: &&PaneRect| {
        matches!(
            r.kind,
            CellKind::TabAdd | CellKind::GroupMenu | CellKind::DrawerRail
        )
    };
    let strip = rects.iter().filter(rest).find(over)?;
    let count = rects
        .iter()
        .filter(|r| is_tab(r) && r.id == strip.id)
        .count();
    Some((strip.id, count))
}

/// The line at which a drop at `index` of a group's tab strip or rail goes in.
pub fn tab_insertion_line_rect(rects: &[PaneRect], group_id: i32, index: usize) -> Option<Rect> {
    let tabs: Vec<&PaneRect> = rects
        .iter()
        .filter(|r| matches!(r.kind, CellKind::TabLabel | CellKind::RailTab) && r.id == group_id)
        .collect();
    let Some(last) = tabs.last() else {
        // No tab yet: all of the strip.
        let kinds = [CellKind::DrawerRail, CellKind::TabAdd];
        return rects
            .iter()
            .find(|r| kinds.contains(&r.kind) && r.id == group_id)
            .map(|r| r.rect);
    };
    let (tab, after) = match tabs.get(index) {
        Some(tab) => (*tab, 0.0),
        None => (*last, 1.0),
    };
    Some(if tab.extra > 0.0 {
        Rect::new(
            tab.rect.x,
            tab.rect.y + tab.rect.h * after - 1.5,
            tab.rect.w,
            3.0,
        )
    } else {
        Rect::new(
            tab.rect.x + tab.rect.w * after - 1.5,
            tab.rect.y,
            3.0,
            tab.rect.h,
        )
    })
}

/// What a dropped node brings to a group: a group brings its children, for
/// there are no groups in groups.
fn as_children(node: PaneNode) -> Vec<GroupChild> {
    match node {
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => children,
        node => vec![GroupChild { node }],
    }
}

/// Extracts `source` and inserts it into `target_group_id` at `index`
/// (clamped) -- the tab-strip counterpart to `apply_drop`'s zone-based
/// mutations. For a same-group reorder (`source`'s group equals
/// `target_group_id`), `index` is adjusted down by one when it falls
/// after the dragged item's original position, since extracting it first
/// shifts every later sibling down by one -- without this, dragging
/// rightward within the same strip would always land one slot short of
/// where it visually looked like it was dropped.
pub fn apply_index_drop(
    tree: &mut PaneTree,
    source: DragSource,
    target_group_id: i32,
    index: usize,
) -> bool {
    let applied = apply_index_drop_inner(tree, source, target_group_id, index);
    tree.assign_missing_ids();
    applied
}

fn apply_index_drop_inner(
    tree: &mut PaneTree,
    source: DragSource,
    target_group_id: i32,
    index: usize,
) -> bool {
    let Some(root) = tree.root.as_mut() else {
        return false;
    };

    let index = match source {
        DragSource::Group {
            group_id,
            index: from_index,
        } if group_id == target_group_id && index > from_index => index - 1,
        _ => index,
    };

    let Some(dragged) = extract(root, &source) else {
        return false;
    };
    let Some(target) = root.find_node_mut(target_group_id) else {
        // Target vanished mid-drag -- put it back rather than lose it.
        put_back(root, &source, dragged);
        return false;
    };
    reinsert_child(target, index, dragged);
    true
}

/// Takes what is dragged out of the tree.
fn extract(root: &mut PaneNode, source: &DragSource) -> Option<PaneNode> {
    match source {
        DragSource::Group { group_id, index } => {
            extract_child(root.find_node_mut(*group_id)?, *index)
        }
        DragSource::Standalone { node_id } => extract_standalone(root, *node_id),
        DragSource::New { node } => Some(node.clone()),
    }
}

/// Undoes [`extract`] when there is nowhere to go: a pane of its own, whose
/// place may be gone, goes to the right of all others.
fn put_back(root: &mut PaneNode, source: &DragSource, dragged: PaneNode) {
    match source {
        DragSource::Group { group_id, index } => {
            if let Some(group) = root.find_node_mut(*group_id) {
                reinsert_child(group, *index, dragged);
            }
        }
        DragSource::Standalone { .. } => {
            let _ = apply_split_root(root, "horizontal", false, dragged);
        }
        DragSource::New { .. } => {}
    }
}

fn placeholder() -> PaneNode {
    PaneNode::pane(-1, String::new(), String::new())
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

fn group_child_count(node: &PaneNode) -> usize {
    match node {
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => children.len(),
        _ => usize::MAX,
    }
}

fn extract_child(node: &mut PaneNode, index: usize) -> Option<PaneNode> {
    match node {
        PaneNode::Tabs {
            children,
            current_index,
            ..
        }
        | PaneNode::Drawer {
            children,
            current_index,
            ..
        } => {
            if index >= children.len() {
                return None;
            }
            let child = children.remove(index).node;
            if children.is_empty() {
                *current_index = 0;
            } else if *current_index >= children.len() {
                *current_index = children.len() - 1;
            }
            Some(child)
        }
        _ => None,
    }
}

fn reinsert_child(node: &mut PaneNode, index: usize, child: PaneNode) {
    if let PaneNode::Tabs {
        children,
        current_index,
        ..
    }
    | PaneNode::Drawer {
        children,
        current_index,
        ..
    } = node
    {
        let idx = index.min(children.len());
        children.splice(idx..idx, as_children(child));
        *current_index = idx;
    }
}

fn renormalize(children: &mut [SplitChild]) {
    let sum: f64 = children.iter().map(|c| c.size).sum();
    if sum > 0.0 {
        for child in children.iter_mut() {
            child.size /= sum;
        }
    }
}

// PaneDropOverlay.qml's "center" effect: append to an existing tabs/drawer
// group, or -- dropping onto a bare pane -- wrap it in a brand new Tabs
// group with the dragged pane appended as the new/last (selected) tab.
fn apply_center(
    root: &mut PaneNode,
    target_id: i32,
    dragged: PaneNode,
    new_group_id: i32,
) -> Result<(), PaneNode> {
    let Some(target) = root.find_node_mut(target_id) else {
        return Err(dragged);
    };
    match target {
        PaneNode::Tabs {
            children,
            current_index,
            ..
        }
        | PaneNode::Drawer {
            children,
            current_index,
            ..
        } => {
            children.extend(as_children(dragged));
            *current_index = children.len().saturating_sub(1);
            Ok(())
        }
        PaneNode::Pane { .. } => {
            let old = std::mem::replace(target, placeholder());
            let mut children = vec![GroupChild { node: old }];
            children.extend(as_children(dragged));
            *target = PaneNode::Tabs {
                id: new_group_id,
                current_index: children.len() - 1,
                children,
            };
            Ok(())
        }
        // Unreachable: the target is always a leaf that takes tabs.
        PaneNode::Split { .. } | PaneNode::Toolbar { .. } => Err(dragged),
    }
}

// Same-orientation-merge search, mirroring `pane_tree::split_node_rec` but
// inserting an existing (already-extracted) node rather than constructing
// a fresh pane, and supporting `before` (left/top) vs. after (right/
// bottom) insertion, which the vendored version doesn't need.
fn insert_at_split(
    node: &mut PaneNode,
    target_id: i32,
    orientation: &str,
    before: bool,
    slot: &mut Option<PaneNode>,
) -> bool {
    if node.id() == Some(target_id) {
        let Some(new_node) = slot.take() else {
            return false;
        };
        let old = std::mem::replace(node, placeholder());
        let children = if before {
            pair(new_node, old, 0.5)
        } else {
            pair(old, new_node, 0.5)
        };
        *node = PaneNode::Split {
            id: None,
            orientation: orientation.to_string(),
            children,
        };
        return true;
    }

    match node {
        PaneNode::Split {
            orientation: split_orientation,
            children,
            ..
        } => {
            if split_orientation == orientation {
                if let Some(idx) = children.iter().position(|c| c.node.id() == Some(target_id)) {
                    let Some(new_node) = slot.take() else {
                        return false;
                    };
                    let size = if new_node.is_toolbar() {
                        0.0
                    } else if children[idx].node.is_toolbar() {
                        fair_share(children)
                    } else {
                        children[idx].size /= 2.0;
                        children[idx].size
                    };
                    let insert_idx = if before { idx } else { idx + 1 };
                    children.insert(
                        insert_idx,
                        SplitChild {
                            size,
                            node: new_node,
                        },
                    );
                    renormalize(children);
                    return true;
                }
            }
            children
                .iter_mut()
                .any(|c| insert_at_split(&mut c.node, target_id, orientation, before, slot))
        }
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => children
            .iter_mut()
            .any(|c| insert_at_split(&mut c.node, target_id, orientation, before, slot)),
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => false,
    }
}

// Root-window-edge zones: mirrors `PaneTree::split_root` but taking an
// already-extracted node. Any existing root (Split of any orientation,
// Tabs, Drawer, or bare Pane) gets wrapped wholesale alongside the dragged
// node 50/50, unless the root is already a same-orientation Split, in
// which case the dragged node just becomes a new sibling at that end.
fn apply_split_root(
    root: &mut PaneNode,
    orientation: &str,
    before: bool,
    dragged: PaneNode,
) -> Result<(), PaneNode> {
    let root_node = std::mem::replace(root, placeholder());
    match root_node {
        PaneNode::Split {
            id,
            orientation: root_orientation,
            mut children,
        } if root_orientation == orientation => {
            let insert_idx = if before { 0 } else { children.len() };
            let panes = children.iter().filter(|c| !c.node.is_toolbar()).count();
            let new_share = if dragged.is_toolbar() {
                0.0
            } else {
                1.0 / (panes as f64 + 1.0)
            };
            children.insert(
                insert_idx,
                SplitChild {
                    size: new_share,
                    node: dragged,
                },
            );
            renormalize(&mut children);
            *root = PaneNode::Split {
                id,
                orientation: root_orientation,
                children,
            };
            Ok(())
        }
        other => {
            let children = if before {
                pair(dragged, other, 0.5)
            } else {
                pair(other, dragged, 0.5)
            };
            *root = PaneNode::Split {
                id: None,
                orientation: orientation.to_string(),
                children,
            };
            Ok(())
        }
    }
}

fn apply_split(
    root: &mut PaneNode,
    target_id: i32,
    orientation: &str,
    before: bool,
    dragged: PaneNode,
    is_root: bool,
) -> Result<(), PaneNode> {
    if is_root {
        return apply_split_root(root, orientation, before, dragged);
    }
    let mut slot = Some(dragged);
    if insert_at_split(root, target_id, orientation, before, &mut slot) {
        Ok(())
    } else {
        Err(slot.take().unwrap())
    }
}

/// Where a dragged node is being extracted from -- a tab/rail child inside
/// a Tabs/Drawer group (the pre-existing drag gesture), or a node sitting
/// directly as a Split child, dragged as a whole unit via its own grip
/// (`PaneHeader`'s grip for a bare pane, a `DrawerRail`'s grip for an
/// entire Drawer node -- either way, `node_id` names whatever node id is
/// being moved, not necessarily a `Pane`). `New` is in no layout yet; its id
/// has to be one the tree does not have.
#[derive(Debug, Clone, PartialEq)]
pub enum DragSource {
    Group { group_id: i32, index: usize },
    Standalone { node_id: i32 },
    New { node: PaneNode },
}

// Mirrors `pane_tree::remove_standalone_node`'s search/collapse/
// renormalize shape, but returns the removed node instead of just
// reporting success -- needed here since the whole point is to reinsert it
// elsewhere, whereas `remove_standalone` only ever discards it (a real
// pane close). Never matches `node` itself, only searches its Split/Drawer
// children -- same "never removes the tree's own root" guarantee
// `remove_standalone`'s own doc comment describes.
//
// Deliberately does NOT mirror `remove_standalone_node`'s own
// `collapse_into` id-preservation (which renames the collapsed-into
// survivor to the disappearing Split's old id) -- for a *close*, nothing
// else in the same call is about to look the survivor up by its original
// id, so renaming it is harmless; for a *drag*, `apply_drop`'s caller
// resolves its drop target (which may be exactly this survivor, e.g.
// dragging a Drawer out of a 2-child Split onto its own sibling) by that
// original id in the very same call, after this extraction runs -- a
// rename here would make that lookup fail. Plain-replacing keeps the
// survivor's own id intact.
fn extract_standalone(node: &mut PaneNode, target_id: i32) -> Option<PaneNode> {
    let removable_idx: Option<usize> = match node {
        PaneNode::Split { children, .. } => {
            children.iter().position(|c| c.node.id() == Some(target_id))
        }
        PaneNode::Drawer { children, .. } => {
            children.iter().position(|c| c.node.id() == Some(target_id))
        }
        _ => None,
    };

    if let Some(idx) = removable_idx {
        return match node {
            PaneNode::Split { children, .. } => {
                let removed = children.remove(idx).node;
                if children.len() == 1 && !children[0].node.is_toolbar() {
                    *node = children.remove(0).node;
                } else {
                    renormalize(children);
                }
                Some(removed)
            }
            PaneNode::Drawer {
                children,
                current_index,
                ..
            } => {
                let removed = children.remove(idx).node;
                if *current_index >= children.len() {
                    *current_index = children.len().saturating_sub(1);
                }
                Some(removed)
            }
            _ => unreachable!(),
        };
    }

    match node {
        PaneNode::Split { children, .. } => children
            .iter_mut()
            .find_map(|c| extract_standalone(&mut c.node, target_id)),
        PaneNode::Tabs { children, .. } => children
            .iter_mut()
            .find_map(|c| extract_standalone(&mut c.node, target_id)),
        PaneNode::Drawer { children, .. } => children
            .iter_mut()
            .find_map(|c| extract_standalone(&mut c.node, target_id)),
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => None,
    }
}

/// Moves the node identified by `source` to `target_leaf_id`, applying
/// `zone`'s effect. Self-drop guards: dropping a group's only child back
/// onto that same group (whichever zone) is a no-op, since removing it
/// would just leave the group empty; dropping a bare pane onto itself is
/// always a no-op. On any other failure to apply (target not found --
/// shouldn't normally happen since `target_leaf_id` comes from
/// `find_target_leaf` against the same tree), the dragged node is
/// reinserted where it came from (or, for a `Standalone` source whose
/// original Split position no longer resolves, wrapped back in at the
/// tree's root) so nothing is silently lost.
pub fn apply_drop(
    tree: &mut PaneTree,
    source: DragSource,
    target_leaf_id: i32,
    zone: DropZone,
    is_root: bool,
) -> bool {
    let applied = apply_drop_inner(tree, source, target_leaf_id, zone, is_root);
    tree.assign_missing_ids();
    applied
}

fn apply_drop_inner(
    tree: &mut PaneTree,
    source: DragSource,
    target_leaf_id: i32,
    zone: DropZone,
    is_root: bool,
) -> bool {
    let new_id = tree.gen_id();

    let Some(root) = tree.root.as_mut() else {
        return false;
    };

    match source {
        DragSource::Group { group_id, .. } if target_leaf_id == group_id => {
            if let Some(group) = find_node(root, group_id) {
                if group_child_count(group) <= 1 {
                    return false;
                }
            }
        }
        DragSource::Standalone { node_id } if target_leaf_id == node_id => return false,
        _ => {}
    }

    let Some(dragged) = extract(root, &source) else {
        return false;
    };

    let result = match zone {
        DropZone::Center => apply_center(root, target_leaf_id, dragged, new_id),
        DropZone::Left => apply_split(root, target_leaf_id, "horizontal", true, dragged, is_root),
        DropZone::Right => apply_split(root, target_leaf_id, "horizontal", false, dragged, is_root),
        DropZone::Top => apply_split(root, target_leaf_id, "vertical", true, dragged, is_root),
        DropZone::Bottom => apply_split(root, target_leaf_id, "vertical", false, dragged, is_root),
    };

    match result {
        Ok(()) => true,
        Err(dragged) => {
            put_back(root, &source, dragged);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: i32, view_type: &str) -> PaneNode {
        PaneNode::pane(id, view_type.to_string(), view_type.to_string())
    }

    #[test]
    fn zone_leaf_local_edges() {
        let leaf = Rect::new(100.0, 100.0, 200.0, 200.0);
        let (zone, is_root) = compute_zone(leaf, 1000.0, 1000.0, 105.0, 200.0);
        assert_eq!(zone, DropZone::Left);
        assert!(!is_root);

        let (zone, _) = compute_zone(leaf, 1000.0, 1000.0, 295.0, 200.0);
        assert_eq!(zone, DropZone::Right);

        // Up to the very edge.
        for y in [100.0, 108.0, 130.0] {
            let (zone, _) = compute_zone(leaf, 1000.0, 1000.0, 200.0, y);
            assert_eq!(zone, DropZone::Top, "{y}");
        }

        let (zone, _) = compute_zone(leaf, 1000.0, 1000.0, 200.0, 200.0);
        assert_eq!(zone, DropZone::Center);
    }

    #[test]
    fn only_the_middle_third_joins_however_large_the_leaf() {
        for (w, h) in [(150.0, 150.0), (390.0, 796.0), (1500.0, 300.0)] {
            let leaf = Rect::new(100.0, 100.0, w, h);
            let zone = |across: f32, down: f32| {
                compute_zone(leaf, 4000.0, 4000.0, 100.0 + w * across, 100.0 + h * down).0
            };
            assert_eq!(zone(0.35, 0.65), DropZone::Center);
            assert_eq!(zone(0.3, 0.5), DropZone::Left);
            assert_eq!(zone(0.7, 0.5), DropZone::Right);
            assert_eq!(zone(0.5, 0.3), DropZone::Top);
            assert_eq!(zone(0.5, 0.7), DropZone::Bottom);
        }
    }

    #[test]
    fn zone_root_edge_wins_over_leaf_local() {
        let leaf = Rect::new(0.0, 0.0, 50.0, 50.0);
        let (zone, is_root) = compute_zone(leaf, 800.0, 600.0, 10.0, 25.0);
        assert_eq!(zone, DropZone::Left);
        assert!(is_root);
    }

    #[test]
    fn apply_drop_center_wraps_bare_pane_in_new_tabs() {
        let mut tree = PaneTree::new(Some(PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: PaneNode::Tabs {
                        id: 10,
                        current_index: 0,
                        children: vec![
                            GroupChild {
                                node: pane(1, "board"),
                            },
                            GroupChild {
                                node: pane(2, "table"),
                            },
                        ],
                    },
                },
                SplitChild {
                    size: 0.5,
                    node: pane(3, "calendar"),
                },
            ],
        }));

        assert!(apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 1
            },
            3,
            DropZone::Center,
            false
        ));

        if let Some(PaneNode::Split { children, .. }) = &tree.root {
            if let PaneNode::Tabs { children: c1, .. } = &children[0].node {
                assert_eq!(c1.len(), 1);
                assert_eq!(c1[0].node.id(), Some(1));
            } else {
                panic!("expected group 10 to remain Tabs");
            }
            if let PaneNode::Tabs {
                children: c2,
                current_index,
                ..
            } = &children[1].node
            {
                assert_eq!(c2.len(), 2);
                assert_eq!(c2[0].node.id(), Some(3));
                assert_eq!(c2[1].node.id(), Some(2));
                assert_eq!(*current_index, 1);
            } else {
                panic!("expected pane 3 to have become a Tabs group");
            }
        } else {
            panic!("expected Split root");
        }
    }

    #[test]
    fn apply_drop_left_wraps_target_in_new_split() {
        let mut tree = PaneTree::new(Some(PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![
                GroupChild {
                    node: pane(1, "board"),
                },
                GroupChild {
                    node: pane(2, "table"),
                },
            ],
        }));

        // No other leaf to drop onto -- drop tab 2 onto its own group's
        // left edge, wrapping the (now single-child) group in a new split.
        assert!(apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 1
            },
            10,
            DropZone::Left,
            false
        ));

        if let Some(PaneNode::Split {
            orientation,
            children,
            ..
        }) = &tree.root
        {
            assert_eq!(orientation, "horizontal");
            assert_eq!(children.len(), 2);
            assert_eq!(children[0].node.id(), Some(2));
            if let PaneNode::Tabs {
                children: remaining,
                ..
            } = &children[1].node
            {
                assert_eq!(remaining.len(), 1);
                assert_eq!(remaining[0].node.id(), Some(1));
            } else {
                panic!("expected remaining Tabs group as the other split child");
            }
        } else {
            panic!("expected Split root");
        }
    }

    /// Every split id in the tree, in order.
    fn split_ids(node: &PaneNode, out: &mut Vec<Option<i32>>) {
        match node {
            PaneNode::Split { id, children, .. } => {
                out.push(*id);
                children.iter().for_each(|c| split_ids(&c.node, out));
            }
            PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => {
                children.iter().for_each(|c| split_ids(&c.node, out));
            }
            PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => {}
        }
    }

    #[test]
    fn a_split_created_by_a_drop_gets_an_id_so_its_divider_can_be_resized() {
        let mut tree = PaneTree::new(Some(PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![
                GroupChild {
                    node: pane(1, "board"),
                },
                GroupChild {
                    node: pane(2, "table"),
                },
            ],
        }));
        assert!(apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 1
            },
            10,
            DropZone::Left,
            false
        ));

        let Some(PaneNode::Split {
            id: Some(split_id), ..
        }) = &tree.root
        else {
            panic!("the new split needs an id, got {:?}", tree.root);
        };
        let split_id = *split_id;
        assert!(
            tree.divider_baseline(split_id, 0).is_some(),
            "the divider must be resizable"
        );
    }

    #[test]
    fn nested_splits_created_by_drops_all_have_distinct_ids() {
        // Split(0) [ pane 1, tabs 10 [pane 2, pane 3] ]: drag tab 3 onto the
        // bottom of pane 1, which wraps pane 1 in a new vertical split.
        let mut tree = PaneTree::new(Some(PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".to_string(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: pane(1, "board"),
                },
                SplitChild {
                    size: 0.5,
                    node: PaneNode::Tabs {
                        id: 10,
                        current_index: 0,
                        children: vec![
                            GroupChild {
                                node: pane(2, "table"),
                            },
                            GroupChild {
                                node: pane(3, "text"),
                            },
                        ],
                    },
                },
            ],
        }));
        assert!(apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 1
            },
            1,
            DropZone::Bottom,
            false
        ));

        let mut ids = Vec::new();
        split_ids(tree.root.as_ref().unwrap(), &mut ids);
        assert_eq!(ids.len(), 2, "expected a nested split, got {ids:?}");
        assert!(ids.iter().all(Option::is_some), "{ids:?}");
        assert_ne!(ids[0], ids[1], "split ids must be distinct: {ids:?}");
        for id in ids.into_iter().flatten() {
            assert!(
                tree.divider_baseline(id, 0).is_some(),
                "split {id} must be resizable"
            );
        }
    }

    #[test]
    fn apply_drop_root_edge_wraps_whole_tree() {
        let mut tree = PaneTree::new(Some(PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".into(),
            children: vec![SplitChild {
                size: 1.0,
                node: PaneNode::Tabs {
                    id: 10,
                    current_index: 0,
                    children: vec![
                        GroupChild {
                            node: pane(1, "board"),
                        },
                        GroupChild {
                            node: pane(2, "table"),
                        },
                    ],
                },
            }],
        }));

        assert!(apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 0
            },
            10,
            DropZone::Bottom,
            true
        ));

        if let Some(PaneNode::Split {
            orientation,
            children,
            ..
        }) = &tree.root
        {
            assert_eq!(orientation, "vertical");
            assert_eq!(children.len(), 2);
            assert_eq!(children[1].node.id(), Some(1));
        } else {
            panic!("expected a new vertical Split at the root");
        }
    }

    #[test]
    fn apply_drop_self_drop_on_sole_child_is_noop() {
        let mut tree = PaneTree::new(Some(PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![GroupChild {
                node: pane(1, "board"),
            }],
        }));

        assert!(!apply_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 0
            },
            10,
            DropZone::Left,
            false
        ));
        if let Some(PaneNode::Tabs { children, .. }) = &tree.root {
            assert_eq!(children.len(), 1);
        } else {
            panic!("tree should be unchanged");
        }
    }

    #[test]
    fn apply_drop_standalone_drags_a_whole_drawer_not_just_a_pane() {
        // `DragSource::Standalone`/`extract_standalone` work on any node
        // type sitting directly as a Split child, not only bare Panes --
        // this exercises dragging an entire (collapsed) Drawer via its
        // own rail grip.
        let mut tree = PaneTree::new(Some(PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.3,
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
                    size: 0.7,
                    node: pane(2, "board"),
                },
            ],
        }));

        assert!(apply_drop(
            &mut tree,
            DragSource::Standalone { node_id: 10 },
            2,
            DropZone::Center,
            false
        ));

        if let Some(PaneNode::Tabs { children, .. }) = &tree.root {
            // All the drawer had joins the tabs: no group is in a group.
            let ids: Vec<_> = children.iter().map(|c| c.node.id()).collect();
            assert_eq!(ids, [Some(2), Some(1)]);
        } else {
            panic!("expected Split root to have become Tabs (bare pane 2 wrapped by center-drop)");
        }
    }

    // Three tabs in group 10, each 60px wide starting at x=0, y=0..30, plus
    // a 30px-wide TabAdd cell right after them -- a minimal stand-in for
    // what `layout_tabs` actually produces.
    fn test_rect(id: i32, rect: Rect, index: i32, kind: CellKind) -> PaneRect {
        PaneRect {
            id,
            child_id: 0,
            index,
            extra: 0.0,
            rect,
            z: 2,
            kind,
            view_type: String::new(),
            title: String::new(),
            active: false,
            overlay: false,
            size: Default::default(),
            lines: 1,
        }
    }

    fn tab_strip_rects(group_id: i32, count: i32) -> Vec<PaneRect> {
        let mut rects: Vec<PaneRect> = (0..count)
            .map(|i| {
                test_rect(
                    group_id,
                    Rect::new(i as f32 * 60.0, 0.0, 60.0, 30.0),
                    i,
                    CellKind::TabLabel,
                )
            })
            .collect();
        rects.push(test_rect(
            group_id,
            Rect::new(count as f32 * 60.0, 0.0, 30.0, 30.0),
            0,
            CellKind::TabAdd,
        ));
        rects
    }

    #[test]
    fn tab_strip_target_picks_side_by_midpoint() {
        let rects = tab_strip_rects(10, 3);
        // Left half of tab index 1 (x in [60,90)) -> insert before it (index 1).
        assert_eq!(find_tab_strip_target(&rects, 70.0, 15.0), Some((10, 1)));
        // Right half of tab index 1 (x in [90,120)) -> insert after it (index 2).
        assert_eq!(find_tab_strip_target(&rects, 110.0, 15.0), Some((10, 2)));
        // On the TabAdd cell -> append at the end.
        assert_eq!(find_tab_strip_target(&rects, 190.0, 15.0), Some((10, 3)));
        // Below the strip entirely -> no tab-strip target.
        assert_eq!(find_tab_strip_target(&rects, 70.0, 100.0), None);
    }

    #[test]
    fn tab_insertion_line_tracks_index() {
        let rects = tab_strip_rects(10, 3);
        assert_eq!(tab_insertion_line_rect(&rects, 10, 0).unwrap().x, -1.5);
        assert_eq!(tab_insertion_line_rect(&rects, 10, 2).unwrap().x, 118.5);
        assert_eq!(tab_insertion_line_rect(&rects, 10, 3).unwrap().x, 178.5);
    }

    #[test]
    fn apply_index_drop_reorders_within_same_group_adjusting_for_shift() {
        let mut tree = PaneTree::new(Some(PaneNode::Tabs {
            id: 10,
            current_index: 0,
            children: vec![
                GroupChild {
                    node: pane(1, "board"),
                },
                GroupChild {
                    node: pane(2, "calendar"),
                },
                GroupChild {
                    node: pane(3, "table"),
                },
            ],
        }));

        // Drag pane 1 (index 0) to land after pane 3 (raw target index 3,
        // computed as if pane 1 were still in place) -- should end up
        // last, not second-to-last, once the -1 shift adjustment applies.
        assert!(apply_index_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 0
            },
            10,
            3
        ));

        if let Some(PaneNode::Tabs { children, .. }) = &tree.root {
            let ids: Vec<_> = children.iter().map(|c| c.node.id()).collect();
            assert_eq!(ids, vec![Some(2), Some(3), Some(1)]);
        } else {
            panic!("expected Tabs root");
        }
    }

    #[test]
    fn apply_index_drop_inserts_across_groups_at_position() {
        let mut tree = PaneTree::new(Some(PaneNode::Split {
            id: Some(0),
            orientation: "horizontal".into(),
            children: vec![
                SplitChild {
                    size: 0.5,
                    node: PaneNode::Tabs {
                        id: 10,
                        current_index: 0,
                        children: vec![GroupChild {
                            node: pane(1, "board"),
                        }],
                    },
                },
                SplitChild {
                    size: 0.5,
                    node: PaneNode::Tabs {
                        id: 20,
                        current_index: 0,
                        children: vec![
                            GroupChild {
                                node: pane(2, "calendar"),
                            },
                            GroupChild {
                                node: pane(3, "table"),
                            },
                        ],
                    },
                },
            ],
        }));

        // Move pane 1 from group 10 into group 20 at index 1 (between the
        // two existing tabs), not just appended at the end.
        assert!(apply_index_drop(
            &mut tree,
            DragSource::Group {
                group_id: 10,
                index: 0
            },
            20,
            1
        ));

        if let Some(PaneNode::Split { children, .. }) = &tree.root {
            if let PaneNode::Tabs { children: c1, .. } = &children[0].node {
                assert!(c1.is_empty());
            } else {
                panic!("expected group 10 to remain Tabs (now empty)");
            }
            if let PaneNode::Tabs { children: c2, .. } = &children[1].node {
                let ids: Vec<_> = c2.iter().map(|c| c.node.id()).collect();
                assert_eq!(ids, vec![Some(2), Some(1), Some(3)]);
            } else {
                panic!("expected group 20 Tabs");
            }
        } else {
            panic!("expected Split root");
        }
    }
}
