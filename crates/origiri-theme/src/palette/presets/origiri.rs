use crate::palette::{DARK_PRESET, DEFAULT_ACCENT, LIGHT_PRESET, RICE_CARD_PRESET};

use super::VariantInfo;
use crate::environment::ColorScheme;

pub const ORIGIRI_VARIANTS: &[VariantInfo] = &[
    VariantInfo {
        id: "light",
        name: "Shio-musubi",
        color_scheme: ColorScheme::Light,
        preset: LIGHT_PRESET,
        default_accent: DEFAULT_ACCENT,
    },
    VariantInfo {
        id: "dark",
        name: "Nori-musubi",
        color_scheme: ColorScheme::Dark,
        preset: DARK_PRESET,
        default_accent: DEFAULT_ACCENT,
    },
    VariantInfo {
        id: "rice-card",
        name: "Nori-musubi (rice card)",
        color_scheme: ColorScheme::Dark,
        preset: RICE_CARD_PRESET,
        default_accent: DEFAULT_ACCENT,
    },
];
