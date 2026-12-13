//! Slint shortcut-editor view (`@origiri-shortcuts/shortcuts_view.slint`)
//! combining action-list, shortcut-list, and visual-keyboard (`origiri-keyboard`)
//! modes with live key recording, reverse lookup, and conflict resolution.

/// Absolute path to this crate's Slint UI library directory (`@origiri-shortcuts`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub use origiri_keyboard;
pub use origiri_shortcuts;
