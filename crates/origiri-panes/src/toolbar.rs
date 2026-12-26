//! Toolbars in a layout: bars of a fixed thickness beside the panes.
//!
//! A toolbar lies across the split it is in: a row in a vertical one, a column
//! in a horizontal one. Three things follow from that, which are what this
//! module is about:
//!
//! - it is always the child of a split, never a tab nor all there is;
//! - it takes no share of the split (`SplitChild::size` is 0), so it comes and
//!   goes without the panes changing their proportions;
//! - when the panes beside it in its split are gone, it goes to the ones next
//!   to that split rather than turning round.

use serde::{Deserialize, Serialize};

use crate::pane_tree::{PaneNode, SplitChild};

/// How large the controls of a toolbar are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolbarSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// How thick toolbars are, in the units of the app's theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToolbarMetrics {
    /// One of medium size.
    pub medium: f32,
    /// The small spacing: what a row leaves above and below its controls, and
    /// what those of one size are larger than those of the size before (twice,
    /// for the large ones).
    pub step: f32,
}

impl ToolbarMetrics {
    /// A column is as wide as its controls: they are icons in a square of their
    /// own already, where a row has fields and buttons with a frame.
    pub fn thickness(self, size: ToolbarSize, lines: u8, column: bool) -> f32 {
        // A press needs as much room in a small one as in a medium one.
        let least = self.medium - self.step * 3.0;
        let (first, line) = match size {
            ToolbarSize::Small => (self.medium - self.step, least),
            ToolbarSize::Medium => (self.medium, least),
            ToolbarSize::Large => (self.medium + self.step * 2.0, least + self.step * 2.0),
        };
        let around = if column { self.step * 2.0 } else { 0.0 };
        first - around + line * f32::from(lines.max(1) - 1)
    }
}

/// How a toolbar may lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarDirection {
    Row,
    Column,
    Both,
}

impl ToolbarDirection {
    pub fn allows(self, column: bool) -> bool {
        match self {
            Self::Row => !column,
            Self::Column => column,
            Self::Both => true,
        }
    }
}

/// Whether the toolbars in a split of `orientation` are columns.
pub fn is_column(orientation: &str) -> bool {
    orientation == "horizontal"
}

impl PaneNode {
    pub fn is_toolbar(&self) -> bool {
        matches!(self, Self::Toolbar { .. })
    }

    /// Nothing but toolbars, however nested.
    fn only_toolbars(&self) -> bool {
        match self {
            Self::Split { children, .. } => children.iter().all(|c| c.node.only_toolbars()),
            _ => self.is_toolbar(),
        }
    }

    /// Whether all there is beside `id` is toolbars, so that it has to stay.
    pub fn is_all(&self, id: i32) -> bool {
        if self.id() == Some(id) {
            return true;
        }
        match self {
            Self::Split { children, .. } => children.iter().all(|c| c.node.is_all(id)),
            Self::Tabs { .. } | Self::Drawer { .. } | Self::Pane { .. } => false,
            Self::Toolbar { .. } => true,
        }
    }

    /// Whether every toolbar is in a split, and `fits` there.
    pub fn toolbars_fit(&self, fits: &impl Fn(&str, bool) -> bool) -> bool {
        match self {
            Self::Split {
                orientation,
                children,
                ..
            } => children.iter().all(|c| match &c.node {
                Self::Toolbar { view_type, .. } => fits(view_type, is_column(orientation)),
                node => node.toolbars_fit(fits),
            }),
            Self::Tabs { children, .. } | Self::Drawer { children, .. } => {
                children.iter().all(|c| c.node.toolbars_fit(fits))
            }
            Self::Pane { .. } => true,
            Self::Toolbar { .. } => false,
        }
    }

    /// Whether the toolbar `id` is a column, if there is one in a split.
    pub fn toolbar_column(&self, id: i32) -> Option<bool> {
        match self {
            Self::Split {
                orientation,
                children,
                ..
            } => {
                if children
                    .iter()
                    .any(|c| c.node.is_toolbar() && c.node.id() == Some(id))
                {
                    return Some(is_column(orientation));
                }
                children.iter().find_map(|c| c.node.toolbar_column(id))
            }
            Self::Tabs { children, .. } | Self::Drawer { children, .. } => {
                children.iter().find_map(|c| c.node.toolbar_column(id))
            }
            Self::Pane { .. } | Self::Toolbar { .. } => None,
        }
    }

    /// What the toolbars along the edges leave for the panes: what is put
    /// beside this stays inside of them.
    pub fn work_area(&self) -> &PaneNode {
        if let Self::Split { children, .. } = self {
            let mut panes = children.iter().filter(|c| !c.node.is_toolbar());
            if let (Some(only), None) = (panes.next(), panes.next()) {
                return only.node.work_area();
            }
        }
        self
    }

    /// The layout as it is while `id` is maximized: that, and the toolbars of
    /// every split around it.
    pub fn maximized(&self, id: i32) -> Option<PaneNode> {
        if self.id() == Some(id) {
            return Some(self.clone());
        }
        match self {
            Self::Split {
                id: split,
                orientation,
                children,
            } => {
                let at = children.iter().position(|c| c.node.find(id).is_some())?;
                let shown = children[at].node.maximized(id)?;
                if !children.iter().any(|c| c.node.is_toolbar()) {
                    return Some(shown);
                }
                let children = children
                    .iter()
                    .enumerate()
                    .filter(|(i, c)| *i == at || c.node.is_toolbar())
                    .map(|(i, c)| {
                        if i == at {
                            SplitChild {
                                size: 1.0,
                                node: shown.clone(),
                            }
                        } else {
                            c.clone()
                        }
                    })
                    .collect();
                Some(Self::Split {
                    id: *split,
                    orientation: orientation.clone(),
                    children,
                })
            }
            Self::Tabs { children, .. } | Self::Drawer { children, .. } => {
                children.iter().find_map(|c| c.node.maximized(id))
            }
            Self::Pane { .. } | Self::Toolbar { .. } => None,
        }
    }
}

/// The share a new child of a split gets that no sibling makes room for: as
/// much as each of the others has on average.
pub fn fair_share(children: &[SplitChild]) -> f64 {
    let panes: Vec<f64> = children
        .iter()
        .filter(|c| !c.node.is_toolbar())
        .map(|c| c.size)
        .collect();
    if panes.is_empty() {
        1.0
    } else {
        panes.iter().sum::<f64>() / panes.len() as f64
    }
}

/// Two nodes as the children of a new split, in this order. The one named by
/// `share` gets that much of it, unless a toolbar is beside it.
pub fn pair(first: PaneNode, second: PaneNode, first_share: f64) -> Vec<SplitChild> {
    let share = match (first.is_toolbar(), second.is_toolbar()) {
        (true, _) => 0.0,
        (_, true) => 1.0,
        _ => first_share,
    };
    vec![
        SplitChild {
            size: share,
            node: first,
        },
        SplitChild {
            size: 1.0 - share,
            node: second,
        },
    ]
}

/// Gives the toolbars whose panes are gone to the panes next to them.
pub fn settle(node: &mut PaneNode) {
    match node {
        PaneNode::Split { .. } => {}
        PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => {
            children.iter_mut().for_each(|c| settle(&mut c.node));
            return;
        }
        PaneNode::Pane { .. } | PaneNode::Toolbar { .. } => return,
    }
    let PaneNode::Split {
        orientation,
        children,
        ..
    } = node
    else {
        return;
    };
    children.iter_mut().for_each(|c| settle(&mut c.node));
    let is_left = |c: &SplitChild| !c.node.is_toolbar() && c.node.only_toolbars();
    while let Some(at) = children.iter().position(is_left) {
        let is_host = |c: &SplitChild| !c.node.only_toolbars();
        let host = (at + 1..children.len())
            .chain((0..at).rev())
            .find(|i| is_host(&children[*i]));
        let Some(host) = host else {
            return;
        };
        let left = children.remove(at);
        let host = if host > at { host - 1 } else { host };
        let PaneNode::Split {
            orientation: along,
            children: bars,
            ..
        } = left.node
        else {
            return;
        };
        if along == *orientation {
            children.splice(at..at, bars);
            continue;
        }
        let host = &mut children[host];
        host.size += left.size;
        match &mut host.node {
            PaneNode::Split {
                orientation,
                children,
                ..
            } if *orientation == along => {
                children.splice(0..0, bars);
            }
            other => {
                let split = PaneNode::Split {
                    id: None,
                    orientation: along,
                    children: bars,
                };
                let old = std::mem::replace(other, split);
                if let PaneNode::Split { children, .. } = other {
                    children.push(SplitChild {
                        size: 1.0,
                        node: old,
                    });
                }
            }
        }
    }
    if children.len() == 1 && !children[0].node.is_toolbar() {
        let only = children.remove(0).node;
        *node = only;
    }
}
