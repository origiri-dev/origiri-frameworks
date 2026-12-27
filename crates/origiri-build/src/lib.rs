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

/// Compiles an app's `.slint` file, like `slint_build::compile_with_config`,
/// and writes `$OUT_DIR/mirror.rs`: a `mirror(main, other)` that keeps two
/// instances of `component` the same (`origiri_workspace::Mirror`).
///
/// `own` names the properties, callbacks and globals (as in Slint) each window
/// keeps to itself. Those of the panes and the theme are always so.
pub fn compile_mirrored(
    path: &str,
    component: &str,
    own: &[&str],
    config: slint_build::CompilerConfiguration,
) -> Result<(), slint_build::CompileError> {
    slint_build::compile_with_config(path, config)?;
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set by Cargo"));
    let stem = std::path::Path::new(path)
        .file_stem()
        .expect("a .slint file");
    let generated = std::fs::read_to_string(out_dir.join(stem).with_extension("rs"))
        .expect("the compiled .slint file");
    let own: Vec<String> = (["pane-cells", "pane-status", "pane-event", "Tokens"]
        .iter()
        .chain(own))
    .map(|name| name.replace('-', "_"))
    .collect();
    std::fs::write(
        out_dir.join("mirror.rs"),
        mirror_source(&generated, component, &own),
    )
    .expect("write mirror.rs");
    Ok(())
}

/// The mirror of `component`, from the Rust code Slint generated for it: each
/// property it can read and write, and each callback, of the component and of
/// its public globals.
fn mirror_source(generated: &str, component: &str, own: &[String]) -> String {
    let mut out = format!(
        "#[allow(unused_imports, unused_mut)]\nfn mirror(main: &{component}, other: &{component}) -> ::origiri_workspace::Mirror<{component}> {{\n    use ::slint::ComponentHandle as _;\n    let mut mirror = ::origiri_workspace::Mirror::new(main, other);\n"
    );
    // The component or global the lines belong to, as reached from a window.
    let mut at: Option<String> = None;
    let mut readable = "";
    for line in generated.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("impl ") {
            let name = rest.trim_start_matches("< 'a > ").trim_start_matches("r#");
            at = if name == format!("{component} {{") {
                Some("w".into())
            } else if let Some(global) = name.strip_suffix(" < 'a > {")
                && rest.starts_with("< 'a > r#")
                && !own.iter().any(|o| o == global)
            {
                Some(format!("w.global::<{global}>()"))
            } else {
                None
            };
        }
        let (Some(at), Some(function)) = (&at, line.strip_prefix("pub fn ")) else {
            continue;
        };
        let name = function.split(' ').next().unwrap_or_default();
        let is_own = |name: &str| own.iter().any(|o| o == name);
        if let Some(property) = name.strip_prefix("get_") {
            readable = property;
        } else if let Some(property) = name.strip_prefix("set_")
            && property == readable
            && !is_own(property)
        {
            out += &format!(
                "    mirror.property(|w| {at}.get_{property}(), |w, v| {at}.set_{property}(v));\n"
            );
        } else if let Some(callback) = name.strip_prefix("on_")
            && !is_own(callback)
            && let Some((_, signature)) = function.split_once("impl FnMut (")
            && let Some((arguments, result)) = signature.split_once(") ->")
        {
            let count = argument_count(arguments);
            let names = (0..count)
                .map(|i| format!("a{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            // One that answers may be asked by a binding, which must not
            // change anything.
            let answers = !result.trim_start().starts_with("()");
            let (take, give) = if answers {
                ("", "")
            } else {
                (
                    "        let handover = mirror.handover();\n",
                    "handover(); ",
                )
            };
            out += &format!(
                "    {{\n        let main = main.as_weak();\n        let w = other;\n{take}        {at}.on_{callback}(move |{names}| {{ {give}main.upgrade().map(|w| {at}.invoke_{callback}({names})).unwrap_or_default() }});\n    }}\n"
            );
        }
    }
    out + "    mirror\n}\n"
}

/// How many types a comma-separated list has.
fn argument_count(list: &str) -> usize {
    let mut depth = 0;
    let commas = list.chars().filter(|c| {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            _ => {}
        }
        *c == ',' && depth == 0
    });
    let commas = commas.count();
    let trailing = list.trim_end().ends_with(',');
    if list.trim().is_empty() {
        0
    } else {
        commas + usize::from(!trailing)
    }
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
    fn a_mirror_lists_what_both_windows_have() {
        let generated = "
     impl < 'a > r#Tokens < 'a > {
         pub fn get_accent (& self) -> sp :: Color {
         pub fn set_accent (& self , value : sp :: Color) {
     impl < 'a > r#Brush < 'a > {
         pub fn get_size (& self) -> f32 {
         pub fn set_size (& self , value : f32) {
     impl InnerApp {
         pub fn get_hidden (& self) -> f32 {
         pub fn set_hidden (& self , value : f32) {
     impl r#App {
         pub fn new () -> :: core :: result :: Result < Self , slint :: PlatformError > {
         pub fn get_name (& self) -> sp :: SharedString {
         pub fn set_name (& self , value : sp :: SharedString) {
         pub fn get_only_read (& self) -> bool {
         pub fn invoke_moved (& self , arg_0 : f32 , arg_1 : sp :: ModelRc < i32 > ,) -> bool {
         pub fn on_moved (& self , mut f : impl FnMut (f32 , sp :: ModelRc < i32 >) -> bool + 'static) {
         pub fn on_saved (& self , mut f : impl FnMut () -> () + 'static) {
         pub fn on_pane_event (& self , mut f : impl FnMut (r#PaneEvent) -> () + 'static) {
";
        let own = ["Tokens".to_string(), "pane_event".to_string()];
        let source = mirror_source(generated, "App", &own);
        for want in [
            "mirror.property(|w| w.get_name(), |w, v| w.set_name(v));",
            "mirror.property(|w| w.global::<Brush>().get_size(), |w, v| w.global::<Brush>().set_size(v));",
            "w.on_moved(move |a0, a1| { main.upgrade().map(|w| w.invoke_moved(a0, a1)).unwrap_or_default() });",
            "w.on_saved(move || { handover(); main.upgrade().map(|w| w.invoke_saved()).unwrap_or_default() });",
        ] {
            assert!(source.contains(want), "{want}\n{source}");
        }
        for unwanted in ["accent", "hidden", "only_read", "pane_event"] {
            assert!(!source.contains(unwanted), "{unwanted}\n{source}");
        }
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
