//! Connects an app's windows to its panes ([`origiri_panes::workspace`]): draws
//! them with `PaneHost`, applies what the user does, saves the layout, and opens
//! and closes the windows panes are moved to.
//!
//! The app's root component has, by these names,
//!
//! ```slint
//! in property <[PaneCell]> pane-cells;
//! in property <PaneStatus> pane-status;
//! callback pane-event(PaneEvent);
//! ```
//!
//! passes them to its `PaneHost` and `PaneOverlay`, and exports `PaneCell`, `PaneStatus`,
//! `PaneDrop`, `PaneEvent`, `PaneEventKind` and `MenuItemEntry`. While `pane-status.detached` is
//! set it shows nothing but its panes: a window a pane is moved to is another
//! instance of the same component, kept equal to the main one by a [`Mirror`].
//!
//! ```ignore
//! // build.rs
//! origiri_build::compile_mirrored("ui/app.slint", "AppWindow", &[], config);
//!
//! // next to `slint::include_modules!()`
//! // (how a view's icon is found: a folded drawer shows its panes as icons)
//! origiri_workspace::pane_window!(AppWindow, |window, view| window.global::<MenuIcons>().invoke_view(view.into()));
//!
//! // at startup
//! let panes = Panes::new(registry, default_layout).load(&path);
//! let workspace = Workspace::new(&app, panes, Some(path), move |window| appearance.attach(window));
//! ```
//!
//! An app whose settings screen has the layout in it (`LayoutSettings` of
//! `@origiri-settings/layout.slint`) exports that file's `PaneLayout`,
//! `LayoutPart`, `LayoutPartKind` and `LayoutView`, with `SubmenuEntry` and
//! `MenuItemKind` of `@origiri/widgets.slint`, and connects them:
//!
//! ```ignore
//! origiri_workspace::layout_settings!(AppWindow);
//!
//! workspace.connect_layout_settings();
//! ```

mod mirror;

use std::cell::{OnceCell, Ref, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak as RcWeak};
use std::time::Duration;

use origiri_panes::registry::{ViewDef, ViewRole};
use origiri_panes::workspace::map::{Destination, LayoutMap, MapEvent, MapPart, PartKind, Piece};
use origiri_panes::workspace::{Cell, DropMark, MAIN, PaneEvent, PaneLock, Panes, WindowId};
use slint::{CloseRequestResponse, ComponentHandle, LogicalSize, Weak};

pub use mirror::Mirror;

#[doc(hidden)]
pub mod __private {
    pub use origiri;
    pub use origiri_panes;
    pub use slint;
}

/// What a window shows of its panes, beside their cells.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub maximized: Option<i32>,
    pub detached: bool,
    /// It is a window for a view that is from no layout: closing it leaves
    /// nothing behind.
    pub transient: bool,
    pub title: String,
    pub drop: Option<DropMark>,
    /// A drawer's pane is over the others.
    pub overlay: bool,
    pub lock: PaneLock,
    /// The toolbars no window has, to put in at a divider.
    pub toolbars: Vec<ViewDef>,
}

impl Status {
    /// What a divider's menu says of [`Self::toolbars`], each with whether it may lie as a
    /// column, or as a row.
    pub fn toolbar_entries(&self, column: bool) -> impl Iterator<Item = (String, bool)> {
        self.toolbars.iter().map(move |v| {
            let fits = matches!(v.role, ViewRole::Toolbar(direction) if direction.allows(column));
            (format!("Insert {}", v.title), fits)
        })
    }
}

/// A component that shows panes. Implemented by [`pane_window!`].
pub trait PaneWindow: ComponentHandle + Sized + 'static {
    fn create() -> Result<Self, slint::PlatformError>;
    fn show_panes(&self, cells: Vec<Cell>, status: Status);
    fn on_pane_event(&self, event: impl Fn(PaneEvent) + 'static);
    /// Makes `self` show and do what `main` does.
    fn follow(&self, main: &Self) -> Mirror<Self>;
}

/// What the layout rows of a settings screen show.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutShown {
    /// The height of the panes for a width of 1.
    pub aspect: f32,
    pub parts: Vec<MapPart>,
    /// The views the layout does not have: their ids and titles.
    pub views: Vec<(String, String)>,
    /// What is chosen: an index of `parts`, and after those of `views`.
    pub selected: Option<usize>,
    pub selected_title: String,
    pub drop: Option<DropMark>,
    pub destinations: Vec<Destination>,
    pub can_convert: bool,
    pub can_close: bool,
    pub lock: PaneLock,
}

impl LayoutShown {
    fn of(map: &LayoutMap, panes: &Panes) -> Self {
        let parts = map.parts(panes);
        let views: Vec<_> = panes
            .absent_views()
            .map(|v| (v.id.clone(), v.title.clone()))
            .collect();
        let selected = map.selected(panes).and_then(|piece| match piece {
            Piece::Node(id) => parts.iter().position(|p| p.id == id),
            Piece::View(view) => {
                let at = views.iter().position(|(id, _)| *id == view)?;
                Some(parts.len() + at)
            }
        });
        let selected_title = match selected {
            Some(i) if i < parts.len() => match parts[i].kind {
                PartKind::Tabs | PartKind::Drawer => {
                    let tabs = parts[i + 1..].iter();
                    let titles = tabs
                        .take_while(|p| p.kind == PartKind::Tab)
                        .map(|p| p.title.as_str());
                    titles.collect::<Vec<_>>().join(", ")
                }
                _ => parts[i].title.clone(),
            },
            Some(i) => views[i - parts.len()].1.clone(),
            None => String::new(),
        };
        let area = panes.area(MAIN).filter(|a| a.w > 0.0 && a.h > 0.0);
        Self {
            aspect: area.map_or(0.6, |a| a.h / a.w),
            parts,
            views,
            selected,
            selected_title,
            drop: map.mark(),
            destinations: map.destinations(panes),
            can_convert: map.can_convert(panes),
            can_close: map.can_close(panes),
            lock: panes.lock(),
        }
    }
}

/// What the user does on the layout rows. An index is one of
/// [`LayoutShown::selected`].
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutEvent {
    Select(usize),
    Drag { index: usize, x: f32, y: f32 },
    Map(MapEvent),
}

/// A component whose settings screen has the layout in it. Implemented by
/// [`layout_settings!`].
pub trait LayoutWindow: PaneWindow {
    fn show_layout(&self, shown: LayoutShown);
    fn on_layout_event(&self, event: impl Fn(LayoutEvent) + 'static);
}

/// Implements [`LayoutWindow`] for an app's component, where the types Slint
/// generated for it are in scope.
#[macro_export]
macro_rules! layout_settings {
    ($window:ident) => {
        impl $crate::LayoutWindow for $window {
            fn show_layout(&self, shown: $crate::LayoutShown) {
                use $crate::__private::origiri_panes::drop::DropZone;
                use $crate::__private::origiri_panes::workspace::{
                    DropKind, PaneLock, map::PartKind,
                };
                use $crate::__private::slint::{
                    ComponentHandle as _, Model as _, ModelRc, VecModel,
                };
                let layout = self.global::<PaneLayout>();
                let parts: ::std::vec::Vec<LayoutPart> = shown
                    .parts
                    .into_iter()
                    .map(|p| LayoutPart {
                        kind: match p.kind {
                            PartKind::Pane => LayoutPartKind::Pane,
                            PartKind::Tabs => LayoutPartKind::Tabs,
                            PartKind::Drawer => LayoutPartKind::Drawer,
                            PartKind::Toolbar => LayoutPartKind::Toolbar,
                            PartKind::Tab => LayoutPartKind::Tab,
                        },
                        x: p.rect.x,
                        y: p.rect.y,
                        width: p.rect.w,
                        height: p.rect.h,
                        id: p.id,
                        title: p.title.into(),
                        current: p.current,
                        column: p.column,
                    })
                    .collect();
                let views: ::std::vec::Vec<LayoutView> = shown
                    .views
                    .into_iter()
                    .map(|(id, title)| LayoutView {
                        id: id.into(),
                        title: title.into(),
                    })
                    .collect();
                // Rows are updated where they are: a part being dragged stays
                // the part under the pointer.
                let model = layout.get_parts();
                match model.as_any().downcast_ref::<VecModel<LayoutPart>>() {
                    Some(model) => $crate::__private::origiri::sync_vec_model!(model, parts),
                    None => layout.set_parts(ModelRc::new(VecModel::from(parts))),
                }
                let model = layout.get_views();
                match model.as_any().downcast_ref::<VecModel<LayoutView>>() {
                    Some(model) => $crate::__private::origiri::sync_vec_model!(model, views),
                    None => layout.set_views(ModelRc::new(VecModel::from(views))),
                }
                let zone = |zone: DropZone, in_window: bool| match (zone, in_window) {
                    (DropZone::Left, true) => "Left Edge",
                    (DropZone::Right, true) => "Right Edge",
                    (DropZone::Top, true) => "Top Edge",
                    (DropZone::Bottom, true) => "Bottom Edge",
                    (DropZone::Left, false) => "To the Left",
                    (DropZone::Right, false) => "To the Right",
                    (DropZone::Top, false) => "Above",
                    (DropZone::Bottom, false) => "Below",
                    (DropZone::Center, _) => "Add to Tabs",
                };
                let destinations: ::std::vec::Vec<MenuItemEntry> = shown
                    .destinations
                    .into_iter()
                    .map(|to| {
                        let in_window = to.titles.is_empty();
                        let entries: ::std::vec::Vec<SubmenuEntry> = to
                            .zones
                            .iter()
                            .map(|(to, goes)| SubmenuEntry {
                                label: zone(*to, in_window).into(),
                                enabled: *goes,
                                ..::core::default::Default::default()
                            })
                            .collect();
                        MenuItemEntry {
                            kind: MenuItemKind::Submenu,
                            label: if in_window {
                                "Window".into()
                            } else {
                                to.titles.join(", ").into()
                            },
                            enabled: entries.iter().any(|e| e.enabled),
                            submenu: ModelRc::new(VecModel::from(entries)),
                            ..::core::default::Default::default()
                        }
                    })
                    .collect();
                layout.set_destinations(ModelRc::new(VecModel::from(destinations)));
                layout.set_aspect(shown.aspect);
                layout.set_selected(shown.selected.map_or(-1, |i| i as i32));
                layout.set_selected_title(shown.selected_title.into());
                layout.set_drop(shown.drop.map_or_else(PaneDrop::default, |mark| PaneDrop {
                    shown: true,
                    joins: mark.kind == DropKind::Joins,
                    inserts: mark.kind == DropKind::Inserts,
                    x: mark.rect.x,
                    y: mark.rect.y,
                    width: mark.rect.w,
                    height: mark.rect.h,
                }));
                layout.set_can_convert(shown.can_convert);
                layout.set_can_close(shown.can_close);
                layout.set_lock(
                    match shown.lock {
                        PaneLock::None => "none",
                        PaneLock::Layout => "layout",
                        PaneLock::LayoutAndSize => "size",
                    }
                    .into(),
                );
            }

            fn on_layout_event(&self, event: impl Fn($crate::LayoutEvent) + 'static) {
                use $crate::__private::origiri_panes::workspace::{PaneLock, map::MapEvent};
                use $crate::__private::slint::ComponentHandle as _;
                use $crate::LayoutEvent as Event;
                let layout = self.global::<PaneLayout>();
                let event = ::std::rc::Rc::new(event);
                let to = event.clone();
                layout.on_resized(move |width, height| {
                    to(Event::Map(MapEvent::Resized { width, height }))
                });
                let to = event.clone();
                layout.on_select(move |index| to(Event::Select(index.max(0) as usize)));
                let to = event.clone();
                layout.on_drag(move |index, x, y| {
                    let index = index.max(0) as usize;
                    to(Event::Drag { index, x, y })
                });
                let to = event.clone();
                layout.on_drag_end(move || to(Event::Map(MapEvent::Drop)));
                let to = event.clone();
                layout.on_drag_cancel(move || to(Event::Map(MapEvent::CancelDrag)));
                let to = event.clone();
                layout.on_place(move |destination, zone| {
                    to(Event::Map(MapEvent::Place {
                        destination: destination.max(0) as usize,
                        zone: zone.max(0) as usize,
                    }))
                });
                let to = event.clone();
                layout.on_convert(move || to(Event::Map(MapEvent::Convert)));
                let to = event.clone();
                layout.on_close(move || to(Event::Map(MapEvent::Close)));
                let to = event.clone();
                layout.on_set_lock(move |lock| {
                    to(Event::Map(MapEvent::Lock(match lock.as_str() {
                        "layout" => PaneLock::Layout,
                        "size" => PaneLock::LayoutAndSize,
                        _ => PaneLock::None,
                    })))
                });
                layout.on_reset(move || event(Event::Map(MapEvent::Reset)));
            }
        }
    };
}

/// Implements [`PaneWindow`] for an app's component, where the types Slint
/// generated for it are in scope.
#[macro_export]
macro_rules! pane_window {
    ($window:ident, |$from:ident, $view:ident| $icon:expr) => {
        include!(concat!(env!("OUT_DIR"), "/mirror.rs"));

        impl $crate::PaneWindow for $window {
            fn create() -> ::core::result::Result<Self, $crate::__private::slint::PlatformError> {
                Self::new()
            }

            fn show_panes(
                &self,
                cells: ::std::vec::Vec<$crate::__private::origiri_panes::workspace::Cell>,
                status: $crate::Status,
            ) {
                use $crate::__private::origiri_panes::{layout::CellKind, workspace::DropKind};
                use $crate::__private::slint::{Model as _, ModelRc, VecModel};
                let kind = |kind| match kind {
                    CellKind::Content => "content",
                    CellKind::TabLabel => "tab-label",
                    CellKind::TabAdd => "tab-add",
                    CellKind::DrawerRail => "drawer-rail",
                    CellKind::Divider => "divider",
                    CellKind::GroupFrame => "group-frame",
                    CellKind::Leaf => "leaf",
                    CellKind::Header => "header",
                    CellKind::GroupGrip => "group-grip",
                    CellKind::GroupMenu => "group-menu",
                    CellKind::Toolbar => "toolbar",
                    CellKind::ToolbarGrip => "toolbar-grip",
                    CellKind::ToolbarMenu => "toolbar-menu",
                    CellKind::HeaderMark => "header-mark",
                    CellKind::Empty => "empty",
                    CellKind::RailToggle => "rail-toggle",
                    CellKind::RailTab => "rail-tab",
                    CellKind::OverlayFrame => "overlay-frame",
                    CellKind::OverlayDismiss => "overlay-dismiss",
                };
                let icon = |view: &str| -> $crate::__private::slint::Image {
                    let ($from, $view) = (self, view);
                    $icon
                };
                let rows: ::std::vec::Vec<PaneCell> = cells
                    .into_iter()
                    .map(|c| {
                        // Only a rail shows its panes as icons.
                        let icon = (c.kind == CellKind::RailTab)
                            .then(|| icon(&c.view_type))
                            .unwrap_or_default();
                        PaneCell {
                            x: c.rect.x,
                            y: c.rect.y,
                            width: c.rect.w,
                            height: c.rect.h,
                            z: c.z,
                            kind: kind(c.kind).into(),
                            id: c.id,
                            child_id: c.child_id,
                            index: c.index,
                            extra: c.extra,
                            view_type: c.view_type.into(),
                            title: c.title.into(),
                            active: c.active,
                            locked: c.locked,
                            menus: ModelRc::default(),
                            overlay: c.overlay,
                            size: c.size as i32,
                            lines: i32::from(c.lines),
                            max_lines: i32::from(c.max_lines),
                            has_icon: icon.size().width > 0,
                            icon,
                        }
                    })
                    .collect();
                // Rows are updated where they are: a part being dragged stays
                // the part under the pointer.
                let model = self.get_pane_cells();
                match model.as_any().downcast_ref::<VecModel<PaneCell>>() {
                    Some(model) => $crate::__private::origiri::sync_vec_model!(model, rows),
                    None => self.set_pane_cells(ModelRc::new(VecModel::from(rows))),
                }
                let drop = status.drop.map_or_else(PaneDrop::default, |mark| PaneDrop {
                    shown: true,
                    joins: mark.kind == DropKind::Joins,
                    inserts: mark.kind == DropKind::Inserts,
                    x: mark.rect.x,
                    y: mark.rect.y,
                    width: mark.rect.w,
                    height: mark.rect.h,
                });
                let toolbars = |column: bool| {
                    let entries: ::std::vec::Vec<MenuItemEntry> = status
                        .toolbar_entries(column)
                        .map(|(title, fits)| MenuItemEntry {
                            label: title.into(),
                            enabled: fits,
                            ..::core::default::Default::default()
                        })
                        .collect();
                    ModelRc::new(VecModel::from(entries))
                };
                let toolbar_ids: ::std::vec::Vec<$crate::__private::slint::SharedString> = status
                    .toolbars
                    .iter()
                    .map(|v| v.id.as_str().into())
                    .collect();
                self.set_pane_status(PaneStatus {
                    toolbars: ModelRc::new(VecModel::from(toolbar_ids)),
                    toolbar_rows: toolbars(false),
                    toolbar_columns: toolbars(true),
                    maximized: status.maximized.unwrap_or(-1),
                    detached: status.detached,
                    transient: status.transient,
                    overlay: status.overlay,
                    layout_locked: status.lock
                        != $crate::__private::origiri_panes::workspace::PaneLock::None,
                    size_locked: status.lock
                        == $crate::__private::origiri_panes::workspace::PaneLock::LayoutAndSize,
                    title: status.title.into(),
                    drop,
                });
            }

            fn on_pane_event(
                &self,
                event: impl Fn($crate::__private::origiri_panes::workspace::PaneEvent) + 'static,
            ) {
                use $crate::__private::origiri_panes::toolbar::{ToolbarMetrics, ToolbarSize};
                use $crate::__private::origiri_panes::{
                    layout::Rect, workspace::PaneEvent as Event,
                };
                self.on_pane_event(move |e| {
                    let id = e.id;
                    let group = (e.group >= 0).then_some(e.group);
                    let index = e.index.max(0) as usize;
                    let view = e.view.to_string();
                    event(match e.kind {
                        PaneEventKind::Resized => Event::Resized {
                            area: Rect::new(e.x, e.y, e.width, e.height),
                            toolbars: ToolbarMetrics {
                                medium: e.toolbar,
                                step: e.toolbar_step,
                            },
                        },
                        PaneEventKind::SelectTab => Event::SelectTab { group: id, index },
                        PaneEventKind::ClosePane => Event::ClosePane { pane: id, group },
                        PaneEventKind::ToggleDrawer => Event::ToggleDrawer { drawer: id },
                        PaneEventKind::ConvertGroup => Event::ConvertGroup { group: id },
                        PaneEventKind::ToggleMaximize => Event::ToggleMaximize { leaf: id },
                        PaneEventKind::ToggleHeader => Event::ToggleHeader { pane: id },
                        PaneEventKind::SetToolbarSize => Event::SetToolbarSize {
                            toolbar: id,
                            size: match e.size {
                                0 => ToolbarSize::Small,
                                2 => ToolbarSize::Large,
                                _ => ToolbarSize::Medium,
                            },
                        },
                        PaneEventKind::SetToolbarLines => Event::SetToolbarLines {
                            toolbar: id,
                            lines: e.lines.clamp(1, 9) as u8,
                        },
                        PaneEventKind::Activate => Event::Activate { leaf: id },
                        PaneEventKind::MoveToWindow => Event::MoveToWindow { pane: id, group },
                        PaneEventKind::SwitchView => Event::SwitchView { pane: id, view },
                        PaneEventKind::AddTab => Event::AddTab { group: id, view },
                        PaneEventKind::InsertToolbar => Event::InsertToolbar {
                            split: id,
                            index,
                            view,
                        },
                        PaneEventKind::DividerStart => Event::DividerStart { split: id, index },
                        PaneEventKind::DividerMove => Event::DividerMove {
                            split: id,
                            pair: e.pair,
                            delta: e.delta,
                        },
                        PaneEventKind::DividerEnd => Event::DividerEnd,
                        PaneEventKind::DragMove => Event::DragMove {
                            node: id,
                            group,
                            x: e.x,
                            y: e.y,
                        },
                        PaneEventKind::DragEnd => Event::DragEnd,
                        PaneEventKind::DragCancel => Event::DragCancel,
                        PaneEventKind::TurnRail => Event::TurnRail { drawer: id },
                        PaneEventKind::CloseTabs => Event::CloseTabs { group: id },
                        PaneEventKind::CloseGroup => Event::CloseGroup { group: id },
                        PaneEventKind::CloseOverlay => Event::CloseOverlay,
                        PaneEventKind::ResizeOverlay => Event::ResizeOverlay {
                            drawer: id,
                            size: e.delta,
                            done: e.done,
                        },
                    });
                });
            }

            fn follow(&self, main: &Self) -> $crate::Mirror<Self> {
                mirror(main, self)
            }
        }
    };
}

/// An app's panes and the windows that show them. Lives on the UI thread;
/// clones share the same state.
pub struct Workspace<C: PaneWindow> {
    inner: Rc<Inner<C>>,
}

impl<C: PaneWindow> Clone for Workspace<C> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

struct Inner<C: PaneWindow> {
    main: Weak<C>,
    panes: RefCell<Panes>,
    /// Where the layout is saved.
    path: Option<PathBuf>,
    windows: RefCell<Vec<Detached<C>>>,
    /// Sets up a new window.
    created: Box<dyn Fn(&C)>,
    /// Told after every change.
    shown: RefCell<Rc<dyn Fn(&Panes)>>,
    /// The layout on the settings screen, and what shows it there.
    map: RefCell<LayoutMap>,
    show_map: OnceCell<fn(&C, LayoutShown)>,
}

struct Detached<C: PaneWindow> {
    id: WindowId,
    window: C,
    _mirror: Mirror<C>,
}

impl<C: PaneWindow> Workspace<C> {
    /// Shows `panes` in `main`, and in windows of their own those that were
    /// moved there. The layout is saved to `path` when it changes. `created`
    /// sets up each new window (its theme).
    pub fn new(
        main: &C,
        panes: Panes,
        path: Option<PathBuf>,
        created: impl Fn(&C) + 'static,
    ) -> Self {
        let inner = Rc::new(Inner {
            main: main.as_weak(),
            panes: RefCell::new(panes),
            path,
            windows: RefCell::default(),
            created: Box::new(created),
            shown: RefCell::new(Rc::new(|_| ())),
            map: RefCell::default(),
            show_map: OnceCell::new(),
        });
        inner.connect(main, MAIN);
        inner.show();
        Self { inner }
    }

    /// Calls `shown` now and after every change of the panes.
    pub fn on_shown(&self, shown: impl Fn(&Panes) + 'static) {
        shown(&self.inner.panes.borrow());
        *self.inner.shown.borrow_mut() = Rc::new(shown);
    }

    pub fn panes(&self) -> Ref<'_, Panes> {
        self.inner.panes.borrow()
    }

    /// Changes the panes, shows the result and saves it.
    pub fn update<R>(&self, change: impl FnOnce(&mut Panes) -> R) -> R {
        let result = change(&mut self.inner.panes.borrow_mut());
        self.inner.save();
        self.inner.show();
        result
    }

    /// Brings up a view of the app ([`Panes::open_view`]).
    pub fn open_view(&self, view: &str, size: (f32, f32)) {
        let id = self.update(|panes| panes.open_view(view, size));
        #[cfg(feature = "winit")]
        if let Some(open) = self.inner.windows.borrow().iter().find(|w| w.id == id) {
            use slint::winit_030::WinitWindowAccessor;
            open.window
                .window()
                .with_winit_window(|window| window.focus_window());
        }
        #[cfg(not(feature = "winit"))]
        let _ = id;
    }

    /// Does what the user would do in the main window.
    pub fn apply(&self, event: PaneEvent) {
        self.inner.apply(MAIN, event);
    }

    /// Saves the layout. False when there is no place to.
    pub fn save(&self) -> std::io::Result<bool> {
        match &self.inner.path {
            Some(path) => self.inner.panes.borrow().save(path).map(|()| true),
            None => Ok(false),
        }
    }

    /// The windows panes were moved to.
    pub fn windows(&self) -> Vec<C> {
        self.inner
            .windows
            .borrow()
            .iter()
            .map(|w| w.window.clone_strong())
            .collect()
    }

    /// Closes the windows panes were moved to, for the app is about to end.
    /// They open again with it.
    pub fn close_windows(&self) {
        self.inner.save();
        for detached in self.inner.windows.borrow_mut().drain(..) {
            let _ = detached.window.hide();
        }
    }
}

impl<C: LayoutWindow> Workspace<C> {
    /// Lets the user arrange the panes on the app's settings screen
    /// ([`layout_settings!`]).
    pub fn connect_layout_settings(&self) {
        let Some(main) = self.inner.main.upgrade() else {
            return;
        };
        let _ = self.inner.show_map.set(C::show_layout);
        let inner = Rc::downgrade(&self.inner);
        main.on_layout_event(move |event| {
            if let Some(inner) = inner.upgrade() {
                inner.apply_to_map(event);
            }
        });
    }
}

impl<C: PaneWindow> Inner<C> {
    fn apply_to_map(self: &Rc<Self>, event: LayoutEvent) {
        let changed = {
            let (mut map, mut panes) = (self.map.borrow_mut(), self.panes.borrow_mut());
            let piece = |index: usize| {
                let parts = map.parts(&panes);
                let view = || panes.absent_views().nth(index - parts.len());
                match parts.get(index) {
                    Some(part) => Some(Piece::Node(part.id)),
                    None => view().map(|v| Piece::View(v.id.clone())),
                }
            };
            let event = match event {
                LayoutEvent::Select(index) => piece(index).map(MapEvent::Select),
                LayoutEvent::Drag { index, x, y } => {
                    piece(index).map(|piece| MapEvent::Drag { piece, x, y })
                }
                LayoutEvent::Map(event) => Some(event),
            };
            event.is_some_and(|event| map.apply(&mut panes, event))
        };
        if changed {
            self.save();
            self.show();
        } else {
            self.show_layout();
        }
    }

    /// Shows the layout on the settings screen, once that was opened.
    fn show_layout(&self) {
        if let (Some(show), Some(main)) = (self.show_map.get(), self.main.upgrade())
            && self.map.borrow().is_shown()
        {
            let shown = LayoutShown::of(&self.map.borrow(), &self.panes.borrow());
            show(&main, shown);
        }
    }

    fn connect(self: &Rc<Self>, window: &C, id: WindowId) {
        let inner = Rc::downgrade(self);
        PaneWindow::on_pane_event(window, move |event| {
            if let Some(inner) = inner.upgrade() {
                inner.apply(id, event);
            }
        });
    }

    fn apply(self: &Rc<Self>, window: WindowId, event: PaneEvent) {
        let changed = self.panes.borrow_mut().apply(window, event);
        if changed {
            self.save();
        }
        self.show();
    }

    fn save(&self) {
        if let Some(path) = &self.path
            && let Err(err) = self.panes.borrow().save(path)
        {
            eprintln!("cannot save the pane layout: {err}");
        }
    }

    fn show(self: &Rc<Self>) {
        let Some(main) = self.main.upgrade() else {
            return;
        };
        self.show_in(&main, MAIN);
        for detached in &*self.windows.borrow() {
            self.show_in(&detached.window, detached.id);
        }
        self.show_layout();
        let shown = self.shown.borrow().clone();
        shown(&self.panes.borrow());

        let same = {
            let (panes, windows) = (self.panes.borrow(), self.windows.borrow());
            panes.detached().eq(windows.iter().map(|w| w.id))
        };
        if !same {
            // Later: this may run in a callback of a window that is to go.
            let inner = Rc::downgrade(self);
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(inner) = RcWeak::upgrade(&inner) {
                    inner.open_and_close();
                }
            });
        }
    }

    fn show_in(&self, window: &C, id: WindowId) {
        let (cells, status) = {
            let panes = self.panes.borrow();
            let cells = panes.cells(id);
            let title = if id == MAIN {
                None
            } else {
                cells
                    .iter()
                    .find(|c| c.view_type != "")
                    .map(|c| c.title.clone())
            };
            let status = Status {
                maximized: panes.maximized(id),
                detached: id != MAIN,
                transient: panes.is_transient(id),
                title: title.unwrap_or_default(),
                drop: panes.drop_mark(id),
                overlay: cells.iter().any(|c| c.overlay),
                lock: panes.lock(),
                toolbars: panes.absent_toolbars().cloned().collect(),
            };
            (cells, status)
        };
        window.show_panes(cells, status);
    }

    /// Opens and closes windows until they are those the panes are in.
    fn open_and_close(self: &Rc<Self>) {
        let wanted: Vec<_> = {
            let panes = self.panes.borrow();
            panes
                .detached()
                .filter_map(|id| Some((id, panes.area(id)?)))
                .collect()
        };
        let gone: Vec<_> = {
            let mut windows = self.windows.borrow_mut();
            let (stay, gone) = std::mem::take(&mut *windows)
                .into_iter()
                .partition(|w| wanted.iter().any(|(id, _)| *id == w.id));
            *windows = stay;
            gone
        };
        for detached in gone {
            let _ = detached.window.hide();
        }
        for (id, area) in wanted {
            if self.windows.borrow().iter().any(|w| w.id == id) {
                continue;
            }
            match self.open(id, LogicalSize::new(area.w, area.h)) {
                Ok(Some(detached)) => self.windows.borrow_mut().push(detached),
                Ok(None) => return,
                Err(err) => {
                    eprintln!("cannot open a window for a pane: {err}");
                    self.panes.borrow_mut().dock(id);
                    self.show();
                    return;
                }
            }
        }
    }

    fn open(
        self: &Rc<Self>,
        id: WindowId,
        size: LogicalSize,
    ) -> Result<Option<Detached<C>>, slint::PlatformError> {
        let Some(main) = self.main.upgrade() else {
            return Ok(None);
        };
        let window = C::create()?;
        let mirror = window.follow(&main);
        (self.created)(&window);
        self.show_in(&window, id);
        self.connect(&window, id);
        let inner = Rc::downgrade(self);
        // Closed, it gives back what is from the main window.
        window.window().on_close_requested(move || {
            if let Some(inner) = inner.upgrade() {
                inner.panes.borrow_mut().close_window(id);
                inner.save();
                inner.show();
            }
            CloseRequestResponse::HideWindow
        });
        window.window().set_size(size);
        window.show()?;
        Ok(Some(Detached {
            id,
            window,
            _mirror: mirror,
        }))
    }
}
