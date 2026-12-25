//! Built-in QMK `info.json` and `keymap.json` presets bundled with the crate.

use crate::qmk::{KeyboardLayout, QmkInfoError, QmkKeymapJson, parse_info_json, parse_keymap_json};

/// A bundled keyboard layout preset consisting of standard QMK `info.json` and
/// `keymap.json` documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardPreset {
    /// Stable identifier (for example `"corne_6col"`, `"us_ansi"`, `"jis"`).
    pub id: &'static str,
    /// Human-readable display name.
    pub display_name: &'static str,
    /// Raw QMK `info.json` source.
    pub info_json: &'static str,
    /// Raw QMK Configurator `keymap.json` source.
    pub keymap_json: &'static str,
}

impl KeyboardPreset {
    /// Parses this preset's `info.json` into normalized [`KeyboardLayout`]s.
    pub fn parse_layouts(&self) -> Result<Vec<KeyboardLayout>, QmkInfoError> {
        parse_info_json(self.info_json)
    }

    /// Parses this preset's `keymap.json`.
    pub fn parse_keymap(&self) -> Result<QmkKeymapJson, QmkInfoError> {
        parse_keymap_json(self.keymap_json)
    }
}

const BUILTIN_PRESETS: [KeyboardPreset; 3] = [
    KeyboardPreset {
        id: "corne_6col",
        display_name: "Corne (6-col, 42 keys)",
        info_json: include_str!("../assets/corne_6col.info.json"),
        keymap_json: include_str!("../assets/corne_6col.keymap.json"),
    },
    KeyboardPreset {
        id: "us_ansi",
        display_name: "US (ANSI)",
        info_json: include_str!("../assets/us_ansi.info.json"),
        keymap_json: include_str!("../assets/us_ansi.keymap.json"),
    },
    KeyboardPreset {
        id: "jis",
        display_name: "JIS (Japanese)",
        info_json: include_str!("../assets/jis.info.json"),
        keymap_json: include_str!("../assets/jis.keymap.json"),
    },
];

/// Returns all built-in QMK keyboard presets bundled with `origiri-keyboard`.
#[must_use]
pub fn builtin_presets() -> &'static [KeyboardPreset] {
    &BUILTIN_PRESETS
}

/// Looks up a built-in keyboard preset by its stable [`KeyboardPreset::id`].
#[must_use]
pub fn find_builtin_preset(id: &str) -> Option<&'static KeyboardPreset> {
    BUILTIN_PRESETS.iter().find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_presets_parse_with_positive_bounds_and_no_overlaps() {
        let presets = builtin_presets();
        assert_eq!(presets.len(), 3);

        for preset in presets {
            let layouts = preset
                .parse_layouts()
                .unwrap_or_else(|err| panic!("preset `{}` info.json failed: {err}", preset.id));
            assert!(
                !layouts.is_empty(),
                "preset `{}` should contain at least one layout",
                preset.id
            );

            let keymap = preset
                .parse_keymap()
                .unwrap_or_else(|err| panic!("preset `{}` keymap.json failed: {err}", preset.id));
            let base_layer = keymap
                .base_layer()
                .unwrap_or_else(|| panic!("preset `{}` should have a base layer", preset.id));

            let layout = &layouts[0];
            assert!(
                layout.width_u > 0.0 && layout.height_u > 0.0,
                "preset `{}` must have positive bounds ({} x {})",
                preset.id,
                layout.width_u,
                layout.height_u
            );
            assert_eq!(
                base_layer.len(),
                layout.keys.len(),
                "preset `{}` keymap base layer count must match layout key count",
                preset.id
            );

            // Every key must lie inside [0, width_u] x [0, height_u].
            for (i, key) in layout.keys.iter().enumerate() {
                assert!(
                    key.x >= -1e-4 && key.y >= -1e-4,
                    "preset `{}` key #{i} has negative coordinate ({}, {})",
                    preset.id,
                    key.x,
                    key.y
                );
                assert!(
                    key.x + key.w <= layout.width_u + 1e-4
                        && key.y + key.h <= layout.height_u + 1e-4,
                    "preset `{}` key #{i} exceeds layout bounds",
                    preset.id
                );
            }

            // Pairwise overlap check (touching edges are allowed).
            let eps = 1e-4;
            for i in 0..layout.keys.len() {
                for j in (i + 1)..layout.keys.len() {
                    let a = &layout.keys[i];
                    let b = &layout.keys[j];
                    let overlap_x = a.x + a.w - eps > b.x && b.x + b.w - eps > a.x;
                    let overlap_y = a.y + a.h - eps > b.y && b.y + b.h - eps > a.y;
                    assert!(
                        !(overlap_x && overlap_y),
                        "preset `{}` keys #{i} ({:?}) and #{j} ({:?}) overlap",
                        preset.id,
                        a.label,
                        b.label
                    );
                }
            }
        }
    }

    #[test]
    fn corne_preset_has_42_keys() {
        let corne = find_builtin_preset("corne_6col").expect("corne_6col preset exists");
        let layouts = corne.parse_layouts().expect("valid corne_6col info.json");
        assert_eq!(layouts[0].layout_name, "LAYOUT_split_3x6_3");
        assert_eq!(layouts[0].keys.len(), 42);
    }
}
