//! Multi-binding keymap with diff-based persistence, conflict detection,
//! bidirectional search, and visual-keyboard lookup.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::key::{KeyStroke, Modifiers};
use crate::registry::{ActionDef, ActionRegistry, GLOBAL_CONTEXT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub action_id: String,
    pub action_label: String,
    pub context: String,
    pub stroke: KeyStroke,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchFilter {
    #[default]
    All,
    Modified,
    Conflicts,
    Unbound,
}

#[derive(Clone, Debug, Default)]
pub struct SearchQuery {
    pub text: String,
    pub stroke: Option<KeyStroke>,
    /// Selected categories to include (empty = all categories).
    pub categories: Vec<String>,
    /// Selected state filters to include (empty = all states).
    pub filters: Vec<SearchFilter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEntry {
    pub action: ActionDef,
    pub bindings: Vec<KeyStroke>,
    pub is_modified: bool,
    pub conflicts: Vec<Conflict>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRow {
    pub stroke: KeyStroke,
    pub actions: Vec<ActionDef>,
    pub has_conflict: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct PersistedKeymap {
    #[serde(default)]
    overrides: BTreeMap<String, Vec<KeyStroke>>,
}

/// Live shortcut map backed by an [`ActionRegistry`] and user overrides.
#[derive(Clone, Debug)]
pub struct Keymap {
    registry: ActionRegistry,
    overrides: BTreeMap<String, Vec<KeyStroke>>,
}

impl Keymap {
    pub fn new(registry: ActionRegistry) -> Self {
        Self {
            registry,
            overrides: BTreeMap::new(),
        }
    }

    pub fn registry(&self) -> &ActionRegistry {
        &self.registry
    }

    pub fn load_from_file(registry: ActionRegistry, path: &Path) -> Self {
        let mut map = Self::new(registry);
        let Ok(raw) = std::fs::read_to_string(path) else {
            return map;
        };
        if let Ok(parsed) = serde_json::from_str::<PersistedKeymap>(&raw) {
            for (id, bindings) in parsed.overrides {
                if map.registry.get(&id).is_some() {
                    map.set_bindings(&id, bindings);
                }
            }
        }
        map
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = PersistedKeymap {
            overrides: self.overrides.clone(),
        };
        let json = serde_json::to_string_pretty(&data)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn bindings_for(&self, action_id: &str) -> &[KeyStroke] {
        if let Some(custom) = self.overrides.get(action_id) {
            return custom;
        }
        self.registry
            .get(action_id)
            .map(|a| a.default_bindings.as_slice())
            .unwrap_or(&[])
    }

    pub fn is_modified(&self, action_id: &str) -> bool {
        self.overrides.contains_key(action_id)
    }

    pub fn set_bindings(&mut self, action_id: &str, mut bindings: Vec<KeyStroke>) {
        // Deduplicate while preserving order.
        let mut deduped = Vec::with_capacity(bindings.len());
        for b in bindings.drain(..) {
            if !deduped.contains(&b) {
                deduped.push(b);
            }
        }
        if let Some(def) = self.registry.get(action_id) {
            if deduped == def.default_bindings {
                self.overrides.remove(action_id);
            } else {
                self.overrides.insert(action_id.to_string(), deduped);
            }
        }
    }

    pub fn add_binding(&mut self, action_id: &str, stroke: KeyStroke) {
        let mut list = self.bindings_for(action_id).to_vec();
        if !list.contains(&stroke) {
            list.push(stroke);
            self.set_bindings(action_id, list);
        }
    }

    pub fn remove_binding(&mut self, action_id: &str, index: usize) {
        let mut list = self.bindings_for(action_id).to_vec();
        if index < list.len() {
            list.remove(index);
            self.set_bindings(action_id, list);
        }
    }

    pub fn replace_binding(&mut self, action_id: &str, index: usize, stroke: KeyStroke) {
        let mut list = self.bindings_for(action_id).to_vec();
        if index < list.len() {
            list[index] = stroke;
            self.set_bindings(action_id, list);
        } else {
            self.add_binding(action_id, stroke);
        }
    }

    /// Removes `stroke` from all conflicting actions and adds it to `action_id`.
    pub fn assign_and_unbind_conflicts(&mut self, action_id: &str, stroke: KeyStroke) {
        let conflicts = self.find_conflicts(action_id, &stroke);
        for c in conflicts {
            let mut other = self.bindings_for(&c.action_id).to_vec();
            other.retain(|b| b != &stroke);
            self.set_bindings(&c.action_id, other);
        }
        self.add_binding(action_id, stroke);
    }

    pub fn reset_action(&mut self, action_id: &str) {
        self.overrides.remove(action_id);
    }

    pub fn reset_all(&mut self) {
        self.overrides.clear();
    }

    /// Finds actions whose context overlaps `action_id`'s context and that
    /// already bind `stroke`.
    pub fn find_conflicts(&self, action_id: &str, stroke: &KeyStroke) -> Vec<Conflict> {
        let Some(target) = self.registry.get(action_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for other in self.registry.actions() {
            if other.id == action_id {
                continue;
            }
            let contexts_overlap = target.context == GLOBAL_CONTEXT
                || other.context == GLOBAL_CONTEXT
                || target.context == other.context;
            if !contexts_overlap {
                continue;
            }
            if self.bindings_for(&other.id).contains(stroke) {
                out.push(Conflict {
                    action_id: other.id.clone(),
                    action_label: other.label.clone(),
                    context: other.context.clone(),
                    stroke: stroke.clone(),
                });
            }
        }
        out
    }

    /// Resolves `stroke` at runtime given the active contexts (e.g. `["canvas", "global"]`).
    /// More specific (non-global) contexts are returned before `"global"`.
    pub fn resolve(&self, stroke: &KeyStroke, active_contexts: &[&str]) -> Vec<&ActionDef> {
        let mut specific = Vec::new();
        let mut global = Vec::new();
        for action in self.registry.actions() {
            if !self.bindings_for(&action.id).contains(stroke) {
                continue;
            }
            if action.context == GLOBAL_CONTEXT {
                global.push(action);
            } else if active_contexts.contains(&action.context.as_str()) {
                specific.push(action);
            }
        }
        specific.extend(global);
        specific
    }

    /// Queries actions matching `query` (text, reverse-lookup stroke, category, and state filter).
    pub fn search(&self, query: &SearchQuery) -> Vec<ActionEntry> {
        let text_q = query.text.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for action in self.registry.actions() {
            if !query.categories.is_empty() && !query.categories.contains(&action.category) {
                continue;
            }
            let bindings = self.bindings_for(&action.id).to_vec();
            if let Some(ref stroke) = query.stroke
                && !bindings.contains(stroke)
            {
                continue;
            }
            let is_modified = self.is_modified(&action.id);
            let mut conflicts = Vec::new();
            for b in &bindings {
                conflicts.extend(self.find_conflicts(&action.id, b));
            }
            let matches_filter = query.filters.is_empty()
                || query.filters.iter().any(|f| match f {
                    SearchFilter::All => true,
                    SearchFilter::Modified => is_modified,
                    SearchFilter::Conflicts => !conflicts.is_empty(),
                    SearchFilter::Unbound => bindings.is_empty(),
                });
            if !matches_filter {
                continue;
            }
            if !text_q.is_empty() {
                let in_label = action.label.to_ascii_lowercase().contains(&text_q);
                let in_cat = action.category.to_ascii_lowercase().contains(&text_q);
                let in_desc = action.description.to_ascii_lowercase().contains(&text_q);
                let in_bind = bindings
                    .iter()
                    .any(|b| b.to_string().to_ascii_lowercase().contains(&text_q));
                if !in_label && !in_cat && !in_desc && !in_bind {
                    continue;
                }
            }
            out.push(ActionEntry {
                action: action.clone(),
                bindings,
                is_modified,
                conflicts,
            });
        }
        out
    }

    /// Returns all active shortcuts sorted by keystroke, grouped with the actions
    /// bound to each shortcut (for the By-Shortcut view).
    pub fn by_shortcut(&self, query: &SearchQuery) -> Vec<ShortcutRow> {
        let entries = self.search(query);
        let mut map: BTreeMap<KeyStroke, Vec<ActionDef>> = BTreeMap::new();
        for entry in entries {
            for b in entry.bindings {
                if let Some(ref filter_stroke) = query.stroke
                    && &b != filter_stroke
                {
                    continue;
                }
                map.entry(b).or_default().push(entry.action.clone());
            }
        }
        map.into_iter()
            .map(|(stroke, actions)| {
                let has_conflict = actions.len() > 1
                    && actions.iter().enumerate().any(|(i, a)| {
                        actions.iter().skip(i + 1).any(|b| {
                            a.context == GLOBAL_CONTEXT
                                || b.context == GLOBAL_CONTEXT
                                || a.context == b.context
                        })
                    });
                ShortcutRow {
                    stroke,
                    actions,
                    has_conflict,
                }
            })
            .collect()
    }

    /// Maps each normalized key identifier to the actions bound to it under `mods`
    /// (for the Visual Keyboard view).
    pub fn keys_for_modifiers(&self, mods: Modifiers) -> BTreeMap<String, Vec<ActionDef>> {
        let mut map: BTreeMap<String, Vec<ActionDef>> = BTreeMap::new();
        for action in self.registry.actions() {
            for b in self.bindings_for(&action.id) {
                if b.modifiers == mods {
                    map.entry(b.key.clone()).or_default().push(action.clone());
                }
            }
        }
        map
    }
}
