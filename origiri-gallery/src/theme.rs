// The gallery's binding to `origiri-appearance` and its starting theme.

use origiri_theme::{Look, Mode, ThemeSettings};

use crate::Tokens;

origiri_appearance::bind_tokens!(pub Theme = Tokens);

/// The gallery's theme state, shown on its windows.
pub type Appearance = origiri_appearance::Appearance<Theme>;

/// The gallery's own starting theme: the Origiri look, dark. Fixed rather
/// than following the system, so snapshots look the same on every host.
pub fn gallery_default() -> ThemeSettings {
    ThemeSettings {
        look: Look::scheme(origiri_theme::palette::presets::ORIGIRI),
        mode: Mode::Dark,
        ..ThemeSettings::default()
    }
}
