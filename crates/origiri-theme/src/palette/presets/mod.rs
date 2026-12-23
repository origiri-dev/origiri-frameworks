//! The scheme catalogue: Origiri's own scheme, the platform schemes Native
//! stands for (Fluent, Cupertino), and well-known editor color schemes
//! (Blender, TokyoNight, Catppuccin, Flexoki).
//!
//! A scheme is chosen as a whole ([`Look::Scheme`](crate::Look::Scheme));
//! each declares the variant it shows in each mode, its shape, and the
//! window material it prefers. Variant ids are local to their scheme.
//!
//! Every non-Origiri variant's base colors and `default_accent` are taken
//! from that design's own published or rendered palette (see each file)
//! using one fixed mapping rule:
//! - `base` = the scheme's main content background.
//! - `window`/`button` = a distinct chrome background one shade off from
//!   `base`, where the source provides one; reused from `base` where it
//!   doesn't -- noted per variant, not silently fabricated.
//! - `text`/`window_text`/`button_text` = the scheme's main foreground.
//! - `alternate_base` = a secondary surface shade where available, else
//!   reused from `base`.
//! - `tooltip_base`/`tooltip_text` = same as `window`/`text`.
//! - `light` = a raised-surface shade: white for light-mode variants, or
//!   the scheme's own lighter secondary surface for dark-mode variants.

mod blender;
mod catppuccin;
mod cupertino;
mod flexoki;
mod fluent;
mod origiri;
mod tokyonight;

use super::{PalettePreset, RgbColor};
use crate::environment::{ColorScheme, WindowMaterial};
use crate::settings::{BorderWidth, CornerRadius};

use blender::BLENDER_VARIANTS;
use catppuccin::CATPPUCCIN_VARIANTS;
use cupertino::CUPERTINO_VARIANTS;
use flexoki::FLEXOKI_VARIANTS;
use fluent::FLUENT_VARIANTS;
use origiri::ORIGIRI_VARIANTS;
use tokyonight::TOKYONIGHT_VARIANTS;

/// The Origiri scheme's id: the default look, and the fallback for an
/// unknown scheme id.
pub const ORIGIRI: &str = "origiri";
/// The scheme [`Look::Native`](crate::Look::Native) stands for on Windows.
pub const FLUENT: &str = "fluent";
/// The scheme [`Look::Native`](crate::Look::Native) stands for on macOS.
pub const CUPERTINO: &str = "cupertino";

/// One selectable palette within a [`SchemeInfo`], e.g. Catppuccin's Mocha.
pub struct VariantInfo {
    /// Unique within its scheme.
    pub id: &'static str,
    pub name: &'static str,
    /// The mode this variant is for.
    pub color_scheme: ColorScheme,
    pub preset: PalettePreset,
    pub default_accent: RgbColor,
}

/// A look's shape: how round and how outlined its controls are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookShape {
    pub corner_radius: CornerRadius,
    pub border_width: BorderWidth,
}

/// Origiri's own shape, also used by looks that have none of their own.
pub const ORIGIRI_SHAPE: LookShape = LookShape {
    corner_radius: CornerRadius::Small,
    border_width: BorderWidth::Default,
};

pub struct SchemeInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub variants: &'static [VariantInfo],
    /// The variant shown in dark mode unless the look pins another.
    pub dark: &'static str,
    /// The variant shown in light mode unless the look pins another.
    pub light: &'static str,
    pub shape: LookShape,
    /// The window material this scheme prefers, if any.
    pub material: Option<WindowMaterial>,
}

impl SchemeInfo {
    pub fn variant(&self, id: &str) -> Option<&'static VariantInfo> {
        self.variants.iter().find(|variant| variant.id == id)
    }

    /// The variant this scheme shows for `color_scheme`: `pinned` when it
    /// names one of this scheme's variants made for that mode, else the
    /// scheme's own default for it.
    pub fn variant_for(
        &self,
        color_scheme: ColorScheme,
        pinned: Option<&str>,
    ) -> &'static VariantInfo {
        pinned
            .and_then(|id| self.variant(id))
            .filter(|variant| variant.color_scheme == color_scheme)
            .unwrap_or_else(|| {
                let default = match color_scheme {
                    ColorScheme::Dark => self.dark,
                    ColorScheme::Light => self.light,
                };
                self.variant(default)
                    .expect("every scheme's default variants exist (catalogue test)")
            })
    }
}

pub const SCHEMES: &[SchemeInfo] = &[
    SchemeInfo {
        id: ORIGIRI,
        name: "Origiri",
        variants: ORIGIRI_VARIANTS,
        dark: "dark",
        light: "light",
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: FLUENT,
        name: "Fluent",
        variants: FLUENT_VARIANTS,
        dark: "dark",
        light: "light",
        shape: LookShape {
            corner_radius: CornerRadius::Small,
            border_width: BorderWidth::Default,
        },
        material: Some(WindowMaterial::Mica),
    },
    SchemeInfo {
        id: CUPERTINO,
        name: "Cupertino",
        variants: CUPERTINO_VARIANTS,
        dark: "dark",
        light: "light",
        shape: LookShape {
            corner_radius: CornerRadius::Medium,
            border_width: BorderWidth::Default,
        },
        material: None,
    },
    SchemeInfo {
        id: "blender",
        name: "Blender",
        variants: BLENDER_VARIANTS,
        dark: "dark",
        light: "light",
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "tokyonight",
        name: "TokyoNight",
        variants: TOKYONIGHT_VARIANTS,
        dark: "night",
        light: "day",
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "catppuccin",
        name: "Catppuccin",
        variants: CATPPUCCIN_VARIANTS,
        dark: "mocha",
        light: "latte",
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "flexoki",
        name: "Flexoki",
        variants: FLEXOKI_VARIANTS,
        dark: "dark",
        light: "light",
        shape: ORIGIRI_SHAPE,
        material: None,
    },
];

/// The scheme with this id, or `None` when the catalogue has no such scheme.
pub fn scheme(id: &str) -> Option<&'static SchemeInfo> {
    SCHEMES.iter().find(|scheme| scheme.id == id)
}

/// The Origiri scheme.
pub fn origiri() -> &'static SchemeInfo {
    scheme(ORIGIRI).expect("the Origiri scheme is in the catalogue")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::contrast_ratio;

    #[test]
    fn scheme_ids_are_unique_and_findable() {
        for (i, a) in SCHEMES.iter().enumerate() {
            assert_eq!(scheme(a.id).map(|s| s.id), Some(a.id));
            for b in &SCHEMES[i + 1..] {
                assert_ne!(a.id, b.id);
            }
        }
    }

    #[test]
    fn variant_ids_are_unique_within_their_scheme() {
        for scheme in SCHEMES {
            for (i, a) in scheme.variants.iter().enumerate() {
                for b in &scheme.variants[i + 1..] {
                    assert_ne!(a.id, b.id, "duplicate variant id in {}", scheme.id);
                }
            }
        }
    }

    #[test]
    fn every_scheme_has_a_default_variant_for_both_modes() {
        for scheme in SCHEMES {
            let dark = scheme
                .variant(scheme.dark)
                .unwrap_or_else(|| panic!("{}", scheme.id));
            let light = scheme
                .variant(scheme.light)
                .unwrap_or_else(|| panic!("{}", scheme.id));
            assert_eq!(dark.color_scheme, ColorScheme::Dark, "{}", scheme.id);
            assert_eq!(light.color_scheme, ColorScheme::Light, "{}", scheme.id);
        }
    }

    #[test]
    fn every_variant_is_tagged_with_the_mode_its_colors_are_for() {
        let black = RgbColor::new(0, 0, 0);
        let white = RgbColor::new(0xff, 0xff, 0xff);
        for scheme in SCHEMES {
            for variant in scheme.variants {
                let base = variant.preset.base;
                let looks_dark = contrast_ratio(base, black) < contrast_ratio(base, white);
                assert_eq!(
                    looks_dark,
                    variant.color_scheme.is_dark(),
                    "{}/{}",
                    scheme.id,
                    variant.id
                );
            }
        }
    }

    #[test]
    fn a_pinned_variant_applies_only_to_its_own_mode() {
        let catppuccin = scheme("catppuccin").unwrap();
        assert_eq!(
            catppuccin.variant_for(ColorScheme::Dark, Some("frappe")).id,
            "frappe"
        );
        assert_eq!(
            catppuccin.variant_for(ColorScheme::Dark, Some("latte")).id,
            "mocha"
        );
        assert_eq!(
            catppuccin
                .variant_for(ColorScheme::Light, Some("unknown"))
                .id,
            "latte"
        );
        assert_eq!(catppuccin.variant_for(ColorScheme::Light, None).id, "latte");
    }
}
