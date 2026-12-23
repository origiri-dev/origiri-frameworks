//! The resolved tokens by Slint property name, for name-based consumers
//! (specimen runs set them on an interpreted stage).

use origiri::NamedColorToken;
use origiri_theme::{ResolvedTheme, Rgba};

/// A `Tokens` property's value.
#[derive(Debug, Clone, PartialEq)]
pub enum NamedToken {
    Color(Rgba),
    /// A ground's `GroundColors`, as `(field name, color)` pairs.
    Ground(Vec<(String, Rgba)>),
    Number(f64),
}

/// Every resolved `Tokens` property of `theme` as presented (over its
/// window material, if one is shown), by Slint name: the same list the live
/// app pushes.
pub fn named_tokens(theme: &ResolvedTheme) -> Vec<(String, NamedToken)> {
    let colors = origiri::color_tokens_by_name!(theme.presented())
        .into_iter()
        .map(|(name, token)| {
            let token = match token {
                NamedColorToken::Color(color) => NamedToken::Color(color),
                NamedColorToken::Ground(colors) => NamedToken::Ground(colors),
            };
            (name, token)
        });
    let scalars = origiri::scalar_tokens_by_name!(theme)
        .into_iter()
        .map(|(name, value)| (name, NamedToken::Number(value)));
    colors.chain(scalars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_theme::{Environment, ThemeSettings};

    #[test]
    fn every_resolved_token_is_named_once() {
        let theme = origiri_theme::resolve(&ThemeSettings::default(), &Environment::default());
        let names: Vec<String> = named_tokens(&theme)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        for expected in [
            "background",
            "on-surface",
            "corner-radius",
            "spacing-large",
            "anim-long",
        ] {
            assert!(names.iter().any(|n| n == expected), "{expected} missing");
        }
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
    }
}
