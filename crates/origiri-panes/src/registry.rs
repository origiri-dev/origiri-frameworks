//! View registry and policy types for `origiri-panes`.
//!
//! Separates fixed-layout workspaces (`PanePolicy::Fixed`, which require no
//! view switching) from switchable workspaces (`PanePolicy::Switchable`, which
//! require a non-empty `ViewRegistry` so unregistered view types or empty
//! switchers are structurally impossible).

use std::collections::HashSet;
use std::fmt;

use crate::pane_tree::{PaneNode, PaneTree};

/// Metadata describing a view type that can appear inside a pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewDef {
    /// Stable identifier (matches `PaneNode::Pane { view_type, .. }`).
    pub id: String,
    /// Human-readable title shown in pane headers and view pickers.
    pub title: String,
    /// Whether the user may switch this pane to another view or add it via pickers.
    /// Set `false` for pinned/primary views (e.g. the main drawing canvas).
    pub switchable: bool,
}

impl ViewDef {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            switchable: true,
        }
    }

    pub fn fixed(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            switchable: false,
        }
    }
}

/// Errors produced when constructing a `ViewRegistry` or validating a `PaneNode` tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    Empty,
    DuplicateId(String),
    UnknownViewType(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::Empty => write!(f, "ViewRegistry requires at least one ViewDef"),
            RegistryError::DuplicateId(id) => write!(f, "duplicate view id in ViewRegistry: {id}"),
            RegistryError::UnknownViewType(id) => write!(f, "unregistered view_type: {id}"),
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
        self.views.iter().filter(|v| v.switchable)
    }

    pub fn get(&self, id: &str) -> Option<&ViewDef> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn is_locked(&self, id: &str) -> bool {
        self.get(id).is_some_and(|v| !v.switchable)
    }

    /// Verifies that every `PaneNode::Pane` in `node` refers to a registered view.
    pub fn validate_tree(&self, node: &PaneNode) -> Result<(), RegistryError> {
        match node {
            PaneNode::Pane { view_type, .. } => {
                if self.get(view_type).is_none() {
                    return Err(RegistryError::UnknownViewType(view_type.clone()));
                }
                Ok(())
            }
            PaneNode::Split { children, .. } => {
                for c in children {
                    self.validate_tree(&c.node)?;
                }
                Ok(())
            }
            PaneNode::Tabs { children, .. } | PaneNode::Drawer { children, .. } => {
                for c in children {
                    self.validate_tree(&c.node)?;
                }
                Ok(())
            }
        }
    }

    /// Switches `pane_id` to `new_view_id` if both the target view and the
    /// current pane are switchable. Returns `true` when the tree changed.
    pub fn switch_pane_view(&self, tree: &mut PaneTree, pane_id: i32, new_view_id: &str) -> bool {
        let Some(target) = self.get(new_view_id).filter(|v| v.switchable) else {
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
    /// Fixed split/drawer/tab layout with no view-type switching.
    Fixed,
    /// Switchable workspace backed by a non-empty `ViewRegistry`.
    Switchable(ViewRegistry),
}
