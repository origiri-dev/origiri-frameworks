//! Toolkit-independent shortcut engine for Origiri applications.

pub mod key;
pub mod keymap;
pub mod registry;

pub use key::{
    InputSource, KeyStroke, Modifiers, MouseButton, PadControl, PenButton, TriggerMode,
    WheelDirection, display_key_label, is_modifier_only, normalize_key_name,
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
    fn the_controls_of_a_tablet_are_bound_and_stored() {
        let controls = [
            (PadControl::Button(0), "Pad 1"),
            (
                PadControl::Ring {
                    ring: 0,
                    clockwise: true,
                },
                "Ring Right",
            ),
            (
                PadControl::Ring {
                    ring: 1,
                    clockwise: false,
                },
                "Ring 2 Left",
            ),
            (
                PadControl::Strip {
                    strip: 0,
                    forward: false,
                },
                "Strip Up",
            ),
        ];
        for (control, label) in controls {
            let source = InputSource::Pad(control);
            assert_eq!(source.display_label(), label);
            assert_eq!(InputSource::from_token_id(&source.id_string()), source);

            let stroke = KeyStroke::with_source(Modifiers::NONE, source, TriggerMode::Press);
            let mut km = Keymap::new(sample_registry());
            km.add_binding("tool.brush", stroke.clone());
            assert_eq!(km.resolve(&stroke, &["canvas"])[0].id, "tool.brush");
            let json = serde_json::to_string(&stroke).unwrap();
            assert_eq!(serde_json::from_str::<KeyStroke>(&json).unwrap(), stroke);
        }
        let pen = InputSource::Pen(PenButton::Tertiary);
        assert_eq!(InputSource::from_token_id(&pen.id_string()), pen);
        // What is no control is a key, as before.
        assert!(matches!(
            InputSource::from_token_id("pad:ring:0"),
            InputSource::Key(_)
        ));
    }

    #[test]
    fn a_binding_can_be_for_one_pen() {
        let all = KeyStroke::pen(Modifiers::NONE, PenButton::Primary, TriggerMode::Press);
        let one = all.clone().for_pen(Some("00c0ffee12".into()));
        assert_eq!(one.to_tokens(), ["Pen EE12", "Pen Btn 1"]);
        let mut km = Keymap::new(sample_registry());
        km.add_binding("file.save", all.clone());
        assert!(km.find_conflicts("edit.redo", &one).is_empty());
        km.add_binding("edit.redo", one.clone());
        assert_eq!(km.resolve(&all, &[])[0].id, "file.save");
        assert_eq!(km.resolve(&one, &[])[0].id, "edit.redo");
        // Files from before have no pen.
        let json = serde_json::to_string(&all).unwrap();
        assert!(!json.contains("pen_id"));
        assert_eq!(serde_json::from_str::<KeyStroke>(&json).unwrap(), all);
    }

    #[test]
    fn bindings_wait_for_an_action_that_is_gone() {
        let dir = std::env::temp_dir().join(format!("origiri-keymap-{}", std::process::id()));
        let path = dir.join("keymap.json");
        let made = |extra: bool| {
            let mut actions = sample_registry().actions().to_vec();
            actions.extend(extra.then(|| ActionDef::new("brush:ink", "Ink", "Brushes", vec![])));
            ActionRegistry::new(actions).unwrap()
        };
        let mut km = Keymap::new(made(true));
        km.add_binding("brush:ink", KeyStroke::plain("1"));
        km.save_to_file(&path).unwrap();

        let mut km = Keymap::load_from_file(made(false), &path);
        assert!(km.resolve(&KeyStroke::plain("1"), &[]).is_empty());
        assert_eq!(km.missing_actions().collect::<Vec<_>>(), ["brush:ink"]);
        km.save_to_file(&path).unwrap();
        let mut km = Keymap::load_from_file(made(false), &path);
        km.set_registry(made(true));
        assert_eq!(km.resolve(&KeyStroke::plain("1"), &[])[0].id, "brush:ink");
        std::fs::remove_dir_all(dir).unwrap();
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
