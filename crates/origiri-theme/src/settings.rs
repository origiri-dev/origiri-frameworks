//! What the user chooses about the theme: three independent axes (look,
//! mode, accent) plus shape, window material and motion. Plain data with no
//! persistence: an app that remembers the user's choice stores these axes
//! however it likes and builds a [`ThemeSettings`] from them.

use crate::environment::WindowMaterial;
use crate::palette::RgbColor;
use crate::palette::material::MaterialLook;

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

/// Which visual design: the palette for each mode, the default accent, the
/// shape and the preferred window material.
#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// A scheme from [`crate::palette::presets::SCHEMES`]. `dark` / `light`
    /// pin one of its variants for that mode; `None` (or a variant that is
    /// unknown or made for the other mode) takes the scheme's default. An
    /// unknown scheme id resolves as the Origiri scheme.
    Scheme {
        id: String,
        dark: Option<String>,
        light: Option<String>,
    },
    /// A palette generated from a seed color.
    Material(MaterialLook),
    /// The look of the platform the app runs on
    /// ([`Environment::platform`](crate::Environment)).
    Native,
}

impl Look {
    /// A scheme with its default variants.
    pub fn scheme(id: impl Into<String>) -> Self {
        Self::Scheme {
            id: id.into(),
            dark: None,
            light: None,
        }
    }
}

/// Which of the look's two modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Light,
    Dark,
    /// As the OS reports it.
    #[default]
    System,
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
    pub mode: Mode,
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
    /// The Origiri look, following the system's mode, with its own accent.
    fn default() -> Self {
        Self {
            look: Look::scheme(crate::palette::presets::ORIGIRI),
            mode: Mode::default(),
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
