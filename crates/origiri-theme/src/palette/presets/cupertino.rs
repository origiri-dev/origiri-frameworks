use crate::palette::{PalettePreset, RgbColor};

use super::VariantInfo;
use crate::environment::ColorScheme;

// Source: macOS's semantic system colors as rendered (Apple publishes no hex
// values for them): `windowBackgroundColor` (window / button chrome),
// `controlBackgroundColor` (base), `alternatingContentBackgroundColors[1]`
// (alternate base), `labelColor` (85% black / white, composited onto the
// ground it is read on). Chrome (`button`) is the window background, as in
// every scheme here. Default accent is `controlAccentColor`'s system blue.

pub const CUPERTINO_LIGHT: PalettePreset = PalettePreset {
    window: RgbColor::new(0xec, 0xec, 0xec), // windowBackgroundColor
    window_text: RgbColor::new(0x26, 0x26, 0x26), // labelColor over window
    base: RgbColor::new(0xff, 0xff, 0xff),   // controlBackgroundColor
    alternate_base: RgbColor::new(0xf4, 0xf5, 0xf5), // alternating row
    text: RgbColor::new(0x26, 0x26, 0x26),   // labelColor over base
    button: RgbColor::new(0xec, 0xec, 0xec), // windowBackgroundColor
    button_text: RgbColor::new(0x26, 0x26, 0x26),
    tooltip_base: RgbColor::new(0xff, 0xff, 0xff),
    tooltip_text: RgbColor::new(0x26, 0x26, 0x26),
    light: RgbColor::new(0xff, 0xff, 0xff), // light-mode variant convention
    overlay: RgbColor::new(0xff, 0xff, 0xff),
    control_ground: None,
};

pub const CUPERTINO_DARK: PalettePreset = PalettePreset {
    window: RgbColor::new(0x32, 0x32, 0x32), // windowBackgroundColor
    window_text: RgbColor::new(0xe0, 0xe0, 0xe0), // labelColor over window
    base: RgbColor::new(0x1e, 0x1e, 0x1e),   // controlBackgroundColor
    alternate_base: RgbColor::new(0x2a, 0x2a, 0x2a), // alternating row (5% white)
    text: RgbColor::new(0xdd, 0xdd, 0xdd),   // labelColor over base
    button: RgbColor::new(0x32, 0x32, 0x32), // windowBackgroundColor
    button_text: RgbColor::new(0xe0, 0xe0, 0xe0),
    tooltip_base: RgbColor::new(0x32, 0x32, 0x32),
    tooltip_text: RgbColor::new(0xe0, 0xe0, 0xe0),
    light: RgbColor::new(0x46, 0x46, 0x46), // raised: one step up from `button`
    overlay: RgbColor::new(0x46, 0x46, 0x46),
    control_ground: None,
};

const SYSTEM_BLUE_LIGHT: RgbColor = RgbColor::new(0x00, 0x7a, 0xff);
const SYSTEM_BLUE_DARK: RgbColor = RgbColor::new(0x0a, 0x84, 0xff);

pub const CUPERTINO_VARIANTS: &[VariantInfo] = &[
    VariantInfo {
        id: "light",
        name: "Light",
        color_scheme: ColorScheme::Light,
        preset: CUPERTINO_LIGHT,
        default_accent: SYSTEM_BLUE_LIGHT,
    },
    VariantInfo {
        id: "dark",
        name: "Dark",
        color_scheme: ColorScheme::Dark,
        preset: CUPERTINO_DARK,
        default_accent: SYSTEM_BLUE_DARK,
    },
];
