use std::path::PathBuf;

/// Specimens also compiled ahead of time, so the hyohon parity test can
/// check that the interpreter renders them exactly like generated code.
const PARITY_SPECIMENS: &[&str] = &["action_button", "toggle_group", "text_field"];

fn enable_component_container() {
    // `views/richtext/ui/flow_view.slint` uses `ComponentContainer` /
    // `component-factory`, which Slint 1.19 gates behind the
    // `component-container` experimental feature.
    let updated = match std::env::var("SLINT_ENABLE_EXPERIMENTAL_FEATURES") {
        Ok(existing)
            if existing
                .split(',')
                .any(|f| f.trim() == "component-container") =>
        {
            return;
        }
        Ok(existing) if !existing.trim().is_empty() => format!("{existing},component-container"),
        _ => "component-container".to_string(),
    };
    // SAFETY: build scripts run single-threaded at the start of `main()`.
    unsafe {
        std::env::set_var("SLINT_ENABLE_EXPERIMENTAL_FEATURES", updated);
    }
}

fn main() {
    enable_component_container();
    let config = origiri_build::configure(slint_build::CompilerConfiguration::new());
    origiri_build::compile_mirrored("ui/app.slint", "AppWindow", &[], config).unwrap();

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let specimens_dir = manifest_dir.join("../crates/origiri/specimens");
    for stem in PARITY_SPECIMENS {
        let input = specimens_dir.join(format!("{stem}.slint"));
        let output = out_dir.join(format!("specimen_{stem}.rs"));
        // Debug info lets `ElementHandle` see ids and types in generated code,
        // so the element trees can be compared too.
        let config = origiri_build::configure(slint_build::CompilerConfiguration::new())
            .with_debug_info(true);
        let deps = slint_build::compile_with_output_path(&input, &output, config).unwrap();
        for dep in deps {
            println!("cargo:rerun-if-changed={}", dep.display());
        }
    }
}
