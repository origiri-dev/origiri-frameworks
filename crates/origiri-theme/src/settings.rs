//! What the user chooses about the theme: two independent axes (look and
//! accent) plus shape, window material and motion. Plain data with no
//! persistence: an app that remembers the user's choice stores these axes
//! however it likes and builds a [`ThemeSettings`] from them.

use crate::environment::{ColorScheme, WindowMaterial};
use crate::palette::RgbColor;
use crate::palette::material::MaterialLook;
use crate::palette::presets::{SchemeVariant, origiri};

/// Corner rounding of controls. `Circle` is fully round (pill shapes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerRadius {
    Disabled,
    Small,
    Medium,
    Large,
    Circle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderWidth {
    Disabled,
    Thin,
    Default,
    Thick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnimationSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

/// Which visual design: the palette, the default accent, the shape and the
/// preferred window material.
#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// What the system shows now: the desktop's own palette where it
    /// publishes one, else the scheme of the platform
    /// ([`Environment::platform`](crate::Environment)).
    System,
    /// One coloring, whatever the system shows.
    Fixed(Coloring),
    /// One coloring while the system is light and another while it is dark.
    LightDark { light: Coloring, dark: Coloring },
}

/// A complete set of colors: itself light or dark, with no other half.
#[derive(Debug, Clone, PartialEq)]
pub enum Coloring {
    /// From the catalogue ([`crate::palette::presets`]).
    Scheme(SchemeVariant),
    /// Generated from a seed color.
    Material(MaterialLook),
}

impl From<SchemeVariant> for Coloring {
    fn from(variant: SchemeVariant) -> Self {
        Self::Scheme(variant)
    }
}

impl Default for Look {
    /// Origiri's own light and dark.
    fn default() -> Self {
        Self::LightDark {
            light: origiri(ColorScheme::Light).into(),
            dark: origiri(ColorScheme::Dark).into(),
        }
    }
}

/// Which accent color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    /// The look's own accent (for a Material look, its seed).
    #[default]
    Look,
    /// As the OS reports it; the look's own when the OS reports none.
    System,
    Custom(RgbColor),
}

/// Which window material to show behind the app's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialChoice {
    /// The look's preferred material, if it has one.
    #[default]
    FromLook,
    None,
    Use(WindowMaterial),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeSettings {
    pub look: Look,
    pub accent: Accent,
    /// `None` takes the look's own.
    pub corner_radius: Option<CornerRadius>,
    /// `None` takes the look's own.
    pub border_width: Option<BorderWidth>,
    pub window_material: MaterialChoice,
    pub animation_speed: AnimationSpeed,
    pub animations_enabled: bool,
    /// Multiplies the spacing tokens only (not shapes or fonts).
    pub ui_scale: f32,
}

impl Default for ThemeSettings {
    /// Origiri's light or dark, as the system is, with its own accent.
    fn default() -> Self {
        Self {
            look: Look::default(),
            accent: Accent::default(),
            corner_radius: None,
            border_width: None,
            window_material: MaterialChoice::default(),
            animation_speed: AnimationSpeed::default(),
            animations_enabled: true,
            ui_scale: 1.0,
        }
    }
}
