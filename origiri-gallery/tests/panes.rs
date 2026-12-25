//! The Pane System page driven by real pointer events: `PaneHost`,
//! `origiri-panes`, `origiri-workspace` and the windows panes are moved to.

use origiri_gallery::{AppWindow, PaneCell, gallery, snapshot};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

const WIDTH: u32 = 1040;
const HEIGHT: u32 = 760;

fn settle(app: &AppWindow) {
    let size = app.window().size();
    snapshot::render_settled_frame(app, size.width.max(1), size.height.max(1));
}

fn move_to(app: &AppWindow, (x, y): (f32, f32)) {
    let position = LogicalPosition::new(x, y);
    app.window().dispatch_event(WindowEvent::PointerMoved { position });
}

fn button(app: &AppWindow, at: (f32, f32), down: bool) {
    let position = LogicalPosition::new(at.0, at.1);
    let button = PointerEventButton::Left;
    move_to(app, at);
    app.window().dispatch_event(if down {
        WindowEvent::PointerPressed { position, button }
    } else {
        WindowEvent::PointerReleased { position, button }
    });
}

fn click(app: &AppWindow, at: (f32, f32)) {
    button(app, at, true);
    button(app, at, false);
    settle(app);
}

struct Page {
    app: AppWindow,
    context: gallery::GalleryContext,
    /// The top left corner of the panes in the window.
    origin: (f32, f32),
}

fn page() -> Page {
    snapshot::init_software_platform();
    let app = AppWindow::new().unwrap();
    let context = gallery::setup_app(&app);
    app.set_current_tab(2);
    app.show().unwrap();
    snapshot::render_settled_frame(&app, WIDTH, HEIGHT);
    let area = context.workspace.panes().area(0).unwrap();
    assert!(area.x > 100.0 && area.w < WIDTH as f32, "{area:?}");
    Page { app, context, origin: (area.x, area.y) }
}

fn cell(app: &AppWindow, kind: &str, title: &str) -> Option<PaneCell> {
    app.get_pane_cells().iter().find(|c| c.kind == kind && c.title == title)
}

impl Page {
    fn at(&self, cell: &PaneCell, dx: f32, dy: f32) -> (f32, f32) {
        (self.origin.0 + cell.x + dx, self.origin.1 + cell.y + dy)
    }
}

#[test]
fn a_tab_is_chosen_by_the_press_even_if_the_pointer_shakes() {
    let page = page();
    let tab = cell(&page.app, "tab-label", "Schedule").unwrap();
    assert!(!tab.active);
    let at = page.at(&tab, 30.0, 15.0);
    button(&page.app, at, true);
    assert!(cell(&page.app, "tab-label", "Schedule").unwrap().active);
    move_to(&page.app, (at.0 + 2.0, at.1 + 1.0));
    assert!(!page.app.get_pane_status().drop.shown);
    button(&page.app, (at.0 + 2.0, at.1 + 1.0), false);
    assert!(cell(&page.app, "content", "Schedule").is_some());
}

#[test]
fn a_tab_is_dragged_beside_another_pane() {
    let page = page();
    let from = page.at(&cell(&page.app, "tab-label", "Kanban Board").unwrap(), 30.0, 15.0);
    let notes = cell(&page.app, "content", "Notes").unwrap();
    let to = page.at(&notes, notes.width - 40.0, notes.height / 2.0);
    button(&page.app, from, true);
    move_to(&page.app, ((from.0 + to.0) / 2.0, to.1));
    move_to(&page.app, to);
    settle(&page.app);
    let drop = page.app.get_pane_status().drop;
    assert!(drop.shown && !drop.joins, "{drop:?}");
    button(&page.app, to, false);
    settle(&page.app);

    assert!(!page.app.get_pane_status().drop.shown);
    assert!(cell(&page.app, "tab-label", "Kanban Board").is_none());
    let moved = cell(&page.app, "content", "Kanban Board").unwrap();
    assert!(moved.x > cell(&page.app, "content", "Notes").unwrap().x);
}

#[test]
fn a_folded_drawer_unfolds_again() {
    let page = page();
    let rail = cell(&page.app, "drawer-rail", "Explorer").unwrap();
    let at = page.at(&rail, 18.0, 200.0);
    click(&page.app, at);
    assert!(cell(&page.app, "content", "Explorer").is_none());
    click(&page.app, at);
    assert!(cell(&page.app, "content", "Explorer").is_some());
}

#[test]
fn a_pane_moves_to_a_window_that_shares_the_state_and_back() {
    let page = page();
    let notes = cell(&page.app, "header", "Notes").unwrap();
    // The button before the close button.
    click(&page.app, page.at(&notes, notes.width - 44.0, notes.height / 2.0));
    settle(&page.app);
    assert!(cell(&page.app, "content", "Notes").is_none());
    let windows = page.context.workspace.windows();
    let [window] = &windows[..] else {
        panic!("{} windows", windows.len());
    };
    snapshot::render_settled_frame(window, 480, 640);
    let status = window.get_pane_status();
    assert!(status.detached);
    assert_eq!(status.title, "Notes");
    let content = cell(window, "content", "Notes").unwrap();
    assert!(content.width > 440.0 && content.height > 560.0, "{content:?}");

    // What changes in one changes in the other; callbacks reach the app.
    page.app.set_richtext_preset("cjk".into());
    settle(&page.app);
    assert_eq!(window.get_richtext_preset(), "cjk");
    window.set_richtext_preset("mixed".into());
    settle(&page.app);
    assert_eq!(page.app.get_richtext_preset(), "mixed");
    let items = page.app.get_editable_items().row_count();
    window.invoke_list_add_requested();
    assert_eq!(page.app.get_editable_items().row_count(), items + 1);
    assert_eq!(window.get_editable_items().row_count(), items + 1);

    // Closing it gives the pane back.
    window.window().dispatch_event(WindowEvent::CloseRequested);
    settle(&page.app);
    settle(&page.app);
    assert!(page.context.workspace.windows().is_empty());
    assert!(cell(&page.app, "content", "Notes").is_some());
}
