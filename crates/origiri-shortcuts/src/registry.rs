//! Declarative action definitions and validated `ActionRegistry`.

use std::collections::HashSet;
use std::fmt;

use crate::key::KeyStroke;

pub const GLOBAL_CONTEXT: &str = "global";

/// Metadata and default shortcuts for a single bindable application action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionDef {
    pub id: String,
    pub label: String,
    pub category: String,
    pub description: String,
    /// Scope in which this action is active (e.g. `"global"`, `"canvas"`).
    pub context: String,
    pub default_bindings: Vec<KeyStroke>,
}

impl ActionDef {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        category: impl Into<String>,
        default_bindings: Vec<KeyStroke>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            category: category.into(),
            description: String::new(),
            context: GLOBAL_CONTEXT.to_string(),
            default_bindings,
        }
    }

    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = context.into();
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    Empty,
    DuplicateId(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::Empty => write!(f, "ActionRegistry requires at least one ActionDef"),
            RegistryError::DuplicateId(id) => {
                write!(f, "duplicate action id in ActionRegistry: {id}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Validated, non-empty catalog of actions registered by an application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionRegistry {
    actions: Vec<ActionDef>,
}

impl ActionRegistry {
    pub fn new(actions: Vec<ActionDef>) -> Result<Self, RegistryError> {
        if actions.is_empty() {
            return Err(RegistryError::Empty);
        }
        let mut seen = HashSet::with_capacity(actions.len());
        for a in &actions {
            if !seen.insert(a.id.as_str()) {
                return Err(RegistryError::DuplicateId(a.id.clone()));
            }
        }
        Ok(Self { actions })
    }

    pub fn actions(&self) -> &[ActionDef] {
        &self.actions
    }

    pub fn get(&self, id: &str) -> Option<&ActionDef> {
        self.actions.iter().find(|a| a.id == id)
    }

    /// Returns distinct category names in registration order.
    pub fn categories(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for a in &self.actions {
            if seen.insert(a.category.as_str()) {
                out.push(a.category.as_str());
            }
        }
        out
    }
}
