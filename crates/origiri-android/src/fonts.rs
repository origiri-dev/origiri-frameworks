//! Android system font fallback repair for Slint (`fontique_012`).

/// Registers common Android system CJK and fallback fonts with Slint's shared
/// fontique collection so Japanese/CJK text renders cleanly without tofu glyphs.
///
/// On non-Android targets this is a no-op.
pub fn repair_fallbacks() {
    #[cfg(target_os = "android")]
    {
        use std::sync::Arc;
        use slint::fontique_012::{fontique, shared_collection};

        const CANDIDATES: &[&str] = &[
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/NotoSerifCJK-Regular.ttc",
            "/system/fonts/NotoSansJP-Regular.otf",
            "/system/fonts/DroidSansFallback.ttf",
        ];
        const CJK_SCRIPTS: &[[u8; 4]] = &[*b"Hira", *b"Kana", *b"Hani", *b"Hang"];

        let mut collection = shared_collection();
        for path in CANDIDATES {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let blob = fontique::Blob::new(Arc::new(bytes));
            let registered = collection.register_fonts(blob, None);
            for script_tag in CJK_SCRIPTS {
                let key = fontique::FallbackKey::new(fontique::Script::from_bytes(*script_tag), None);
                collection.append_fallbacks(key, registered.iter().map(|(id, _)| *id));
            }
        }
    }
}
