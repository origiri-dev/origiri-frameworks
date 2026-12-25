//! The scheme catalogue: Origiri's own scheme, the platform schemes
//! [`Look::System`](crate::Look::System) stands for (Fluent, Cupertino), and
//! well-known editor color schemes (Blender, TokyoNight, Catppuccin, Flexoki).
//!
//! A scheme is a family of variants that share a shape and a window material.
//! What is chosen is one variant ([`SchemeVariant`]), light or dark or neither
//! quite; a family has as many of either as it likes. Variant ids are local to
//! their scheme.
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
//! - `overlay` = the scheme's own menu background where it has one apart
//!   from its raised surface, else `light`.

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

/// The Origiri scheme's id.
pub const ORIGIRI: &str = "origiri";
/// The scheme [`Look::System`](crate::Look::System) stands for on Windows.
pub const FLUENT: &str = "fluent";
/// The scheme [`Look::System`](crate::Look::System) stands for on macOS.
pub const CUPERTINO: &str = "cupertino";

/// One selectable palette within a [`SchemeInfo`], e.g. Catppuccin's Mocha.
pub struct VariantInfo {
    /// Unique within its scheme.
    pub id: &'static str,
    pub name: &'static str,
    /// Whether it is light or dark.
    pub color_scheme: ColorScheme,
    pub preset: PalettePreset,
    pub default_accent: RgbColor,
}

/// A look's shape: how round and how outlined its controls are, how large
/// their parts, and how keyboard focus is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookShape {
    pub corner_radius: CornerRadius,
    pub border_width: BorderWidth,
    pub controls: ControlShape,
    pub focus: FocusShape,
}

/// The measures of the controls that have parts, in whole pixels so that
/// their edges stay sharp. Drawn sizes only: what the pointer can hit keeps
/// its own minimum (`Tokens.target-min`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlShape {
    /// The box of a check and the circle of a radio button.
    pub check_size: u8,
    /// The corners of a check's box, unless the user chose a corner radius.
    pub check_corner_radius: u8,
    pub switch_width: u8,
    pub switch_height: u8,
    pub switch_knob_size: u8,
    pub slider_track_height: u8,
    pub slider_knob_size: u8,
}

/// The ring around the control that has the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusShape {
    pub width: u8,
    /// Between the control and its ring. An accent ring needs one, or it
    /// melts into a control that is itself filled with the accent.
    pub gap: u8,
    pub color: FocusColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusColor {
    /// The color of the text.
    Text,
    Accent,
}

/// Origiri's own shape, also used by looks that have none of their own.
pub const ORIGIRI_SHAPE: LookShape = LookShape {
    corner_radius: CornerRadius::Small,
    border_width: BorderWidth::Default,
    controls: ControlShape {
        check_size: 18,
        check_corner_radius: 4,
        switch_width: 38,
        switch_height: 22,
        switch_knob_size: 16,
        slider_track_height: 6,
        slider_knob_size: 16,
    },
    focus: FocusShape {
        width: 2,
        gap: 0,
        color: FocusColor::Text,
    },
};

/// macOS' regular control size, before Liquid Glass. The check, the radio
/// button and the switch are the sizes AppKit draws them at; the parts of the
/// switch and the slider, which it does not name, are read off the screen.
const CUPERTINO_SHAPE: LookShape = LookShape {
    corner_radius: CornerRadius::Medium,
    border_width: BorderWidth::Default,
    controls: ControlShape {
        check_size: 14,
        check_corner_radius: 3,
        switch_width: 38,
        switch_height: 22,
        switch_knob_size: 18,
        slider_track_height: 4,
        slider_knob_size: 20,
    },
    focus: FocusShape {
        width: 3,
        gap: 1,
        color: FocusColor::Accent,
    },
};

pub struct SchemeInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub variants: &'static [VariantInfo],
    pub shape: LookShape,
    /// The window material this scheme prefers, if any.
    pub material: Option<WindowMaterial>,
}

/// One variant of one scheme: what the user chooses.
#[derive(Clone, Copy)]
pub struct SchemeVariant {
    scheme: &'static SchemeInfo,
    variant: &'static VariantInfo,
}

impl SchemeVariant {
    /// `scheme/variant`, e.g. `catppuccin/mocha`: the name to store it under.
    pub fn id(self) -> String {
        format!("{}/{}", self.scheme.id, self.variant.id)
    }

    /// The variant [`Self::id`] names.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::all().find(|variant| variant.id() == id)
    }

    /// Every variant there is, scheme by scheme.
    pub fn all() -> impl Iterator<Item = Self> {
        SCHEMES.iter().flat_map(|scheme| {
            scheme
                .variants
                .iter()
                .map(move |variant| Self { scheme, variant })
        })
    }

    pub fn scheme(self) -> &'static SchemeInfo {
        self.scheme
    }

    pub fn info(self) -> &'static VariantInfo {
        self.variant
    }
}

impl PartialEq for SchemeVariant {
    fn eq(&self, other: &Self) -> bool {
        (self.scheme.id, self.variant.id) == (other.scheme.id, other.variant.id)
    }
}

impl Eq for SchemeVariant {}

impl std::fmt::Debug for SchemeVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.id())
    }
}

/// The variant a scheme that has both shows in a light or dark system: the
/// first it lists for it.
fn of_system(scheme: &str, color_scheme: ColorScheme) -> SchemeVariant {
    SchemeVariant::all()
        .find(|v| v.scheme.id == scheme && v.variant.color_scheme == color_scheme)
        .expect("the schemes a system stands for are light and dark (catalogue test)")
}

/// Origiri's own light or dark.
pub fn origiri(color_scheme: ColorScheme) -> SchemeVariant {
    of_system(ORIGIRI, color_scheme)
}

/// Windows' light or dark.
pub fn fluent(color_scheme: ColorScheme) -> SchemeVariant {
    of_system(FLUENT, color_scheme)
}

/// macOS' light or dark.
pub fn cupertino(color_scheme: ColorScheme) -> SchemeVariant {
    of_system(CUPERTINO, color_scheme)
}

pub const SCHEMES: &[SchemeInfo] = &[
    SchemeInfo {
        id: ORIGIRI,
        name: "Origiri",
        variants: ORIGIRI_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: FLUENT,
        name: "Fluent",
        variants: FLUENT_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: Some(WindowMaterial::Mica),
    },
    SchemeInfo {
        id: CUPERTINO,
        name: "Cupertino",
        variants: CUPERTINO_VARIANTS,
        shape: CUPERTINO_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "blender",
        name: "Blender",
        variants: BLENDER_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "tokyonight",
        name: "TokyoNight",
        variants: TOKYONIGHT_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "catppuccin",
        name: "Catppuccin",
        variants: CATPPUCCIN_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: None,
    },
    SchemeInfo {
        id: "flexoki",
        name: "Flexoki",
        variants: FLEXOKI_VARIANTS,
        shape: ORIGIRI_SHAPE,
        material: None,
    },
];

/// The scheme with this id, or `None` when the catalogue has no such scheme.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::contrast_ratio;

    #[test]
    fn every_variant_is_found_by_its_own_id() {
        for variant in SchemeVariant::all() {
            let found = SchemeVariant::from_id(&variant.id()).unwrap();
            assert!(std::ptr::eq(found.info(), variant.info()), "{variant:?}");
        }
        assert_eq!(SchemeVariant::from_id("catppuccin/noon"), None);
    }

    #[test]
    fn the_schemes_a_system_stands_for_are_light_and_dark() {
        for of in [origiri, fluent, cupertino] {
            for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
                assert_eq!(of(color_scheme).info().color_scheme, color_scheme);
            }
        }
        assert_eq!(origiri(ColorScheme::Dark).id(), "origiri/dark");
    }

    #[test]
    fn every_variant_is_tagged_as_its_colors_are() {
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
}
