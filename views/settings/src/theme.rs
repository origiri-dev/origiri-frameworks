//! The theme the user chose, by names: what a settings file stores and what
//! the choices on a settings screen are called.

use origiri_theme::palette::RgbColor;
use origiri_theme::palette::presets::{SchemeVariant, origiri};
use origiri_theme::{
    Accent, AnimationSpeed, BorderWidth, ColorScheme, CornerRadius, Look, ThemeSettings,
};
use serde::{Deserialize, Serialize};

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
/// scheme that is gone) means the default. It does not cover a Material look
/// or a window material, which no app offers to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeChoice {
    /// `light`, `dark`, or `system`: as the system is.
    pub mode: String,
    /// While the mode is `system`: the system's own colors, rather than the
    /// two themes.
    pub system_colors: bool,
    /// The light theme and the dark one: the id of a [`SchemeVariant`] of that
    /// kind each.
    pub light: String,
    pub dark: String,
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
    /// What the system shows.
    fn default() -> Self {
        Self {
            mode: "system".into(),
            system_colors: true,
            light: origiri(ColorScheme::Light).id(),
            dark: origiri(ColorScheme::Dark).id(),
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
        let theme = |id: &str, kind| {
            SchemeVariant::from_id(id)
                .filter(|variant| variant.info().color_scheme == kind)
                .unwrap_or_else(|| origiri(kind))
                .into()
        };
        let light = theme(&self.light, ColorScheme::Light);
        let dark = theme(&self.dark, ColorScheme::Dark);
        ThemeSettings {
            look: match self.mode.as_str() {
                "light" => Look::Fixed(light),
                "dark" => Look::Fixed(dark),
                _ if self.system_colors => Look::System,
                _ => Look::LightDark { light, dark },
            },
            accent: match self.accent.as_str() {
                "look" => Accent::Look,
                "custom" => {
                    RgbColor::from_hex(&self.accent_color).map_or(Accent::System, Accent::Custom)
                }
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

/// A theme to choose, with the colors it is known by.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeOption {
    /// As [`ThemeChoice`] stores it.
    pub id: String,
    /// The scheme's name and the variant's.
    pub name: String,
    pub background: RgbColor,
    pub surface: RgbColor,
    pub accent: RgbColor,
}

/// Every light theme there is, or every dark one; Origiri's first.
pub fn theme_options(kind: ColorScheme) -> Vec<ThemeOption> {
    SchemeVariant::all()
        .filter(|variant| variant.info().color_scheme == kind)
        .map(|variant| {
            let info = variant.info();
            ThemeOption {
                id: variant.id(),
                name: format!("{} {}", variant.scheme().name, info.name),
                background: info.preset.base,
                surface: info.preset.button,
                accent: info.default_accent,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_theme::{Environment, resolve};

    #[test]
    fn the_default_is_what_the_system_shows() {
        let settings = ThemeChoice::default().to_settings();
        assert_eq!(settings.look, Look::System);
        assert_eq!(settings.accent, Accent::System);
        assert_eq!(
            (settings.corner_radius, settings.border_width),
            (None, None)
        );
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
        assert_ne!(with(&|c| c.system_colors = false), base);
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
            assert_ne!(
                with(&|c| c.animation = animation.into()),
                base,
                "{animation}"
            );
        }
        for spacing in ["compact", "wide"] {
            assert_ne!(with(&|c| c.spacing = spacing.into()), base, "{spacing}");
        }
    }

    #[test]
    fn a_file_with_parts_missing_or_unknown_still_loads() {
        let choice: ThemeChoice =
            serde_json::from_str(r#"{ "mode": "dark", "dark": "gone/dark", "newer": 1 }"#).unwrap();
        assert_eq!(
            choice.to_settings().look,
            Look::Fixed(origiri(ColorScheme::Dark).into())
        );
        let choice: ThemeChoice = serde_json::from_str(r#"{ "mode": "gone" }"#).unwrap();
        assert_eq!(choice.to_settings().look, Look::System);

        let bad = ThemeChoice {
            accent: "custom".into(),
            accent_color: "no color".into(),
            ..ThemeChoice::default()
        };
        assert_eq!(bad.to_settings().accent, Accent::System);
    }

    #[test]
    fn every_theme_offered_is_one_of_its_kind_with_its_colors() {
        for kind in [ColorScheme::Light, ColorScheme::Dark] {
            let options = theme_options(kind);
            assert_eq!(options[0].id, origiri(kind).id());
            for option in options {
                let mut choice = ThemeChoice {
                    accent: "look".into(),
                    ..ThemeChoice::default()
                };
                if kind.is_dark() {
                    (choice.mode, choice.dark) = ("dark".into(), option.id.clone());
                } else {
                    (choice.mode, choice.light) = ("light".into(), option.id.clone());
                }
                let colors = resolve(&choice.to_settings(), &Environment::default()).colors;
                let rgb = |c: origiri_theme::Rgba| RgbColor::new(c.r, c.g, c.b);
                assert_eq!(rgb(colors.background), option.background, "{}", option.id);
                assert_eq!(rgb(colors.surface), option.surface, "{}", option.id);
                assert_eq!(rgb(colors.accent), option.accent, "{}", option.id);
            }
        }
    }

    #[test]
    fn the_light_and_the_dark_theme_are_chosen_apart() {
        let choice = ThemeChoice {
            system_colors: false,
            light: "flexoki/light".into(),
            dark: "catppuccin/frappe".into(),
            ..ThemeChoice::default()
        };
        let theme = |id| SchemeVariant::from_id(id).unwrap().into();
        let (light, dark) = (theme("flexoki/light"), theme("catppuccin/frappe"));
        assert_eq!(choice.to_settings().look, Look::LightDark { light, dark });

        // A dark theme is no light one.
        let choice = ThemeChoice {
            mode: "light".into(),
            light: "catppuccin/frappe".into(),
            ..ThemeChoice::default()
        };
        let light = origiri(ColorScheme::Light).into();
        assert_eq!(choice.to_settings().look, Look::Fixed(light));
    }
}
