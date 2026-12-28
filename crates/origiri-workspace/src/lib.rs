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
//! passes them to its `PaneHost` and `PaneOverlay`, and exports `PaneCell`, `PaneBarState`,
//! `PaneStatus`, `PaneDrop`, `PaneEvent`, `PaneEventKind`, `MenuItemEntry`,
//! `SubmenuEntry` and `MenuItemKind`. While `pane-status.detached` is
//! set it shows nothing but its panes: a window a pane is moved to is another
//! instance of the same component, kept equal to the main one by a [`Mirror`].
//!
//! ```ignore
//! // build.rs
//! origiri_build::compile_mirrored("ui/app.slint", "AppWindow", &[], config);
//!
//! // next to `slint::include_modules!()`
//! // (how a view's icon is found: a bar can show its panes as icons)
//! origiri_workspace::pane_window!(AppWindow, |window, view| window.global::<MenuIcons>().invoke_view(view.into()));
//!
//! // at startup
//! let panes = Panes::new(registry, default_layout).load(&path);
//! let workspace = Workspace::new(&app, panes, Some(path), move |window| appearance.attach(window));
//! ```
//!
//! An app whose settings screen has the layout in it (`LayoutSettings` of
//! `@origiri-settings/layout.slint`) exports that file's `PaneLayout`,
//! `LayoutPart`, `LayoutPartKind` and `LayoutView`, and connects
//! them:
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
use origiri_panes::workspace::{
    Cell, DividerSide, DropMark, Floating, MAIN, PaneEvent, PaneLock, Panes, PointedDivider,
    WindowId,
};
use slint::{CloseRequestResponse, ComponentHandle, LogicalSize, Weak};

/// Files dropped on a workspace window from another application.
#[cfg(feature = "file-drops")]
#[derive(Clone, Debug, PartialEq)]
pub struct DroppedFiles {
    pub window: WindowId,
    pub files: Vec<PathBuf>,
    /// Where in the window, in logical pixels; `None` where the system does not tell.
    pub at: Option<(f32, f32)>,
}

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
    /// What is dragged is called, and where the pointer is.
    pub dragged: Option<(String, (f32, f32))>,
    /// What floats over the others.
    pub floating: Vec<Floating>,
    /// A folded pane's content is over the others.
    pub overlay: bool,
    pub lock: PaneLock,
    /// The toolbars no window has, to put in at a divider.
    pub toolbars: Vec<ViewDef>,
    /// The views a pane can show.
    pub views: Vec<ViewDef>,
    /// The divider the user points at.
    pub divider: Option<PointedDivider>,
}

impl Status {
    /// What a divider's menu says of [`Self::toolbars`], each with whether it may lie as a
    /// column, or as a row.
    pub fn toolbar_entries(&self, column: bool) -> impl Iterator<Item = (String, bool)> {
        self.toolbars.iter().map(move |v| {
            let fits = matches!(v.role, ViewRole::Toolbar(direction) if direction.allows(column));
            (v.title.clone(), fits)
        })
    }
}

/// What a divider's menu calls the bar of what is beside it: by its side first,
/// for what both show may be the same.
pub fn side_label(column: bool, side: &DividerSide) -> String {
    let at = match (column, side.first) {
        (true, true) => "Left",
        (true, false) => "Right",
        (false, true) => "Upper",
        (false, false) => "Lower",
    };
    format!("Show {at} Bar ({})", side.title)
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
                PartKind::Tabs => {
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
                    floats: false,
                    x: mark.rect.x,
                    y: mark.rect.y,
                    width: mark.rect.w,
                    height: mark.rect.h,
                }));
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
                use $crate::__private::origiri_panes::{
                    bar::BarLabels,
                    layout::CellKind,
                    workspace::{DropKind, PaneLock},
                };
                use $crate::__private::slint::{Model as _, ModelRc, VecModel};
                let kind = |kind| match kind {
                    CellKind::Content => "content",
                    CellKind::TabLabel => "tab-label",
                    CellKind::TabMenu => "tab-menu",
                    CellKind::TabAdd => "tab-add",
                    CellKind::Bar => "bar",
                    CellKind::PaneName => "pane-name",
                    CellKind::BarFold => "bar-fold",
                    CellKind::BarRestore => "bar-restore",
                    CellKind::BarMenu => "bar-menu",
                    CellKind::Divider => "divider",
                    CellKind::GroupFrame => "group-frame",
                    CellKind::Leaf => "leaf",
                    CellKind::Toolbar => "toolbar",
                    CellKind::ToolbarBar => "toolbar-bar",
                    CellKind::ToolbarMenu => "toolbar-menu",
                    CellKind::ToolbarSettings => "toolbar-settings",
                    CellKind::Empty => "empty",
                    CellKind::OverlayFrame => "overlay-frame",
                    CellKind::OverlayDismiss => "overlay-dismiss",
                };
                let icon = |view: &str| -> $crate::__private::slint::Image {
                    let ($from, $view) = (self, view);
                    $icon
                };
                let labels = |labels| match labels {
                    BarLabels::All => 0,
                    BarLabels::Labels => 1,
                    BarLabels::Icons => 2,
                    BarLabels::Current => 3,
                };
                let view_choices: ::std::vec::Vec<SubmenuEntry> = status
                    .views
                    .iter()
                    .map(|v| {
                        let icon = icon(&v.id);
                        SubmenuEntry {
                            label: v.title.as_str().into(),
                            enabled: true,
                            has_icon: icon.size().width > 0,
                            icon,
                            ..::core::default::Default::default()
                        }
                    })
                    .collect();
                let view_choices = ModelRc::new(VecModel::from(view_choices));
                // The bars beside the divider the user points at, and what can be
                // put in there.
                let free = status.lock == PaneLock::None;
                let submenu = |label: &str, submenu| MenuItemEntry {
                    kind: MenuItemKind::Submenu,
                    label: label.into(),
                    enabled: free,
                    submenu,
                    ..::core::default::Default::default()
                };
                let mut divider_items = ::std::vec::Vec::new();
                let mut sides = ::std::vec::Vec::new();
                if let Some(divider) = &status.divider {
                    for side in &divider.sides {
                        divider_items.push(MenuItemEntry {
                            kind: MenuItemKind::Toggle,
                            label: $crate::side_label(divider.column, side).into(),
                            checked: side.has_bar,
                            enabled: true,
                            ..::core::default::Default::default()
                        });
                        sides.push(PaneSide {
                            id: side.leaf,
                            x: side.rect.x,
                            y: side.rect.y,
                            width: side.rect.w,
                            height: side.rect.h,
                        });
                    }
                    if !sides.is_empty() {
                        divider_items.push(MenuItemEntry {
                            kind: MenuItemKind::Separator,
                            ..::core::default::Default::default()
                        });
                    }
                    divider_items.push(submenu("Add View", view_choices.clone()));
                    let toolbars: ::std::vec::Vec<SubmenuEntry> = status
                        .toolbar_entries(divider.column)
                        .map(|(title, fits)| SubmenuEntry {
                            label: title.into(),
                            enabled: fits,
                            ..::core::default::Default::default()
                        })
                        .collect();
                    if !toolbars.is_empty() {
                        let toolbars = ModelRc::new(VecModel::from(toolbars));
                        divider_items.push(submenu("Add Toolbar", toolbars));
                    }
                }
                let rows: ::std::vec::Vec<PaneCell> = cells
                    .into_iter()
                    .map(|c| {
                        // The tabs its menu has, for a menu and for a submenu.
                        let tabs = || {
                            c.names.iter().enumerate().map(|(i, (view, title))| {
                                let icon = icon(view);
                                let current = match c.kind {
                                    CellKind::BarMenu => c.index - 1,
                                    _ => c.index,
                                };
                                SubmenuEntry {
                                    kind: MenuItemKind::Radio,
                                    label: title.as_str().into(),
                                    enabled: true,
                                    checked: i as i32 == current,
                                    has_icon: icon.size().width > 0,
                                    icon,
                                }
                            })
                        };
                        let tab_choices: ::std::vec::Vec<SubmenuEntry> = tabs().collect();
                        let tab_items: ::std::vec::Vec<MenuItemEntry> = tabs()
                            .map(|tab| MenuItemEntry {
                                kind: tab.kind,
                                label: tab.label,
                                enabled: tab.enabled,
                                checked: tab.checked,
                                has_icon: tab.has_icon,
                                icon: tab.icon,
                                ..::core::default::Default::default()
                            })
                            .collect();
                        let shows_icon = matches!(
                            c.kind,
                            CellKind::TabLabel | CellKind::PaneName | CellKind::TabMenu
                        ) || !c.names.is_empty();
                        let icon = shows_icon.then(|| icon(&c.view_type)).unwrap_or_default();
                        PaneCell {
                            x: c.rect.x,
                            y: c.rect.y,
                            width: c.rect.w,
                            height: c.rect.h,
                            z: c.z,
                            float: c.float,
                            layer: c.layer,
                            kind: kind(c.kind).into(),
                            id: c.id,
                            child_id: c.child_id,
                            index: c.index,
                            extra: c.extra,
                            view_type: c.view_type.into(),
                            title: c.title.into(),
                            active: c.active,
                            locked: c.locked,
                            group: c.group,
                            tabs: c.tabs as i32,
                            folded: c.folded,
                            bar: PaneBarState {
                                left: c.bar.left,
                                stays_open: c.bar.stays_open,
                                labels: labels(c.bar.labels),
                            },
                            labels: labels(c.labels),
                            overlay: c.overlay,
                            size: c.size as i32,
                            lines: i32::from(c.lines),
                            max_lines: i32::from(c.max_lines),
                            has_icon: icon.size().width > 0,
                            icon,
                            mark_at: c.mark.map_or(0.0, |mark| mark.0),
                            mark_length: c.mark.map_or(0.0, |mark| mark.1),
                            tab_items: ModelRc::new(VecModel::from(tab_items)),
                            tab_choices: ModelRc::new(VecModel::from(tab_choices)),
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
                    floats: mark.kind == DropKind::Floats,
                    x: mark.rect.x,
                    y: mark.rect.y,
                    width: mark.rect.w,
                    height: mark.rect.h,
                });
                let view_ids: ::std::vec::Vec<$crate::__private::slint::SharedString> =
                    status.views.iter().map(|v| v.id.as_str().into()).collect();
                let view_items: ::std::vec::Vec<MenuItemEntry> = status
                    .views
                    .iter()
                    .map(|v| {
                        let icon = icon(&v.id);
                        MenuItemEntry {
                            label: v.title.as_str().into(),
                            enabled: true,
                            has_icon: icon.size().width > 0,
                            icon,
                            ..::core::default::Default::default()
                        }
                    })
                    .collect();
                let toolbar_ids: ::std::vec::Vec<$crate::__private::slint::SharedString> = status
                    .toolbars
                    .iter()
                    .map(|v| v.id.as_str().into())
                    .collect();
                let floating: ::std::vec::Vec<PaneFloating> = status
                    .floating
                    .iter()
                    .map(|f| PaneFloating {
                        slot: f.slot,
                        x: f.rect.x,
                        y: f.rect.y,
                        width: f.rect.w,
                        height: f.rect.h,
                        layer: f.layer,
                        folded: f.folded,
                        fitted: f.fitted,
                    })
                    .collect();
                // As the cells: what is resized stays under the pointer.
                let shown = self.get_pane_status().floating;
                let floating = match shown.as_any().downcast_ref::<VecModel<PaneFloating>>() {
                    Some(model) => {
                        $crate::__private::origiri::sync_vec_model!(model, floating);
                        shown.clone()
                    }
                    None => ModelRc::new(VecModel::from(floating)),
                };
                let (drag_title, (drag_x, drag_y)) = status.dragged.clone().unwrap_or_default();
                self.set_pane_status(PaneStatus {
                    floating,
                    dragged: status.dragged.is_some(),
                    drag_title: drag_title.into(),
                    drag_x,
                    drag_y,
                    toolbars: ModelRc::new(VecModel::from(toolbar_ids)),
                    views: ModelRc::new(VecModel::from(view_ids)),
                    view_items: ModelRc::new(VecModel::from(view_items)),
                    view_choices,
                    sides: ModelRc::new(VecModel::from(sides)),
                    divider_items: ModelRc::new(VecModel::from(divider_items)),
                    maximized: status.maximized.unwrap_or(-1),
                    detached: status.detached,
                    transient: status.transient,
                    overlay: status.overlay,
                    layout_locked: status.lock != PaneLock::None,
                    size_locked: status.lock == PaneLock::LayoutAndSize,
                    title: status.title.into(),
                    drop,
                });
            }

            fn on_pane_event(
                &self,
                event: impl Fn($crate::__private::origiri_panes::workspace::PaneEvent) + 'static,
            ) {
                use $crate::__private::origiri_panes::bar::BarLabels;
                use $crate::__private::origiri_panes::toolbar::{ToolbarMetrics, ToolbarSize};
                use $crate::__private::origiri_panes::{
                    drop::DropZone, layout::Rect, workspace::PaneEvent as Event,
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
                        PaneEventKind::ToggleFold => Event::ToggleFold { leaf: id },
                        PaneEventKind::ToggleBar => Event::ToggleBar { leaf: id },
                        PaneEventKind::ToggleBarSide => Event::ToggleBarSide { leaf: id },
                        PaneEventKind::ToggleFoldable => Event::ToggleFoldable { leaf: id },
                        PaneEventKind::SetBarLabels => Event::SetBarLabels {
                            leaf: id,
                            labels: match e.labels {
                                1 => BarLabels::Labels,
                                2 => BarLabels::Icons,
                                3 => BarLabels::Current,
                                _ => BarLabels::All,
                            },
                        },
                        PaneEventKind::Measured => Event::Measured {
                            titles: ::std::vec![(view, e.width)],
                        },
                        PaneEventKind::ContentSize => Event::ContentSize {
                            pane: id,
                            width: e.width,
                            height: e.height,
                        },
                        PaneEventKind::ToggleMaximize => Event::ToggleMaximize { leaf: id },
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
                        PaneEventKind::ToggleFloat => Event::ToggleFloat { pane: id, group },
                        PaneEventKind::PlaceFloat => Event::PlaceFloat {
                            slot: id,
                            rect: Rect::new(e.x, e.y, e.width, e.height),
                            done: e.done,
                        },
                        PaneEventKind::SwitchView => Event::SwitchView { pane: id, view },
                        PaneEventKind::AddTab => Event::AddTab { leaf: id, view },
                        PaneEventKind::Split => Event::Split {
                            leaf: id,
                            zone: match e.index {
                                0 => DropZone::Left,
                                1 => DropZone::Right,
                                2 => DropZone::Top,
                                _ => DropZone::Bottom,
                            },
                        },
                        PaneEventKind::InsertView => Event::InsertView {
                            split: id,
                            index,
                            view,
                        },
                        PaneEventKind::PointDivider => Event::PointDivider {
                            split: id,
                            index,
                            x: e.x,
                            y: e.y,
                        },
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
                            ground: e.ground,
                            float: e.shift,
                        },
                        PaneEventKind::DragEnd => Event::DragEnd,
                        PaneEventKind::DragCancel => Event::DragCancel,
                        PaneEventKind::CloseTabs => Event::CloseTabs { group: id },
                        PaneEventKind::CloseGroup => Event::CloseGroup { group: id },
                        PaneEventKind::CloseOverlay => Event::CloseOverlay,
                        PaneEventKind::ResizeOverlay => Event::ResizeOverlay {
                            leaf: id,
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
    path: RefCell<Option<PathBuf>>,
    windows: RefCell<Vec<Detached<C>>>,
    /// Sets up a new window.
    created: Box<dyn Fn(&C)>,
    /// Told after every change.
    shown: RefCell<Rc<dyn Fn(&Panes)>>,
    /// Told of files dropped on a window.
    #[cfg(feature = "file-drops")]
    dropped: RefCell<Rc<dyn Fn(DroppedFiles)>>,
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
            path: RefCell::new(path),
            windows: RefCell::default(),
            created: Box::new(created),
            shown: RefCell::new(Rc::new(|_| ())),
            #[cfg(feature = "file-drops")]
            dropped: RefCell::new(Rc::new(|_| ())),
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

    /// Calls `dropped` with files that are dropped on one of the windows from another
    /// application.
    #[cfg(feature = "file-drops")]
    pub fn on_files_dropped(&self, dropped: impl Fn(DroppedFiles) + 'static) {
        *self.inner.dropped.borrow_mut() = Rc::new(dropped);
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

    /// The user pressed the button at a point of the main window
    /// ([`Panes::press`]). With the `winit` feature this notices it by itself.
    pub fn press(&self, x: f32, y: f32) {
        self.inner.press(MAIN, x, y);
    }

    /// Shows the layout saved at `path` in place of this one ([`Panes::open`]), and
    /// saves it there from now on. This one is saved already where it was.
    pub fn open(&self, path: PathBuf) {
        self.inner.panes.borrow_mut().open(&path);
        *self.inner.path.borrow_mut() = Some(path);
        self.inner.show();
    }

    /// Saves the layout at `path` as well, and from now on there. What was saved
    /// until now stays where it is.
    pub fn save_as(&self, path: PathBuf) -> std::io::Result<()> {
        self.inner.panes.borrow().save(&path)?;
        *self.inner.path.borrow_mut() = Some(path);
        Ok(())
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
        #[cfg(feature = "winit")]
        self.notice_events(window, id);
        PaneWindow::on_pane_event(window, move |event| {
            let inner = inner.clone();
            let apply = move |event| {
                if let Some(inner) = RcWeak::upgrade(&inner) {
                    inner.apply(id, event);
                }
            };
            // What the cells say of themselves they say while Slint makes them:
            // there may not be fewer of them before it is done.
            if matches!(
                event,
                PaneEvent::Measured { .. } | PaneEvent::ContentSize { .. }
            ) {
                slint::Timer::single_shot(Duration::ZERO, move || apply(event));
            } else {
                apply(event);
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

    #[cfg(feature = "file-drops")]
    fn files_dropped(&self, dropped: DroppedFiles) {
        let tell = self.dropped.borrow().clone();
        tell(dropped);
    }

    /// Where the user presses the button: the pane there is the one they are in.
    /// What a pane shows takes its presses for itself, so this looks at them before
    /// Slint does. And files that are dropped, which Slint does not tell of. It is
    /// the window's only
    /// [`on_winit_window_event`](slint::winit_030::WinitWindowAccessor::on_winit_window_event).
    #[cfg(feature = "winit")]
    fn notice_events(self: &Rc<Self>, window: &C, id: WindowId) {
        use slint::private_unstable_api::re_exports::WindowInner;
        use slint::winit_030::winit::event::{ElementState, TouchPhase, WindowEvent};
        use slint::winit_030::{EventResult, WinitWindowAccessor};
        let inner = Rc::downgrade(self);
        let mut pointer = (0.0, 0.0);
        #[cfg(feature = "file-drops")]
        let mut drop_watcher = {
            let inner = inner.clone();
            origiri_dnd::WindowDropWatcher::on_files_dropped(move |files, at| {
                if let Some(inner) = inner.upgrade() {
                    inner.files_dropped(DroppedFiles {
                        window: id,
                        files,
                        at,
                    });
                }
            })
        };
        window.window().on_winit_window_event(move |window, event| {
            #[cfg(feature = "file-drops")]
            drop_watcher.handle_winit_event(window, event);
            let pressed = match event {
                WindowEvent::CursorMoved { position, .. } => {
                    pointer = (position.x, position.y);
                    None
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                } => Some(pointer),
                WindowEvent::Touch(touch) if touch.phase == TouchPhase::Started => {
                    Some((touch.location.x, touch.location.y))
                }
                _ => None,
            };
            // A menu or the like is over the panes: the press is its own, or closes it.
            let is_covered = !WindowInner::from_pub(window).active_popups().is_empty();
            let pressed = pressed.filter(|_| !is_covered);
            if let (Some((x, y)), Some(inner)) = (pressed, inner.upgrade()) {
                let scale = f64::from(window.scale_factor());
                inner.press(id, (x / scale) as f32, (y / scale) as f32);
            }
            EventResult::Propagate
        });
    }

    fn press(self: &Rc<Self>, window: WindowId, x: f32, y: f32) {
        let changed = self.panes.borrow_mut().press(window, x, y);
        if changed {
            self.show();
        }
    }

    fn save(&self) {
        if let Some(path) = &*self.path.borrow()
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
                dragged: panes.dragged(id).map(|(title, at)| (title.to_string(), at)),
                floating: if id == MAIN {
                    panes.floating()
                } else {
                    Vec::new()
                },
                overlay: cells.iter().any(|c| c.overlay),
                lock: panes.lock(),
                toolbars: panes.absent_toolbars().cloned().collect(),
                views: (panes.registry().views().iter())
                    .filter(|v| v.is_switchable())
                    .cloned()
                    .collect(),
                divider: panes.pointed_divider(id),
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
