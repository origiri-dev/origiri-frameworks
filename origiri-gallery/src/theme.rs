// Glue between `origiri-theme`'s resolved tokens and the shared `Tokens`
// global (`@origiri/tokens.slint`).

use origiri_theme::{Environment, Look, Mode, ResolvedTheme, Rgba, ThemeSettings};
use slint::{Color, ComponentHandle};

use crate::{AppWindow, Tokens};

pub fn color(rgba: Rgba) -> Color {
    Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
}

/// Pushes `theme`'s presented colors and its scalar tokens.
pub fn apply(app: &AppWindow, theme: &ResolvedTheme) {
    let tokens = app.global::<Tokens>();

    origiri::push_color_tokens!(&tokens, theme.presented(), color);

    tokens.set_corner_radius(theme.shape.corner_radius_px);
    tokens.set_border_width(theme.shape.border_width_px);

    tokens.set_spacing_small(theme.spacing.small_px);
    tokens.set_spacing_medium(theme.spacing.medium_px);
    tokens.set_spacing_large(theme.spacing.large_px);

    tokens.set_anim_very_short(theme.animation.very_short_ms);
    tokens.set_anim_short(theme.animation.short_ms);
    tokens.set_anim_long(theme.animation.long_ms);
    tokens.set_anim_very_long(theme.animation.very_long_ms);
}

/// The non-color tokens by Slint property name, for name-based consumers
/// (the hyohon specimen theme). Keep in step with `apply` above.
pub fn scalar_tokens(theme: &ResolvedTheme) -> [(&'static str, f32); 9] {
    [
        ("corner-radius", theme.shape.corner_radius_px),
        ("border-width", theme.shape.border_width_px),
        ("spacing-small", theme.spacing.small_px),
        ("spacing-medium", theme.spacing.medium_px),
        ("spacing-large", theme.spacing.large_px),
        ("anim-very-short", theme.animation.very_short_ms as f32),
        ("anim-short", theme.animation.short_ms as f32),
        ("anim-long", theme.animation.long_ms as f32),
        ("anim-very-long", theme.animation.very_long_ms as f32),
    ]
}

/// The gallery's own starting theme: the Origiri look, dark. Fixed rather
/// than following the system, so snapshots look the same on every host.
pub fn gallery_default() -> ThemeSettings {
    ThemeSettings {
        look: Look::scheme(origiri_theme::palette::presets::ORIGIRI),
        mode: Mode::Dark,
        ..ThemeSettings::default()
    }
}

/// Applies the gallery's starting theme.
pub fn apply_default(app: &AppWindow) {
    apply(app, &origiri_theme::resolve(&gallery_default(), &Environment::default()));
}
