//! Facts about where an app runs: the platform, what the system reports
//! about the user's preferences, and which window materials can be shown.
//!
//! Plain data with no I/O, compiled in every build. The `system` feature
//! reads [`SystemAppearance`] from the OS ([`crate::system`]); a test or a
//! specimen run builds an [`Environment`] by hand, which is how any
//! platform's look is resolved and checked on any host.

use crate::palette::{PalettePreset, RgbColor};

/// A light or dark color scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorScheme {
    Light,
    Dark,
}

impl ColorScheme {
    pub fn is_dark(self) -> bool {
        self == Self::Dark
    }
}

/// The platform an app runs on. It selects which look
/// [`Look::System`](crate::Look::System) stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Windows,
    MacOS,
    Linux,
    Other,
}

impl Platform {
    /// The platform this build targets.
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOS
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
}

/// What the OS reports about the user's appearance preferences. It holds
/// readings only, never choices: a value is present only when the OS
/// actually reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemAppearance {
    pub color_scheme: ColorScheme,
    /// `None` when the OS has no single accent color (e.g. macOS's
    /// "Multicolor").
    pub accent: Option<RgbColor>,
    /// A full palette the desktop publishes, when it publishes one.
    pub desktop_palette: Option<DesktopPalette>,
}

impl Default for SystemAppearance {
    /// What an OS that reports nothing yields.
    fn default() -> Self {
        Self {
            color_scheme: ColorScheme::Light,
            accent: None,
            desktop_palette: None,
        }
    }
}

/// A full palette published by the desktop, for the one color scheme it was
/// written for (the desktop's current one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopPalette {
    pub color_scheme: ColorScheme,
    pub palette: PalettePreset,
    /// The desktop's own selection color, when the palette names one.
    pub accent: Option<RgbColor>,
}

/// A material the OS draws behind a window, where the window's own pixels
/// are not opaque. Drawing it is the OS integration crates' job; here it is
/// data a look prefers and resolution decides on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowMaterial {
    /// A subtle tint of the desktop wallpaper, for a long-lived main window.
    Mica,
    /// A stronger wallpaper tint, for a window with tabs in its title bar.
    MicaAlt,
    /// A blur of whatever is behind the window, for a transient window.
    Acrylic,
}

impl WindowMaterial {
    pub const ALL: [Self; 3] = [Self::Mica, Self::MicaAlt, Self::Acrylic];

    const fn bit(self) -> u8 {
        match self {
            Self::Mica => 1 << 0,
            Self::MicaAlt => 1 << 1,
            Self::Acrylic => 1 << 2,
        }
    }
}

/// The set of window materials an app's windows can actually show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MaterialSupport(u8);

impl MaterialSupport {
    /// No material can be shown.
    pub const NONE: Self = Self(0);

    /// Every material can be shown.
    pub const ALL: Self = Self(0b111);

    pub const fn with(self, material: WindowMaterial) -> Self {
        Self(self.0 | material.bit())
    }

    pub const fn supports(self, material: WindowMaterial) -> bool {
        self.0 & material.bit() != 0
    }
}

/// Where an app runs: the input to resolution besides what the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    pub platform: Platform,
    pub system: SystemAppearance,
    pub materials: MaterialSupport,
}

impl Environment {
    /// Whether the system has colors of its own to show. Where it has none
    /// (a Linux desktop that publishes no palette),
    /// [`Look::System`](crate::Look::System) shows Origiri's.
    pub fn has_own_colors(&self) -> bool {
        match self.platform {
            Platform::Windows | Platform::MacOS => true,
            Platform::Linux => self.system.desktop_palette.is_some(),
            Platform::Other => false,
        }
    }
}

impl Default for Environment {
    /// Deterministic: [`Platform::Other`], an OS that reports nothing, and
    /// no window materials.
    fn default() -> Self {
        Self {
            platform: Platform::Other,
            system: SystemAppearance::default(),
            materials: MaterialSupport::NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_support_is_a_set() {
        let mica = MaterialSupport::NONE.with(WindowMaterial::Mica);
        assert!(mica.supports(WindowMaterial::Mica));
        assert!(!mica.supports(WindowMaterial::Acrylic));
        for material in WindowMaterial::ALL {
            assert!(MaterialSupport::ALL.supports(material));
            assert!(!MaterialSupport::NONE.supports(material));
        }
    }
}
