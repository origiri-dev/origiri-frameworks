//! Toolkit-independent shortcut engine for Origiri applications.

pub mod key;
pub mod keymap;
pub mod registry;

pub use key::{KeyStroke, Modifiers, display_key_label, is_modifier_only, normalize_key_name};
pub use keymap::{ActionEntry, Conflict, Keymap, SearchFilter, SearchQuery, ShortcutRow};
pub use registry::{ActionDef, ActionRegistry, GLOBAL_CONTEXT, RegistryError};

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_registry() -> ActionRegistry {
        ActionRegistry::new(vec![
            ActionDef::new("file.save", "Save", "File", vec![KeyStroke::ctrl("s")]),
            ActionDef::new(
                "edit.redo",
                "Redo",
                "Edit",
                vec![
                    KeyStroke::ctrl("y"),
                    KeyStroke::new(Modifiers::new(true, true, false, false), "z"),
                ],
            ),
            ActionDef::new("tool.brush", "Brush", "Tools", vec![KeyStroke::plain("b")])
                .with_context("canvas"),
        ])
        .unwrap()
    }

    #[test]
    fn multi_binding_and_diff_override_work() {
        let mut km = Keymap::new(sample_registry());
        assert_eq!(km.bindings_for("edit.redo").len(), 2);
        assert!(!km.is_modified("edit.redo"));

        km.add_binding("file.save", KeyStroke::plain("f2"));
        assert!(km.is_modified("file.save"));
        assert_eq!(km.bindings_for("file.save").len(), 2);

        km.remove_binding("file.save", 1);
        assert!(!km.is_modified("file.save"));
    }

    #[test]
    fn conflict_detection_and_unbind_work() {
        let mut km = Keymap::new(sample_registry());
        let conflicts = km.find_conflicts("edit.redo", &KeyStroke::ctrl("s"));
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].action_id, "file.save");

        km.assign_and_unbind_conflicts("edit.redo", KeyStroke::ctrl("s"));
        assert!(km.bindings_for("file.save").is_empty());
        assert!(km.bindings_for("edit.redo").contains(&KeyStroke::ctrl("s")));
    }

    #[test]
    fn reverse_search_and_modifier_map_work() {
        let km = Keymap::new(sample_registry());
        let found = km.search(&SearchQuery {
            stroke: Some(KeyStroke::plain("b")),
            ..Default::default()
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].action.id, "tool.brush");

        let by_mod = km.keys_for_modifiers(Modifiers::CTRL);
        assert!(by_mod.contains_key("s"));
        assert!(by_mod.contains_key("y"));
    }
}
