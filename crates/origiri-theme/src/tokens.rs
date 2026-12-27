//! Resolves a [`ThemeSettings`] for an [`Environment`] into concrete design
//! tokens (colors, shape, spacing, animation durations). The values mirror
//! the `Tokens` global in `origiri`'s `ui/tokens.slint` 1:1 -- keep both in
//! sync by hand if either changes.

use crate::environment::{ColorScheme, Environment, Platform, WindowMaterial};
use crate::palette::material::MaterialLook;
use crate::palette::presets::{self, FocusColor, LookShape, SchemeVariant};
use crate::palette::{self, RgbColor, contrast_ratio};
use crate::settings::{
    Accent, AnimationSpeed, BorderWidth, Coloring, CornerRadius, Look, MaterialChoice,
    ThemeSettings,
};

/// 8-bit RGBA, straight (not premultiplied) alpha, as Slint's `Color`.
///
/// Every solid token is opaque (`a: 255`): a translucent color changes with
/// whatever is drawn under it, so each ground gets its own pre-blended set
/// instead (see [`GroundTokens`]). Over a window material the background
/// ground is no longer a known color, so [`ResolvedTheme::presented`] turns
/// `window_background` and the washes in `on_background` translucent
/// (see [`ColorTokens::over_backdrop`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn opaque(rgb: RgbColor) -> Self {
        Self {
            r: rgb.r,
            g: rgb.g,
            b: rgb.b,
            a: 255,
        }
    }
}

/// Pre-composites `fg` over `bg` at `alpha`, returning an opaque result --
/// ported from `Theme.qml`'s `opaqueBlend()`.
fn opaque_blend(fg: RgbColor, bg: RgbColor, alpha: f32) -> RgbColor {
    let mix = |f: u8, b: u8| -> u8 { (f as f32 * alpha + b as f32 * (1.0 - alpha)).round() as u8 };
    RgbColor::new(mix(fg.r, bg.r), mix(fg.g, bg.g), mix(fg.b, bg.b))
}

/// `fg` blended over `ground`, starting at `alpha` and raised until it
/// reaches `min_ratio` against every one of `backings` (or is `fg` itself).
/// So a quiet text color stays as quiet as the palette allows, but never
/// below the floor on any of the colors it is drawn over.
fn blend_with_contrast(
    fg: RgbColor,
    ground: RgbColor,
    backings: &[RgbColor],
    alpha: f32,
    min_ratio: f32,
) -> RgbColor {
    let mut a = alpha;
    loop {
        let c = opaque_blend(fg, ground, a);
        if a >= 1.0
            || backings
                .iter()
                .all(|&bg| contrast_ratio(c, bg) >= min_ratio)
        {
            return c;
        }
        a = (a + 0.02).min(1.0);
    }
}

/// Contrast floors for the quiet text colors: WCAG AA for body text, and
/// the 3:1 that AA asks of disabled/incidental UI.
pub const TEXT_SECONDARY_MIN_CONTRAST: f32 = 4.5;
pub const TEXT_DISABLED_MIN_CONTRAST: f32 = 3.0;

/// Mirrors `ui/tokens.slint`'s `Tokens` global 1:1, extended with M3 semantic roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTokens {
    // === Material 3 Semantic Roles ===
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub primary_container: Rgba,
    pub on_primary_container: Rgba,

    pub secondary: Rgba,
    pub on_secondary: Rgba,
    pub secondary_container: Rgba,
    pub on_secondary_container: Rgba,

    pub tertiary: Rgba,
    pub on_tertiary: Rgba,
    pub tertiary_container: Rgba,
    pub on_tertiary_container: Rgba,

    pub error: Rgba,
    pub on_error: Rgba,
    pub error_container: Rgba,
    pub on_error_container: Rgba,

    pub surface_container_lowest: Rgba,
    pub surface_container_low: Rgba,
    pub surface_container: Rgba,
    pub surface_container_high: Rgba,
    pub surface_container_highest: Rgba,

    pub on_surface_variant: Rgba,
    pub outline: Rgba,
    pub outline_variant: Rgba,

    // === Origiri Desktop & Slint Roles ===
    /// The background ground's color. Always opaque: popups, dialogs and
    /// disabled fills that sit on top of other content paint with it too.
    pub background: Rgba,
    /// What the window's own ground (its root, and the shell regions that are
    /// the background ground) paints: `background`, or fully transparent over a
    /// window material ([`ColorTokens::over_backdrop`]).
    pub window_background: Rgba,
    pub surface: Rgba,
    pub surface_raised: Rgba,
    /// What floats over the window: menus, popups, dialogs, tooltips, toasts.
    /// Always opaque.
    pub overlay: Rgba,
    /// An in-window layer on the window's ground (a card, a section): the
    /// `surface` color, or over a window material its translucent
    /// equivalent over `background`, so the backdrop tints it. Both use
    /// `on_surface` for what is drawn on them.
    pub layer: Rgba,
    pub accent: Rgba,
    /// Text drawn on a solid `accent` / `destructive` fill.
    pub text_on_accent: Rgba,
    pub text_on_destructive: Rgba,
    pub text_primary: Rgba,
    /// The ring around the control that has the keyboard focus: the text's
    /// color or the accent, as the look's shape says.
    pub focus_ring: Rgba,
    /// Inside a band dragged around things to select them: a little of the
    /// accent over whatever is there. The band's line is the `accent`.
    pub rubber_band_fill: Rgba,
    /// Outside that line, so that it shows on a ground like the accent: some of
    /// `text_on_accent`, less than would draw the eye from the line.
    pub rubber_band_edge: Rgba,
    pub destructive: Rgba,
    /// A solid `accent` fill under the pointer / pressed.
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub destructive_hover: Rgba,
    pub destructive_pressed: Rgba,
    /// Positive state (a connected radio, a "done" badge).
    pub success: Rgba,
    /// Cautionary state (a busy status, a warning toast).
    pub warning: Rgba,
    /// What to draw on `background` (the content area).
    pub on_background: GroundTokens,
    /// What to draw on `surface` (the chrome).
    pub on_surface: GroundTokens,
    /// What to draw on `surface_raised`.
    pub on_raised: GroundTokens,
    /// What to draw on `overlay`.
    pub on_overlay: GroundTokens,
}

/// The colors that are drawn on top of one solid ground, each already
/// blended against that ground. A view picks the set for the ground it
/// sits on instead of tinting a color at the point of use.
///
/// Over a window material, `on_background`'s washes are instead the
/// translucent colors that blend to the same result over the solid
/// `background`; its text colors stay opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroundTokens {
    pub border: Rgba,
    pub divider: Rgba,
    pub hover: Rgba,
    /// A selected row or tile, a button whose menu is open, a button held down.
    pub selected: Rgba,
    pub text_secondary: Rgba,
    pub text_disabled: Rgba,
    /// A light wash of the accent (a selected day, a text selection).
    pub accent_soft: Rgba,
    /// A heavier wash of the accent (a marker, a highlighted range).
    pub accent_strong: Rgba,
    /// A border under the pointer (stronger than `border`).
    pub border_hover: Rgba,
    /// Washes of the destructive / success colors (an error banner, a badge).
    pub destructive_soft: Rgba,
    pub destructive_border: Rgba,
    pub success_soft: Rgba,
    pub success_border: Rgba,
    /// The fill of a control whose own value changes where it is touched (a
    /// number, a check, a toggle, a choice), at rest and under the pointer:
    /// from the ground towards the text.
    pub value: Rgba,
    pub value_hover: Rgba,
    /// The fill of a toggle or choice that is on, at rest and under the
    /// pointer: the accent, held back towards the ground as far as it
    /// stays clearly apart from `value`. The accent itself is left to the
    /// primary action and to small marks (a check, a slider's fill).
    pub value_on: Rgba,
    pub value_on_hover: Rgba,
    /// Text on `value_on`.
    pub value_on_text: Rgba,
    /// The fill of a control that makes something happen outside itself (a
    /// button, a menu): from the ground away from the text.
    pub action: Rgba,
    pub action_hover: Rgba,
    /// The fill of a field that is typed into: further away than `action`.
    pub entry: Rgba,
}

/// A fixed semantic constant (`Theme.qml`'s `negativeTextColor`)
/// -- not persisted/customizable, matches upstream: it's a hardcoded
/// constant there too, independent of the active scheme/accent.
const DESTRUCTIVE: RgbColor = RgbColor::new(0xda, 0x44, 0x53);
/// Likewise fixed: the "positive" green (`#10b981`, emerald-500).
const SUCCESS: RgbColor = RgbColor::new(0x10, 0xb9, 0x81);
const WARNING: RgbColor = RgbColor::new(0xf5, 0x9e, 0x0b);

const WHITE: RgbColor = RgbColor::new(0xff, 0xff, 0xff);
const BLACK: RgbColor = RgbColor::new(0x00, 0x00, 0x00);

/// A band lies over things of any color, so there is no ground to blend its
/// colors against: they are translucent on every one.
pub(crate) fn rubber_band_fill(accent: RgbColor) -> Rgba {
    Rgba {
        a: 0x1f,
        ..Rgba::opaque(accent)
    }
}

pub(crate) fn rubber_band_edge(text_on_accent: RgbColor) -> Rgba {
    Rgba {
        a: 0x80,
        ..Rgba::opaque(text_on_accent)
    }
}

/// The fills of controls on one ground.
struct ControlFills {
    value: RgbColor,
    value_hover: RgbColor,
    action: RgbColor,
    action_hover: RgbColor,
    entry: RgbColor,
}

/// The contrast against the ground that each fill aims at, and how far
/// towards black or white the two that go there may go: a ground that is
/// nearly black or white keeps some of its tint.
struct FillAims {
    value: f32,
    action: (f32, f32),
    entry: (f32, f32),
    hover: f32,
}

const ON_DARK: FillAims = FillAims {
    value: 1.45,
    action: (1.3, 0.6),
    entry: (1.5, 0.8),
    hover: 1.2,
};
const ON_LIGHT: FillAims = FillAims {
    value: 1.22,
    action: (1.2, 0.6),
    entry: (1.3, 1.0),
    hover: 1.12,
};

/// The first color on the way from `ground` to `to` that reaches `contrast`
/// against it, going at most `most` of the way and no further than `allowed`.
fn toward(
    ground: RgbColor,
    to: RgbColor,
    contrast: f32,
    most: f32,
    allowed: impl Fn(RgbColor) -> bool,
) -> RgbColor {
    let mut reached = ground;
    for step in 1..=100 {
        let next = opaque_blend(to, ground, most * step as f32 / 100.0);
        if !allowed(next) {
            break;
        }
        reached = next;
        if contrast_ratio(next, ground) >= contrast {
            break;
        }
    }
    reached
}

/// Controls are told apart by which side of the ground they are filled on.
/// The text's side is where the light falls on a dark ground and the shade on
/// a light one, so one rule serves both.
fn control_fills(ground: RgbColor, text: RgbColor) -> ControlFills {
    let light_text = palette::relative_luminance(text) > palette::relative_luminance(ground);
    let (aims, far) = if light_text {
        (ON_DARK, BLACK)
    } else {
        (ON_LIGHT, WHITE)
    };
    // Text is drawn on the fill: it keeps the contrast body text needs, or
    // most of what the palette gives it where that is less.
    let floor = (contrast_ratio(text, ground) * 0.85).min(TEXT_SECONDARY_MIN_CONTRAST);
    let readable = |fill: RgbColor| contrast_ratio(text, fill) >= floor;
    let away = |(contrast, most): (f32, f32)| toward(ground, far, contrast, most, |_| true);
    let hover = |fill: RgbColor| toward(fill, text, aims.hover, 1.0, readable);
    let value = toward(ground, text, aims.value, 1.0, readable);
    let action = away(aims.action);
    ControlFills {
        value,
        value_hover: hover(value),
        action,
        action_hover: hover(action),
        entry: away(aims.entry),
    }
}

/// How much of the accent is in `value_on` at least, and how far it is from
/// `value` in OKLab (which sees a difference in hue as well as in lightness).
const ON_MIN_ACCENT: f32 = 0.5;
const ON_MIN_DISTANCE: f32 = 0.15;

/// The fill of what is on: the quietest that is clearly apart from `value`
/// and carries text. A dark accent is used nearly whole, a bright one is held
/// back.
fn on_fill(ground: RgbColor, accent: RgbColor, value: RgbColor) -> RgbColor {
    let mut a = ON_MIN_ACCENT;
    loop {
        let fill = opaque_blend(accent, ground, a);
        let text = contrast_ratio(palette::contrasting_text_color(fill), fill);
        let apart = palette::oklab_distance(fill, value) >= ON_MIN_DISTANCE;
        if a >= 1.0 || (apart && text >= TEXT_SECONDARY_MIN_CONTRAST) {
            return fill;
        }
        a = (a + 0.02).min(1.0);
    }
}

fn ground_tokens(ground: RgbColor, text: RgbColor, accent: RgbColor) -> GroundTokens {
    ground_tokens_with(ground, text, accent, control_fills(ground, text))
}

fn ground_tokens_with(
    ground: RgbColor,
    text: RgbColor,
    accent: RgbColor,
    fills: ControlFills,
) -> GroundTokens {
    let o = Rgba::opaque;
    let on = on_fill(ground, accent, fills.value);
    // Quiet text is drawn over the ground, over what it turns into under the
    // pointer / when selected, and on controls that hold a value.
    let hover = opaque_blend(accent, ground, 0.15);
    let selected = opaque_blend(accent, ground, 0.25);
    let backings = [ground, hover, selected, fills.value];
    GroundTokens {
        // Low alphas on purpose: blending even moderately toward `text` (near-white on a dark
        // ground) swings lightness far more than it looks like it should once the ground itself
        // is very dark -- a resting border/divider should read as a quiet edge of the surface,
        // not a bright line sitting on top of it (see mumeum's 2026-10-10 report, "Blenderと比べ
        // ると配色がキモい"). `border-hover` stays clearly stronger for pointer affordance.
        border: o(opaque_blend(text, ground, 0.12)),
        divider: o(opaque_blend(text, ground, 0.2)),
        hover: o(hover),
        selected: o(selected),
        text_secondary: o(blend_with_contrast(
            text,
            ground,
            &backings,
            0.65,
            TEXT_SECONDARY_MIN_CONTRAST,
        )),
        text_disabled: o(blend_with_contrast(
            text,
            ground,
            &backings,
            0.45,
            TEXT_DISABLED_MIN_CONTRAST,
        )),
        accent_soft: o(opaque_blend(accent, ground, 0.35)),
        accent_strong: o(opaque_blend(accent, ground, 0.6)),
        border_hover: o(opaque_blend(text, ground, 0.32)),
        destructive_soft: o(opaque_blend(DESTRUCTIVE, ground, 0.2)),
        destructive_border: o(opaque_blend(DESTRUCTIVE, ground, 0.5)),
        success_soft: o(opaque_blend(SUCCESS, ground, 0.2)),
        success_border: o(opaque_blend(SUCCESS, ground, 0.5)),
        value: o(fills.value),
        value_hover: o(fills.value_hover),
        value_on: o(on),
        value_on_hover: o(opaque_blend(WHITE, on, 0.15)),
        value_on_text: o(palette::contrasting_text_color(on)),
        action: o(fills.action),
        action_hover: o(fills.action_hover),
        entry: o(fills.entry),
    }
}

/// Derives every `ColorTokens` field from one composed palette:
/// - `background` = the view/content color set's background (`base`).
/// - `surface`/`surface-raised` = the header/chrome color set's background
///   (`button`) / the `light` role (a bevel-highlight shade).
/// - Everything drawn over a ground is blended against that ground, once
///   per ground (`on_background`, `on_surface`, `on_raised`, `on_overlay`),
///   all opaque.
fn resolve_colors(preset: palette::PalettePreset, accent: RgbColor) -> ColorTokens {
    let text_on_accent = palette::contrasting_text_color(accent);
    let bg_text = if contrast_ratio(preset.base, preset.text) >= 4.5 {
        preset.text
    } else {
        palette::contrasting_text_color(preset.base)
    };
    let surf_text = if contrast_ratio(preset.button, preset.button_text) >= 4.5 {
        preset.button_text
    } else {
        preset.text
    };
    let raised_text = if contrast_ratio(preset.light, preset.button_text) >= 4.5 {
        preset.button_text
    } else {
        preset.text
    };
    let overlay_text = if contrast_ratio(preset.overlay, preset.button_text) >= 4.5 {
        preset.button_text
    } else {
        preset.text
    };
    let on = |ground: RgbColor, text: RgbColor| {
        let fills = control_fills(preset.control_ground.unwrap_or(ground), text);
        ground_tokens_with(ground, text, accent, fills)
    };
    let on_bg = on(preset.base, bg_text);
    let on_surf = on(preset.button, surf_text);
    let on_raised = on(preset.light, raised_text);
    let on_overlay = on(preset.overlay, overlay_text);

    let primary = Rgba::opaque(accent);
    let on_primary = Rgba::opaque(text_on_accent);
    let primary_container = Rgba::opaque(opaque_blend(accent, preset.base, 0.25));
    let on_primary_container = Rgba::opaque(preset.text);

    let secondary = Rgba::opaque(accent);
    let on_secondary = Rgba::opaque(text_on_accent);
    let secondary_container = Rgba::opaque(opaque_blend(accent, preset.button, 0.15));
    let on_secondary_container = Rgba::opaque(preset.text);

    let tertiary = Rgba::opaque(opaque_blend(accent, preset.text, 0.4));
    let on_tertiary = Rgba::opaque(text_on_accent);
    let tertiary_container = Rgba::opaque(opaque_blend(accent, preset.base, 0.15));
    let on_tertiary_container = Rgba::opaque(preset.text);

    let error = Rgba::opaque(DESTRUCTIVE);
    let on_error = Rgba::opaque(palette::contrasting_text_color(DESTRUCTIVE));
    let error_container = Rgba::opaque(opaque_blend(DESTRUCTIVE, preset.base, 0.2));
    let on_error_container = Rgba::opaque(DESTRUCTIVE);

    let surface_container_lowest = Rgba::opaque(preset.base);
    let surface_container_low = Rgba::opaque(preset.base);
    let surface_container = Rgba::opaque(preset.button);
    let surface_container_high = Rgba::opaque(preset.light);
    let surface_container_highest = Rgba::opaque(preset.light);

    let on_surface_variant = on_bg.text_secondary;
    let outline = on_bg.border;
    let outline_variant = on_bg.divider;

    ColorTokens {
        primary,
        on_primary,
        primary_container,
        on_primary_container,

        secondary,
        on_secondary,
        secondary_container,
        on_secondary_container,

        tertiary,
        on_tertiary,
        tertiary_container,
        on_tertiary_container,

        error,
        on_error,
        error_container,
        on_error_container,

        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,

        on_surface_variant,
        outline,
        outline_variant,

        background: Rgba::opaque(preset.base),
        window_background: Rgba::opaque(preset.base),
        surface: Rgba::opaque(preset.button),
        surface_raised: Rgba::opaque(preset.light),
        overlay: Rgba::opaque(preset.overlay),
        layer: Rgba::opaque(preset.button),
        accent: Rgba::opaque(accent),
        text_on_accent: Rgba::opaque(text_on_accent),
        text_on_destructive: Rgba::opaque(palette::contrasting_text_color(DESTRUCTIVE)),
        text_primary: Rgba::opaque(preset.text),
        focus_ring: Rgba::opaque(preset.text),
        rubber_band_fill: rubber_band_fill(accent),
        rubber_band_edge: rubber_band_edge(text_on_accent),
        destructive: Rgba::opaque(DESTRUCTIVE),
        accent_hover: Rgba::opaque(opaque_blend(WHITE, accent, 0.12)),
        accent_pressed: Rgba::opaque(opaque_blend(BLACK, accent, 0.2)),
        destructive_hover: Rgba::opaque(opaque_blend(WHITE, DESTRUCTIVE, 0.12)),
        destructive_pressed: Rgba::opaque(opaque_blend(BLACK, DESTRUCTIVE, 0.2)),
        success: Rgba::opaque(SUCCESS),
        warning: Rgba::opaque(WARNING),
        on_background: on_bg,
        on_surface: on_surf,
        on_raised,
        on_overlay,
    }
}

/// The look's shape in px, with the user's own corner radius and border
/// width in place of its. Those two's presets are ported from `Units.qml`'s
/// `_cornerRadiusPresets`/`_borderWidthPresets`. Deliberately not scaled by
/// `ui_scale` -- confirmed neither is upstream either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeTokens {
    pub corner_radius_px: f32,
    pub border_width_px: f32,
    pub check_size_px: f32,
    pub check_corner_radius_px: f32,
    pub switch_width_px: f32,
    pub switch_height_px: f32,
    pub switch_knob_size_px: f32,
    pub slider_track_height_px: f32,
    pub slider_knob_size_px: f32,
    pub focus_ring_width_px: f32,
    pub focus_ring_gap_px: f32,
    /// The line of a band dragged around things, and the edge outside it. Not
    /// the border width: without borders the band still has to be seen.
    pub rubber_band_width_px: f32,
    pub rubber_band_edge_width_px: f32,
}

/// The outline of a selected range of pixels, dashes of two colors that move
/// along it: for what lies on a picture, whose colors are the user's, so it is
/// the same in every look. Only canvases draw it, so `ui/tokens.slint` does not
/// have it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarchingAntsTokens {
    pub light: Rgba,
    pub dark: Rgba,
    pub width_px: f32,
    /// The length of one dash; a light and a dark one take turns.
    pub dash_px: f32,
    /// How far the dashes move in a second: 0 with animations off.
    pub speed_px: f32,
}

/// The handles of a box around something on a canvas (`origiri-handles`), by
/// which it is moved, sized and turned. As the ants they lie on a picture, and
/// only canvases draw them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandleTokens {
    /// What fills a handle.
    pub fill: Rgba,
    /// Around a handle, and the box itself.
    pub line: Rgba,
    /// Outside of the line, so that it shows on a ground like it.
    pub edge: Rgba,
    /// Of the box, which is not to outshine what is in it.
    pub line_width_px: f32,
    pub edge_width_px: f32,
    /// Around a handle: on white paper there is nothing else to see of it.
    pub handle_line_width_px: f32,
    /// The side of a square handle, and across the round one that turns.
    pub size_px: f32,
    /// How near to its middle a handle is taken, by what points at it.
    pub reach: HandleReach,
    /// How far above the box the one is that turns it.
    pub turn_distance_px: f32,
}

/// A pen on a display is off by its thickness and hides what is under it, and a
/// finger more so.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandleReach {
    pub mouse_px: f32,
    pub pen_px: f32,
    pub touch_px: f32,
}

fn marching_ants(animations_enabled: bool) -> MarchingAntsTokens {
    MarchingAntsTokens {
        light: Rgba::opaque(WHITE),
        dark: Rgba::opaque(BLACK),
        width_px: 1.0,
        dash_px: 4.0,
        speed_px: if animations_enabled { 18.0 } else { 0.0 },
    }
}

fn corner_radius_px(preset: CornerRadius) -> f32 {
    match preset {
        CornerRadius::Circle => 9999.0,
        CornerRadius::Large => 14.0,
        CornerRadius::Medium => 8.0,
        CornerRadius::Small => 4.0,
        CornerRadius::Disabled => 0.0,
    }
}

fn border_width_px(preset: BorderWidth) -> f32 {
    match preset {
        BorderWidth::Disabled => 0.0,
        BorderWidth::Thin => 0.5,
        BorderWidth::Default => 1.0,
        BorderWidth::Thick => 2.0,
    }
}

fn shape_tokens(shape: &LookShape, settings: &ThemeSettings) -> ShapeTokens {
    let (controls, focus) = (&shape.controls, &shape.focus);
    ShapeTokens {
        corner_radius_px: corner_radius_px(settings.corner_radius.unwrap_or(shape.corner_radius)),
        border_width_px: border_width_px(settings.border_width.unwrap_or(shape.border_width)),
        check_size_px: controls.check_size.into(),
        check_corner_radius_px: settings
            .corner_radius
            .map_or(controls.check_corner_radius.into(), corner_radius_px),
        switch_width_px: controls.switch_width.into(),
        switch_height_px: controls.switch_height.into(),
        switch_knob_size_px: controls.switch_knob_size.into(),
        slider_track_height_px: controls.slider_track_height.into(),
        slider_knob_size_px: controls.slider_knob_size.into(),
        focus_ring_width_px: focus.width.into(),
        focus_ring_gap_px: focus.gap.into(),
        rubber_band_width_px: 1.0,
        rubber_band_edge_width_px: 1.0,
    }
}

/// This library's fixed spacing values (`ui/tokens.slint`'s `spacing-
/// small/medium/large`), scaled by `ui_scale`. Upstream `Units.qml`
/// instead derives spacing from `gridUnit = round(FontMetrics.height *
/// uiScale)` -- there's no Qt-free equivalent of `FontMetrics` available
/// here, so this is a deliberate simplification (a straight multiplier on
/// already-fixed values), not a port of the gridUnit formula itself.
#[derive(Debug, Clone, Copy)]
pub struct SpacingTokens {
    pub small_px: f32,
    pub medium_px: f32,
    pub large_px: f32,
}

const BASE_SPACING_SMALL_PX: f32 = 4.0;
const BASE_SPACING_MEDIUM_PX: f32 = 8.0;
const BASE_SPACING_LARGE_PX: f32 = 16.0;

fn animation_speed_multiplier(preset: AnimationSpeed) -> f32 {
    match preset {
        AnimationSpeed::Slow => 1.75,
        AnimationSpeed::Fast => 0.5,
        AnimationSpeed::Normal => 1.2,
    }
}

fn scaled_duration(base_ms: f32, multiplier: f32, enabled: bool) -> i32 {
    if enabled {
        (base_ms * multiplier).round() as i32
    } else {
        0
    }
}

/// Ported from `Units.qml`'s `veryShortDuration`/`shortDuration`/
/// `longDuration`/`veryLongDuration` -- all zero when `enabled` is false, a
/// `Behavior`/animation bound to any of these then applies its target
/// value immediately instead of animating, no per-call-site branching
/// needed.
#[derive(Debug, Clone, Copy)]
pub struct AnimationTokens {
    pub enabled: bool,
    pub very_short_ms: i32,
    pub short_ms: i32,
    pub long_ms: i32,
    pub very_long_ms: i32,
}

/// A theme resolved for one environment: the solid token values, the mode
/// they were resolved for, and the window material shown behind them.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedTheme {
    /// The colors as on an opaque window. Push [`presented`](Self::presented),
    /// which is these unless a window material is shown; adjust these.
    pub colors: ColorTokens,
    pub color_scheme: ColorScheme,
    /// The material shown behind the app's windows, or `None`.
    pub window_material: Option<WindowMaterial>,
    pub shape: ShapeTokens,
    pub marching_ants: MarchingAntsTokens,
    pub spacing: SpacingTokens,
    pub animation: AnimationTokens,
}

impl ResolvedTheme {
    /// The handles in the colors as they are, also after an app adjusted them.
    pub fn handles(&self) -> HandleTokens {
        HandleTokens {
            fill: Rgba::opaque(WHITE),
            line: self.colors.accent,
            edge: self.colors.rubber_band_edge,
            line_width_px: 1.0,
            edge_width_px: 1.0,
            handle_line_width_px: 2.0,
            size_px: 11.0,
            reach: HandleReach {
                mouse_px: 12.0,
                pen_px: 16.0,
                touch_px: 22.0,
            },
            turn_distance_px: 26.0,
        }
    }

    /// The colors to push: [`colors`](Self::colors) over the backdrop
    /// ([`ColorTokens::over_backdrop`]) when a window material is shown,
    /// else as they are. An app that adjusts colors adjusts `colors` first.
    pub fn presented(&self) -> ColorTokens {
        match self.window_material {
            Some(_) => self.colors.over_backdrop(),
            None => self.colors,
        }
    }
}

/// The least-alpha color that, composited over `ground`, gives `opaque` again
/// (to the nearest 8-bit step). Engine-agnostic: it does not need to know how
/// `opaque` was derived, only the ground it was blended against.
fn translucent_equivalent(opaque: Rgba, ground: RgbColor) -> Rgba {
    let channels = [
        (opaque.r, ground.r),
        (opaque.g, ground.g),
        (opaque.b, ground.b),
    ];
    let needed = |(c, g): (u8, u8)| -> f32 {
        let (c, g) = (c as f32, g as f32);
        if c > g {
            (c - g) / (255.0 - g)
        } else if c < g {
            (g - c) / g
        } else {
            0.0
        }
    };
    let alpha = channels.iter().copied().map(needed).fold(0.0_f32, f32::max);
    let a = (alpha * 255.0).ceil().clamp(0.0, 255.0) as u8;
    if a == 0 {
        return Rgba {
            r: ground.r,
            g: ground.g,
            b: ground.b,
            a: 0,
        };
    }
    let unblend = |(c, g): (u8, u8)| -> u8 {
        let (c, g) = (c as f32, g as f32);
        (g + (c - g) * 255.0 / a as f32).round().clamp(0.0, 255.0) as u8
    };
    Rgba {
        r: unblend(channels[0]),
        g: unblend(channels[1]),
        b: unblend(channels[2]),
        a,
    }
}

/// Every wash (not the text, nor the fills of controls) of `g` as its translucent equivalent over
/// `ground`, the solid color it was blended against.
fn translucent_washes(g: &mut GroundTokens, ground: RgbColor) {
    let t = |c: Rgba| translucent_equivalent(c, ground);
    g.border = t(g.border);
    g.divider = t(g.divider);
    g.hover = t(g.hover);
    g.selected = t(g.selected);
    g.accent_soft = t(g.accent_soft);
    g.accent_strong = t(g.accent_strong);
    g.border_hover = t(g.border_hover);
    g.destructive_soft = t(g.destructive_soft);
    g.destructive_border = t(g.destructive_border);
    g.success_soft = t(g.success_soft);
    g.success_border = t(g.success_border);
}

impl ColorTokens {
    /// These solid tokens over a window material:
    /// the window's ground becomes transparent, the in-window `layer` becomes
    /// the translucent equivalent of `surface` over `background`, and the
    /// washes drawn on the background and surface grounds become their
    /// translucent equivalents over the solid ground they were blended
    /// against -- so they look the same on an opaque `surface` (floating
    /// widgets) and adapt on the translucent `layer`. Text stays opaque: it is
    /// read, not layered, and its contrast was checked against the solid
    /// ground.
    ///
    /// [`ResolvedTheme::presented`] applies this when a material is shown. An
    /// app that adjusts the solid tokens itself adjusts
    /// [`ResolvedTheme::colors`] first, so the translucent tokens are derived
    /// from the colors it actually shows.
    pub fn over_backdrop(mut self) -> Self {
        let rgb = |c: Rgba| RgbColor::new(c.r, c.g, c.b);
        let (background, surface) = (rgb(self.background), rgb(self.surface));
        self.window_background = Rgba {
            a: 0,
            ..self.background
        };
        self.layer = translucent_equivalent(self.surface, background);
        translucent_washes(&mut self.on_background, background);
        translucent_washes(&mut self.on_surface, surface);
        self
    }
}

/// Resolves what the user chose (`settings`) for where the app runs (`env`)
/// into concrete token values. Pure: the same inputs always give the same
/// tokens, cheap enough to call again on every change.
pub fn resolve(settings: &ThemeSettings, env: &Environment) -> ResolvedTheme {
    let look = resolve_look(&settings.look, settings.accent, env);

    let wanted = match settings.window_material {
        MaterialChoice::FromLook => look.material,
        MaterialChoice::None => None,
        MaterialChoice::Use(material) => Some(material),
    };
    let window_material = wanted.filter(|material| env.materials.supports(*material));

    let multiplier = animation_speed_multiplier(settings.animation_speed);
    let duration = |base_ms: f32| scaled_duration(base_ms, multiplier, settings.animations_enabled);

    ResolvedTheme {
        colors: ColorTokens {
            focus_ring: match look.shape.focus.color {
                FocusColor::Text => look.colors.text_primary,
                FocusColor::Accent => look.colors.accent,
            },
            ..look.colors
        },
        color_scheme: look.color_scheme,
        window_material,
        shape: shape_tokens(&look.shape, settings),
        marching_ants: marching_ants(settings.animations_enabled),
        spacing: SpacingTokens {
            small_px: BASE_SPACING_SMALL_PX * settings.ui_scale,
            medium_px: BASE_SPACING_MEDIUM_PX * settings.ui_scale,
            large_px: BASE_SPACING_LARGE_PX * settings.ui_scale,
        },
        animation: AnimationTokens {
            enabled: settings.animations_enabled,
            very_short_ms: duration(50.0),
            short_ms: duration(150.0),
            long_ms: duration(300.0),
            very_long_ms: duration(500.0),
        },
    }
}

/// What a look contributes: its solid colors (with the accent axis applied),
/// whether they are light or dark, its shape and its preferred window material.
struct ResolvedLook {
    colors: ColorTokens,
    color_scheme: ColorScheme,
    shape: LookShape,
    material: Option<WindowMaterial>,
}

fn resolve_look(look: &Look, accent: Accent, env: &Environment) -> ResolvedLook {
    match look {
        Look::System => resolve_system(accent, env),
        Look::Fixed(coloring) => resolve_coloring(coloring, accent, env),
        Look::LightDark { light, dark } => {
            let coloring = match env.system.color_scheme {
                ColorScheme::Light => light,
                ColorScheme::Dark => dark,
            };
            resolve_coloring(coloring, accent, env)
        }
    }
}

/// What the system shows now. On Linux that is the palette the desktop
/// publishes, light or dark as it was written, even when the portal's
/// preference says otherwise: the two are set by different programs and can
/// disagree. Linux desktops that publish none, and platforms without a design
/// of their own, show Origiri's ([`Environment::has_own_colors`]).
fn resolve_system(accent: Accent, env: &Environment) -> ResolvedLook {
    let color_scheme = env.system.color_scheme;
    match (env.platform, env.system.desktop_palette) {
        (Platform::Windows, _) => resolve_scheme(presets::fluent(color_scheme), accent, env),
        (Platform::MacOS, _) => resolve_scheme(presets::cupertino(color_scheme), accent, env),
        (Platform::Linux, Some(desktop)) => {
            let own = desktop
                .accent
                .unwrap_or(presets::origiri(desktop.color_scheme).info().default_accent);
            ResolvedLook {
                colors: resolve_colors(desktop.palette, accent_color(accent, env, own)),
                color_scheme: desktop.color_scheme,
                shape: presets::ORIGIRI_SHAPE,
                material: None,
            }
        }
        (Platform::Linux | Platform::Other, _) => {
            resolve_scheme(presets::origiri(color_scheme), accent, env)
        }
    }
}

fn resolve_coloring(coloring: &Coloring, accent: Accent, env: &Environment) -> ResolvedLook {
    match coloring {
        Coloring::Scheme(variant) => resolve_scheme(*variant, accent, env),
        Coloring::Material(material) => {
            // A Material palette is generated from its seed, so the accent
            // axis chooses the seed.
            let look = MaterialLook {
                seed: accent_color(accent, env, material.seed),
                ..material.clone()
            };
            ResolvedLook {
                colors: palette::material::resolve_material_colors(&look, ground_tokens),
                color_scheme: look.color_scheme,
                shape: presets::ORIGIRI_SHAPE,
                material: None,
            }
        }
    }
}

fn resolve_scheme(variant: SchemeVariant, accent: Accent, env: &Environment) -> ResolvedLook {
    let info = variant.info();
    ResolvedLook {
        colors: resolve_colors(info.preset, accent_color(accent, env, info.default_accent)),
        color_scheme: info.color_scheme,
        shape: variant.scheme().shape,
        material: variant.scheme().material,
    }
}

/// The accent the accent axis picks, given the look's own (`look_accent`).
fn accent_color(accent: Accent, env: &Environment, look_accent: RgbColor) -> RgbColor {
    match accent {
        Accent::Look => look_accent,
        Accent::System => env.system.accent.unwrap_or(look_accent),
        Accent::Custom(color) => color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::{DesktopPalette, MaterialSupport, SystemAppearance};
    use crate::palette::material::MaterialVariant;

    fn with_look(look: Look) -> ThemeSettings {
        ThemeSettings {
            look,
            ..ThemeSettings::default()
        }
    }

    fn fixed(coloring: impl Into<Coloring>) -> ThemeSettings {
        with_look(Look::Fixed(coloring.into()))
    }

    fn origiri_dark() -> ThemeSettings {
        fixed(presets::origiri(ColorScheme::Dark))
    }

    fn material(look: MaterialLook) -> ThemeSettings {
        with_look(Look::Fixed(Coloring::Material(look)))
    }

    fn on(platform: Platform) -> Environment {
        Environment {
            platform,
            ..Environment::default()
        }
    }

    fn every_variant() -> Vec<ThemeSettings> {
        SchemeVariant::all().map(fixed).collect()
    }

    /// Every scheme variant plus a light and a dark Material look.
    fn every_look() -> Vec<ThemeSettings> {
        let mut all = every_variant();
        for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
            all.push(material(MaterialLook {
                color_scheme,
                ..MaterialLook::default()
            }));
        }
        all
    }

    /// Every color under its path in `ui/tokens.slint`'s `Tokens`: a color
    /// property (`text-primary`) or a field of a ground's `GroundColors`
    /// property (`on-surface.hover`).
    fn slint_properties(c: &ColorTokens) -> Vec<(String, Rgba)> {
        let mut out: Vec<(String, Rgba)> = vec![
            ("background".into(), c.background),
            ("window-background".into(), c.window_background),
            ("surface".into(), c.surface),
            ("surface-raised".into(), c.surface_raised),
            ("overlay".into(), c.overlay),
            ("layer".into(), c.layer),
            ("accent".into(), c.accent),
            ("text-on-accent".into(), c.text_on_accent),
            ("text-on-destructive".into(), c.text_on_destructive),
            ("text-primary".into(), c.text_primary),
            ("focus-ring".into(), c.focus_ring),
            ("rubber-band-fill".into(), c.rubber_band_fill),
            ("rubber-band-edge".into(), c.rubber_band_edge),
            ("destructive".into(), c.destructive),
            ("accent-hover".into(), c.accent_hover),
            ("accent-pressed".into(), c.accent_pressed),
            ("destructive-hover".into(), c.destructive_hover),
            ("destructive-pressed".into(), c.destructive_pressed),
            ("success".into(), c.success),
            ("warning".into(), c.warning),
        ];
        for (ground, g) in [
            ("on-background", &c.on_background),
            ("on-surface", &c.on_surface),
            ("on-raised", &c.on_raised),
            ("on-overlay", &c.on_overlay),
        ] {
            for (name, color) in [
                ("border", g.border),
                ("border-hover", g.border_hover),
                ("divider", g.divider),
                ("hover", g.hover),
                ("selected", g.selected),
                ("text-secondary", g.text_secondary),
                ("text-disabled", g.text_disabled),
                ("accent-soft", g.accent_soft),
                ("accent-strong", g.accent_strong),
                ("destructive-soft", g.destructive_soft),
                ("destructive-border", g.destructive_border),
                ("success-soft", g.success_soft),
                ("success-border", g.success_border),
                ("value", g.value),
                ("value-hover", g.value_hover),
                ("value-on", g.value_on),
                ("value-on-hover", g.value_on_hover),
                ("value-on-text", g.value_on_text),
                ("action", g.action),
                ("action-hover", g.action_hover),
                ("entry", g.entry),
            ] {
                out.push((format!("{ground}.{name}"), color));
            }
        }
        out
    }

    #[test]
    fn corner_radius_presets() {
        assert_eq!(corner_radius_px(CornerRadius::Circle), 9999.0);
        assert_eq!(corner_radius_px(CornerRadius::Large), 14.0);
        assert_eq!(corner_radius_px(CornerRadius::Medium), 8.0);
        assert_eq!(corner_radius_px(CornerRadius::Small), 4.0);
        assert_eq!(corner_radius_px(CornerRadius::Disabled), 0.0);
    }

    #[test]
    fn border_width_presets() {
        assert_eq!(border_width_px(BorderWidth::Disabled), 0.0);
        assert_eq!(border_width_px(BorderWidth::Thin), 0.5);
        assert_eq!(border_width_px(BorderWidth::Default), 1.0);
        assert_eq!(border_width_px(BorderWidth::Thick), 2.0);
    }

    #[test]
    fn animations_disabled_zeroes_every_duration() {
        assert_eq!(scaled_duration(50.0, 1.75, false), 0);
        assert_eq!(scaled_duration(500.0, 0.5, false), 0);
    }

    #[test]
    fn animation_speed_scales_base_durations() {
        let at = |speed, base| scaled_duration(base, animation_speed_multiplier(speed), true);
        assert_eq!(at(AnimationSpeed::Slow, 50.0), 88);
        assert_eq!(at(AnimationSpeed::Fast, 500.0), 250);
        assert_eq!(at(AnimationSpeed::Normal, 300.0), 360);
    }

    #[test]
    fn opaque_blend_mixes_linearly_in_8_bit() {
        let white = RgbColor::new(255, 255, 255);
        let black = RgbColor::new(0, 0, 0);
        assert_eq!(
            opaque_blend(white, black, 0.5),
            RgbColor::new(128, 128, 128)
        );
    }

    #[test]
    fn ui_scale_scales_spacing_only() {
        let settings = ThemeSettings {
            ui_scale: 2.0,
            ..ThemeSettings::default()
        };
        let theme = resolve(&settings, &Environment::default());
        assert_eq!(theme.spacing.small_px, 8.0);
        assert_eq!(theme.spacing.medium_px, 16.0);
        assert_eq!(theme.spacing.large_px, 32.0);
        assert_eq!(
            theme.shape.corner_radius_px, 4.0,
            "shape is unaffected by ui_scale"
        );
    }

    #[test]
    fn a_light_and_dark_look_follows_the_system() {
        let variant = |id| Coloring::from(SchemeVariant::from_id(id).unwrap());
        // Of two schemes: neither has to have the other half.
        let look = with_look(Look::LightDark {
            light: variant("flexoki/light"),
            dark: variant("origiri/rice-card"),
        });
        let mut env = Environment::default();
        for (reported, id) in [
            (ColorScheme::Light, "flexoki/light"),
            (ColorScheme::Dark, "origiri/rice-card"),
        ] {
            env.system.color_scheme = reported;
            let theme = resolve(&look, &env);
            assert_eq!(theme.color_scheme, reported);
            assert_eq!(
                theme.colors,
                resolve(&with_look(Look::Fixed(variant(id))), &env).colors
            );
        }
    }

    #[test]
    fn a_fixed_look_ignores_the_system() {
        let mocha = SchemeVariant::from_id("catppuccin/mocha").unwrap();
        let mut env = on(Platform::Windows);
        for reported in [ColorScheme::Light, ColorScheme::Dark] {
            env.system.color_scheme = reported;
            let theme = resolve(&fixed(mocha), &env);
            assert_eq!(theme.color_scheme, ColorScheme::Dark);
            assert_eq!(
                theme.colors.background,
                Rgba::opaque(mocha.info().preset.base)
            );
            assert_eq!(
                theme.colors.accent,
                Rgba::opaque(mocha.info().default_accent)
            );
        }
    }

    #[test]
    fn the_accent_axis_picks_the_accent() {
        let reported = RgbColor::new(0x11, 0x22, 0x33);
        let custom = RgbColor::new(0x44, 0x55, 0x66);
        let mut env = Environment::default();
        env.system.accent = Some(reported);
        let with = |accent| {
            let settings = ThemeSettings {
                accent,
                ..origiri_dark()
            };
            resolve(&settings, &env).colors.accent
        };
        assert_eq!(with(Accent::Look), Rgba::opaque(palette::DEFAULT_ACCENT));
        assert_eq!(with(Accent::System), Rgba::opaque(reported));
        assert_eq!(with(Accent::Custom(custom)), Rgba::opaque(custom));

        env.system.accent = None;
        let settings = ThemeSettings {
            accent: Accent::System,
            ..origiri_dark()
        };
        assert_eq!(
            resolve(&settings, &env).colors.accent,
            Rgba::opaque(palette::DEFAULT_ACCENT),
            "the look's own accent when the OS reports none"
        );
    }

    #[test]
    fn a_material_look_takes_the_accent_as_its_seed() {
        let seed = RgbColor::new(0x42, 0x85, 0xf4);
        let custom = ThemeSettings {
            accent: Accent::Custom(seed),
            ..material(MaterialLook::default())
        };
        let seeded = material(MaterialLook {
            seed,
            ..MaterialLook::default()
        });
        let env = Environment::default();
        assert_eq!(resolve(&custom, &env).colors, resolve(&seeded, &env).colors);
    }

    #[test]
    fn every_material_variant_resolves_opaque_m3_roles() {
        for variant in [
            MaterialVariant::TonalSpot,
            MaterialVariant::Vivid,
            MaterialVariant::Expressive,
            MaterialVariant::FruitSalad,
            MaterialVariant::Rainbow,
            MaterialVariant::Spritz,
            MaterialVariant::Monochrome,
            MaterialVariant::Content,
        ] {
            let look = material(MaterialLook {
                seed: RgbColor::new(0x42, 0x85, 0xf4),
                variant,
                ..MaterialLook::default()
            });
            let c = resolve(&look, &Environment::default()).colors;
            for role in [
                c.primary,
                c.on_primary,
                c.primary_container,
                c.secondary,
                c.tertiary,
                c.surface_container_lowest,
                c.surface_container_high,
                c.outline,
            ] {
                assert_eq!(role.a, 255, "{variant:?}");
            }
        }
    }

    #[test]
    fn the_system_look_is_the_platform_s_in_the_system_s_mode() {
        for (platform, of, own) in [
            (Platform::Windows, presets::fluent as fn(_) -> _, true),
            (Platform::MacOS, presets::cupertino, true),
            (Platform::Linux, presets::origiri, false),
            (Platform::Other, presets::origiri, false),
        ] {
            for reported in [ColorScheme::Light, ColorScheme::Dark] {
                let mut env = on(platform);
                env.system.color_scheme = reported;
                assert_eq!(env.has_own_colors(), own, "{platform:?}");
                let (theme, want) = (
                    resolve(&with_look(Look::System), &env),
                    resolve(&fixed(of(reported)), &env),
                );
                assert_eq!(theme.colors, want.colors, "{platform:?}");
                assert_eq!(theme.color_scheme, reported);
                assert_eq!(theme.shape, want.shape);
            }
        }
    }

    #[test]
    fn the_system_look_on_linux_is_the_desktop_s_palette() {
        let accent = RgbColor::new(0x3d, 0xae, 0xe9);
        let base = RgbColor::new(12, 12, 12);
        let mut env = on(Platform::Linux);
        env.system.color_scheme = ColorScheme::Light; // the portal disagrees
        env.system.desktop_palette = Some(DesktopPalette {
            color_scheme: ColorScheme::Dark,
            palette: palette::PalettePreset {
                base,
                ..palette::DARK_PRESET
            },
            accent: Some(accent),
        });
        assert!(env.has_own_colors());
        let theme = resolve(&with_look(Look::System), &env);
        assert_eq!(theme.colors.background, Rgba::opaque(base));
        assert_eq!(theme.colors.accent, Rgba::opaque(accent));
        assert_eq!(theme.color_scheme, ColorScheme::Dark);

        // A look with a coloring for either follows the reported preference.
        let own = resolve(&ThemeSettings::default(), &env);
        assert_eq!(own.color_scheme, ColorScheme::Light);
    }

    #[test]
    fn a_window_material_is_shown_only_where_supported() {
        let system = with_look(Look::System);
        let unsupported = on(Platform::Windows);
        assert_eq!(resolve(&system, &unsupported).window_material, None);

        let supported = Environment {
            materials: MaterialSupport::NONE.with(WindowMaterial::Mica),
            ..on(Platform::Windows)
        };
        assert_eq!(
            resolve(&system, &supported).window_material,
            Some(WindowMaterial::Mica)
        );

        let none = ThemeSettings {
            window_material: MaterialChoice::None,
            ..system.clone()
        };
        assert_eq!(resolve(&none, &supported).window_material, None);

        let acrylic = ThemeSettings {
            window_material: MaterialChoice::Use(WindowMaterial::Acrylic),
            ..system
        };
        assert_eq!(resolve(&acrylic, &supported).window_material, None);
        let all = Environment {
            materials: MaterialSupport::ALL,
            ..on(Platform::Windows)
        };
        assert_eq!(
            resolve(&acrylic, &all).window_material,
            Some(WindowMaterial::Acrylic)
        );
    }

    #[test]
    fn shape_overrides_replace_the_look_shape() {
        let settings = ThemeSettings {
            corner_radius: Some(CornerRadius::Large),
            border_width: Some(BorderWidth::Thick),
            ..with_look(Look::System)
        };
        let theme = resolve(&settings, &on(Platform::MacOS));
        assert_eq!(theme.shape.corner_radius_px, 14.0);
        assert_eq!(theme.shape.border_width_px, 2.0);
    }

    #[test]
    fn a_chosen_corner_radius_is_the_check_s_too() {
        let look = fixed(presets::cupertino(ColorScheme::Light));
        let of = |settings: &ThemeSettings| resolve(settings, &Environment::default()).shape;
        assert_eq!(of(&look).check_corner_radius_px, 3.0);
        let chosen = ThemeSettings {
            corner_radius: Some(CornerRadius::Disabled),
            ..look
        };
        assert_eq!(of(&chosen).check_corner_radius_px, 0.0);
    }

    #[test]
    fn the_focus_ring_is_in_the_color_the_look_names() {
        for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
            let of =
                |variant: SchemeVariant| resolve(&fixed(variant), &Environment::default()).colors;
            let origiri = of(presets::origiri(color_scheme));
            assert_eq!(origiri.focus_ring, origiri.text_primary);
            let cupertino = of(presets::cupertino(color_scheme));
            assert_eq!(cupertino.focus_ring, cupertino.accent);
        }
    }

    #[test]
    fn every_solid_token_is_opaque() {
        for settings in every_look() {
            let c = resolve(&settings, &Environment::default()).colors;
            for (path, color) in slint_properties(&c) {
                // It lies over things of any color.
                if path.starts_with("rubber-band") {
                    continue;
                }
                assert_eq!(color.a, 255, "{path} in {settings:?}");
            }
        }
    }

    fn over(top: Rgba, ground: Rgba) -> [u8; 3] {
        let a = top.a as f32 / 255.0;
        let mix = |f: u8, b: u8| (f as f32 * a + b as f32 * (1.0 - a)).round() as u8;
        [
            mix(top.r, ground.r),
            mix(top.g, ground.g),
            mix(top.b, ground.b),
        ]
    }

    fn presented_over_mica(settings: &ThemeSettings) -> (ColorTokens, ColorTokens) {
        let env = Environment {
            materials: MaterialSupport::ALL,
            ..Environment::default()
        };
        let settings = ThemeSettings {
            window_material: MaterialChoice::Use(WindowMaterial::Mica),
            ..settings.clone()
        };
        let theme = resolve(&settings, &env);
        assert_eq!(theme.window_material, Some(WindowMaterial::Mica));
        (theme.colors, theme.presented())
    }

    #[test]
    fn presented_washes_blend_back_to_the_solid_tokens_over_their_ground() {
        for settings in every_look() {
            let (solid, shown) = presented_over_mica(&settings);
            for (ground, s, b) in [
                (solid.background, solid.on_background, shown.on_background),
                (solid.surface, solid.on_surface, shown.on_surface),
            ] {
                for (name, s, b) in [
                    ("border", s.border, b.border),
                    ("divider", s.divider, b.divider),
                    ("hover", s.hover, b.hover),
                    ("selected", s.selected, b.selected),
                    ("accent_soft", s.accent_soft, b.accent_soft),
                    ("accent_strong", s.accent_strong, b.accent_strong),
                    ("border_hover", s.border_hover, b.border_hover),
                    ("destructive_soft", s.destructive_soft, b.destructive_soft),
                    (
                        "destructive_border",
                        s.destructive_border,
                        b.destructive_border,
                    ),
                    ("success_soft", s.success_soft, b.success_soft),
                    ("success_border", s.success_border, b.success_border),
                ] {
                    let got = over(b, ground);
                    for (g, w) in got.into_iter().zip([s.r, s.g, s.b]) {
                        assert!(
                            g.abs_diff(w) <= 1,
                            "{name} in {settings:?}: {b:?} over ground = {got:?}, want {s:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn presented_changes_only_the_window_ground_and_its_washes() {
        for settings in every_look() {
            let (solid, shown) = presented_over_mica(&settings);
            assert_eq!(solid.window_background, solid.background);
            assert_eq!(shown.window_background.a, 0);
            assert_eq!(shown.background, solid.background);
            assert_eq!(
                shown.on_background.text_secondary,
                solid.on_background.text_secondary
            );
            assert_eq!(
                shown.on_background.text_disabled,
                solid.on_background.text_disabled
            );
            assert_eq!(shown.text_primary, solid.text_primary);
            assert_eq!(
                shown.on_surface.text_secondary,
                solid.on_surface.text_secondary
            );
            assert_eq!(
                shown.on_surface.text_disabled,
                solid.on_surface.text_disabled
            );
            assert_eq!(shown.surface, solid.surface);
            assert_eq!(shown.surface_raised, solid.surface_raised);
            assert_eq!(shown.on_raised, solid.on_raised);
            assert_eq!(shown.overlay, solid.overlay);
            assert_eq!(shown.on_overlay, solid.on_overlay);
            assert_eq!(solid.layer, solid.surface);
            let layer = over(shown.layer, solid.background);
            for (g, w) in layer
                .into_iter()
                .zip([solid.surface.r, solid.surface.g, solid.surface.b])
            {
                assert!(g.abs_diff(w) <= 1, "layer in {settings:?}");
            }
        }
    }

    #[test]
    fn presented_is_the_solid_colors_without_a_material() {
        let theme = resolve(&ThemeSettings::default(), &Environment::default());
        assert_eq!(theme.window_material, None);
        assert_eq!(theme.presented(), theme.colors);
    }

    #[test]
    fn translucent_equivalent_of_the_ground_itself_is_fully_transparent() {
        let ground = RgbColor::new(10, 20, 30);
        assert_eq!(translucent_equivalent(Rgba::opaque(ground), ground).a, 0);
    }

    #[test]
    fn quiet_text_stays_readable_on_every_ground_of_every_variant() {
        let rgb = |t: Rgba| RgbColor::new(t.r, t.g, t.b);
        for settings in every_variant() {
            let c = resolve(&settings, &Environment::default()).colors;
            for (name, ground, g) in [
                ("background", c.background, c.on_background),
                ("surface", c.surface, c.on_surface),
                ("raised", c.surface_raised, c.on_raised),
                ("overlay", c.overlay, c.on_overlay),
            ] {
                // On the ground itself the floors are absolute; under the
                // pointer or when selected they are as high as the body text
                // itself reaches there (the accent wash can leave even that
                // short of them).
                for (over, backing, strict) in [
                    ("", rgb(ground), true),
                    (" hovered", rgb(g.hover), false),
                    (" selected", rgb(g.selected), false),
                    (" a value on", rgb(g.value), false),
                ] {
                    let cap = contrast_ratio(rgb(c.text_primary), backing);
                    let floor = |min: f32| if strict { min } else { min.min(cap) - 0.05 };
                    let s = contrast_ratio(rgb(g.text_secondary), backing);
                    let d = contrast_ratio(rgb(g.text_disabled), backing);
                    assert!(
                        s >= floor(TEXT_SECONDARY_MIN_CONTRAST),
                        "secondary on{over} {name}: {s} in {settings:?}"
                    );
                    assert!(
                        d >= floor(TEXT_DISABLED_MIN_CONTRAST),
                        "disabled on{over} {name}: {d} in {settings:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn controls_are_told_apart_by_their_fill_on_every_ground_of_every_variant() {
        let rgb = |t: Rgba| RgbColor::new(t.r, t.g, t.b);
        for variant in SchemeVariant::all() {
            let settings = fixed(variant);
            let made_for = variant.info().preset.control_ground;
            let c = resolve(&settings, &Environment::default()).colors;
            for (name, ground, g) in [
                ("background", c.background, c.on_background),
                ("surface", c.surface, c.on_surface),
                ("raised", c.surface_raised, c.on_raised),
                ("overlay", c.overlay, c.on_overlay),
            ] {
                let ground = made_for.unwrap_or(rgb(ground));
                let (value, action) = (rgb(g.value), rgb(g.action));
                let lum = palette::relative_luminance;
                let to_text = lum(rgb(g.text_secondary)) > lum(ground);
                let what = format!("{name} in {settings:?}");
                // One on each side of the ground, clearly apart.
                assert_eq!(lum(value) > lum(ground), to_text, "value on {what}");
                let away = lum(action) == lum(ground) || (lum(action) < lum(ground)) == to_text;
                assert!(away, "action on {what}");
                assert!(
                    contrast_ratio(value, action) >= 1.15,
                    "{what}: {value:?} {action:?}"
                );
                // What is typed into is the furthest from the text.
                let (entry, text) = (rgb(g.entry), rgb(c.text_primary));
                assert!(
                    contrast_ratio(entry, text) >= contrast_ratio(action, text) - 0.01,
                    "entry on {what}"
                );
            }
        }
    }

    #[test]
    fn what_is_on_is_a_quiet_accent_clearly_apart_from_what_is_off() {
        let rgb = |t: Rgba| RgbColor::new(t.r, t.g, t.b);
        for settings in every_variant() {
            let c = resolve(&settings, &Environment::default()).colors;
            for g in [c.on_background, c.on_surface, c.on_raised, c.on_overlay] {
                let on = rgb(g.value_on);
                let apart = palette::oklab_distance(on, rgb(g.value)) >= ON_MIN_DISTANCE;
                let text = contrast_ratio(rgb(g.value_on_text), on);
                let readable = text >= TEXT_SECONDARY_MIN_CONTRAST;
                // The accent itself is as far as it goes.
                let whole = g.value_on == c.accent;
                assert!(
                    (apart && readable) || whole,
                    "{on:?} ({text}) in {settings:?}"
                );
            }
        }
    }

    #[test]
    fn the_fills_of_blender_dark_are_blenders() {
        let settings = fixed(SchemeVariant::from_id("blender/dark").unwrap());
        let c = resolve(&settings, &Environment::default()).colors;
        // Its default theme, wherever they are: numbers and toggles 54, menus 28, text fields 1d.
        for g in [c.on_background, c.on_surface, c.on_raised, c.on_overlay] {
            for (ours, theirs) in [(g.value, 0x54_u8), (g.action, 0x28), (g.entry, 0x1d)] {
                assert!(ours.r.abs_diff(theirs) <= 4, "{ours:?} is not {theirs:#x}");
            }
        }
    }

    /// The Origiri dark look, which `ui/tokens.slint`'s literal defaults are.
    fn tokens_slint_theme() -> ColorTokens {
        resolve(&origiri_dark(), &Environment::default()).colors
    }

    /// `ui/tokens.slint`'s literal defaults are the Origiri dark look
    /// resolved; this fails (and prints the lines to paste) when they drift.
    #[test]
    fn tokens_slint_defaults_match_the_origiri_dark_look() {
        let slint = include_str!("../../origiri/ui/tokens.slint");
        // `name` is a color property, `set.field` a field of a
        // `GroundColors` property (declared one field per line).
        let declared = |path: &str| -> Option<String> {
            let value = |l: &str, prefix: &str, end: char| {
                l.trim()
                    .strip_prefix(prefix)
                    .map(|v| v.trim_end_matches(end).to_string())
            };
            match path.split_once('.') {
                None => {
                    let prefix = format!("in-out property <color> {path}: ");
                    slint.lines().find_map(|l| value(l, &prefix, ';'))
                }
                Some((set, field)) => {
                    let start = format!("in-out property <GroundColors> {set}: {{");
                    let prefix = format!("{field}: ");
                    slint
                        .lines()
                        .skip_while(|l| l.trim() != start)
                        .skip(1)
                        .take_while(|l| l.trim() != "};")
                        .find_map(|l| value(l, &prefix, ','))
                }
            }
        };
        let mut wrong = Vec::new();
        for (path, c) in slint_properties(&tokens_slint_theme()) {
            let mut want = format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
            if c.a != 0xff {
                want += &format!("{:02x}", c.a);
            }
            if declared(&path).as_deref() != Some(want.as_str()) {
                wrong.push(format!("    {path}: {want}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "tokens.slint is out of date:\n{}",
            wrong.join("\n")
        );
    }

    /// The same for the shape.
    #[test]
    fn tokens_slint_shape_defaults_match_origiri_s() {
        let slint = include_str!("../../origiri/ui/tokens.slint");
        let s = resolve(&origiri_dark(), &Environment::default()).shape;
        for (name, px) in [
            ("corner-radius", s.corner_radius_px),
            ("border-width", s.border_width_px),
            ("check-size", s.check_size_px),
            ("check-corner-radius", s.check_corner_radius_px),
            ("switch-width", s.switch_width_px),
            ("switch-height", s.switch_height_px),
            ("switch-knob-size", s.switch_knob_size_px),
            ("slider-track-height", s.slider_track_height_px),
            ("slider-knob-size", s.slider_knob_size_px),
            ("focus-ring-width", s.focus_ring_width_px),
            ("focus-ring-gap", s.focus_ring_gap_px),
            ("rubber-band-width", s.rubber_band_width_px),
            ("rubber-band-edge-width", s.rubber_band_edge_width_px),
        ] {
            let line = format!("in-out property <length> {name}: {px}px;");
            assert!(slint.lines().any(|l| l.trim() == line), "missing: {line}");
        }
    }

    #[test]
    fn a_band_is_seen_on_every_ground_and_its_edge_on_its_line() {
        let rgb = |t: Rgba| RgbColor::new(t.r, t.g, t.b);
        for settings in every_look() {
            let theme = resolve(&settings, &Environment::default());
            let c = theme.colors;
            let [r, g, b] = over(c.rubber_band_edge, c.accent);
            let edge = contrast_ratio(RgbColor::new(r, g, b), rgb(c.accent));
            assert!(edge >= 1.5, "{edge} in {settings:?}");
            assert_eq!(rgb(c.rubber_band_fill), rgb(c.accent));
            assert!(c.rubber_band_fill.a < 0x40);
        }
    }

    #[test]
    fn the_ants_stand_still_without_animations() {
        let ants = |animations_enabled| {
            let settings = ThemeSettings {
                animations_enabled,
                ..origiri_dark()
            };
            resolve(&settings, &Environment::default()).marching_ants
        };
        assert!(ants(true).speed_px > 0.0);
        assert_eq!(ants(false).speed_px, 0.0);
        assert_eq!(ants(false).width_px, ants(true).width_px);
    }

    /// Same check for `origiri-mobile`'s `ThemeColors` global -- its roles
    /// are a named subset of `ColorTokens` / `GroundTokens` (see
    /// `origiri_mobile::push_mobile_color_tokens!`'s field list, which this
    /// mirrors).
    #[test]
    fn mobile_theme_colors_defaults_match_the_origiri_dark_look() {
        let slint = include_str!("../../origiri-mobile/ui/tokens.slint");
        let declared = |name: &str| -> Option<String> {
            let prefix = format!("in-out property <color> {name}: ");
            slint.lines().find_map(|l| {
                l.trim()
                    .strip_prefix(&prefix)
                    .map(|v| v.trim_end_matches(';').to_string())
            })
        };
        let c = tokens_slint_theme();
        let mapping: [(&str, Rgba); 33] = [
            ("foreground", c.text_primary),
            ("danger", c.destructive),
            ("success", c.success),
            ("warning", c.warning),
            ("separator", c.on_background.divider),
            ("muted", c.on_background.text_secondary),
            ("page-background", c.background),
            ("surface", c.surface),
            ("surface-elevated", c.surface_raised),
            ("card-border", c.on_raised.border),
            ("primary", c.primary),
            ("on-primary", c.on_primary),
            ("primary-container", c.primary_container),
            ("on-primary-container", c.on_primary_container),
            ("secondary", c.secondary),
            ("on-secondary", c.on_secondary),
            ("secondary-container", c.secondary_container),
            ("on-secondary-container", c.on_secondary_container),
            ("tertiary", c.tertiary),
            ("on-tertiary", c.on_tertiary),
            ("tertiary-container", c.tertiary_container),
            ("on-tertiary-container", c.on_tertiary_container),
            ("error", c.error),
            ("on-error", c.on_error),
            ("error-container", c.error_container),
            ("on-error-container", c.on_error_container),
            ("surface-container-lowest", c.surface_container_lowest),
            ("surface-container-low", c.surface_container_low),
            ("surface-container", c.surface_container),
            ("surface-container-high", c.surface_container_high),
            ("surface-container-highest", c.surface_container_highest),
            ("outline", c.outline),
            ("outline-variant", c.outline_variant),
        ];
        let mut wrong = Vec::new();
        for (name, color) in mapping {
            let want = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
            if declared(name).as_deref() != Some(want.as_str()) {
                wrong.push(format!("    in-out property <color> {name}: {want};"));
            }
        }
        assert!(
            wrong.is_empty(),
            "origiri-mobile's ui/tokens.slint ThemeColors is out of date:\n{}",
            wrong.join("\n")
        );
    }

    #[test]
    fn the_default_system_appearance_reports_nothing() {
        let system = SystemAppearance::default();
        assert_eq!(system.color_scheme, ColorScheme::Light);
        assert_eq!(system.accent, None);
        assert_eq!(system.desktop_palette, None);
    }
}
