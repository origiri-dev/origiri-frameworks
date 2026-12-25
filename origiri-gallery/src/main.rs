#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use origiri_gallery::{AppWindow, gallery, snapshot};
use slint::ComponentHandle;

enum CliMode {
    Interactive,
    Snapshot(PathBuf),
}

fn parse_args() -> Result<CliMode, String> {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let s = arg.to_string_lossy();
        if s == "--snapshot" {
            let dir = args
                .next()
                .ok_or_else(|| "missing output directory after --snapshot".to_string())?;
            return Ok(CliMode::Snapshot(PathBuf::from(dir)));
        }
        if let Some(dir) = s.strip_prefix("--snapshot=") {
            if dir.is_empty() {
                return Err("missing output directory after --snapshot=".to_string());
            }
            return Ok(CliMode::Snapshot(PathBuf::from(dir)));
        }
        return Err(format!("unknown argument: {s}"));
    }
    Ok(CliMode::Interactive)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match parse_args() {
        Ok(CliMode::Snapshot(out_dir)) => snapshot::run(&out_dir),
        Ok(CliMode::Interactive) => run_interactive(),
        Err(msg) => {
            eprintln!("error: {msg}");
            eprintln!("usage: origiri-gallery [--snapshot <out_dir>]");
            std::process::exit(2);
        }
    }
}

fn run_interactive() -> Result<(), Box<dyn std::error::Error>> {
    let _ = slint::BackendSelector::new()
        .require_wgpu_30(origiri_viewport::shared_wgpu())
        .with_winit_window_attributes_hook(origiri_appearance::window_attributes)
        .select();

    let app = AppWindow::new()?;
    let context = gallery::setup_app(&app);
    let workspace = context.workspace.clone();
    app.window().on_close_requested(move || {
        workspace.close_windows();
        slint::CloseRequestResponse::HideWindow
    });
    app.run()?;
    Ok(())
}
