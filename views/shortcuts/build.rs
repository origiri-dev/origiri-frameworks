fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-env=DEP_ORIGIRI_SHORTCUTS_UI_DIR={manifest_dir}/ui");
}
