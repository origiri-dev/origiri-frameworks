//! The theme the user chose, by names: what a settings file stores and what
//! the choices on a settings screen are called.

use origiri_theme::palette::presets::SchemeVariant;
use origiri_theme::palette::{RgbColor, contrasting_text_color};
use origiri_theme::{Accent, AnimationSpeed, BorderWidth, CornerRadius, Look, ThemeSettings};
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
    /// `system` (what the system shows), `fixed` (the variant `fixed`) or
    /// `light-dark` (`light` or `dark`, as the system is).
    pub look: String,
    /// The id of a [`SchemeVariant`], as are the next two. Those the look does
    /// not use are kept for when it does.
    pub fixed: String,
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
            look: "system".into(),
            fixed: "origiri/dark".into(),
            light: "origiri/light".into(),
            dark: "origiri/dark".into(),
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
        let variant = |id: &str, default: &str| {
            SchemeVariant::from_id(id)
                .or_else(|| SchemeVariant::from_id(default))
                .expect("the defaults are in the catalogue")
                .into()
        };
        let default = Self::default();
        ThemeSettings {
            look: match self.look.as_str() {
                "fixed" => Look::Fixed(variant(&self.fixed, &default.fixed)),
                "light-dark" => Look::LightDark {
                    light: variant(&self.light, &default.light),
                    dark: variant(&self.dark, &default.dark),
                },
                _ => Look::System,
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

/// A variant to choose, with the colors its picture is drawn in.
#[derive(Debug, Clone, PartialEq)]
pub struct LookPreview {
    /// As [`ThemeChoice`] stores it.
    pub id: String,
    pub name: &'static str,
    pub background: RgbColor,
    pub surface: RgbColor,
    pub text: RgbColor,
    pub accent: RgbColor,
    /// What reads on the accent.
    pub on_accent: RgbColor,
}

/// The variants of one scheme.
#[derive(Debug, Clone, PartialEq)]
pub struct LookFamily {
    pub name: &'static str,
    /// How many there are in the families before it.
    pub first: usize,
    pub looks: Vec<LookPreview>,
}

/// Every variant of every scheme, Origiri's first.
pub fn look_families() -> Vec<LookFamily> {
    let mut families: Vec<LookFamily> = Vec::new();
    for (index, variant) in SchemeVariant::all().enumerate() {
        let (scheme, info) = (variant.scheme().name, variant.info());
        if families.last().is_none_or(|family| family.name != scheme) {
            families.push(LookFamily {
                name: scheme,
                first: index,
                looks: Vec::new(),
            });
        }
        let look = LookPreview {
            id: variant.id(),
            name: info.name,
            background: info.preset.base,
            surface: info.preset.button,
            text: info.preset.text,
            accent: info.default_accent,
            on_accent: contrasting_text_color(info.default_accent),
        };
        families
            .last_mut()
            .expect("one was just made")
            .looks
            .push(look);
    }
    families
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_theme::palette::presets::origiri;
    use origiri_theme::{ColorScheme, Environment, resolve};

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
        for look in ["fixed", "light-dark"] {
            assert_ne!(with(&|c| c.look = look.into()), base, "{look}");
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
            serde_json::from_str(r#"{ "look": "fixed", "fixed": "gone/dark", "newer": 1 }"#)
                .unwrap();
        assert_eq!(
            choice.to_settings().look,
            Look::Fixed(origiri(ColorScheme::Dark).into())
        );
        let choice: ThemeChoice = serde_json::from_str(r#"{ "look": "gone" }"#).unwrap();
        assert_eq!(choice.to_settings().look, Look::System);

        let bad = ThemeChoice {
            accent: "custom".into(),
            accent_color: "no color".into(),
            ..ThemeChoice::default()
        };
        assert_eq!(bad.to_settings().accent, Accent::System);
    }

    #[test]
    fn every_picture_is_of_a_look_that_can_be_chosen() {
        let families = look_families();
        assert!(
            families
                .windows(2)
                .all(|f| f[0].first + f[0].looks.len() == f[1].first)
        );
        for look in families.into_iter().flat_map(|family| family.looks) {
            let choice = ThemeChoice {
                look: "fixed".into(),
                fixed: look.id.clone(),
                accent: "look".into(),
                ..ThemeChoice::default()
            };
            let colors = resolve(&choice.to_settings(), &Environment::default()).colors;
            let rgb = |c: origiri_theme::Rgba| RgbColor::new(c.r, c.g, c.b);
            assert_eq!(rgb(colors.background), look.background, "{}", look.id);
            assert_eq!(rgb(colors.surface), look.surface, "{}", look.id);
            assert_eq!(rgb(colors.text_primary), look.text, "{}", look.id);
            assert_eq!(rgb(colors.accent), look.accent, "{}", look.id);
        }
    }

    #[test]
    fn the_two_halves_are_chosen_apart() {
        let choice = ThemeChoice {
            look: "light-dark".into(),
            light: "flexoki/light".into(),
            dark: "catppuccin/frappe".into(),
            ..ThemeChoice::default()
        };
        let Look::LightDark { light, dark } = choice.to_settings().look else {
            panic!("{choice:?}");
        };
        assert_eq!(
            light,
            SchemeVariant::from_id("flexoki/light").unwrap().into()
        );
        assert_eq!(
            dark,
            SchemeVariant::from_id("catppuccin/frappe").unwrap().into()
        );
    }
}
