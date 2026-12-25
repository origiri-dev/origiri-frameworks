//! Toolkit-independent shortcut engine for Origiri applications.

pub mod key;
pub mod keymap;
pub mod registry;

pub use key::{
    InputSource, KeyStroke, Modifiers, MouseButton, PenButton, TriggerMode, WheelDirection,
    display_key_label, is_modifier_only, normalize_key_name,
};
pub use keymap::{
    ActionEntry, Conflict, Keymap, KeymapPreset, SearchFilter, SearchQuery, ShortcutRow,
};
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

    #[test]
    fn mouse_wheel_pen_and_trigger_modes_work() {
        let reg = ActionRegistry::new(vec![
            ActionDef::new(
                "nav.pan",
                "Pan Canvas",
                "View",
                vec![
                    KeyStroke::hold_key(Modifiers::NONE, "space"),
                    KeyStroke::mouse(Modifiers::NONE, MouseButton::Middle, TriggerMode::Hold),
                ],
            ),
            ActionDef::new(
                "nav.zoom_in",
                "Zoom In",
                "View",
                vec![KeyStroke::wheel(Modifiers::CTRL, WheelDirection::Up)],
            ),
            ActionDef::new(
                "tool.eyedropper_hold",
                "Temporary Eyedropper",
                "Tools",
                vec![KeyStroke::pen(
                    Modifiers::NONE,
                    PenButton::Secondary,
                    TriggerMode::Hold,
                )],
            ),
            ActionDef::new(
                "edit.fit",
                "Fit View",
                "View",
                vec![KeyStroke::with_source(
                    Modifiers::NONE,
                    InputSource::key("space"),
                    TriggerMode::Press,
                )],
            ),
        ])
        .unwrap();

        let km = Keymap::new(reg);
        // Hold Space vs Press Space do not conflict!
        let hold_space = KeyStroke::hold_key(Modifiers::NONE, "space");
        let press_space = KeyStroke::plain("space");
        assert!(km.find_conflicts("nav.pan", &hold_space).is_empty());
        assert_eq!(km.resolve(&hold_space, &[])[0].id, "nav.pan");
        assert_eq!(km.resolve(&press_space, &[])[0].id, "edit.fit");

        assert_eq!(
            km.resolve(&KeyStroke::wheel(Modifiers::CTRL, WheelDirection::Up), &[])[0].id,
            "nav.zoom_in"
        );
        assert_eq!(
            km.resolve(
                &KeyStroke::pen(Modifiers::NONE, PenButton::Secondary, TriggerMode::Hold),
                &[]
            )[0]
            .id,
            "tool.eyedropper_hold"
        );
        assert_eq!(hold_space.to_tokens(), vec!["Hold", "Space"]);
        assert_eq!(
            KeyStroke::wheel(Modifiers::CTRL, WheelDirection::Up).to_tokens(),
            vec!["Ctrl", "Wheel Up"]
        );
    }

    #[test]
    fn preset_switching_resets_modified_baseline() {
        let mut alt_bindings = std::collections::BTreeMap::new();
        alt_bindings.insert("tool.brush".to_string(), vec![KeyStroke::plain("f")]);
        let presets = vec![
            KeymapPreset {
                id: "default".to_string(),
                name: "Default".to_string(),
                bindings: std::collections::BTreeMap::new(),
            },
            KeymapPreset {
                id: "krita".to_string(),
                name: "Krita".to_string(),
                bindings: alt_bindings,
            },
        ];
        let mut km = Keymap::with_presets(sample_registry(), presets);
        assert_eq!(km.active_preset_id(), Some("default"));
        assert!(km.select_preset("krita"));
        assert_eq!(km.active_preset_id(), Some("krita"));
        assert!(!km.is_modified("tool.brush"));
        assert_eq!(km.bindings_for("tool.brush"), &[KeyStroke::plain("f")]);

        km.set_bindings("tool.brush", vec![KeyStroke::plain("q")]);
        assert!(km.is_modified("tool.brush"));
        km.reset_action("tool.brush");
        assert!(!km.is_modified("tool.brush"));
        assert_eq!(km.bindings_for("tool.brush"), &[KeyStroke::plain("f")]);

        // Create and delete custom preset
        let cid = km.create_preset_from_current("My Custom").unwrap();
        assert!(km.active_preset_is_custom());
        assert_eq!(km.active_preset_id(), Some(cid.as_str()));
        assert!(!km.delete_preset("krita")); // built-in cannot be deleted
        assert!(km.delete_preset(&cid));
        assert!(!km.active_preset_is_custom());
        assert_eq!(km.active_preset_id(), Some("default"));
    }
}
