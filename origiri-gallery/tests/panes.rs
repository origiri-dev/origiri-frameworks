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

/// Settles, and saves what the window shows as `<name>.ppm` in the directory
/// `ORIGIRI_TEST_PICTURES` names.
fn picture(app: &AppWindow, name: &str) {
    let size = app.window().size();
    let pixels = snapshot::render_settled_frame(app, size.width, size.height);
    if let Some(dir) = std::env::var_os("ORIGIRI_TEST_PICTURES") {
        let mut ppm = format!("P6 {} {} 255\n", size.width, size.height).into_bytes();
        ppm.extend(pixels.iter().flat_map(|p| [p.r, p.g, p.b]));
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), ppm).unwrap();
    }
}

fn move_to(app: &AppWindow, (x, y): (f32, f32)) {
    let position = LogicalPosition::new(x, y);
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
}

fn button(app: &AppWindow, at: (f32, f32), down: bool) {
    press(app, at, PointerEventButton::Left, down);
}

fn press(app: &AppWindow, at: (f32, f32), button: PointerEventButton, down: bool) {
    let position = LogicalPosition::new(at.0, at.1);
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

/// Opens the menu under a point with the right button and takes its `row`.
fn choose(app: &AppWindow, at: (f32, f32), row: usize) {
    press(app, at, PointerEventButton::Right, true);
    press(app, at, PointerEventButton::Right, false);
    settle(app);
    // Its rows are 28px high, in a 4px margin.
    click(app, (at.0 + 60.0, at.1 + 4.0 + 14.0 + 28.0 * row as f32));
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
    Page {
        app,
        context,
        origin: (area.x, area.y),
    }
}

fn cell(app: &AppWindow, kind: &str, title: &str) -> Option<PaneCell> {
    app.get_pane_cells()
        .iter()
        .find(|c| c.kind == kind && c.title == title)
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
    let from = page.at(
        &cell(&page.app, "tab-label", "Kanban Board").unwrap(),
        30.0,
        15.0,
    );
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

/// The first cell of a kind.
fn part(app: &AppWindow, kind: &str) -> Option<PaneCell> {
    app.get_pane_cells().iter().find(|c| c.kind == kind)
}

#[test]
fn a_folded_drawer_shows_its_pane_over_the_others() {
    let page = page();
    let app = &page.app;
    let toggle = page.at(&part(app, "rail-toggle").unwrap(), 18.0, 16.0);
    click(app, toggle);
    picture(app, "folded");
    assert!(cell(app, "content", "Explorer").is_none());

    let tab = page.at(&cell(app, "rail-tab", "Explorer").unwrap(), 18.0, 16.0);
    click(app, tab);
    picture(app, "overlay");
    let over = cell(app, "content", "Explorer").unwrap();
    assert!(over.overlay && app.get_pane_status().overlay);

    // Its edge resizes it.
    let frame = part(app, "overlay-frame").unwrap();
    let edge = page.at(&frame, frame.width + 1.0, 100.0);
    button(app, edge, true);
    move_to(app, (edge.0 + 50.0, edge.1));
    button(app, (edge.0 + 50.0, edge.1), false);
    settle(app);
    assert!((part(app, "overlay-frame").unwrap().width - frame.width - 50.0).abs() < 2.0);

    // The tab again, or a press elsewhere, puts it away.
    click(app, tab);
    assert!(!app.get_pane_status().overlay);
    click(app, tab);
    click(app, (900.0, 600.0));
    assert!(!app.get_pane_status().overlay);
    click(app, toggle);
    assert!(!cell(app, "content", "Explorer").unwrap().overlay);
}

#[test]
fn a_group_has_a_menu_and_a_tab_too() {
    let page = page();
    let app = &page.app;
    let tab = cell(app, "tab-label", "Schedule").unwrap();
    choose(app, page.at(&tab, 30.0, 15.0), 0);
    assert!(cell(app, "tab-label", "Schedule").is_none());

    // The button at the end of the strip: the first entry makes it a drawer.
    let menu = app
        .get_pane_cells()
        .iter()
        .find(|c| c.kind == "group-menu" && c.index == 0)
        .unwrap();
    click(app, page.at(&menu, 16.0, 16.0));
    picture(app, "group-menu");
    let at = page.at(&menu, 0.0, menu.height);
    click(app, (at.0 + 60.0, at.1 + 18.0));
    picture(app, "drawer");
    assert!(cell(app, "rail-tab", "Kanban Board").is_some());
}

#[test]
fn a_lock_takes_the_grips_away() {
    let page = page();
    let app = &page.app;
    let dividers = || {
        app.get_pane_cells()
            .iter()
            .filter(|c| c.kind == "divider")
            .count()
    };
    let count = dividers();
    app.invoke_pane_lock("layout".into());
    picture(app, "layout-locked");
    assert!(part(app, "group-grip").is_none() && part(app, "tab-add").is_none());
    assert!(app.get_pane_status().layout_locked && !app.get_pane_status().size_locked);
    // A tab does not come along with the pointer.
    let from = page.at(&cell(app, "tab-label", "Kanban Board").unwrap(), 30.0, 15.0);
    button(app, from, true);
    move_to(app, (from.0 + 300.0, from.1 + 200.0));
    assert!(!app.get_pane_status().drop.shown);
    button(app, (from.0 + 300.0, from.1 + 200.0), false);
    assert!(cell(app, "tab-label", "Kanban Board").is_some());
    app.invoke_pane_lock("size".into());
    picture(app, "size-locked");
    assert!(app.get_pane_status().size_locked);
    assert_eq!(dividers(), count, "the panes stay apart");
}

#[test]
fn a_pane_moves_to_a_window_that_shares_the_state_and_back() {
    let page = page();
    let notes = cell(&page.app, "header", "Notes").unwrap();
    let at = page.at(&notes, notes.width - 40.0, notes.height / 2.0);
    press(&page.app, at, PointerEventButton::Right, true);
    press(&page.app, at, PointerEventButton::Right, false);
    picture(&page.app, "pane-menu");
    click(&page.app, (at.0 - 60.0, at.1 + 46.0));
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
    assert!(
        content.width > 440.0 && content.height > 560.0,
        "{content:?}"
    );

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

#[test]
fn a_toolbar_is_moved_closed_and_put_in_at_a_divider() {
    let page = page();
    let app = &page.app;
    picture(app, "toolbar-column");
    let tools = part(app, "toolbar").unwrap();
    assert!(tools.extra > 0.0 && tools.height > 400.0, "{tools:?}");

    // Dropped on the lower half of a pane it is a row under it.
    let grip = page.at(&part(app, "toolbar-grip").unwrap(), 18.0, 12.0);
    let notes = cell(app, "content", "Notes").unwrap();
    let to = page.at(&notes, notes.width / 2.0, notes.height - 30.0);
    button(app, grip, true);
    move_to(app, ((grip.0 + to.0) / 2.0, to.1));
    move_to(app, to);
    settle(app);
    picture(app, "toolbar-drag");
    assert!(app.get_pane_status().drop.shown);
    button(app, to, false);
    settle(app);
    picture(app, "toolbar-row");
    let row = part(app, "toolbar").unwrap();
    assert!(
        row.extra == 0.0 && row.width < 400.0 && row.y > 400.0,
        "{row:?}"
    );

    // Its menu: three sizes, one row or two, and closing it.
    let menu = |app: &AppWindow, y: f32| {
        let button = part(app, "toolbar-menu").unwrap();
        click(app, page.at(&button, 12.0, button.height / 2.0));
        picture(app, "toolbar-menu");
        // At the bottom of the window the menu ends with it.
        click(
            app,
            (page.at(&button, 60.0, 0.0).0, HEIGHT as f32 - 194.0 + y),
        );
        settle(app);
    };
    menu(app, 4.0 + 28.0 * 2.5);
    assert_eq!(part(app, "toolbar").unwrap().height, 44.0);
    menu(app, 4.0 + 28.0 * 4.5 + 9.0);
    picture(app, "toolbar-two-rows");
    assert_eq!(
        (
            part(app, "toolbar").unwrap().lines,
            part(app, "toolbar").unwrap().height
        ),
        (2, 76.0)
    );
    menu(app, 4.0 + 28.0 * 5.5 + 18.0);
    assert!(part(app, "toolbar").is_none());

    // At the divider before the notes.
    let divider = app
        .get_pane_cells()
        .iter()
        .filter(|c| c.kind == "divider")
        .last()
        .unwrap();
    let at = page.at(&divider, 2.0, 100.0);
    press(app, at, PointerEventButton::Right, true);
    press(app, at, PointerEventButton::Right, false);
    picture(app, "divider-menu");
    click(app, (at.0 + 60.0, at.1 + 18.0));
    settle(app);
    let tools = part(app, "toolbar").unwrap();
    assert!(tools.extra > 0.0 && tools.x > 500.0, "{tools:?}");
}

#[test]
fn a_header_is_hidden_and_its_mark_brings_it_back() {
    let page = page();
    let app = &page.app;
    let header = cell(app, "header", "Notes").unwrap();
    choose(app, page.at(&header, 160.0, 10.0), 2);
    picture(app, "header-hidden");
    assert!(cell(app, "header", "Notes").is_none());
    let mark = cell(app, "header-mark", "Notes").unwrap();

    // The right button has the pane's menu there too; the left one shows it.
    let at = page.at(&mark, 12.0, 12.0);
    press(app, at, PointerEventButton::Right, true);
    press(app, at, PointerEventButton::Right, false);
    settle(app);
    click(app, (at.0 - 60.0, at.1 + 18.0));
    settle(app);
    assert!(app.get_pane_status().maximized >= 0);
    let mark = cell(app, "header-mark", "Notes").unwrap();
    click(app, page.at(&mark, 12.0, 12.0));
    assert!(cell(app, "header", "Notes").is_some());
}
