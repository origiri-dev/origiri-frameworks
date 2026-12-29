//! Slint-side widgets and build-time wiring (`ui/*.slint`, `build.rs`'s
//! `UI_DIR`). The pane tree/layout/drag-drop logic lives in `origiri-panes`
//! (toolkit-independent, no Slint dependency) -- a consuming app depends on
//! both crates directly and assembles them itself; this crate only
//! supplies the Slint widgets (`PaneHost`, ...), which take
//! plain Slint structs and have no Rust-level dependency on
//! `origiri-panes`.

pub mod layout;

/// Absolute path to this crate's Slint UI library directory (`@origiri`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

/// Updates a `slint::VecModel` in place (via `set_row_data` / `push` /
/// `remove`) instead of `set_vec`, preserving existing row elements and any
/// active `TouchArea` pointer grabs across relayouts (e.g. `PaneHost` divider
/// drags).
#[macro_export]
macro_rules! sync_vec_model {
    ($model:expr, $rows:expr) => {{
        use ::slint::Model as _;
        let model = &$model;
        let rows = $rows;
        let new_len = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            if i < model.row_count() {
                model.set_row_data(i, row);
            } else {
                model.push(row);
            }
        }
        while model.row_count() > new_len {
            model.remove(model.row_count() - 1);
        }
    }};
}

/// The single list of color tokens: each `Tokens` color property's setter
/// and the `origiri_theme::ColorTokens` field it takes, then each ground's
/// `GroundColors` property (getter, setter, field), then the fields every
/// `GroundColors` / `origiri_theme::GroundTokens` shares. Keep it in step
/// with `ui/tokens.slint`. A Slint name is the Rust field name with `_` as
/// `-` (the inverse of Slint's own naming rule).
///
/// Invokes `$crate::$callback! { $($prefix)* ; <entries> }`; consumers use
/// [`push_color_tokens!`] or [`color_tokens_by_name!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! color_token_table {
    ($callback:ident { $($prefix:tt)* }) => {
        $crate::$callback! { $($prefix)* ;
            colors: [
                set_background => background;
                set_window_background => window_background;
                set_surface => surface;
                set_surface_raised => surface_raised;
                set_overlay => overlay;
                set_layer => layer;
                set_accent => accent;
                set_text_on_accent => text_on_accent;
                set_text_on_destructive => text_on_destructive;
                set_text_primary => text_primary;
                set_focus_ring => focus_ring;
                set_rubber_band_fill => rubber_band_fill;
                set_rubber_band_edge => rubber_band_edge;
                set_destructive => destructive;
                set_accent_hover => accent_hover;
                set_accent_pressed => accent_pressed;
                set_destructive_hover => destructive_hover;
                set_destructive_pressed => destructive_pressed;
                set_success => success;
                set_warning => warning;
            ]
            grounds: [
                get_on_background set_on_background => on_background;
                get_on_surface set_on_surface => on_surface;
                get_on_raised set_on_raised => on_raised;
                get_on_overlay set_on_overlay => on_overlay;
            ]
            ground_colors: [
                border, border_hover, divider, hover, selected,
                text_secondary, text_disabled, accent_soft, accent_strong,
                destructive_soft, destructive_border, success_soft, success_border,
                value, value_hover, value_on, value_on_hover,
                value_on_text, action, action_hover, entry,
            ]
        }
    };
}

/// Pushes every color of an `origiri_theme::ColorTokens` onto an app's
/// generated `Tokens` global. The global's accessors are generated per app
/// (`slint::include_modules!`), so this expands at the call site:
///
/// ```ignore
/// origiri::push_color_tokens!(app.global::<Tokens>(), theme.colors, color);
/// ```
///
/// where `color` turns an `origiri_theme::Rgba` into a `slint::Color`.
#[macro_export]
macro_rules! push_color_tokens {
    ($tokens:expr, $colors:expr, $color:expr) => {
        $crate::color_token_table!(__push_color_tokens { ($tokens) ($colors) ($color) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __push_color_tokens {
    (
        ($tokens:expr) ($colors:expr) ($color:expr) ;
        colors: [$($set:ident => $field:ident;)*]
        grounds: [$($get_ground:ident $set_ground:ident => $ground:ident;)*]
        ground_colors: $ground_colors:tt
    ) => {{
        let tokens = $tokens;
        let c = &$colors;
        $( tokens.$set($color(c.$field)); )*
        // The app's generated `GroundColors` type is only reachable through
        // the getter, so each set is read, overwritten field by field, and
        // written back.
        $({
            let mut set = tokens.$get_ground();
            $crate::__fill_ground_colors!(set, c.$ground, $color, $ground_colors);
            tokens.$set_ground(set);
        })*
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __fill_ground_colors {
    ($set:ident, $source:expr, $color:expr, [$($field:ident),* $(,)?]) => {
        $( $set.$field = $color($source.$field); )*
    };
}

/// The single list of resolved non-color tokens: each `Tokens` property's
/// setter, its Slint name (as a Rust identifier), and where
/// `origiri_theme::ResolvedTheme` holds its value. Keep it in step with
/// `ui/tokens.slint`.
///
/// Invokes `$crate::$callback! { $($prefix)* ; <entries> }`; consumers use
/// [`push_scalar_tokens!`] or [`scalar_tokens_by_name!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! scalar_token_table {
    ($callback:ident { $($prefix:tt)* }) => {
        $crate::$callback! { $($prefix)* ;
            set_corner_radius corner_radius => shape.corner_radius_px;
            set_border_width border_width => shape.border_width_px;
            set_check_size check_size => shape.check_size_px;
            set_check_corner_radius check_corner_radius => shape.check_corner_radius_px;
            set_switch_width switch_width => shape.switch_width_px;
            set_switch_height switch_height => shape.switch_height_px;
            set_switch_knob_size switch_knob_size => shape.switch_knob_size_px;
            set_slider_track_height slider_track_height => shape.slider_track_height_px;
            set_slider_knob_size slider_knob_size => shape.slider_knob_size_px;
            set_focus_ring_width focus_ring_width => shape.focus_ring_width_px;
            set_focus_ring_gap focus_ring_gap => shape.focus_ring_gap_px;
            set_rubber_band_width rubber_band_width => shape.rubber_band_width_px;
            set_rubber_band_edge_width rubber_band_edge_width => shape.rubber_band_edge_width_px;
            set_spacing_small spacing_small => spacing.small_px;
            set_spacing_medium spacing_medium => spacing.medium_px;
            set_spacing_large spacing_large => spacing.large_px;
            set_anim_very_short anim_very_short => animation.very_short_ms;
            set_anim_short anim_short => animation.short_ms;
            set_anim_long anim_long => animation.long_ms;
            set_anim_very_long anim_very_long => animation.very_long_ms;
        }
    };
}

/// Pushes every resolved non-color token (shape, spacing, animation) of an
/// `origiri_theme::ResolvedTheme` onto an app's generated `Tokens` global:
///
/// ```ignore
/// origiri::push_scalar_tokens!(app.global::<Tokens>(), theme);
/// ```
#[macro_export]
macro_rules! push_scalar_tokens {
    ($tokens:expr, $theme:expr) => {
        $crate::scalar_token_table!(__push_scalar_tokens { ($tokens) ($theme) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __push_scalar_tokens {
    (
        ($tokens:expr) ($theme:expr) ;
        $($set:ident $name:ident => $group:ident . $field:ident;)*
    ) => {{
        let tokens = $tokens;
        let theme = &$theme;
        $( tokens.$set(theme.$group.$field); )*
    }};
}

/// Every resolved non-color token of an `origiri_theme::ResolvedTheme` as
/// `[(slint_property_name, f64); N]`, for name-based consumers such as
/// `slint-interpreter`.
#[macro_export]
macro_rules! scalar_tokens_by_name {
    ($theme:expr) => {
        $crate::scalar_token_table!(__scalar_tokens_by_name { ($theme) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __scalar_tokens_by_name {
    (
        ($theme:expr) ;
        $($set:ident $name:ident => $group:ident . $field:ident;)*
    ) => {{
        let theme = &$theme;
        [ $( ($crate::slint_name(stringify!($name)), f64::from(theme.$group.$field)), )* ]
    }};
}

/// A `Tokens` color property's value, for name-based consumers: a plain
/// color, or a ground's `GroundColors` set as `(field name, color)` pairs.
#[derive(Debug, Clone, PartialEq)]
pub enum NamedColorToken<C> {
    Color(C),
    Ground(Vec<(String, C)>),
}

/// Every color property of an `origiri_theme::ColorTokens` as
/// `[(slint_property_name, NamedColorToken); N]`, for name-based consumers
/// such as `slint-interpreter` (`set_global_property("Tokens", name, ...)`).
///
/// ```ignore
/// for (name, token) in origiri::color_tokens_by_name!(theme.colors) { /* ... */ }
/// ```
#[macro_export]
macro_rules! color_tokens_by_name {
    ($colors:expr) => {
        $crate::color_token_table!(__color_tokens_by_name { ($colors) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __color_tokens_by_name {
    (
        ($colors:expr) ;
        colors: [$($set:ident => $field:ident;)*]
        grounds: [$($get_ground:ident $set_ground:ident => $ground:ident;)*]
        ground_colors: $ground_colors:tt
    ) => {{
        let c = &$colors;
        [
            $((
                $crate::slint_name(stringify!($field)),
                $crate::NamedColorToken::Color(c.$field),
            ),)*
            $((
                $crate::slint_name(stringify!($ground)),
                $crate::NamedColorToken::Ground(
                    $crate::__ground_colors_by_name!(c.$ground, $ground_colors),
                ),
            ),)*
        ]
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __ground_colors_by_name {
    ($source:expr, [$($field:ident),* $(,)?]) => {
        vec![$( ($crate::slint_name(stringify!($field)), $source.$field) ),*]
    };
}

/// Maps a Rust field name (`text_on_accent`) to its Slint name
/// (`text-on-accent`).
#[doc(hidden)]
pub fn slint_name(field: &str) -> String {
    field.replace('_', "-")
}
