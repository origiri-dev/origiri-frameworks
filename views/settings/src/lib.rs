//! What an app needs besides its own code to offer a settings screen: Slint
//! parts (`@origiri-settings/settings.slint`: the frame with its sections
//! and search, rows, and the pickers of a theme and an accent;
//! `@origiri-settings/layout.slint`: the layout of the panes, which
//! `origiri-workspace` connects), the search they use ([`matches`]), and the
//! theme as something to store and to show ([`ThemeChoice`]).
//!
//! It is not a settings screen. Which settings there are, their order and
//! the file they are kept in are the app's.
//!
//! Like `origiri-timeline`, this crate has no `slint` dependency: Slint's
//! generated types belong to the consuming application's compilation unit.

/// Absolute path to this crate's Slint UI library directory (`@origiri-settings`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

mod theme;

pub use theme::{ACCENT_SWATCHES, ThemeChoice, ThemeOption, theme_options};

/// Whether a setting described by `words` is one the user searches for with
/// `text`: every word of the text is part of the description, in any order
/// and case.
pub fn matches(words: &str, text: &str) -> bool {
    let words = words.to_lowercase();
    let text = text.to_lowercase();
    text.split_whitespace().all(|word| words.contains(word))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_search_finds_words_in_any_order_and_case() {
        let words = "Corner radius rounding";
        assert!(matches(words, "corner"));
        assert!(matches(words, "Radius COR"));
        assert!(matches(words, "  "));
        assert!(!matches(words, "corner width"));
        assert!(matches("自動保存の間隔", "保存"));
    }
}
