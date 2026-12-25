//! Color palettes: Origiri's own presets, the role set every scheme fills
//! in (`PalettePreset`), and the color arithmetic resolution uses.
//!
//! `presets` holds the scheme catalogue built on these types.

pub mod material;
pub mod presets;

/// An 8-bit-per-channel RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#').unwrap_or(s);
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }
}

/// The color roles a scheme variant defines. The accent is not one of them:
/// it is chosen on its own axis and combined with the preset during
/// resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PalettePreset {
    pub window: RgbColor,
    pub window_text: RgbColor,
    pub base: RgbColor,
    pub alternate_base: RgbColor,
    pub text: RgbColor,
    pub button: RgbColor,
    pub button_text: RgbColor,
    pub tooltip_base: RgbColor,
    pub tooltip_text: RgbColor,
    pub light: RgbColor,
    /// What floats over the window: menus, popups, dialogs, tooltips, toasts.
    pub overlay: RgbColor,
    /// The ground the fills of controls are made for, in a scheme whose
    /// controls look the same wherever they are. `None`: each ground has its
    /// own.
    pub control_ground: Option<RgbColor>,
}

/// Origiri Shiomusubi Light Preset (warm rice whites with deep sesame-charcoal text).
pub const LIGHT_PRESET: PalettePreset = PalettePreset {
    window: RgbColor::new(0xf3, 0xf0, 0xe8),
    window_text: RgbColor::new(0x23, 0x22, 0x20),
    base: RgbColor::new(0xfc, 0xfb, 0xf9),
    alternate_base: RgbColor::new(0xea, 0xe6, 0xdd),
    text: RgbColor::new(0x23, 0x22, 0x20),
    button: RgbColor::new(0xf3, 0xf0, 0xe8),
    button_text: RgbColor::new(0x23, 0x22, 0x20),
    tooltip_base: RgbColor::new(0xff, 0xff, 0xff),
    tooltip_text: RgbColor::new(0x23, 0x22, 0x20),
    light: RgbColor::new(0xff, 0xff, 0xff),
    overlay: RgbColor::new(0xff, 0xff, 0xff),
    control_ground: None,
};

/// Origiri Norimusubi Dark Preset (deepest roasted nori black base, nori-slate chrome,
/// and warm rice-white text). `light` is the raised-surface shade, one step up from `button`.
pub const DARK_PRESET: PalettePreset = PalettePreset {
    window: RgbColor::new(0x0e, 0x11, 0x0f),
    window_text: RgbColor::new(0xf4, 0xf5, 0xf3),
    base: RgbColor::new(0x07, 0x09, 0x08),
    alternate_base: RgbColor::new(0x16, 0x1a, 0x17),
    text: RgbColor::new(0xf4, 0xf5, 0xf3),
    button: RgbColor::new(0x1c, 0x22, 0x1e),
    button_text: RgbColor::new(0xf4, 0xf5, 0xf3),
    tooltip_base: RgbColor::new(0x16, 0x1a, 0x17),
    tooltip_text: RgbColor::new(0xf4, 0xf5, 0xf3),
    light: RgbColor::new(0x2a, 0x32, 0x2c),
    overlay: RgbColor::new(0x2a, 0x32, 0x2c),
    control_ground: None,
};

/// Origiri Norimusubi White Rice Card Preset (bicolor onigiri: deepest roasted nori
/// black background, fluffy white rice cards/surfaces, and deep charcoal text).
pub const RICE_CARD_PRESET: PalettePreset = PalettePreset {
    window: RgbColor::new(0x0e, 0x11, 0x0f),
    window_text: RgbColor::new(0xf4, 0xf5, 0xf3),
    base: RgbColor::new(0x07, 0x09, 0x08),
    alternate_base: RgbColor::new(0x16, 0x1a, 0x17),
    text: RgbColor::new(0x23, 0x22, 0x20),
    button: RgbColor::new(0xfc, 0xfb, 0xf9),
    button_text: RgbColor::new(0x23, 0x22, 0x20),
    tooltip_base: RgbColor::new(0x16, 0x1a, 0x17),
    tooltip_text: RgbColor::new(0xf4, 0xf5, 0xf3),
    light: RgbColor::new(0xff, 0xff, 0xff),
    overlay: RgbColor::new(0xff, 0xff, 0xff),
    control_ground: None,
};

/// Origiri's signature umeboshi (pickled plum) red accent, evoking the center of an onigiri.
pub const DEFAULT_ACCENT: RgbColor = RgbColor::new(0xd4, 0x38, 0x38);

/// WCAG relative luminance.
pub fn relative_luminance(c: RgbColor) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio, 1.0..=21.0.
pub fn contrast_ratio(a: RgbColor, b: RgbColor) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// How different two colors look, in hue as well as in lightness: their
/// distance in OKLab (black to white is 1).
pub fn oklab_distance(a: RgbColor, b: RgbColor) -> f32 {
    let lab = |c: RgbColor| {
        let lin = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    };
    let (a, b) = (lab(a), lab(b));
    let square = |i: usize| (a[i] - b[i]) * (a[i] - b[i]);
    (square(0) + square(1) + square(2)).sqrt()
}

/// `LIGHT_PRESET.window_text`.
const NEAR_BLACK: RgbColor = RgbColor::new(0x23, 0x22, 0x20);
/// `DARK_PRESET.text`.
const NEAR_WHITE: RgbColor = RgbColor::new(0xf4, 0xf5, 0xf3);

/// Perceptual luminance (0..255, ITU BT.601 weights) above which black text
/// reads better than white on a solid fill of this color. 150 rather than
/// the naive midpoint 128 keeps white text on `DEFAULT_ACCENT` (luminance
/// ~147).
const CONTRAST_LUMINANCE_THRESHOLD: f32 = 150.0;

/// Near-black or near-white, whichever reads better on a solid `fill`.
pub fn contrasting_text_color(fill: RgbColor) -> RgbColor {
    let luminance = 0.299 * fill.r as f32 + 0.587 * fill.g as f32 + 0.114 * fill.b as f32;
    if luminance > CONTRAST_LUMINANCE_THRESHOLD {
        NEAR_BLACK
    } else {
        NEAR_WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let color = RgbColor::new(0x6e, 0x62, 0xe4);
        assert_eq!(color.to_hex(), "#6e62e4");
        assert_eq!(RgbColor::from_hex("#6e62e4"), Some(color));
        assert_eq!(RgbColor::from_hex("6e62e4"), Some(color));
    }

    #[test]
    fn from_hex_rejects_malformed_input() {
        assert_eq!(RgbColor::from_hex("#6e62e"), None);
        assert_eq!(RgbColor::from_hex("#6e62e4ff"), None);
        assert_eq!(RgbColor::from_hex("#gggggg"), None);
    }

    #[test]
    fn default_accent_takes_white_text() {
        assert_eq!(contrasting_text_color(DEFAULT_ACCENT), NEAR_WHITE);
    }

    #[test]
    fn contrast_picks_black_text_on_bright_accent() {
        let bright_yellow = RgbColor::new(0xff, 0xff, 0x00);
        assert_eq!(contrasting_text_color(bright_yellow), NEAR_BLACK);
    }

    #[test]
    fn contrast_picks_white_text_on_dark_accent() {
        let dark_purple = RgbColor::new(0x30, 0x10, 0x40);
        assert_eq!(contrasting_text_color(dark_purple), NEAR_WHITE);
    }
}
