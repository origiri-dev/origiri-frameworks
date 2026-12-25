//! The theme the user chose, by names: what a settings file stores and what
//! the choices on a settings screen are called.

use origiri_theme::palette::RgbColor;
use origiri_theme::palette::presets::{ORIGIRI, SCHEMES};
use origiri_theme::{
    Accent, AnimationSpeed, BorderWidth, CornerRadius, Environment, Look, Mode, ThemeSettings,
    resolve,
};
use serde::{Deserialize, Serialize};

/// The `look` of the platform's own look; every other one is the id of a
/// scheme.
pub const NATIVE: &str = "native";

/// Accents to offer beside the system's and the look's.
pub const ACCENT_SWATCHES: [RgbColor; 8] = [
    RgbColor::new(0xd4, 0x38, 0x38),
    RgbColor::new(0xed, 0x8e, 0x26),
    RgbColor::new(0xe0, 0xb0, 0x20),
    RgbColor::new(0x10, 0xb9, 0x81),
    RgbColor::new(0x06, 0x9f, 0xb8),
    RgbColor::new(0x47, 0x72, 0xb3),
    RgbColor::new(0x7c, 0x5c, 0xd6),
    RgbColor::new(0xd6, 0x4f, 0x8c),
];

/// A [`ThemeSettings`] in names. A name it does not know (an old file, a
/// scheme that is gone) means the default. It does not cover a
/// [`Look::Material`] or a window material, which no app offers to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeChoice {
    /// [`NATIVE`] or the id of a scheme.
    pub look: String,
    /// `system`, `light` or `dark`.
    pub mode: String,
    /// `system`, `look` or `custom` (then `accent_color` says which).
    pub accent: String,
    /// `#rrggbb`.
    pub accent_color: String,
    /// `look` (the look's own), `disabled`, `small`, `medium`, `large` or
    /// `circle`.
    pub corner_radius: String,
    /// `look` (the look's own), `disabled`, `thin`, `default` or `thick`.
    pub border_width: String,
    /// `off`, `slow`, `normal` or `fast`.
    pub animation: String,
    /// `compact`, `normal` or `wide`.
    pub spacing: String,
}

impl Default for ThemeChoice {
    /// The platform's own look, following the system.
    fn default() -> Self {
        Self {
            look: NATIVE.into(),
            mode: "system".into(),
            accent: "system".into(),
            accent_color: ACCENT_SWATCHES[0].to_hex(),
            corner_radius: "look".into(),
            border_width: "look".into(),
            animation: "normal".into(),
            spacing: "normal".into(),
        }
    }
}

impl ThemeChoice {
    pub fn to_settings(&self) -> ThemeSettings {
        let look = match self.look.as_str() {
            id if SCHEMES.iter().any(|scheme| scheme.id == id) => Look::scheme(id),
            _ => Look::Native,
        };
        ThemeSettings {
            look,
            mode: match self.mode.as_str() {
                "light" => Mode::Light,
                "dark" => Mode::Dark,
                _ => Mode::System,
            },
            accent: match self.accent.as_str() {
                "look" => Accent::Look,
                "custom" => RgbColor::from_hex(&self.accent_color)
                    .map_or(Accent::System, Accent::Custom),
                _ => Accent::System,
            },
            corner_radius: match self.corner_radius.as_str() {
                "disabled" => Some(CornerRadius::Disabled),
                "small" => Some(CornerRadius::Small),
                "medium" => Some(CornerRadius::Medium),
                "large" => Some(CornerRadius::Large),
                "circle" => Some(CornerRadius::Circle),
                _ => None,
            },
            border_width: match self.border_width.as_str() {
                "disabled" => Some(BorderWidth::Disabled),
                "thin" => Some(BorderWidth::Thin),
                "default" => Some(BorderWidth::Default),
                "thick" => Some(BorderWidth::Thick),
                _ => None,
            },
            animation_speed: match self.animation.as_str() {
                "slow" => AnimationSpeed::Slow,
                "fast" => AnimationSpeed::Fast,
                _ => AnimationSpeed::Normal,
            },
            animations_enabled: self.animation != "off",
            ui_scale: match self.spacing.as_str() {
                "compact" => 0.75,
                "wide" => 1.5,
                _ => 1.0,
            },
            ..ThemeSettings::default()
        }
    }
}

/// A look to choose, with the colors its picture is drawn in.
#[derive(Debug, Clone, PartialEq)]
pub struct LookPreview {
    pub id: &'static str,
    pub name: &'static str,
    pub background: RgbColor,
    pub surface: RgbColor,
    pub text: RgbColor,
    pub accent: RgbColor,
}

/// Every look there is, as it is in the mode `choice` gives here. The
/// platform's own comes first, then Origiri's.
pub fn look_previews(choice: &ThemeChoice, env: &Environment) -> Vec<LookPreview> {
    let native = std::iter::once((NATIVE, "System"));
    let schemes = SCHEMES.iter().map(|scheme| (scheme.id, scheme.name));
    debug_assert_eq!(SCHEMES[0].id, ORIGIRI);
    native
        .chain(schemes)
        .map(|(id, name)| {
            // Its own accent: the picture shows the look, not the choice.
            let accent = if id == NATIVE { "system" } else { "look" };
            let shown = ThemeChoice {
                look: id.into(),
                accent: accent.into(),
                ..choice.clone()
            };
            let colors = resolve(&shown.to_settings(), env).colors;
            let rgb = |c: origiri_theme::Rgba| RgbColor::new(c.r, c.g, c.b);
            LookPreview {
                id,
                name,
                background: rgb(colors.background),
                surface: rgb(colors.surface),
                text: rgb(colors.text_primary),
                accent: rgb(colors.accent),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_platform_s_own_look() {
        let settings = ThemeChoice::default().to_settings();
        assert_eq!(settings.look, Look::Native);
        assert_eq!((settings.mode, settings.accent), (Mode::System, Accent::System));
        assert_eq!((settings.corner_radius, settings.border_width), (None, None));
        assert!(settings.animations_enabled);
        assert_eq!(settings.ui_scale, 1.0);
    }

    #[test]
    fn every_name_a_screen_offers_means_something() {
        let base = ThemeChoice::default().to_settings();
        let with = |change: &dyn Fn(&mut ThemeChoice)| {
            let mut choice = ThemeChoice::default();
            change(&mut choice);
            choice.to_settings()
        };
        for mode in ["light", "dark"] {
            assert_ne!(with(&|c| c.mode = mode.into()), base, "{mode}");
        }
        for accent in ["look", "custom"] {
            assert_ne!(with(&|c| c.accent = accent.into()), base, "{accent}");
        }
        for radius in ["disabled", "small", "medium", "large", "circle"] {
            assert_ne!(with(&|c| c.corner_radius = radius.into()), base, "{radius}");
        }
        for border in ["disabled", "thin", "default", "thick"] {
            assert_ne!(with(&|c| c.border_width = border.into()), base, "{border}");
        }
        for animation in ["off", "slow", "fast"] {
            assert_ne!(with(&|c| c.animation = animation.into()), base, "{animation}");
        }
        for spacing in ["compact", "wide"] {
            assert_ne!(with(&|c| c.spacing = spacing.into()), base, "{spacing}");
        }
    }

    #[test]
    fn a_file_with_parts_missing_or_unknown_still_loads() {
        let choice: ThemeChoice =
            serde_json::from_str(r#"{ "look": "gone", "mode": "dark", "newer": 1 }"#).unwrap();
        let settings = choice.to_settings();
        assert_eq!((settings.look, settings.mode), (Look::Native, Mode::Dark));

        let bad = ThemeChoice {
            accent: "custom".into(),
            accent_color: "no color".into(),
            ..ThemeChoice::default()
        };
        assert_eq!(bad.to_settings().accent, Accent::System);
    }

    #[test]
    fn a_picture_shows_its_look_in_the_chosen_mode() {
        let env = Environment::default();
        let looks = |mode: &str| {
            let choice = ThemeChoice {
                mode: mode.into(),
                ..ThemeChoice::default()
            };
            look_previews(&choice, &env)
        };
        let (dark, light) = (looks("dark"), looks("light"));
        assert_eq!(dark.len(), SCHEMES.len() + 1);
        assert_eq!((dark[0].id, dark[1].id), (NATIVE, ORIGIRI));
        for (dark, light) in dark.iter().zip(&light) {
            assert_ne!(dark.background, light.background, "{}", dark.id);
        }
    }
}
