//! Language tags and localized application text.

use std::collections::BTreeMap;
use std::fmt;

/// A BCP 47 language tag (`en`, `ja`, `pt-BR`, `zh-Hant-TW`), normalized on creation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lang(Box<str>);

impl Lang {
    /// Normalizes `tag`: the primary subtag is lowercase, a 2-letter region is
    /// uppercase, a 4-letter script is title case. `_` is accepted as a separator.
    pub fn new(tag: &str) -> Self {
        let mut parts = tag.trim().split(['-', '_']).filter(|p| !p.is_empty());
        let mut out = parts.next().unwrap_or("en").to_ascii_lowercase();
        for part in parts {
            out.push('-');
            match part.len() {
                2 => out.push_str(&part.to_ascii_uppercase()),
                4 => {
                    let lower = part.to_ascii_lowercase();
                    let mut chars = lower.chars();
                    if let Some(first) = chars.next() {
                        out.push(first.to_ascii_uppercase());
                        out.extend(chars);
                    }
                }
                _ => out.push_str(&part.to_ascii_lowercase()),
            }
        }
        Self(out.into_boxed_str())
    }

    pub fn en() -> Self {
        Self::new("en")
    }

    pub fn ja() -> Self {
        Self::new("ja")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The primary language subtag (`pt` for `pt-BR`).
    pub fn primary(&self) -> &str {
        self.0.split('-').next().unwrap_or("en")
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Application-defined text in several languages. English is the required fallback.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text(BTreeMap<Lang, String>);

impl Text {
    pub fn en(text: impl Into<String>) -> Self {
        Self::default().with(Lang::en(), text)
    }

    /// English plus Japanese, the pair most applications ship.
    pub fn en_ja(en: impl Into<String>, ja: impl Into<String>) -> Self {
        Self::en(en).with(Lang::ja(), ja)
    }

    pub fn with(mut self, lang: Lang, text: impl Into<String>) -> Self {
        self.0.insert(lang, text.into());
        self
    }

    pub fn has_en(&self) -> bool {
        self.0.contains_key(&Lang::en())
    }

    /// Resolves for `lang`: exact tag, then same primary language, then English,
    /// then any entry, then empty.
    pub fn get(&self, lang: &Lang) -> &str {
        if let Some(text) = self.0.get(lang) {
            return text;
        }
        if let Some((_, text)) = self.0.iter().find(|(l, _)| l.primary() == lang.primary()) {
            return text;
        }
        if let Some(text) = self.0.get(&Lang::en()) {
            return text;
        }
        self.0.values().next().map_or("", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_normalized() {
        assert_eq!(Lang::new("JA").as_str(), "ja");
        assert_eq!(Lang::new("pt_br").as_str(), "pt-BR");
        assert_eq!(Lang::new("zh-hant-tw").as_str(), "zh-Hant-TW");
        assert_eq!(Lang::new("pt-BR").primary(), "pt");
        assert_eq!(Lang::new("").as_str(), "en");
    }

    #[test]
    fn text_falls_back_primary_then_english() {
        let text = Text::en("hello")
            .with(Lang::ja(), "こんにちは")
            .with(Lang::new("pt-BR"), "olá");
        assert_eq!(text.get(&Lang::ja()), "こんにちは");
        assert_eq!(text.get(&Lang::new("ja-JP")), "こんにちは");
        assert_eq!(text.get(&Lang::new("pt-PT")), "olá");
        assert_eq!(text.get(&Lang::new("fr")), "hello");
        assert_eq!(Text::default().get(&Lang::en()), "");
        assert!(text.has_en());
    }
}
