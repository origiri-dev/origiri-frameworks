//! The Key Frames page driven by real pointer and key events: the Slint view,
//! `origiri-keyframes`' model and the application seam together.

use origiri_gallery::{AppWindow, KeyframeKey, gallery, snapshot};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

const WIDTH: u32 = 1040;
const HEIGHT: u32 = 760;
/// The lanes' top left corner in the window.
const LANES: (f32, f32) = (360.0, 112.0);

fn move_to(app: &AppWindow, (x, y): (f32, f32)) {
    let position = LogicalPosition::new(LANES.0 + x, LANES.1 + y);
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
}

fn button(app: &AppWindow, (x, y): (f32, f32), down: bool) {
    let position = LogicalPosition::new(LANES.0 + x, LANES.1 + y);
    let button = PointerEventButton::Left;
    app.window().dispatch_event(if down {
        WindowEvent::PointerPressed { position, button }
    } else {
        WindowEvent::PointerReleased { position, button }
    });
}

fn drag(app: &AppWindow, from: (f32, f32), to: (f32, f32)) {
    move_to(app, from);
    button(app, from, true);
    move_to(app, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
    move_to(app, to);
    button(app, to, false);
    snapshot::render_settled_frame(app, WIDTH, HEIGHT);
}

fn press_key(app: &AppWindow, key: Key) {
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

fn keys(app: &AppWindow) -> Vec<KeyframeKey> {
    app.get_keyframes_data().keys.iter().collect()
}

fn selected(app: &AppWindow) -> KeyframeKey {
    // Rows that sum up several tracks (color -1) mark it too.
    let mut selected = keys(app).into_iter().filter(|k| k.selected && k.color >= 0);
    let key = selected.next().expect("a selected key");
    assert!(selected.next().is_none(), "one selected key");
    key
}

#[test]
fn the_pointer_edits_keys_in_the_sheet_and_the_curves() {
    snapshot::init_software_platform();
    let app = AppWindow::new().unwrap();
    let _context = gallery::setup_app(&app);
    app.set_current_tab(12);
    app.show().unwrap();
    snapshot::render_settled_frame(&app, WIDTH, HEIGHT);

    // Sheet: drag the selected key half of the way to the start.
    let before = selected(&app);
    let to = (before.x / 2.0, before.y);
    drag(&app, (before.x, before.y), to);
    let moved = selected(&app);
    assert!((moved.x - to.0).abs() < 15.0, "{} -> {}", before.x, moved.x);
    assert_eq!(moved.y, before.y);

    // Delete removes it, from its track and from the rows that sum it up.
    let count = keys(&app).len();
    press_key(&app, Key::Delete);
    assert!(keys(&app).len() < count);
    assert!(keys(&app).iter().all(|k| !k.selected));

    // Curves: a key moves in both directions, and its handles show.
    app.invoke_keyframes_command("undo".into());
    app.invoke_keyframes_mode_picked("curves".into());
    snapshot::render_settled_frame(&app, WIDTH, HEIGHT);
    let key = keys(&app)
        .into_iter()
        .find(|k| k.color == 1 && k.x > 50.0)
        .expect("the middle key of x");
    let to = (key.x + 60.0, key.y + 80.0);
    drag(&app, (key.x, key.y), to);
    let moved = selected(&app);
    assert!((moved.y - to.1).abs() < 2.0, "{} -> {}", key.y, moved.y);
    assert_eq!(app.get_keyframes_data().handles.row_count(), 2);

    // Escape during a drag puts it back.
    move_to(&app, (moved.x, moved.y));
    button(&app, (moved.x, moved.y), true);
    move_to(&app, (moved.x, moved.y - 100.0));
    press_key(&app, Key::Escape);
    button(&app, (moved.x, moved.y - 100.0), false);
    assert_eq!(selected(&app).y, moved.y);

    // The ruler moves the playhead.
    let ruler = (300.0, -14.0);
    move_to(&app, ruler);
    button(&app, ruler, true);
    button(&app, ruler, false);
    assert!((app.get_keyframes_data().playhead - 300.0).abs() < 15.0);
}
