//! View registry and policy types for `origiri-panes`.
//!
//! Separates fixed-layout workspaces (`PanePolicy::Fixed`, which require no
//! view switching) from switchable workspaces (`PanePolicy::Switchable`, which
//! require a non-empty `ViewRegistry` so unregistered view types or empty
//! switchers are structurally impossible).

use std::collections::HashSet;
use std::fmt;

use crate::pane_tree::{PaneNode, PaneTree};
use crate::toolbar::{ToolbarDirection, is_column};

/// What a view may be shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewRole {
    /// Any pane: the user picks it there, and adds it to groups.
    Switchable,
    /// The pane it is in, for good (e.g. the main drawing canvas).
    Pinned,
    /// A toolbar, lying in one of these directions.
    Toolbar(ToolbarDirection),
}

/// Metadata describing a view type that can appear in a layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewDef {
    /// Stable identifier (matches `PaneNode::Pane { view_type, .. }`).
    pub id: String,
    /// Human-readable title shown in pane headers and view pickers.
    pub title: String,
    pub role: ViewRole,
    /// For a toolbar: in how many columns or rows the user may put its controls.
    pub max_lines: u8,
    /// See [`Self::as_large_as_content`].
    pub content_size: bool,
}

impl ViewDef {
    /// A view the user can show in any pane.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            role: ViewRole::Switchable,
            max_lines: 1,
            content_size: false,
        }
    }

    /// A view that keeps its pane.
    pub fn fixed(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            role: ViewRole::Pinned,
            ..Self::new(id, title)
        }
    }

    pub fn toolbar(
        id: impl Into<String>,
        title: impl Into<String>,
        direction: ToolbarDirection,
    ) -> Self {
        Self {
            role: ViewRole::Toolbar(direction),
            ..Self::new(id, title)
        }
    }

    /// A toolbar whose controls can be in up to `lines` columns or rows.
    pub fn with_lines(self, lines: u8) -> Self {
        Self {
            max_lines: lines,
            ..self
        }
    }

    /// A view that knows how high it is at its width, and how wide it is as a
    /// column ([`PaneEvent::ContentSize`](crate::workspace::PaneEvent::ContentSize)):
    /// above or below others its pane is as high as that, beside others as wide,
    /// and takes no share.
    pub fn as_large_as_content(self) -> Self {
        Self {
            content_size: true,
            ..self
        }
    }

    pub fn is_switchable(&self) -> bool {
        self.role == ViewRole::Switchable
    }

    pub fn is_pinned(&self) -> bool {
        self.role == ViewRole::Pinned
    }
}

/// Errors produced when constructing a `ViewRegistry` or validating a `PaneNode` tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    Empty,
    DuplicateId(String),
    UnknownViewType(String),
    /// A toolbar's view in a pane, a pane's in a toolbar, or a toolbar where
    /// it may not lie.
    Misplaced(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::Empty => write!(f, "ViewRegistry requires at least one ViewDef"),
            RegistryError::DuplicateId(id) => write!(f, "duplicate view id in ViewRegistry: {id}"),
            RegistryError::UnknownViewType(id) => write!(f, "unregistered view_type: {id}"),
            RegistryError::Misplaced(id) => write!(f, "view in a place it is not for: {id}"),
        }
    }
}

impl std::error::Error for RegistryError {}

/// Non-empty catalog of registered views for a switchable pane workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewRegistry {
    views: Vec<ViewDef>,
}

impl ViewRegistry {
    pub fn new(views: Vec<ViewDef>) -> Result<Self, RegistryError> {
        if views.is_empty() {
            return Err(RegistryError::Empty);
        }
        let mut seen = HashSet::with_capacity(views.len());
        for v in &views {
            if !seen.insert(v.id.as_str()) {
                return Err(RegistryError::DuplicateId(v.id.clone()));
            }
        }
        Ok(Self { views })
    }

    pub fn views(&self) -> &[ViewDef] {
        &self.views
    }

    pub fn switchable_views(&self) -> impl Iterator<Item = &ViewDef> {
        self.views.iter().filter(|v| v.is_switchable())
    }

    pub fn get(&self, id: &str) -> Option<&ViewDef> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn is_locked(&self, id: &str) -> bool {
        self.get(id).is_some_and(|v| v.is_pinned())
    }

    /// Whether the toolbar `view` may lie as a column, or as a row.
    pub fn toolbar_fits(&self, view: &str, column: bool) -> bool {
        matches!(self.get(view).map(|v| v.role), Some(ViewRole::Toolbar(direction)) if direction.allows(column))
    }

    /// Verifies that `node` is a layout of registered views, each in a place
    /// it is for.
    pub fn validate_tree(&self, node: &PaneNode) -> Result<(), RegistryError> {
        self.validate(node, None)
    }

    /// `column`: how a toolbar lies there, if there may be one.
    fn validate(&self, node: &PaneNode, column: Option<bool>) -> Result<(), RegistryError> {
        match node {
            PaneNode::Pane { view_type, .. } | PaneNode::Toolbar { view_type, .. } => {
                let Some(view) = self.get(view_type) else {
                    return Err(RegistryError::UnknownViewType(view_type.clone()));
                };
                let fits = match view.role {
                    ViewRole::Toolbar(direction) => {
                        node.is_toolbar() && column.is_some_and(|column| direction.allows(column))
                    }
                    ViewRole::Switchable | ViewRole::Pinned => !node.is_toolbar(),
                };
                if fits {
                    Ok(())
                } else {
                    Err(RegistryError::Misplaced(view_type.clone()))
                }
            }
            PaneNode::Split {
                orientation,
                children,
                ..
            } => (children.iter())
                .try_for_each(|c| self.validate(&c.node, Some(is_column(orientation)))),
            PaneNode::Tabs { children, .. } => children
                .iter()
                .try_for_each(|c| self.validate(&c.node, None)),
        }
    }

    /// Switches `pane_id` to `new_view_id` if both the target view and the
    /// current pane are switchable. Returns `true` when the tree changed.
    pub fn switch_pane_view(&self, tree: &mut PaneTree, pane_id: i32, new_view_id: &str) -> bool {
        let Some(target) = self.get(new_view_id).filter(|v| v.is_switchable()) else {
            return false;
        };
        let Some(root) = tree.root.as_mut() else {
            return false;
        };
        let Some(PaneNode::Pane {
            view_type, title, ..
        }) = root.find_node_mut(pane_id)
        else {
            return false;
        };
        if self.is_locked(view_type) || view_type == &target.id {
            return false;
        }
        *view_type = target.id.clone();
        *title = target.title.clone();
        true
    }
}

/// Workspace-level policy distinguishing fixed split layouts from switchable ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanePolicy {
    /// Fixed split/tab layout with no view-type switching.
    Fixed,
    /// Switchable workspace backed by a non-empty `ViewRegistry`.
    Switchable(ViewRegistry),
}
