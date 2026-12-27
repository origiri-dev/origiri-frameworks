//! Material Design 3 (M3) Dynamic Color calculation using Material Color Utilities.

use mcu_dynamiccolor::{
    ColorSpecDelegate, ColorSpecDelegateImpl2021, ColorSpecDelegateImpl2025, DynamicColor,
    DynamicScheme, DynamicSchemeOptions, Platform, SpecVersion, Variant,
};
use mcu_hct::Hct;

use crate::environment::ColorScheme;
use crate::palette::RgbColor;
use crate::tokens::{ColorTokens, GroundTokens, Rgba};

/// The Material Design 3 scheme style / variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialVariant {
    #[default]
    TonalSpot,
    Vivid,
    Expressive,
    FruitSalad,
    Rainbow,
    Spritz,
    Monochrome,
    Content,
}

/// The Material Design 3 color specification version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialSpecVersion {
    /// Original Material 3 (2021) tonal specification.
    Spec2021,
    /// Material 3 Expressive (2025) specification with enhanced chroma multipliers
    /// and variant-aware surface tones.
    #[default]
    Spec2025,
}

/// A Material look: everything that generates its palette.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialLook {
    pub seed: RgbColor,
    /// Whether its colors are light or dark.
    pub color_scheme: ColorScheme,
    pub variant: MaterialVariant,
    /// Contrast level: -1.0 (reduced), 0.0 (standard default), 0.5 (medium), 1.0 (high).
    pub contrast: f64,
    pub spec_version: MaterialSpecVersion,
}

impl Default for MaterialLook {
    fn default() -> Self {
        Self {
            seed: RgbColor::new(0x67, 0x50, 0xa4), // M3 baseline purple
            color_scheme: ColorScheme::Light,
            variant: MaterialVariant::TonalSpot,
            contrast: 0.0,
            spec_version: MaterialSpecVersion::default(),
        }
    }
}

pub fn create_dynamic_scheme(
    hct: Hct,
    variant: MaterialVariant,
    is_dark: bool,
    contrast: f64,
    spec_version: MaterialSpecVersion,
) -> DynamicScheme {
    let mcu_variant = match variant {
        MaterialVariant::TonalSpot => Variant::TonalSpot,
        MaterialVariant::Vivid => Variant::Vibrant,
        MaterialVariant::Expressive => Variant::Expressive,
        MaterialVariant::FruitSalad => Variant::FruitSalad,
        MaterialVariant::Rainbow => Variant::Rainbow,
        MaterialVariant::Spritz => Variant::Neutral,
        MaterialVariant::Monochrome => Variant::Monochrome,
        MaterialVariant::Content => Variant::Content,
    };
    let mcu_spec = match spec_version {
        MaterialSpecVersion::Spec2021 => SpecVersion::Spec2021,
        MaterialSpecVersion::Spec2025 => SpecVersion::Spec2025,
    };
    let mut options = DynamicSchemeOptions::new(hct, mcu_variant, contrast, is_dark);
    options.platform = Some(Platform::Phone);
    options.spec_version = Some(mcu_spec);
    DynamicScheme::new(options)
}

pub fn argb_to_rgba(argb: u32) -> Rgba {
    let a = ((argb >> 24) & 0xff) as u8;
    let r = ((argb >> 16) & 0xff) as u8;
    let g = ((argb >> 8) & 0xff) as u8;
    let b = (argb & 0xff) as u8;
    Rgba { r, g, b, a }
}

pub fn rgba_to_rgb(rgba: Rgba) -> RgbColor {
    RgbColor::new(rgba.r, rgba.g, rgba.b)
}

/// Resolves a full set of `ColorTokens` using Material Design 3 dynamic color algorithms.
pub fn resolve_material_colors(
    settings: &MaterialLook,
    ground_tokens_fn: impl Fn(RgbColor, RgbColor, RgbColor) -> GroundTokens,
) -> ColorTokens {
    static SPEC_2021: ColorSpecDelegateImpl2021 = ColorSpecDelegateImpl2021;
    static SPEC_2025: ColorSpecDelegateImpl2025 = ColorSpecDelegateImpl2025;

    let seed_argb = 0xff000000
        | ((settings.seed.r as u32) << 16)
        | ((settings.seed.g as u32) << 8)
        | (settings.seed.b as u32);
    let hct = Hct::from_int(seed_argb);
    let scheme = create_dynamic_scheme(
        hct,
        settings.variant,
        settings.color_scheme.is_dark(),
        settings.contrast,
        settings.spec_version,
    );
    let spec: &dyn ColorSpecDelegate = match scheme.spec_version {
        SpecVersion::Spec2025 => &SPEC_2025,
        SpecVersion::Spec2021 => &SPEC_2021,
    };

    let get = |color: DynamicColor| argb_to_rgba(color.get_argb(&scheme));

    let primary = get(spec.primary());
    let on_primary = get(spec.on_primary());
    let primary_container = get(spec.primary_container());
    let on_primary_container = get(spec.on_primary_container());

    let secondary = get(spec.secondary());
    let on_secondary = get(spec.on_secondary());
    let secondary_container = get(spec.secondary_container());
    let on_secondary_container = get(spec.on_secondary_container());

    let tertiary = get(spec.tertiary());
    let on_tertiary = get(spec.on_tertiary());
    let tertiary_container = get(spec.tertiary_container());
    let on_tertiary_container = get(spec.on_tertiary_container());

    let error = get(spec.error());
    let on_error = get(spec.on_error());
    let error_container = get(spec.error_container());
    let on_error_container = get(spec.on_error_container());

    let m3_surface = get(spec.surface());
    let on_surface = get(spec.on_surface());
    let on_surface_variant = get(spec.on_surface_variant());

    let surface_container_lowest = get(spec.surface_container_lowest());
    let surface_container_low = get(spec.surface_container_low());
    let surface_container = get(spec.surface_container());
    let surface_container_high = get(spec.surface_container_high());
    let surface_container_highest = get(spec.surface_container_highest());

    let outline = get(spec.outline());
    let outline_variant = get(spec.outline_variant());

    // Success color (M3 palette key or harmonized green)
    let success = Rgba::opaque(RgbColor::new(0x2e, 0x7d, 0x32));
    // Material 3 has no warning role either; same amber as the presets.
    let warning = Rgba::opaque(RgbColor::new(0xf5, 0x9e, 0x0b));

    // Ground tokens for Material 3 Expressive (Spec2025) surfaces:
    // - Light mode uses Android 16 / M3 Expressive grouped-card hierarchy:
    //   `background` = `surface_container` (tinted Tone 94 canvas),
    //   `surface` = `surface_container_low` (Tone 96 intermediate chrome),
    //   `surface_raised` = `surface_container_lowest` (crisp pure-white Tone 100 cards).
    // - Dark mode uses:
    //   `background` = M3 `surface` (Tone 4),
    //   `surface` = `surface_container` (Tone 9),
    //   `surface_raised` = `surface_container_highest` (tinted Tone 15 cards).
    let (background, surface_role, surface_raised) = if settings.color_scheme.is_dark() {
        (m3_surface, surface_container, surface_container_highest)
    } else {
        (
            surface_container,
            surface_container_low,
            surface_container_lowest,
        )
    };
    let background_rgb = rgba_to_rgb(background);
    let surface_rgb = rgba_to_rgb(surface_role);
    let on_surface_rgb = rgba_to_rgb(on_surface);
    let primary_rgb = rgba_to_rgb(primary);
    let raised_rgb = rgba_to_rgb(surface_raised);

    let with_m3_tokens = |mut g: GroundTokens| {
        g.text_secondary = on_surface_variant;
        g.divider = outline_variant;
        g.border = outline;
        g
    };

    let on_raised = with_m3_tokens(ground_tokens_fn(raised_rgb, on_surface_rgb, primary_rgb));

    ColorTokens {
        // M3 Semantic Roles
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

        surface: surface_role,
        on_surface_variant,

        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,

        outline,
        outline_variant,

        // Aliases / Compatibility roles
        background,
        window_background: background,
        surface_raised,
        overlay: surface_raised,
        layer: surface_role,
        accent: primary,
        text_on_accent: on_primary,
        text_on_destructive: on_error,
        text_primary: on_surface,
        focus_ring: on_surface,
        rubber_band_fill: crate::tokens::rubber_band_fill(primary_rgb),
        rubber_band_edge: crate::tokens::rubber_band_edge(rgba_to_rgb(on_primary)),
        destructive: error,
        accent_hover: primary,
        accent_pressed: primary,
        destructive_hover: error,
        destructive_pressed: error,
        success,
        warning,
        on_background: with_m3_tokens(ground_tokens_fn(
            background_rgb,
            on_surface_rgb,
            primary_rgb,
        )),
        on_surface: with_m3_tokens(ground_tokens_fn(surface_rgb, on_surface_rgb, primary_rgb)),
        on_raised,
        on_overlay: on_raised,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_ground_tokens(_: RgbColor, _: RgbColor, _: RgbColor) -> crate::tokens::GroundTokens {
        let zero = Rgba::opaque(RgbColor::new(0, 0, 0));
        crate::tokens::GroundTokens {
            border: zero,
            divider: zero,
            hover: zero,
            selected: zero,
            text_secondary: zero,
            text_disabled: zero,
            accent_soft: zero,
            accent_strong: zero,
            border_hover: zero,
            destructive_soft: zero,
            destructive_border: zero,
            success_soft: zero,
            success_border: zero,
            value: zero,
            value_hover: zero,
            value_on: zero,
            value_on_hover: zero,
            value_on_text: zero,
            action: zero,
            action_hover: zero,
            entry: zero,
        }
    }

    #[test]
    fn test_material_generation() {
        let look = MaterialLook {
            color_scheme: ColorScheme::Dark,
            ..MaterialLook::default()
        };
        let tokens = resolve_material_colors(&look, dummy_ground_tokens);
        assert_eq!(tokens.primary.a, 255);
        assert_eq!(tokens.tertiary.a, 255);
        assert_eq!(tokens.surface_container_lowest.a, 255);
    }

    #[test]
    fn light_theme_background_differs_across_palette_styles_in_spec2025() {
        let white = Rgba::opaque(RgbColor::new(0xff, 0xff, 0xff));
        let seed = RgbColor::new(0x67, 0x50, 0xa4);
        let tokens_for = |variant: MaterialVariant| {
            resolve_material_colors(
                &MaterialLook {
                    seed,
                    color_scheme: ColorScheme::Light,
                    variant,
                    contrast: 0.0,
                    spec_version: MaterialSpecVersion::Spec2025,
                },
                dummy_ground_tokens,
            )
        };
        let tonal_spot = tokens_for(MaterialVariant::TonalSpot);
        let vivid = tokens_for(MaterialVariant::Vivid);
        let expressive = tokens_for(MaterialVariant::Expressive);
        let spritz = tokens_for(MaterialVariant::Spritz);
        let monochrome = tokens_for(MaterialVariant::Monochrome);

        assert_ne!(tonal_spot.background, white);
        assert_eq!(tonal_spot.surface_raised, white);
        assert_ne!(tonal_spot.background, vivid.background);
        assert_ne!(tonal_spot.background, expressive.background);
        assert_ne!(tonal_spot.background, spritz.background);
        assert_ne!(tonal_spot.background, monochrome.background);
    }

    #[test]
    fn spec2025_contrast_adjusts_m3_ground_and_accent_tokens() {
        let seed = RgbColor::new(0x67, 0x50, 0xa4);
        let resolve_at = |color_scheme: ColorScheme, contrast: f64| {
            resolve_material_colors(
                &MaterialLook {
                    seed,
                    color_scheme,
                    variant: MaterialVariant::TonalSpot,
                    contrast,
                    spec_version: MaterialSpecVersion::Spec2025,
                },
                dummy_ground_tokens,
            )
        };

        for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
            let std_c = resolve_at(color_scheme, 0.0);
            let med_c = resolve_at(color_scheme, 0.5);
            let high_c = resolve_at(color_scheme, 1.0);

            assert_ne!(std_c.on_background.divider, med_c.on_background.divider);
            assert_ne!(med_c.on_background.divider, high_c.on_background.divider);
            assert_ne!(std_c.on_background.border, high_c.on_background.border);
            assert_ne!(
                std_c.on_background.text_secondary,
                high_c.on_background.text_secondary
            );
            assert_ne!(std_c.primary_container, high_c.primary_container);
        }

        // Light mode `on_surface_variant` steps at both Medium (0.5) and High (1.0).
        let light_std = resolve_at(ColorScheme::Light, 0.0);
        let light_med = resolve_at(ColorScheme::Light, 0.5);
        let light_high = resolve_at(ColorScheme::Light, 1.0);
        assert_ne!(
            light_std.on_background.text_secondary,
            light_med.on_background.text_secondary
        );
        assert_ne!(
            light_med.on_background.text_secondary,
            light_high.on_background.text_secondary
        );
    }
}
