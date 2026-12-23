//! Headless checks of the gallery app as a whole: rendering, focus moving
//! across widgets and the app root, the composition of bars. Source-level
//! checks live in `lint.rs`; per-widget checks (overflow at narrow widths,
//! centering, containment, layout neutrality, sharp borders, presses,
//! accessibility, ...) in `hyohon.rs`, over the specimens.

use std::collections::HashSet;
use std::path::PathBuf;

use origiri_gallery::{AppWindow, MenuBarClearanceHarness, SliderFocusHarness, gallery, snapshot};
use origiri_hyohon::{Pixels, golden_file};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

#[test]
fn headless_render_and_layout_invariants() {
    snapshot::init_software_platform();
    let app = AppWindow::new().expect("create AppWindow");
    let _ctx = gallery::setup_app(&app);
    app.show().expect("show AppWindow");

    let sizes: &[(u32, u32, &str)] = &[(1040, 760, "desktop"), (640, 760, "narrow")];

    for &(width, height, label) in sizes {
        for tab in 0..=7 {
            app.set_current_tab(tab);
            let buffer = snapshot::render_settled_frame(&app, width, height);

            assert_eq!(
                buffer.len(),
                (width as usize) * (height as usize),
                "unexpected buffer length on tab {tab} ({label})"
            );

            let mut distinct = HashSet::new();
            for px in &buffer {
                distinct.insert((px.r, px.g, px.b));
                if distinct.len() >= 16 {
                    break;
                }
            }
            assert!(
                distinct.len() >= 8,
                "tab {tab} ({label} {width}x{height}) rendered blank or near-blank ({} distinct colors)",
                distinct.len()
            );

            if tab == 2 {
                let cells = app.get_pane_cells();
                assert!(
                    cells.row_count() > 0,
                    "pane_cells must be populated on PanePage ({label})"
                );
                for (i, cell) in cells.iter().enumerate() {
                    assert!(
                        cell.width > 0.0 && cell.height > 0.0,
                        "pane_cells[{i}] ({label}) has non-positive size: {}x{}",
                        cell.width,
                        cell.height
                    );
                    assert!(
                        cell.x >= 0.0 && cell.y >= 0.0,
                        "pane_cells[{i}] ({label}) has negative origin: ({}, {})",
                        cell.x,
                        cell.y
                    );
                    assert!(
                        cell.x + cell.width <= (width as f32) + 1.0
                            && cell.y + cell.height <= (height as f32) + 1.0,
                        "pane_cells[{i}] ({label}) exceeds viewport {width}x{height}: rect=({}, {}, {}, {})",
                        cell.x,
                        cell.y,
                        cell.width,
                        cell.height
                    );
                }
            }
        }
    }
}

fn dispatch_click(window: &slint::Window, x: f32, y: f32) {
    let pos = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position: pos });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
}

#[test]
fn headless_click_away_focus_dismissal() {
    snapshot::init_software_platform();
    {
        let h = SliderFocusHarness::new().expect("SliderFocusHarness");
        h.set_container_width(480.0);
        h.show().expect("show SliderFocusHarness");

        let win_w = 480 + 64;
        let win_h = 160 + 64;
        let _ = snapshot::render_settled_frame(&h, win_w, win_h);
        assert!(
            h.get_bg_has_focus(),
            "background FocusScope should start focused"
        );
        assert!(
            !h.get_vs_is_editing(),
            "ValueSlider should not start editing"
        );

        // Click ValueSlider to enter inline editing / focus.
        let vs_cx = h.get_value_slider_x() + h.get_value_slider_w() / 2.0;
        let vs_cy = h.get_value_slider_y() + h.get_value_slider_h() / 2.0;
        dispatch_click(h.window(), vs_cx, vs_cy);
        let _ = snapshot::render_settled_frame(&h, win_w, win_h);
        assert!(
            !h.get_bg_has_focus(),
            "clicking ValueSlider should move focus into ValueSlider's TextInput"
        );
        assert!(
            h.get_vs_is_editing(),
            "clicking ValueSlider should enter inline editing mode"
        );

        // Click Slider (another widget) -> ValueSlider must lose focus and exit editing.
        let os_cx = h.get_slider_x() + h.get_slider_w() / 2.0;
        let os_cy = h.get_slider_y() + h.get_slider_h() - 12.0;
        dispatch_click(h.window(), os_cx, os_cy);
        let _ = snapshot::render_settled_frame(&h, win_w, win_h);
        assert!(
            !h.get_vs_is_editing(),
            "clicking Slider should dismiss ValueSlider editing/focus"
        );
        assert!(
            h.get_slider_has_focus(),
            "Slider should receive focus when clicked"
        );

        // Re-focus ValueSlider, then click empty background area to dismiss focus.
        dispatch_click(h.window(), vs_cx, vs_cy);
        let _ = snapshot::render_settled_frame(&h, win_w, win_h);
        assert!(
            h.get_vs_is_editing(),
            "clicking ValueSlider again should re-enter inline editing mode"
        );

        let bg_x = h.get_container_x() + 12.0;
        let bg_y = h.get_container_y() + h.get_container_h() - 12.0;
        dispatch_click(h.window(), bg_x, bg_y);
        let _ = snapshot::render_settled_frame(&h, win_w, win_h);
        assert!(
            h.get_bg_has_focus(),
            "clicking background should dismiss ValueSlider editing/focus"
        );
        assert!(
            !h.get_vs_is_editing(),
            "ValueSlider should exit editing after clicking background"
        );
    }

    // Verify AppWindow's root-level click-away focus dismissal.
    {
        let app = AppWindow::new().expect("create AppWindow");
        let _ctx = gallery::setup_app(&app);
        app.show().expect("show AppWindow");
        let _ = snapshot::render_settled_frame(&app, 1040, 760);
        assert!(
            app.get_bg_has_focus(),
            "AppWindow root FocusScope should start focused"
        );

        // Tab moves focus into a child focusable control.
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: slint::platform::Key::Tab.into(),
        });
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: slint::platform::Key::Tab.into(),
        });
        let _ = snapshot::render_settled_frame(&app, 1040, 760);
        assert!(
            !app.get_bg_has_focus(),
            "Tab should move focus away from AppWindow root FocusScope"
        );

        // Clicking empty space in AppWindow header/background restores root focus.
        dispatch_click(app.window(), 240.0, 3.0);
        let _ = snapshot::render_settled_frame(&app, 1040, 760);
        assert!(
            app.get_bg_has_focus(),
            "clicking empty space in AppWindow should dismiss child focus back to root"
        );
    }
}

/// Whole-app VRT: every frame of the gallery snapshot set against its golden
/// in `tests/snapshots` (Git LFS aware, via `golden_file`).
/// `ORIGIRI_UPDATE_SNAPSHOTS=1` rewrites the goldens instead.
#[test]
fn golden_snapshots_match() {
    let golden_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let update = std::env::var("ORIGIRI_UPDATE_SNAPSHOTS").as_deref() == Ok("1");
    let mut mismatches = Vec::new();
    snapshot::render_all(|frame| {
        let path = golden_dir.join(&frame.name);
        let actual = Pixels {
            width: frame.width,
            height: frame.height,
            data: frame.pixels,
        };
        if update {
            golden_file::write(&path, &actual.encode_png()?)?;
            return Ok(());
        }
        let golden = match golden_file::read(&path).and_then(|png| Pixels::decode_png(&png)) {
            Ok(golden) => golden,
            Err(e) => {
                mismatches.push(format!("{}: cannot read golden: {e}", frame.name));
                return Ok(());
            }
        };
        match actual.diff(&golden) {
            Some(d) if d.differing == 0 => {}
            Some(d) => mismatches.push(format!(
                "{}: {}/{} pixels differ (max channel delta {})",
                frame.name, d.differing, d.total, d.max_channel_delta
            )),
            None => mismatches.push(format!(
                "{}: size changed: {}x{} (golden {}x{})",
                frame.name, actual.width, actual.height, golden.width, golden.height
            )),
        }
        Ok(())
    })
    .expect("render the gallery snapshot set");
    assert!(
        mismatches.is_empty(),
        "golden snapshots differ (accept with `just update-snapshots`):\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn headless_menu_bar_bottom_clearance() {
    snapshot::init_software_platform();
    let h = MenuBarClearanceHarness::new().expect("MenuBarClearanceHarness");
    h.show().expect("show MenuBarClearanceHarness");
    let _ = snapshot::render_settled_frame(&h, 640 + 64, 260 + 64);

    // 1. HeaderMenuBar + ToolBar vertical clearance (>= 4px)
    let hmb_bottom = h.get_hmb_y() + h.get_hmb_h();
    let tb_top = h.get_tb_y();
    let header_clearance = tb_top - hmb_bottom;
    assert!(
        header_clearance >= 4.0,
        "HeaderMenuBar -> ToolBar vertical clearance must be >= 4px, got {header_clearance:.1}px"
    );

    // 2. PaneHost-style MenuBar (ファイル / 追加 / 表示) -> active underline clearance (>= 4px)
    let mb_bottom = h.get_pane_mb_y() + h.get_pane_mb_h();
    let underline_top = h.get_pane_underline_y();
    let pane_clearance = underline_top - mb_bottom;
    assert!(
        pane_clearance >= 4.0,
        "PaneHost MenuBar -> active underline clearance must be >= 4px, got {pane_clearance:.1}px"
    );
}
