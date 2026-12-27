//! The Pane System page driven by real pointer events: `PaneHost`,
//! `origiri-panes`, `origiri-workspace` and the windows panes are moved to.

use origiri_gallery::{AppWindow, PaneCell, gallery, snapshot};
use slint::platform::{Key, PointerEventButton, WindowEvent};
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
    save(app, &pixels, name);
}

fn save(app: &AppWindow, pixels: &[slint::Rgb8Pixel], name: &str) {
    let size = app.window().size();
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
    // Its rows are 28px high, in a 4px margin, under its heading and a line.
    click(
        app,
        (at.0 + 60.0, at.1 + 4.0 + 37.0 + 14.0 + 28.0 * row as f32),
    );
    settle(app);
}

/// Takes entry `row` of the open menu with the keyboard, not counting its lines,
/// or `sub` of its submenu.
fn take(app: &AppWindow, row: usize, sub: Option<usize>) {
    let key = |key: Key| {
        let text = slint::SharedString::from(key);
        let window = app.window();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
        settle(app);
    };
    (0..=row).for_each(|_| key(Key::DownArrow));
    if let Some(sub) = sub {
        key(Key::RightArrow);
        (0..sub).for_each(|_| key(Key::DownArrow));
    }
    key(Key::Return);
}

fn open_menu(app: &AppWindow, at: (f32, f32)) {
    press(app, at, PointerEventButton::Right, true);
    press(app, at, PointerEventButton::Right, false);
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

/// The cell of a kind for a pane or group.
fn of(app: &AppWindow, kind: &str, id: i32) -> Option<PaneCell> {
    let cells = app.get_pane_cells();
    cells.iter().find(|c| c.kind == kind && c.id == id)
}

/// The first cell of a kind.
fn part(app: &AppWindow, kind: &str) -> Option<PaneCell> {
    app.get_pane_cells().iter().find(|c| c.kind == kind)
}

#[test]
fn a_folded_group_shows_its_pane_over_the_others() {
    let page = page();
    let app = &page.app;
    picture(app, "open");
    let fold = |app: &AppWindow| page.at(&of(app, "bar-fold", 1).unwrap(), 16.0, 16.0);
    click(app, fold(app));
    picture(app, "folded");
    assert!(cell(app, "content", "Explorer").is_none());

    let tab = page.at(&cell(app, "tab-label", "Explorer").unwrap(), 16.0, 16.0);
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
    click(app, fold(app));
    assert!(!cell(app, "content", "Explorer").unwrap().overlay);
}

#[test]
fn a_group_has_a_menu_and_a_tab_too() {
    let page = page();
    let app = &page.app;
    let tab = cell(app, "tab-label", "Schedule").unwrap();
    choose(app, page.at(&tab, 30.0, 15.0), 1);
    assert!(cell(app, "tab-label", "Schedule").is_none());

    // Its last tab closed, the place stays and takes another.
    let tab = cell(app, "tab-label", "Kanban Board").unwrap();
    choose(app, page.at(&tab, 30.0, 15.0), 1);
    picture(app, "empty");
    let add = of(app, "tab-add", part(app, "empty").unwrap().id).unwrap();
    click(app, page.at(&add, 16.0, 16.0));
    picture(app, "add");
    click(app, page.at(&add, 40.0, 32.0 + 4.0 + 14.0));
    assert!(part(app, "empty").is_none());
}

/// How many of the window's pixels a menu changes.
fn changed(app: &AppWindow, from: &[slint::Rgb8Pixel]) -> usize {
    let now = snapshot::render_settled_frame(app, WIDTH, HEIGHT);
    now.iter().zip(from).filter(|(a, b)| a != b).count()
}

#[test]
fn a_menu_button_closes_its_menu_and_a_name_opens_none() {
    for (kind, title) in [
        ("bar-menu", "Notes"),
        ("bar-menu", "Explorer"),
        ("tab-add", "Notes"),
        ("toolbar-menu", "Tools"),
        ("toolbar-settings", "Tools"),
        ("pane-name", "Notes"),
    ] {
        let page = page();
        let app = &page.app;
        let button_cell = cell(app, kind, title).unwrap();
        let at = page.at(
            &button_cell,
            button_cell.width / 2.0,
            button_cell.height / 2.0,
        );
        move_to(app, at);
        let rest = snapshot::render_settled_frame(app, WIDTH, HEIGHT).to_vec();
        click(app, at);
        let open = changed(app, &rest);
        assert_eq!(open > 6000, kind != "pane-name", "{kind} {title}: {open}");
        click(app, at);
        let closed = changed(app, &rest);
        assert!(closed < 6000, "{kind} {title}: {closed}");
    }
}

#[test]
fn a_pane_takes_a_tab_and_an_empty_place_beside_it() {
    let page = page();
    let app = &page.app;
    let add = cell(app, "tab-add", "Notes").unwrap();
    click(app, page.at(&add, 16.0, 16.0));
    picture(app, "add-to-pane");
    take(app, 0, None);
    let notes = cell(app, "tab-label", "Notes").unwrap();
    assert!(!notes.active && cell(app, "pane-name", "Notes").is_none());

    // The menu of the group: "Split", "Below".
    click(
        app,
        page.at(&of(app, "bar-menu", notes.id).unwrap(), 16.0, 16.0),
    );
    take(app, 5, Some(3));
    picture(app, "split-below");
    let empty = part(app, "empty").unwrap();
    assert!(empty.y > of(app, "group-frame", notes.id).unwrap().y);
}

#[test]
fn a_view_is_changed_in_the_menu_and_added_at_a_divider() {
    let page = page();
    let app = &page.app;
    let id = cell(app, "pane-name", "Notes").unwrap().id;
    let menu = |app: &AppWindow| page.at(&of(app, "bar-menu", id).unwrap(), 16.0, 16.0);
    let views = app.get_pane_status().views.row_count();
    click(app, menu(app));
    take(app, 5, Some(0));
    let first = of(app, "pane-name", id).unwrap().title;
    assert_ne!(first, "Notes");
    assert_eq!(app.get_pane_status().view_choices.row_count(), views);

    // "Bar", "Icon Only".
    click(app, menu(app));
    take(app, 7, Some(4));
    assert_eq!(of(app, "pane-name", id).unwrap().labels, 2);
    // It stays open for another choice, until a press elsewhere.
    click(app, (5.0, 700.0));

    let contents = |app: &AppWindow| {
        let cells = app.get_pane_cells();
        cells.iter().filter(|c| c.kind == "content").count()
    };
    let before = contents(app);
    let cells = app.get_pane_cells();
    let divider = cells.iter().filter(|c| c.kind == "divider").last().unwrap();
    open_menu(app, page.at(&divider, 2.0, 100.0));
    take(app, 2, Some(0));
    picture(app, "view-at-divider");
    assert_eq!(contents(app), before + 1);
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
    assert!(part(app, "tab-add").is_some());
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
    let notes = cell(&page.app, "bar", "Notes").unwrap();
    open_menu(
        &page.app,
        page.at(&notes, notes.width - 110.0, notes.height / 2.0),
    );
    picture(&page.app, "pane-menu");
    take(&page.app, 2, None);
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

/// Neither the menu's button nor the room around it takes a pane or a toolbar
/// along while the layout is locked; else both do.
#[test]
fn a_pane_is_dragged_by_the_ground_of_its_bar_and_by_its_menu() {
    for (kind, x, y) in [
        // At the left of its pane.
        ("bar", 16.0, 250.0),
        ("bar-menu", 16.0, 16.0),
        ("toolbar-menu", 14.0, 16.0),
        ("toolbar-bar", 2.0, 2.0),
    ] {
        for locked in [true, false] {
            let page = page();
            let app = &page.app;
            app.invoke_pane_lock(if locked { "layout" } else { "none" }.into());
            settle(app);
            let from = page.at(&part(app, kind).unwrap(), x, y);
            button(app, from, true);
            move_to(app, (from.0 + 20.0, from.1 + 20.0));
            move_to(app, (WIDTH as f32 - 20.0, 300.0));
            assert_eq!(app.get_pane_status().drop.shown, !locked, "{kind}");
        }
    }
}

#[test]
fn a_toolbar_is_moved_closed_and_put_in_at_a_divider() {
    let page = page();
    let app = &page.app;
    picture(app, "toolbar-column");
    let tools = part(app, "toolbar").unwrap();
    assert!(tools.extra > 0.0 && tools.height > 400.0, "{tools:?}");

    // Dropped on the lower half of a pane it is a row under it.
    let grip = page.at(&part(app, "toolbar-menu").unwrap(), 14.0, 16.0);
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

    // Its settings: three sizes, one row or two.
    let choose = |kind: &str, row: usize| {
        let button = part(app, kind).unwrap();
        let at = page.at(&button, button.width / 2.0, button.height / 2.0);
        click(app, at);
        picture(app, kind);
        take(app, row, None);
        // They leave it open.
        if kind == "toolbar-settings" || row == 0 {
            click(app, at);
        }
    };
    choose("toolbar-settings", 2);
    assert_eq!(part(app, "toolbar").unwrap().height, 44.0);
    choose("toolbar-settings", 4);
    picture(app, "toolbar-two-rows");
    assert_eq!(
        (
            part(app, "toolbar").unwrap().lines,
            part(app, "toolbar").unwrap().height
        ),
        (2, 76.0)
    );
    // Its menu: leaving out its bar, and closing it.
    let bar = part(app, "toolbar-bar").unwrap();
    choose("toolbar-menu", 0);
    assert!(part(app, "toolbar-bar").is_none());
    let toolbar = part(app, "toolbar").unwrap();
    assert_eq!(toolbar.x, bar.x);
    page.context
        .workspace
        .apply(origiri_panes::workspace::PaneEvent::ToggleBar { leaf: toolbar.id });
    choose("toolbar-menu", 1);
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
    // After the bars of the two panes beside it, and the views.
    take(app, 3, Some(0));
    let tools = part(app, "toolbar").unwrap();
    assert!(tools.extra > 0.0 && tools.x > 500.0, "{tools:?}");
}

#[test]
fn a_bar_is_hidden_and_a_divider_brings_it_back() {
    let page = page();
    let app = &page.app;
    let bar = cell(app, "bar", "Notes").unwrap();
    open_menu(app, page.at(&bar, bar.width - 110.0, 10.0));
    take(app, 0, None);
    picture(app, "bar-hidden");
    assert!(cell(app, "bar", "Notes").is_none());
    // The menu is still open, and takes it back.
    let key = |key: Key| {
        let text = slint::SharedString::from(key);
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        settle(app);
    };
    key(Key::Return);
    assert!(cell(app, "bar", "Notes").is_some());
    key(Key::Return);
    key(Key::Escape);
    assert!(cell(app, "bar", "Notes").is_none());

    // At the divider beside it, which names the pane on each side.
    let cells = app.get_pane_cells();
    let divider = cells.iter().filter(|c| c.kind == "divider").last().unwrap();
    let at = page.at(&divider, 2.0, 100.0);
    press(app, at, PointerEventButton::Right, true);
    press(app, at, PointerEventButton::Right, false);
    picture(app, "divider-menu");
    let status = app.get_pane_status();
    let labels: Vec<_> = status
        .divider_items
        .iter()
        .map(|i| i.label.to_string())
        .collect();
    assert_eq!(labels[1], "Show Right Bar (Notes)");
    assert_eq!(status.sides.row_count(), 2);
    take(app, 1, None);
    assert!(cell(app, "bar", "Notes").is_some());
}

/// Where the tabs have no room, one of them opens the list of all; and on the
/// shortest bar its menu has them, and the pane is dragged by it.
#[test]
fn tabs_without_room_are_chosen_from_a_menu() {
    let page = page();
    let app = &page.app;
    let group = cell(app, "tab-label", "Schedule").unwrap().id;
    let of = |kind: &str| {
        app.get_pane_cells()
            .iter()
            .find(|c| c.kind == kind && c.id == group)
    };
    // As wide a window as leaves it no more room.
    let mut width = WIDTH as f32;
    let mut narrow = |until: &dyn Fn() -> bool| {
        while !until() {
            width -= 8.0;
            assert!(width > 200.0);
            app.window()
                .set_size(slint::LogicalSize::new(width, HEIGHT as f32));
            settle(app);
        }
    };
    let current = || {
        let shown = of("tab-menu").or_else(|| of("bar-menu"));
        shown.unwrap().title.to_string()
    };

    // The page around the panes changes with the window.
    let at = |cell: &PaneCell, dx: f32| {
        let area = page.context.workspace.panes().area(0).unwrap();
        (area.x + cell.x + dx, area.y + cell.y + 15.0)
    };

    narrow(&|| of("tab-menu").is_some());
    let first = current();
    let tab = of("tab-menu").unwrap();
    let other = usize::from(tab.index == 0);
    let on_tab = at(&tab, 10.0);
    click(app, on_tab);
    picture(app, "tab-menu");
    take(app, other, None);
    let second = current();
    assert_ne!(first, second);
    // A press beside the open menu closes it, on the tab as well.
    click(app, on_tab);
    click(app, on_tab);
    picture(app, "tab-menu-closed");
    take(app, 1 - other, None);
    assert_eq!(current(), second);

    narrow(&|| of("bar-menu").unwrap().index > 0);
    let menu = of("bar-menu").unwrap();
    let at = at(&menu, menu.width / 2.0);
    click(app, at);
    picture(app, "bar-menu");
    take(app, 1, Some(1 - other));
    assert_eq!(current(), first);
    // Dragged, it opens nothing, and the pane goes along: beside all others.
    let area = page.context.workspace.panes().area(0).unwrap();
    let edge = (area.x + area.w - 6.0, area.y + 300.0);
    button(app, at, true);
    move_to(app, (at.0 + 20.0, at.1 + 20.0));
    move_to(app, edge);
    settle(app);
    picture(app, "bar-menu-drag");
    assert!(app.get_pane_status().drop.shown);
    button(app, edge, false);
    settle(app);
    let frame = of("bar").unwrap();
    assert!(frame.x + frame.width > area.w - 4.0, "{frame:?}");
}

/// The tabs slide to where they are when another one is chosen, and are there at
/// once when the window gets another size.
#[test]
fn tabs_slide_only_when_another_is_chosen() {
    let page = page();
    let app = &page.app;
    let group = cell(app, "tab-label", "Schedule").unwrap().id;
    let labels = origiri_gallery::PaneEvent {
        kind: origiri_gallery::PaneEventKind::SetBarLabels,
        id: group,
        labels: 3,
        ..Default::default()
    };
    app.invoke_pane_event(labels);
    settle(app);
    let rest = snapshot::render_settled_frame(app, WIDTH, HEIGHT).to_vec();
    let tab = cell(app, "tab-label", "Schedule").unwrap();
    let at = page.at(&tab, tab.width / 2.0, 15.0);
    move_to(app, at);
    button(app, at, true);
    // The bar's row of pixels with the line: it goes on from where it was.
    let bar = cell(app, "bar", "Schedule").unwrap();
    let y = (page.origin.1 + bar.y + bar.height - 2.0) as usize;
    let from = (page.origin.0 + bar.x) as usize;
    let line = |pixels: &[slint::Rgb8Pixel]| {
        let row = &pixels[y * WIDTH as usize..(y + 1) * WIDTH as usize];
        let red = |p: &slint::Rgb8Pixel| p.r > 180 && p.g < 100;
        let first = row[from..].iter().position(red);
        first.map(|x| (x, row[from + x..].iter().take_while(|p| red(p)).count()))
    };
    let before = line(&rest).unwrap();
    let mut seen = Vec::new();
    for n in 0..16 {
        let pixels = snapshot::render_frame_after(app, 20);
        save(app, &pixels, &format!("slide-{n}"));
        seen.push(line(&pixels).unwrap());
    }
    button(app, at, false);
    let after = *seen.last().unwrap();
    assert!(after.0 > before.0 + 20, "{before:?} {seen:?}");
    assert!(
        seen.is_sorted_by_key(|s| s.0),
        "it goes one way: {before:?} {seen:?}"
    );
    let between = seen.iter().filter(|s| s.0 > before.0 && s.0 < after.0);
    assert!(between.count() >= 4, "{before:?} {seen:?}");
    assert_eq!(seen[12], after, "it is there after 0.2 s");

    // With other labels the tabs are as long at once.
    let labels = |labels| {
        app.invoke_pane_event(origiri_gallery::PaneEvent {
            kind: origiri_gallery::PaneEventKind::SetBarLabels,
            id: group,
            labels,
            ..Default::default()
        });
        line(&snapshot::render_frame_after(app, 20)).unwrap()
    };
    let icons = labels(2);
    assert_ne!(icons, after);
    assert_eq!(line(&snapshot::render_frame_after(app, 200)), Some(icons));
}

/// A pane floats over the others: it is taken about by its bar, resized at its edge,
/// folded, and goes back. What is under it is not reached through it.
#[test]
fn a_pane_floats_over_the_others() {
    let page = page();
    let app = &page.app;
    let floating = || app.get_pane_status().floating.iter().next();
    let bar = cell(app, "bar", "Notes").unwrap();
    open_menu(app, page.at(&bar, bar.width - 110.0, 10.0));
    picture(app, "float-menu");
    // "Float", after "Show Bar", "Maximize" and "Move to Window".
    take(app, 3, None);
    let first = floating().expect("it floats");
    let content = cell(app, "content", "Notes").unwrap();
    assert!(content.float > 0 && content.layer > first.layer);
    // To the middle, over the board.
    let ground = |app: &AppWindow| {
        let bar = cell(app, "bar", "Notes").unwrap();
        page.at(&bar, bar.width - 110.0, 6.0)
    };
    let from = ground(app);
    let to = (page.origin.0 + 420.0, page.origin.1 + 220.0);
    button(app, from, true);
    move_to(app, (from.0 - 20.0, from.1 + 20.0));
    move_to(app, to);
    settle(app);
    picture(app, "float-moves");
    assert!(!app.get_pane_status().drop.shown && !app.get_pane_status().dragged);
    button(app, to, false);
    settle(app);
    let moved = floating().unwrap();
    assert!(moved.x < first.x - 100.0 && moved.y > first.y + 100.0, "{moved:?}");
    assert_eq!((moved.width, moved.height), (first.width, first.height));

    // Its right edge, and the corner at the lower left.
    let pull = |from: (f32, f32), by: (f32, f32)| {
        let from = (page.origin.0 + from.0, page.origin.1 + from.1);
        button(app, from, true);
        move_to(app, (from.0 + by.0, from.1 + by.1));
        button(app, (from.0 + by.0, from.1 + by.1), false);
        settle(app);
    };
    let middle = moved.y + moved.height / 2.0;
    pull((moved.x + moved.width + 1.0, middle), (60.0, 0.0));
    let wider = floating().unwrap();
    assert_eq!((wider.x, wider.width), (moved.x, moved.width + 60.0));
    let corner = (wider.x - 1.0, wider.y + wider.height + 1.0);
    pull(corner, (30.0, -40.0));
    let smaller = floating().unwrap();
    assert_eq!((smaller.x, smaller.y), (wider.x + 30.0, wider.y));
    assert_eq!(
        (smaller.width, smaller.height),
        (wider.width - 30.0, wider.height - 40.0)
    );

    // The tab under it is not chosen through it.
    let tab = cell(app, "tab-label", "Schedule").unwrap();
    let over = |app: &AppWindow| {
        let bar = cell(app, "bar", "Notes").unwrap();
        page.at(&bar, bar.width - 110.0, 6.0)
    };
    let from = over(app);
    let to = page.at(&tab, 40.0, 10.0);
    button(app, from, true);
    move_to(app, (from.0, from.1 - 20.0));
    move_to(app, to);
    button(app, to, false);
    settle(app);
    picture(app, "float-over-tabs");
    let at = page.at(&tab, 40.0, 24.0);
    click(app, at);
    assert!(!cell(app, "tab-label", "Schedule").unwrap().active);

    // Folded it is its name's icon and the menu; the icon opens it.
    let fold = app
        .get_pane_cells()
        .iter()
        .find(|c| c.kind == "bar-fold" && c.float > 0)
        .unwrap();
    click(app, page.at(&fold, 16.0, 16.0));
    picture(app, "float-folded");
    let folded = floating().unwrap();
    assert!(folded.folded && folded.width < 80.0 && folded.height < 40.0);
    let name = cell(app, "pane-name", "Notes").unwrap();
    click(app, page.at(&name, 16.0, 16.0));
    assert!(!floating().unwrap().folded);

    // Back where it was.
    let bar = cell(app, "bar", "Notes").unwrap();
    open_menu(app, page.at(&bar, bar.width - 110.0, 6.0));
    picture(app, "dock-menu");
    take(app, 3, None);
    assert!(floating().is_none());
    assert_eq!(cell(app, "bar", "Notes").unwrap().x, bar_x(&page));
}

fn bar_x(page: &Page) -> f32 {
    let fresh = self::page();
    let _ = page;
    cell(&fresh.app, "bar", "Notes").unwrap().x
}
