//! Pure QMK keyboard geometry parser, built-in presets, and Slint keyboard
//! visualization component (`@origiri-keyboard/keyboard_view.slint`).
//!
//! Following the same pattern as `origiri-richtext`, this crate has no `slint`
//! dependency and does not run `slint-build` itself: Slint's generated types
//! belong to the consuming application's compilation unit. Instead, `build.rs`
//! exports `ui/` via `links = "origiri_keyboard"` (`DEP_ORIGIRI_KEYBOARD_UI_DIR`),
//! which `origiri-build::configure()` registers as the `@origiri-keyboard`
//! import library path.

/// Absolute path to this crate's Slint UI library directory (`@origiri-keyboard`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub mod presets;
pub mod qmk;

pub use presets::{KeyboardPreset, builtin_presets, find_builtin_preset};
pub use qmk::{
    KeyGeometry, KeyboardLayout, QmkInfoError, QmkInfoFile, QmkKeyDef, QmkKeymapJson, QmkLayoutDef,
    parse_info_file, parse_info_json, parse_keymap_json,
};
