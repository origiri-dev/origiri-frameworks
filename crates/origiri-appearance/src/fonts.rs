//! Installed system font enumeration and filtering for `origiri::FontPicker`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFont {
    pub family: String,
    pub monospaced: bool,
}

/// Returns all unique installed font families sorted case-insensitively.
pub fn system_fonts() -> &'static [SystemFont] {
    static FONTS: OnceLock<Vec<SystemFont>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut map: BTreeMap<String, (String, bool)> = BTreeMap::new();
        for face in db.faces() {
            for (family, _) in &face.families {
                let key = family.to_lowercase();
                map.entry(key)
                    .and_modify(|(_, mono)| *mono |= face.monospaced)
                    .or_insert_with(|| (family.clone(), face.monospaced));
            }
        }
        map.into_values()
            .map(|(family, monospaced)| SystemFont { family, monospaced })
            .collect()
    })
}

/// Filters installed fonts by case-insensitive substring `query` and optional `mono_only`.
pub fn filter_fonts(query: &str, mono_only: bool) -> Vec<SystemFont> {
    let q = query.trim().to_lowercase();
    system_fonts()
        .iter()
        .filter(|f| {
            (!mono_only || f.monospaced) && (q.is_empty() || f.family.to_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_fonts_is_sorted_and_unique() {
        let fonts = system_fonts();
        for pair in fonts.windows(2) {
            assert!(pair[0].family.to_lowercase() <= pair[1].family.to_lowercase());
            assert_ne!(pair[0].family.to_lowercase(), pair[1].family.to_lowercase());
        }
    }

    #[test]
    fn filter_fonts_respects_mono_and_query() {
        let monos = filter_fonts("", true);
        assert!(monos.iter().all(|f| f.monospaced));
        let narrow = filter_fonts("zzzz_no_such_font_xyz", false);
        assert!(narrow.is_empty());
    }
}
