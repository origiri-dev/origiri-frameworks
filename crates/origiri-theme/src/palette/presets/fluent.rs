use crate::palette::{PalettePreset, RgbColor};

use super::VariantInfo;
use crate::environment::ColorScheme;

// Source: Windows 11 Fluent Design / WinUI 3 solid neutral surface tokens.
// Dark: SolidBackgroundFillColorBase (#202020), CardBackgroundFillColorDefault
// composited onto #202020 (#2b2b2b), raised surface (#363636), TextFillColorPrimary (#ffffff).
pub const FLUENT_DARK: PalettePreset = PalettePreset {
    window: RgbColor::new(0x1c, 0x1c, 0x1c),
    window_text: RgbColor::new(0xff, 0xff, 0xff),
    base: RgbColor::new(0x20, 0x20, 0x20),
    alternate_base: RgbColor::new(0x27, 0x27, 0x27),
    text: RgbColor::new(0xff, 0xff, 0xff),
    button: RgbColor::new(0x2b, 0x2b, 0x2b),
    button_text: RgbColor::new(0xff, 0xff, 0xff),
    tooltip_base: RgbColor::new(0x2c, 0x2c, 0x2c),
    tooltip_text: RgbColor::new(0xff, 0xff, 0xff),
    light: RgbColor::new(0x36, 0x36, 0x36),
    overlay: RgbColor::new(0x36, 0x36, 0x36),
    control_ground: None,
};

// Light: SolidBackgroundFillColorBase (#f3f3f3), CardBackgroundFillColorDefault (#fbfbfb),
// raised surface (#ffffff), TextFillColorPrimary (#1a1a1a).
pub const FLUENT_LIGHT: PalettePreset = PalettePreset {
    window: RgbColor::new(0xee, 0xee, 0xee),
    window_text: RgbColor::new(0x1a, 0x1a, 0x1a),
    base: RgbColor::new(0xf3, 0xf3, 0xf3),
    alternate_base: RgbColor::new(0xf9, 0xf9, 0xf9),
    text: RgbColor::new(0x1a, 0x1a, 0x1a),
    button: RgbColor::new(0xfb, 0xfb, 0xfb),
    button_text: RgbColor::new(0x1a, 0x1a, 0x1a),
    tooltip_base: RgbColor::new(0xff, 0xff, 0xff),
    tooltip_text: RgbColor::new(0x1a, 0x1a, 0x1a),
    light: RgbColor::new(0xff, 0xff, 0xff),
    overlay: RgbColor::new(0xff, 0xff, 0xff),
    control_ground: None,
};

pub const FLUENT_VARIANTS: &[VariantInfo] = &[
    VariantInfo {
        id: "dark",
        name: "Dark",
        color_scheme: ColorScheme::Dark,
        preset: FLUENT_DARK,
        default_accent: RgbColor::new(0x60, 0xcd, 0xff), // Windows 11 Dark Accent Blue
    },
    VariantInfo {
        id: "light",
        name: "Light",
        color_scheme: ColorScheme::Light,
        preset: FLUENT_LIGHT,
        default_accent: RgbColor::new(0x00, 0x5f, 0xb8), // Windows 11 Light Accent Blue
    },
];
