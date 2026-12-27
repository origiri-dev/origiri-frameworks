// Tree edits beyond add/close/move/split: a pane to tabs and back, closing a
// whole group, and divider resizing.

use crate::bar::PaneBar;
use crate::layout::{ContentSizes, content_sizes};
use crate::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};

/// Smallest a split child may get while its divider is dragged, in pixels.
pub const MIN_CHILD_PX_HORIZONTAL: f64 = 80.0;
pub const MIN_CHILD_PX_VERTICAL: f64 = 60.0;

/// A divider drag's starting state, frozen when the drag begins and read
/// (never mutated) on every tick -- see `PaneTree::resize_pair`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DividerDragBaseline {
    pub split_id: i32,
    /// The children it resizes: the nearest on either side whose size is not
    /// fixed.
    pub left_index: usize,
    pub right_index: usize,
    /// Their size fractions.
    pub orig_a: f64,
    pub orig_b: f64,
}

/// Its size in a split is not a share of it: a toolbar, a folded pane or group.
pub fn is_fixed(node: &PaneNode) -> bool {
    node.is_toolbar() || node.bar().is_some_and(|bar| bar.is_folded())
}

/// The children a drag of the divider after child `index` resizes. `contents`:
/// what panes are as large as, where that is not up to the user.
pub fn resized_by(
    children: &[SplitChild],
    orientation: &str,
    index: usize,
    contents: &ContentSizes,
) -> Option<(usize, usize)> {
    let fitted = content_sizes(children, orientation, contents);
    let flexible = |i: &usize| !is_fixed(&children[*i].node) && fitted[*i].is_none();
    let left = (0..children.len().min(index + 1)).rev().find(flexible)?;
    let right = (index + 1..children.len()).find(flexible)?;
    Some((left, right))
}

impl PaneTree {
    /// The bar of the pane or group `id`.
    pub fn bar_mut(&mut self, id: i32) -> Option<&mut PaneBar> {
        self.root.as_mut()?.find_node_mut(id)?.bar_mut()
    }

    /// Makes a pane tabs with that pane in it, which keep its bar: the id of the
    /// tabs. What is in tabs already is not made any.
    pub fn make_tabs(&mut self, id: i32) -> Option<i32> {
        fn is_tab(node: &PaneNode, id: i32) -> bool {
            match node {
                PaneNode::Split { children, .. } => children.iter().any(|c| is_tab(&c.node, id)),
                PaneNode::Tabs { children, .. } => children.iter().any(|c| c.node.id() == Some(id)),
                PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => false,
            }
        }
        if self.root.as_ref().is_some_and(|root| is_tab(root, id)) {
            return None;
        }
        let new_id = self.gen_id();
        let node = self.root.as_mut()?.find_node_mut(id)?;
        let PaneNode::Pane { bar, .. } = node else {
            return None;
        };
        let bar = std::mem::take(bar);
        let empty = PaneNode::Tabs {
            id: new_id,
            children: Vec::new(),
            current_index: 0,
            bar,
        };
        let pane = std::mem::replace(node, empty);
        if let PaneNode::Tabs { children, .. } = node {
            children.push(GroupChild { node: pane });
        }
        Some(new_id)
    }

    /// Removes every tab from a tabs group but keeps the (now empty)
    /// group itself (`closeAllTabs`). False if `group_id` is not a group.
    pub fn close_all_tabs(&mut self, group_id: i32) -> bool {
        match self.root.as_mut().and_then(|r| r.find_node_mut(group_id)) {
            Some(PaneNode::Tabs {
                children,
                current_index,
                ..
            }) => {
                children.clear();
                *current_index = 0;
                true
            }
            _ => false,
        }
    }

    /// Removes a group, split or pane together with everything inside it
    /// (`closeGroup`). Closing the root empties the tree. False if the id
    /// is not found.
    pub fn close_group(&mut self, node_id: i32) -> bool {
        if self.root.as_ref().and_then(|r| r.id()) == Some(node_id) {
            self.root = None;
            return true;
        }
        self.remove_standalone(node_id)
    }

    /// Captures the baseline for dragging the divider after child
    /// `left_index` of split `split_id`. None if there is no such divider.
    pub fn divider_baseline(
        &self,
        split_id: i32,
        left_index: usize,
        contents: &ContentSizes,
    ) -> Option<DividerDragBaseline> {
        match self.root.as_ref()?.find(split_id)? {
            PaneNode::Split {
                children,
                orientation,
                ..
            } => {
                let (left_index, right_index) =
                    resized_by(children, orientation, left_index, contents)?;
                Some(DividerDragBaseline {
                    split_id,
                    left_index,
                    right_index,
                    orig_a: children[left_index].size,
                    orig_b: children[right_index].size,
                })
            }
            _ => None,
        }
    }

    /// Resizes the two children around a dragged divider (`setSplitSizes`).
    /// Sizes are recomputed from `baseline` plus the *total* pointer delta
    /// since the press, not accumulated tick by tick, so a transient
    /// minimum-size clamp does not swallow motion that counts once the
    /// pointer returns to a valid range. `pair_px` is the combined pixel
    /// extent of the two children.
    pub fn resize_pair(
        &mut self,
        baseline: DividerDragBaseline,
        pair_px: f32,
        total_delta_px: f32,
    ) {
        if pair_px <= 0.0 {
            return;
        }
        let DividerDragBaseline {
            split_id,
            left_index,
            right_index,
            orig_a,
            orig_b,
        } = baseline;
        let Some(PaneNode::Split {
            orientation,
            children,
            ..
        }) = self.root.as_mut().and_then(|r| r.find_node_mut(split_id))
        else {
            return;
        };
        if left_index.max(right_index) >= children.len() {
            return;
        }
        let min_child_px = if orientation == "horizontal" {
            MIN_CHILD_PX_HORIZONTAL
        } else {
            MIN_CHILD_PX_VERTICAL
        };
        let pair_px = pair_px as f64;
        let pair_ratio = orig_a + orig_b;
        let delta_ratio = (total_delta_px as f64 / pair_px) * pair_ratio;
        let min = (min_child_px / pair_px) * pair_ratio;
        let mut a = orig_a + delta_ratio;
        let mut b = orig_b - delta_ratio;
        if a < min {
            b -= min - a;
            a = min;
        }
        if b < min {
            a -= min - b;
            b = min;
        }
        children[left_index].size = a.max(0.0);
        children[right_index].size = b.max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: i32) -> PaneNode {
        PaneNode::pane(id, format!("p{id}"), "text")
    }

    fn group(id: i32, panes: &[i32]) -> PaneNode {
        PaneNode::Tabs {
            bar: PaneBar::default(),
            id,
            children: panes
                .iter()
                .map(|&p| GroupChild { node: pane(p) })
                .collect(),
            current_index: 1.min(panes.len().saturating_sub(1)),
        }
    }

    fn split(id: i32, kids: Vec<(f64, PaneNode)>) -> PaneNode {
        PaneNode::Split {
            id: Some(id),
            orientation: "horizontal".into(),
            children: kids
                .into_iter()
                .map(|(size, node)| SplitChild { size, node })
                .collect(),
        }
    }

    #[test]
    fn a_pane_becomes_tabs_with_its_bar() {
        let mut t = PaneTree::new(Some(split(0, vec![(0.5, pane(1)), (0.5, pane(2))])));
        t.bar_mut(1).unwrap().left = true;
        let group = t.make_tabs(1).unwrap();
        let node = t.root.as_ref().unwrap().find(group).unwrap();
        assert_eq!(
            (node.group_len(), node.bar().unwrap().left),
            (Some(1), true)
        );
        assert_eq!(node.group_child(0).unwrap().id(), Some(1));
        assert!(!node.group_child(0).unwrap().bar().unwrap().left);
        assert_eq!(t.make_tabs(1), None, "a tab is in tabs already");
        assert_eq!(t.make_tabs(group), None);
        assert_eq!(t.make_tabs(42), None);
    }

    #[test]
    fn close_all_tabs_empties_but_keeps_the_group() {
        let mut t = PaneTree::new(Some(split(
            0,
            vec![(0.5, pane(1)), (0.5, group(2, &[3, 4]))],
        )));
        assert!(t.close_all_tabs(2));
        assert!(matches!(
            t.root.as_ref().unwrap().find(2),
            Some(PaneNode::Tabs { children, current_index: 0, .. }) if children.is_empty()
        ));
        assert!(!t.close_all_tabs(1), "a pane is not a group");
    }

    #[test]
    fn close_group_removes_subtree_and_collapses_split() {
        let mut t = PaneTree::new(Some(split(
            0,
            vec![(0.5, pane(1)), (0.5, group(2, &[3, 4]))],
        )));
        assert!(t.close_group(2));
        assert_survivor_is_p1(&t);
        assert!(!t.close_group(2));
    }

    #[test]
    fn close_group_on_root_empties_the_tree() {
        let mut t = PaneTree::new(Some(group(1, &[2])));
        assert!(t.close_group(1));
        assert!(t.root.is_none());
    }

    #[test]
    fn find_and_tab_index() {
        let root = split(0, vec![(0.5, pane(1)), (0.5, group(2, &[3, 4]))]);
        assert!(matches!(root.find(4), Some(PaneNode::Pane { id: 4, .. })));
        assert!(root.find(99).is_none());
        assert_eq!(root.tab_index(2, 4), Some(1));
        assert_eq!(root.tab_index(2, 1), None);
        assert_eq!(root.tab_index(1, 1), None, "a pane is not a group");
    }

    /// A split that drops to one child collapses into it and the survivor
    /// takes the split's id (`collapse_into`), so identify it by title.
    fn assert_survivor_is_p1(t: &PaneTree) {
        assert!(
            matches!(&t.root, Some(PaneNode::Pane { title, .. }) if title == "p1"),
            "expected the tree to collapse into pane p1, got {:?}",
            t.root
        );
    }

    fn sizes(t: &PaneTree) -> (f64, f64) {
        match &t.root {
            Some(PaneNode::Split { children, .. }) => (children[0].size, children[1].size),
            _ => panic!("expected split"),
        }
    }

    #[test]
    fn resize_moves_the_divider_by_the_total_delta_from_baseline() {
        let mut t = PaneTree::new(Some(split(0, vec![(0.5, pane(1)), (0.5, pane(2))])));
        let base = t.divider_baseline(0, 0, &ContentSizes::new()).unwrap();
        t.resize_pair(base, 1000.0, 100.0);
        let (a, b) = sizes(&t);
        assert!((a - 0.6).abs() < 1e-9 && (b - 0.4).abs() < 1e-9);
        // Same baseline, new total delta: recomputed, not accumulated.
        t.resize_pair(base, 1000.0, 50.0);
        let (a, _) = sizes(&t);
        assert!((a - 0.55).abs() < 1e-9);
    }

    #[test]
    fn resize_clamps_to_the_minimum_child_size() {
        let mut t = PaneTree::new(Some(split(0, vec![(0.5, pane(1)), (0.5, pane(2))])));
        let base = t.divider_baseline(0, 0, &ContentSizes::new()).unwrap();
        t.resize_pair(base, 1000.0, -900.0);
        let (a, b) = sizes(&t);
        let min = MIN_CHILD_PX_HORIZONTAL / 1000.0;
        assert!((a - min).abs() < 1e-9);
        assert!((a + b - 1.0).abs() < 1e-9, "the pair keeps its total");
    }

    #[test]
    fn resize_and_baseline_reject_bad_input() {
        let mut t = PaneTree::new(Some(split(0, vec![(0.5, pane(1)), (0.5, pane(2))])));
        assert!(
            t.divider_baseline(0, 1, &ContentSizes::new()).is_none(),
            "no divider after the last child"
        );
        assert!(t.divider_baseline(7, 0, &ContentSizes::new()).is_none());
        let base = t.divider_baseline(0, 0, &ContentSizes::new()).unwrap();
        t.resize_pair(base, 0.0, 50.0);
        assert_eq!(sizes(&t), (0.5, 0.5));
    }
}
