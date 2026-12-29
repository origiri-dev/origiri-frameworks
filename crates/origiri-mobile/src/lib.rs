//! Generic, app-agnostic mobile Slint widgets (`ui/tokens.slint`,
//! `ui/icons.slint`, `ui/components.slint`), kept independent of any one
//! consuming app's own domain-specific components. Mirrors `origiri`'s
//! `links` + `cargo:UI_DIR=...` build-script convention and `ui/` file
//! split.

/// Absolute path to this crate's Slint UI library directory (`@origiri-mobile`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

/// The single list of mobile color tokens: each `ThemeColors` setter and
/// the `origiri_theme::ColorTokens` field it takes. Keep it in step with
/// `ui/tokens.slint`'s `ThemeColors`. The Slint property name is the setter
/// name without `set_` and with `_` as `-`.
///
/// Invokes `$crate::$callback! { $($prefix)* ; <entries> }`; consumers use
/// [`push_mobile_color_tokens!`] or [`mobile_color_tokens_by_name!`].
#[doc(hidden)]
#[macro_export]
macro_rules! mobile_color_token_table {
    ($callback:ident { $($prefix:tt)* }) => {
        $crate::$callback! { $($prefix)* ;
            set_foreground => text_primary;
            set_danger => destructive;
            set_success => success;
            set_warning => warning;
            set_separator => on_background.divider;
            set_muted => on_background.text_secondary;
            set_page_background => background;
            set_surface => surface;
            set_surface_elevated => surface_raised;
            set_card_border => on_raised.border;
            set_primary => primary;
            set_on_primary => on_primary;
            set_primary_container => primary_container;
            set_on_primary_container => on_primary_container;
            set_secondary => secondary;
            set_on_secondary => on_secondary;
            set_secondary_container => secondary_container;
            set_on_secondary_container => on_secondary_container;
            set_tertiary => tertiary;
            set_on_tertiary => on_tertiary;
            set_tertiary_container => tertiary_container;
            set_on_tertiary_container => on_tertiary_container;
            set_error => error;
            set_on_error => on_error;
            set_error_container => error_container;
            set_on_error_container => on_error_container;
            set_surface_container_lowest => surface_container_lowest;
            set_surface_container_low => surface_container_low;
            set_surface_container => surface_container;
            set_surface_container_high => surface_container_high;
            set_surface_container_highest => surface_container_highest;
            set_outline => outline;
            set_outline_variant => outline_variant;
            set_focus_ring => focus_ring;
            set_accent_hover => accent_hover;
            set_accent_pressed => accent_pressed;
            set_destructive_hover => destructive_hover;
            set_destructive_pressed => destructive_pressed;
            set_text_on_accent => text_on_accent;
            set_text_on_destructive => text_on_destructive;
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __mobile_fill_ground_colors {
    ($set:ident, $source:expr, $color:expr, [$($field:ident),* $(,)?]) => {
        $( $set.$field = $color($source.$field); )*
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __mobile_push_one_ground {
    ($tokens:expr, $get:ident, $set:ident, $source:expr, $color:expr) => {{
        let mut set = $tokens.$get();
        $crate::__mobile_fill_ground_colors!(
            set,
            $source,
            $color,
            [
                border, border_hover, divider, hover, selected,
                text_secondary, text_disabled, accent_soft, accent_strong,
                destructive_soft, destructive_border, success_soft, success_border,
                value, value_hover, value_on, value_on_hover,
                value_on_text, action, action_hover, entry,
            ]
        );
        $tokens.$set(set);
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __mobile_push_grounds {
    ($tokens:expr, $colors:expr, $color:expr) => {{
        let tokens = $tokens;
        let c = &$colors;
        $crate::__mobile_push_one_ground!(tokens, get_on_background, set_on_background, c.on_background, $color);
        $crate::__mobile_push_one_ground!(tokens, get_on_surface, set_on_surface, c.on_surface, $color);
        $crate::__mobile_push_one_ground!(tokens, get_on_raised, set_on_raised, c.on_raised, $color);
        $crate::__mobile_push_one_ground!(tokens, get_on_overlay, set_on_overlay, c.on_overlay, $color);
    }};
}

/// Pushes every color of an `origiri_theme::ColorTokens` onto an app's
/// generated `ThemeColors` global and flips `Theme.use-custom` to `true`
/// in the same call -- unlike `origiri::push_color_tokens!`, which only
/// pushes fields (desktop's `Tokens` global has no system/custom switch
/// to flip), this one also owns the switch so a caller can't push colors
/// and forget to flip it, leaving the UI silently still on OS colors.
///
/// Expands at the call site:
///
/// ```ignore
/// origiri_mobile::push_mobile_color_tokens!(
///     app.global::<ThemeColors>(), app.global::<Theme>(), theme.colors, color
/// );
/// ```
///
/// where `color` turns an `origiri_theme::Rgba` into a `slint::Color`.
/// Keep the field list in step with `ui/tokens.slint`'s `ThemeColors`.
#[macro_export]
macro_rules! push_mobile_color_tokens {
    ($theme_colors:expr, $theme_flag:expr, $colors:expr, $color:expr) => {{
        $crate::mobile_color_token_table!(__push_mobile_color_tokens { ($theme_colors) ($colors) ($color) });
        $crate::__mobile_push_grounds!($theme_colors, $colors, $color);
        $theme_flag.set_use_custom(true);
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __push_mobile_color_tokens {
    (($tokens:expr) ($colors:expr) ($color:expr) ; $($setter:ident => $($field:ident).+ ;)*) => {{
        let tokens = $tokens;
        let c = &$colors;
        $( tokens.$setter($color(c.$($field).+)); )*
    }};
}

/// Every mobile color of an `origiri_theme::ColorTokens` as
/// `[(slint_property_name, value); N]`, for name-based consumers such as
/// `slint-interpreter` (`set_global_property("ThemeColors", name, ...)`).
/// Like [`push_mobile_color_tokens!`], a consumer must also set
/// `Theme.use-custom` to `true` for the colors to apply.
///
/// ```ignore
/// for (name, rgba) in origiri_mobile::mobile_color_tokens_by_name!(theme.colors) { /* ... */ }
/// ```
#[macro_export]
macro_rules! mobile_color_tokens_by_name {
    ($colors:expr) => {
        $crate::mobile_color_token_table!(__mobile_color_tokens_by_name { ($colors) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __mobile_color_tokens_by_name {
    (($colors:expr) ; $($setter:ident => $($field:ident).+ ;)*) => {{
        let c = &$colors;
        [$( ($crate::slint_property_name(stringify!($setter)), c.$($field).+) ),*]
    }};
}

/// Maps a generated setter name (`set_page_background`) to its Slint
/// property name (`page-background`).
#[doc(hidden)]
pub fn slint_property_name(setter: &str) -> String {
    setter
        .strip_prefix("set_")
        .unwrap_or(setter)
        .replace('_', "-")
}
