//! The theme and the pane layout on the settings page, driven by real pointer
//! and key events: `origiri-settings`, and `origiri-workspace`'s part of it.

use origiri_gallery::{
    AppWindow, LayoutPart, LayoutPartKind, PaneDrop, PaneLayout, gallery, snapshot,
};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

const WIDTH: u32 = 1040;
/// All of the page, unscrolled.
const HEIGHT: u32 = 2400;

/// Settles, and saves what the window shows as `<name>.ppm` in the directory
/// `ORIGIRI_TEST_PICTURES` names.
fn picture(app: &AppWindow, name: &str) {
    let pixels = snapshot::render_settled_frame(app, WIDTH, HEIGHT);
    if let Some(dir) = std::env::var_os("ORIGIRI_TEST_PICTURES") {
        let mut ppm = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        ppm.extend(pixels.iter().flat_map(|p| [p.r, p.g, p.b]));
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), ppm).unwrap();
    }
}

fn page() -> (AppWindow, gallery::GalleryContext) {
    snapshot::init_software_platform();
    let app = AppWindow::new().unwrap();
    let context = gallery::setup_app(&app);
    app.set_current_tab(6);
    app.show().unwrap();
    snapshot::render_settled_frame(&app, WIDTH, HEIGHT);
    (app, context)
}

fn part(app: &AppWindow, title: &str) -> Option<LayoutPart> {
    let parts = app.global::<PaneLayout>().get_parts();
    parts.iter().find(|p| p.title == title)
}

/// The top left corner of the map in the window.
const MAP: (f32, f32) = (212.0, 842.0);

fn on_map(part: &LayoutPart, across: f32, down: f32) -> (f32, f32) {
    (
        MAP.0 + part.x + part.width * across,
        MAP.1 + part.y + part.height * down,
    )
}

fn move_to(app: &AppWindow, (x, y): (f32, f32)) {
    let position = LogicalPosition::new(x, y);
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
}

fn button(app: &AppWindow, at: (f32, f32), down: bool) {
    move_to(app, at);
    let position = LogicalPosition::new(at.0, at.1);
    let button = PointerEventButton::Left;
    app.window().dispatch_event(if down {
        WindowEvent::PointerPressed { position, button }
    } else {
        WindowEvent::PointerReleased { position, button }
    });
}

fn click(app: &AppWindow, at: (f32, f32)) {
    button(app, at, true);
    button(app, at, false);
    snapshot::render_settled_frame(app, WIDTH, HEIGHT);
}

fn key(app: &AppWindow, key: Key) {
    let text: slint::SharedString = key.into();
    let window = app.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    snapshot::render_settled_frame(app, WIDTH, HEIGHT);
}

/// Drags to a point, and says what the map showed on the way.
fn drag(app: &AppWindow, from: (f32, f32), to: (f32, f32), name: &str) -> PaneDrop {
    button(app, from, true);
    move_to(app, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
    move_to(app, to);
    picture(app, name);
    let drop = app.global::<PaneLayout>().get_drop();
    button(app, to, false);
    snapshot::render_settled_frame(app, WIDTH, HEIGHT);
    drop
}

#[test]
fn a_pane_is_dragged_on_the_map_and_the_app_follows() {
    let (app, context) = page();
    let notes = part(&app, "Notes").unwrap();

    // The upper edge of a pane: over it, not in a group with it.
    let schedule = part(&app, "Schedule").unwrap();
    let drop = drag(
        &app,
        on_map(&schedule, 0.5, 0.5),
        on_map(&notes, 0.5, 0.08),
        "layout-beside",
    );
    assert!(drop.shown && !drop.joins && !drop.inserts, "{drop:?}");
    assert_eq!((drop.x, drop.height), (notes.x, notes.height / 2.0));
    let schedule = part(&app, "Schedule").unwrap();
    assert_eq!(schedule.kind, LayoutPartKind::Pane);
    assert_eq!(schedule.y, 0.0);
    assert!(part(&app, "Notes").unwrap().y > 0.0);

    // The middle: among its tabs.
    let drop = drag(
        &app,
        on_map(&part(&app, "Notes").unwrap(), 0.5, 0.5),
        on_map(&schedule, 0.5, 0.5),
        "layout-joins",
    );
    assert!(drop.joins, "{drop:?}");
    assert_eq!(part(&app, "Notes").unwrap().kind, LayoutPartKind::Tab);

    let layout = app.global::<PaneLayout>();
    assert!(!layout.get_drop().shown);
    assert_eq!(layout.get_selected_title(), "Notes");
    let panes = context.workspace.panes();
    assert_eq!(panes.root(0).unwrap().pane_count(), 4);
}

#[test]
fn what_is_closed_is_dragged_back_in_and_moved_from_the_menu() {
    let (app, _context) = page();
    let layout = app.global::<PaneLayout>();
    click(&app, on_map(&part(&app, "Tools").unwrap(), 0.5, 0.5));
    assert_eq!(layout.get_selected_title(), "Tools");
    assert!(layout.get_can_close() && !layout.get_can_convert());
    layout.invoke_close();
    picture(&app, "layout-closed");
    assert!(part(&app, "Tools").is_none());
    assert_eq!(layout.get_views().row_count(), 1);

    // Its chip is under the map.
    let map_height = part(&app, "Notes").unwrap().height;
    let chip = (MAP.0 + 40.0, MAP.1 + map_height + 8.0 + 24.0 + 12.0);
    let notes = part(&app, "Notes").unwrap();
    let drop = drag(&app, chip, on_map(&notes, 0.9, 0.5), "layout-view");
    assert!(drop.shown && !drop.joins, "{drop:?}");
    let tools = part(&app, "Tools").unwrap();
    assert!(tools.column && tools.x > notes.x, "{tools:?}");
    assert_eq!(layout.get_selected_title(), "Tools");

    // The menu puts it anywhere: the window's left edge.
    let destinations = layout.get_destinations();
    assert_eq!(destinations.row_data(0).unwrap().label, "Window");
    layout.invoke_place(0, 0);
    assert_eq!(part(&app, "Tools").unwrap().x, 0.0);

    layout.invoke_set_lock("layout".into());
    let explorer = part(&app, "Explorer").unwrap();
    let drop = drag(
        &app,
        on_map(&explorer, 0.5, 0.5),
        on_map(&part(&app, "Notes").unwrap(), 0.5, 0.5),
        "layout-locked",
    );
    assert!(!drop.shown);
    assert_eq!(part(&app, "Explorer").unwrap(), explorer);
    layout.invoke_reset();
    assert_eq!(part(&app, "Tools").unwrap().x, 0.0);
}

#[test]
fn a_theme_is_tried_with_the_arrow_keys_and_picked_by_a_click() {
    let (app, _context) = page();
    let picker = (460.0, 235.0);
    assert_eq!(app.get_settings_theme_dark(), "origiri/dark");
    click(&app, picker);
    picture(&app, "theme-list");
    let second = app.get_settings_dark_themes().row_data(1).unwrap().id;
    key(&app, Key::DownArrow);
    assert_eq!(app.get_settings_theme_dark(), second);
    key(&app, Key::Return);

    click(&app, picker);
    // Its rows are 28px high, in a 4px margin.
    click(&app, (460.0, 253.0 + 4.0 + 28.0 * 2.5));
    let third = app.get_settings_dark_themes().row_data(2).unwrap().id;
    assert_eq!(app.get_settings_theme_dark(), third);
    picture(&app, "theme-picked");

    // As the system is: its own colors, or a theme for each.
    app.set_settings_theme_mode("system".into());
    app.set_settings_theme_system_colors(false);
    app.invoke_set_look();
    picture(&app, "theme-system");
    assert_eq!(app.get_settings_theme_dark(), third);
    assert!(!app.get_settings_theme_system_colors());
}
