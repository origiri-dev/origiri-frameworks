use std::collections::HashMap;
use std::path::PathBuf;

/// Returns the path to the `@origiri` Slint UI library directory.
///
/// Prefers `DEP_ORIGIRI_UI_DIR` (or legacy `DEP_ORIGIRI_SLINT_UI_DIR`) when
/// explicitly provided by Cargo `links`, otherwise resolves directly from
/// [`origiri::UI_DIR`].
pub fn ui_dir() -> PathBuf {
    for env_var in &["DEP_ORIGIRI_UI_DIR", "DEP_ORIGIRI_SLINT_UI_DIR"] {
        if let Ok(dir) = std::env::var(env_var) {
            let path = PathBuf::from(dir);
            if path.exists() {
                return path;
            }
        }
    }
    let direct = PathBuf::from(origiri::UI_DIR);
    if direct.exists() {
        return direct;
    }
    panic!("origiri UI directory not found at {}", direct.display());
}

/// Returns the path to the `@origiri-icons` Slint UI library directory.
///
/// Prefers `DEP_ORIGIRI_ICONS_UI_DIR` when explicitly provided by Cargo
/// `links`, otherwise resolves directly from [`origiri_icons::UI_DIR`] so
/// consumers do not need `origiri-icons` in `[dependencies]` solely for Slint
/// compilation.
pub fn icons_ui_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("DEP_ORIGIRI_ICONS_UI_DIR") {
        let path = PathBuf::from(dir);
        if path.exists() {
            return path;
        }
    }
    let direct = PathBuf::from(origiri_icons::UI_DIR);
    if direct.exists() {
        return direct;
    }
    panic!(
        "origiri-icons UI directory not found at {}",
        direct.display()
    );
}

fn optional_ui_dir(
    dep_env_var: &str,
    self_relative: &str,
    consumer_relatives: &[&str],
) -> Option<PathBuf> {
    if let Ok(dir) = std::env::var(dep_env_var) {
        let path = PathBuf::from(dir);
        if path.exists() {
            return Some(path);
        }
    }
    let from_self = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(self_relative);
    if from_self.exists() {
        return Some(from_self);
    }
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let manifest_path = PathBuf::from(manifest);
        for rel in consumer_relatives {
            let candidate = manifest_path.join(rel);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Returns the path to the `@origiri-mobile` Slint UI library directory,
/// or `None` if unavailable.
pub fn mobile_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_MOBILE_UI_DIR",
        "../origiri-mobile/ui",
        &[
            "../crates/origiri-mobile/ui",
            "../origiri-mobile/ui",
            "../../origiri-mobile/ui",
            "../../../origiri-frameworks/crates/origiri-mobile/ui",
        ],
    )
}

/// Returns the path to the `@origiri-keyboard` Slint UI library directory,
/// or `None` if unavailable.
pub fn keyboard_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_KEYBOARD_UI_DIR",
        "../../views/keyboard/ui",
        &[
            "../views/keyboard/ui",
            "../../views/keyboard/ui",
            "../../../origiri-frameworks/views/keyboard/ui",
        ],
    )
}

/// Returns the path to the `@origiri-shortcuts` Slint UI library directory,
/// or `None` if unavailable.
pub fn shortcuts_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_SHORTCUTS_UI_DIR",
        "../../views/shortcuts/ui",
        &[
            "../views/shortcuts/ui",
            "../../views/shortcuts/ui",
            "../../../origiri-frameworks/views/shortcuts/ui",
        ],
    )
}

/// Returns the path to the `@origiri-overlay` Slint UI library directory,
/// or `None` if unavailable.
pub fn overlay_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_OVERLAY_UI_DIR",
        "../../views/overlay/ui",
        &[
            "../views/overlay/ui",
            "../../views/overlay/ui",
            "../../../origiri-frameworks/views/overlay/ui",
        ],
    )
}

/// Returns the path to the `@origiri-explorer` Slint UI library directory,
/// or `None` if unavailable.
pub fn explorer_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_EXPLORER_UI_DIR",
        "../../views/explorer/ui",
        &[
            "../views/explorer/ui",
            "../../views/explorer/ui",
            "../../../origiri-frameworks/views/explorer/ui",
        ],
    )
}

/// Returns the path to the `@origiri-installer` Slint UI library directory,
/// or `None` if unavailable.
pub fn installer_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_INSTALLER_UI_DIR",
        "../../views/installer/ui",
        &[
            "../views/installer/ui",
            "../../views/installer/ui",
            "../../../origiri-frameworks/views/installer/ui",
        ],
    )
}

/// Returns the path to the `@origiri-calendar` Slint UI library directory,
/// or `None` if unavailable.
pub fn calendar_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_CALENDAR_UI_DIR",
        "../../views/calendar/ui",
        &[
            "../views/calendar/ui",
            "../../views/calendar/ui",
            "../../../origiri-frameworks/views/calendar/ui",
        ],
    )
}

/// Returns the path to the `@origiri-richtext` Slint UI library directory,
/// or `None` if unavailable.
pub fn richtext_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_RICHTEXT_UI_DIR",
        "../../views/richtext/ui",
        &[
            "../views/richtext/ui",
            "../../views/richtext/ui",
            "../../../origiri-frameworks/views/richtext/ui",
        ],
    )
}

/// Returns the path to the `@origiri-settings` Slint UI library directory,
/// or `None` if unavailable.
pub fn settings_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_SETTINGS_UI_DIR",
        "../../views/settings/ui",
        &[
            "../views/settings/ui",
            "../../views/settings/ui",
            "../../../origiri-frameworks/views/settings/ui",
        ],
    )
}

/// Returns the path to the `@origiri-timeline` Slint UI library directory,
/// or `None` if unavailable.
pub fn timeline_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_TIMELINE_UI_DIR",
        "../../views/timeline/ui",
        &[
            "../views/timeline/ui",
            "../../views/timeline/ui",
            "../../../origiri-frameworks/views/timeline/ui",
        ],
    )
}

/// Returns the path to the `@origiri-keyframes` Slint UI library directory,
/// or `None` if unavailable.
pub fn keyframes_ui_dir() -> Option<PathBuf> {
    optional_ui_dir(
        "DEP_ORIGIRI_KEYFRAMES_UI_DIR",
        "../../views/keyframes/ui",
        &[
            "../views/keyframes/ui",
            "../../views/keyframes/ui",
            "../../../origiri-frameworks/views/keyframes/ui",
        ],
    )
}

/// Returns a HashMap mapping `"origiri"` and `"origiri-icons"` to their UI
/// directory paths, plus `"origiri-mobile"`, `"origiri-keyboard"`,
/// `"origiri-overlay"`, `"origiri-explorer"`, `"origiri-installer"`,
/// `"origiri-richtext"`, `"origiri-settings"`, `"origiri-timeline"` and `"origiri-keyframes"` when
/// those are also available.
pub fn library_paths() -> HashMap<String, PathBuf> {
    let mut paths = HashMap::new();
    paths.insert("origiri".to_string(), ui_dir());
    paths.insert("origiri-icons".to_string(), icons_ui_dir());
    if let Some(mobile_dir) = mobile_ui_dir() {
        paths.insert("origiri-mobile".to_string(), mobile_dir);
    }
    if let Some(keyboard_dir) = keyboard_ui_dir() {
        paths.insert("origiri-keyboard".to_string(), keyboard_dir);
    }
    if let Some(shortcuts_dir) = shortcuts_ui_dir() {
        paths.insert("origiri-shortcuts".to_string(), shortcuts_dir);
    }
    if let Some(overlay_dir) = overlay_ui_dir() {
        paths.insert("origiri-overlay".to_string(), overlay_dir);
    }
    if let Some(explorer_dir) = explorer_ui_dir() {
        paths.insert("origiri-explorer".to_string(), explorer_dir);
    }
    if let Some(installer_dir) = installer_ui_dir() {
        paths.insert("origiri-installer".to_string(), installer_dir);
    }
    if let Some(calendar_dir) = calendar_ui_dir() {
        paths.insert("origiri-calendar".to_string(), calendar_dir);
    }
    if let Some(richtext_dir) = richtext_ui_dir() {
        paths.insert("origiri-richtext".to_string(), richtext_dir);
    }
    if let Some(settings_dir) = settings_ui_dir() {
        paths.insert("origiri-settings".to_string(), settings_dir);
    }
    if let Some(timeline_dir) = timeline_ui_dir() {
        paths.insert("origiri-timeline".to_string(), timeline_dir);
    }
    if let Some(keyframes_dir) = keyframes_ui_dir() {
        paths.insert("origiri-keyframes".to_string(), keyframes_dir);
    }
    paths
}

/// Injects the `@origiri` library path into a `slint_build::CompilerConfiguration`.
pub fn configure(config: slint_build::CompilerConfiguration) -> slint_build::CompilerConfiguration {
    config.with_library_paths(library_paths())
}

/// Generates `$OUT_DIR/embedded_msi.rs` from `<ENV_PREFIX>_EMBEDDED_MSI` and
/// `<ENV_PREFIX>_EMBEDDED_PRODUCT_CODE`.
///
/// The generated module defines:
/// - `pub const EMBEDDED_MSI: &[u8]` (`include_bytes!(...)` when set, `&[]` otherwise)
/// - `pub const EMBEDDED_PRODUCT_CODE: Option<&str>`
pub fn embed_msi_from_env(env_prefix: &str) {
    let msi_var = format!("{env_prefix}_EMBEDDED_MSI");
    let code_var = format!("{env_prefix}_EMBEDDED_PRODUCT_CODE");
    println!("cargo:rerun-if-env-changed={msi_var}");
    println!("cargo:rerun-if-env-changed={code_var}");

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set by Cargo"));
    let contents = embedded_msi_source(
        std::env::var(&msi_var).ok().as_deref(),
        std::env::var(&code_var).ok().as_deref(),
        &msi_var,
    );
    if let Some((canonical, _)) = &contents.0 {
        println!("cargo:rerun-if-changed={}", canonical.display());
    }
    std::fs::write(out_dir.join("embedded_msi.rs"), contents.1).expect("write embedded_msi.rs");
}

fn embedded_msi_source(
    msi_path: Option<&str>,
    product_code: Option<&str>,
    msi_var: &str,
) -> (Option<(PathBuf, ())>, String) {
    let (resolved, msi_line) = match msi_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let path = std::fs::canonicalize(raw).unwrap_or_else(|err| {
                panic!("{msi_var} `{raw}` could not be resolved: {err}");
            });
            let line = format!(
                "pub const EMBEDDED_MSI: &[u8] = include_bytes!(r#\"{}\"#);\n",
                path.display()
            );
            (Some((path, ())), line)
        }
        None => (None, "pub const EMBEDDED_MSI: &[u8] = &[];\n".to_string()),
    };
    let code_line = match product_code.map(str::trim).filter(|s| !s.is_empty()) {
        Some(code) => format!("pub const EMBEDDED_PRODUCT_CODE: Option<&str> = Some({code:?});\n"),
        None => "pub const EMBEDDED_PRODUCT_CODE: Option<&str> = None;\n".to_string(),
    };
    (resolved, format!("{msi_line}{code_line}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_keyboard_ui_dir_and_registers_library_path() {
        let dir = keyboard_ui_dir().expect("views/keyboard/ui should be discoverable");
        assert!(dir.join("keyboard_view.slint").is_file());

        let paths = library_paths();
        assert_eq!(paths.get("origiri-keyboard"), Some(&dir));
    }

    #[test]
    fn discovers_explorer_ui_dir_and_registers_library_path() {
        let dir = explorer_ui_dir().expect("views/explorer/ui should be discoverable");
        assert!(dir.join("file_picker.slint").is_file());

        let paths = library_paths();
        assert_eq!(paths.get("origiri-explorer"), Some(&dir));
    }

    #[test]
    fn discovers_overlay_ui_dir_and_registers_library_path() {
        let dir = overlay_ui_dir().expect("views/overlay/ui should be discoverable");
        assert!(dir.join("radial_menu.slint").is_file());

        let paths = library_paths();
        assert_eq!(paths.get("origiri-overlay"), Some(&dir));
    }

    #[test]
    fn discovers_richtext_ui_dir_and_registers_library_path() {
        let dir = richtext_ui_dir().expect("views/richtext/ui should be discoverable");
        assert!(dir.join("flow_view.slint").is_file());

        let paths = library_paths();
        assert_eq!(paths.get("origiri-richtext"), Some(&dir));
    }

    #[test]
    fn discovers_installer_ui_dir_and_registers_library_path() {
        let dir = installer_ui_dir().expect("views/installer/ui should be discoverable");
        assert!(dir.join("installer_view.slint").is_file());

        let paths = library_paths();
        assert_eq!(paths.get("origiri-installer"), Some(&dir));
    }

    #[test]
    fn embedded_msi_source_handles_empty_and_present_inputs() {
        let (_, empty) = embedded_msi_source(None, Some("  "), "APP_EMBEDDED_MSI");
        assert!(empty.contains("EMBEDDED_MSI: &[u8] = &[];"));
        assert!(empty.contains("EMBEDDED_PRODUCT_CODE: Option<&str> = None;"));

        let existing = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let (resolved, populated) = embedded_msi_source(
            Some(existing.to_str().unwrap()),
            Some("{1234-5678}"),
            "APP_EMBEDDED_MSI",
        );
        assert!(resolved.is_some());
        assert!(populated.contains("include_bytes!"));
        assert!(populated.contains("Some(\"{1234-5678}\")"));
    }
}
