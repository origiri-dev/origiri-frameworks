use std::cell::RefCell;
use std::rc::Rc;

use origiri_panes::edit::DividerDragBaseline;
use origiri_panes::layout::{CellKind, LayoutMetrics, PaneRect, Rect, layout_tree};
use origiri_panes::outline::{OutlineKind, OutlineRow, outline};
use origiri_panes::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use origiri_theme::palette::RgbColor;
use origiri_theme::{AnimationSpeed, BorderWidth, CornerRadius, ThemeSettings};
use origiri_windows::backdrop::{self, Backdrop};
use serde_json::json;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{
    AppWindow, BreadcrumbSegment, EditableListEntry, ExplorerPlace, ExplorerTreeRow, FileGridCell,
    KeyboardKey, OverlayDemoIcons, PaletteSlotData, PaneCell, PaneOutlineRow, PieItemData,
    PlacedElement, RadialItemData, RichTextActionChip, RichTextTagChip, RichTextTallCard, Tokens,
    theme, viewport_demo,
};

/// Holds long-lived resources (such as repeating timers) required by the
/// wired `AppWindow` callbacks. Keep this alive for the lifetime of the window.
pub struct GalleryContext {
    _redraw_timer: slint::Timer,
}

/// Wires all themes, models, and callbacks on `app` for both interactive and
/// offscreen snapshot modes.
pub fn setup_app(app: &AppWindow) -> GalleryContext {
    theme::apply_default(app);
    setup_pane_tree(app);
    setup_editable_list(app);
    let redraw_timer = setup_viewport_demo(app);
    let richtext_refresh = setup_richtext(app);
    setup_settings(app, richtext_refresh);
    setup_keyboard(app);
    setup_overlay(app);
    setup_explorer(app);

    GalleryContext {
        _redraw_timer: redraw_timer,
    }
}

fn resolve_variant(scheme: &str, is_dark: bool) -> &'static str {
    match scheme {
        "fluent" => {
            if is_dark {
                "fluent-dark"
            } else {
                "fluent-light"
            }
        }
        "blender" => {
            if is_dark {
                "blender-dark"
            } else {
                "blender-light"
            }
        }
        "tokyonight" => {
            if is_dark {
                "tokyonight-night"
            } else {
                "tokyonight-day"
            }
        }
        "catppuccin" => {
            if is_dark {
                "catppuccin-mocha"
            } else {
                "catppuccin-latte"
            }
        }
        "flexoki" => {
            if is_dark {
                "flexoki-dark"
            } else {
                "flexoki-light"
            }
        }
        _ => {
            if is_dark {
                "dark"
            } else {
                "light"
            }
        }
    }
}

fn create_demo_tree() -> PaneNode {
    PaneNode::Split {
        id: Some(0),
        orientation: "horizontal".into(),
        children: vec![
            SplitChild {
                size: 0.25,
                node: PaneNode::Drawer {
                    id: 1,
                    current_index: 0,
                    expanded: true,
                    children: vec![GroupChild {
                        node: PaneNode::Pane {
                            id: 2,
                            title: "Explorer".into(),
                            view_type: "notes".into(),
                            props: json!({}),
                        },
                    }],
                },
            },
            SplitChild {
                size: 0.45,
                node: PaneNode::Tabs {
                    id: 3,
                    current_index: 0,
                    children: vec![
                        GroupChild {
                            node: PaneNode::Pane {
                                id: 4,
                                title: "Kanban Board".into(),
                                view_type: "board".into(),
                                props: json!({}),
                            },
                        },
                        GroupChild {
                            node: PaneNode::Pane {
                                id: 5,
                                title: "Schedule".into(),
                                view_type: "calendar".into(),
                                props: json!({}),
                            },
                        },
                    ],
                },
            },
            SplitChild {
                size: 0.30,
                node: PaneNode::Pane {
                    id: 6,
                    title: "Notes".into(),
                    view_type: "notes".into(),
                    props: json!({}),
                },
            },
        ],
    }
}

fn kind_str(kind: CellKind) -> &'static str {
    match kind {
        CellKind::Content => "content",
        CellKind::TabLabel => "tab-label",
        CellKind::TabAdd => "tab-add",
        CellKind::DrawerRail => "drawer-rail",
        CellKind::Divider => "divider",
        CellKind::GroupFrame => "group-frame",
        CellKind::Leaf => "leaf",
        CellKind::Header => "header",
    }
}

fn to_cell(r: &PaneRect) -> PaneCell {
    PaneCell {
        x: r.rect.x,
        y: r.rect.y,
        width: r.rect.w,
        height: r.rect.h,
        z: r.z,
        kind: SharedString::from(kind_str(r.kind)),
        id: r.id,
        child_id: r.child_id,
        index: r.index,
        extra: r.extra,
        view_type: SharedString::from(r.view_type.as_str()),
        title: SharedString::from(r.title.as_str()),
        active: r.active,
        locked: false,
        menus: slint::ModelRc::default(),
    }
}

fn to_outline_row(r: &OutlineRow) -> PaneOutlineRow {
    PaneOutlineRow {
        depth: r.depth as i32,
        kind: SharedString::from(match r.kind {
            OutlineKind::Pane => "pane",
            OutlineKind::Tabs => "tabs",
            OutlineKind::Drawer => "drawer",
            OutlineKind::Split => "split",
        }),
        node_id: r.node_id.unwrap_or(-1),
        leaf_id: r.enclosing_leaf_id.unwrap_or(-1),
        title: SharedString::from(r.title.as_str()),
        view_type: SharedString::from(r.view_type.as_str()),
        child_count: r.child_count as i32,
        horizontal: r.horizontal,
        expanded: r.expanded,
        is_current_tab: r.is_current_tab,
        // The gallery keeps no active-leaf state of its own.
        active: false,
    }
}

struct AppState {
    tree: PaneTree,
    viewport: Rect,
    metrics: LayoutMetrics,
    maximized_leaf_id: Option<i32>,
    cells_model: Rc<VecModel<PaneCell>>,
    divider_drag: Option<DividerDragBaseline>,
}

fn relayout(state: &Rc<RefCell<AppState>>, app: &AppWindow) {
    let st = state.borrow();
    let rects = match &st.tree.root {
        Some(root) => layout_tree(root, st.viewport, &st.metrics, None, st.maximized_leaf_id),
        None => Vec::new(),
    };
    let cells: Vec<PaneCell> = rects.iter().map(to_cell).collect();
    let model = st.cells_model.clone();
    app.set_maximized_leaf_id(st.maximized_leaf_id.unwrap_or(-1));
    let outline_rows: Vec<PaneOutlineRow> = outline(st.tree.root.as_ref())
        .iter()
        .map(to_outline_row)
        .collect();
    drop(st);
    app.set_pane_outline(ModelRc::from(Rc::new(VecModel::from(outline_rows))));

    let new_len = cells.len();
    for (i, cell) in cells.into_iter().enumerate() {
        if i < model.row_count() {
            model.set_row_data(i, cell);
        } else {
            model.push(cell);
        }
    }
    while model.row_count() > new_len {
        model.remove(model.row_count() - 1);
    }
}

fn setup_pane_tree(app: &AppWindow) {
    let cells_model = Rc::new(VecModel::default());
    let state = Rc::new(RefCell::new(AppState {
        tree: PaneTree::new(Some(create_demo_tree())),
        viewport: Rect::new(0.0, 0.0, 1040.0, 660.0),
        metrics: LayoutMetrics::default(),
        maximized_leaf_id: None,
        cells_model: cells_model.clone(),
        divider_drag: None,
    }));

    app.set_pane_cells(ModelRc::from(cells_model));

    // Initial layout
    relayout(&state, app);

    // Relayout on size change
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_relayout(move |w, h| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    st.viewport = Rect::new(0.0, 0.0, w, h);
                }
                relayout(&state, &app);
            }
        });
    }

    // Tab selection
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_select_tab(move |group_id, index| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    if let Some(root) = st.tree.root.as_mut() {
                        if let Some(PaneNode::Tabs { current_index, .. }) =
                            root.find_node_mut(group_id)
                        {
                            *current_index = index as usize;
                        }
                    }
                }
                app.set_pane_status(
                    format!("Switched to tab index {} in group {}", index, group_id).into(),
                );
                relayout(&state, &app);
            }
        });
    }

    // Toggle drawer
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_toggle_drawer(move |drawer_id| {
            if let Some(app) = app_weak.upgrade() {
                {
                    state.borrow_mut().tree.toggle_drawer_expanded(drawer_id);
                }
                app.set_pane_status(format!("Toggled drawer {}", drawer_id).into());
                relayout(&state, &app);
            }
        });
    }

    // Structure viewer actions, applied with origiri-panes' own tree edits.
    // "activate" only reports: the gallery keeps no active-leaf state.
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_manager_action(move |node_id, leaf_id, name| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    let tree = &mut st.tree;
                    match name.as_str() {
                        "toggle-expanded" => {
                            tree.toggle_drawer_expanded(node_id);
                        }
                        "convert-to-drawer" | "convert-to-tabs" => {
                            tree.convert_group(node_id);
                        }
                        "close-all-tabs" => {
                            tree.close_all_tabs(node_id);
                        }
                        "close-group" => {
                            tree.close_group(node_id);
                        }
                        "close" => {
                            // A pane inside a group closes as a tab; a
                            // standalone pane is its own leaf.
                            if leaf_id == node_id {
                                tree.remove_standalone(node_id);
                            } else {
                                tree.close_tab(leaf_id, node_id);
                            }
                        }
                        _ => {}
                    }
                    tree.prune_empty_groups(&[]);
                }
                app.set_pane_status(
                    format!("Manager: {} (node {}, leaf {})", name, node_id, leaf_id).into(),
                );
                relayout(&state, &app);
            }
        });
    }

    // Resize divider start
    {
        let state = state.clone();
        app.on_resize_divider_start(move |split_id, index| {
            let mut st = state.borrow_mut();
            st.divider_drag = st.tree.divider_baseline(split_id, index as usize);
        });
    }

    // Resize divider moving
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_resize_divider(move |split_id, _index, pair_px, total_delta_px| {
            if let Some(app) = app_weak.upgrade() {
                let mut st = state.borrow_mut();
                let baseline = st.divider_drag.filter(|b| b.split_id == split_id);
                if let Some(baseline) = baseline {
                    st.tree.resize_pair(baseline, pair_px, total_delta_px);
                }
                drop(st);
                relayout(&state, &app);
            }
        });
    }

    // Resize divider end
    {
        let state = state.clone();
        app.on_resize_divider_end(move || {
            let mut st = state.borrow_mut();
            st.divider_drag = None;
        });
    }

    // Toggle maximize
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_toggle_maximize(move |leaf_id| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    st.maximized_leaf_id = if st.maximized_leaf_id == Some(leaf_id) {
                        None
                    } else {
                        Some(leaf_id)
                    };
                }
                relayout(&state, &app);
            }
        });
    }
}

fn setup_editable_list(app: &AppWindow) {
    let list_model = Rc::new(VecModel::from(vec![
        EditableListEntry {
            label: "Layer 1 (Background)".into(),
        },
        EditableListEntry {
            label: "Layer 2 (Main Art)".into(),
        },
        EditableListEntry {
            label: "Layer 3 (Overlay)".into(),
        },
    ]));
    app.set_editable_items(ModelRc::from(list_model.clone()));

    {
        let list_model = list_model.clone();
        app.on_list_add_requested(move || {
            let next_num = list_model.row_count() + 1;
            list_model.push(EditableListEntry {
                label: format!("Layer {} (New)", next_num).into(),
            });
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_remove_requested(move |index| {
            let idx = index as usize;
            if idx < list_model.row_count() {
                list_model.remove(idx);
            }
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_move_up_requested(move |index| {
            let idx = index as usize;
            if idx > 0 && idx < list_model.row_count() {
                let a = list_model.row_data(idx).unwrap();
                let b = list_model.row_data(idx - 1).unwrap();
                list_model.set_row_data(idx - 1, a);
                list_model.set_row_data(idx, b);
            }
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_move_down_requested(move |index| {
            let idx = index as usize;
            if idx + 1 < list_model.row_count() {
                let a = list_model.row_data(idx).unwrap();
                let b = list_model.row_data(idx + 1).unwrap();
                list_model.set_row_data(idx + 1, a);
                list_model.set_row_data(idx, b);
            }
        });
    }
}

fn setup_viewport_demo(app: &AppWindow) -> slint::Timer {
    let viewport_demo = Rc::new(RefCell::new(viewport_demo::ViewportDemo::new()));

    {
        let viewport_demo = viewport_demo.clone();
        app.on_viewport_resized(move |w, h| {
            viewport_demo
                .borrow_mut()
                .resize(w.max(1.0) as u32, h.max(1.0) as u32);
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        let app_weak = app.as_weak();
        app.on_viewport_toggle_pause(move || {
            let paused = viewport_demo.borrow_mut().toggle_pause();
            if let Some(app) = app_weak.upgrade() {
                app.set_viewport_paused(paused);
            }
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        app.on_viewport_speed_changed(move |speed| {
            viewport_demo.borrow_mut().set_speed(speed);
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        let app_weak = app.as_weak();
        let _ = app.window().set_rendering_notifier(move |state, api| {
            let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api else {
                return;
            };
            let Some(app) = app_weak.upgrade() else {
                return;
            };

            if matches!(state, slint::RenderingState::BeforeRendering) {
                if let Some((img, w, h, fps_opt)) = viewport_demo.borrow_mut().render(device, queue)
                {
                    app.set_viewport_image(img);
                    app.set_viewport_width(w as i32);
                    app.set_viewport_height(h as i32);
                    if let Some(fps) = fps_opt {
                        app.set_viewport_fps(fps);
                    }
                }
            }
        });
    }

    // Continuous redraw timer for viewport animation
    let redraw_timer = slint::Timer::default();
    {
        let app_weak = app.as_weak();
        redraw_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(16),
            move || {
                if let Some(app) = app_weak.upgrade() {
                    if app.get_current_tab() == 4 && !app.get_viewport_paused() {
                        app.window().request_redraw();
                    }
                }
            },
        );
    }

    redraw_timer
}

fn parse_backdrop(mode: &str) -> Option<Backdrop> {
    match mode {
        "mica" => Some(Backdrop::Mica),
        "mica-alt" => Some(Backdrop::MicaAlt),
        "acrylic" => Some(Backdrop::Acrylic),
        _ => None,
    }
}

fn apply_window_backdrop(
    app_weak: &slint::Weak<AppWindow>,
    material: Option<Backdrop>,
    is_dark: bool,
) {
    if !backdrop::is_supported() {
        return;
    }
    let weak = app_weak.clone();
    let _ = slint::spawn_local(async move {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if let Ok(native) = app.window().winit_window().await {
            let res = match material {
                Some(b) => backdrop::apply(&*native, b, is_dark),
                None => backdrop::clear(&*native),
            };
            if let Err(err) = res {
                eprintln!("origiri-gallery: system backdrop: {err}");
            }
        }
    });
}

fn setup_settings(app: &AppWindow, on_theme_changed: Rc<dyn Fn()>) {
    let theme_settings = Rc::new(RefCell::new(ThemeSettings::default()));
    let current_scheme = Rc::new(RefCell::new("origiri".to_string()));
    let current_is_dark = Rc::new(RefCell::new(true));
    let current_backdrop: Rc<RefCell<Option<Backdrop>>> = Rc::new(RefCell::new(None));

    let os_theme = origiri_theme::os::detect();
    let full_palette_available = os_theme.full_palette.is_some();
    let os_scheme_label = match os_theme.color_scheme {
        origiri_theme::os::ColorScheme::Dark => "Dark",
        origiri_theme::os::ColorScheme::Light => "Light",
    };

    app.set_settings_system_scheme_available(full_palette_available);
    app.set_platform_system_scheme_available(full_palette_available);
    app.set_platform_os_color_scheme(os_scheme_label.into());
    app.set_platform_backdrop_supported(backdrop::is_supported());

    let apply_theme_fn = {
        let theme_settings = theme_settings.clone();
        let app_weak = app.as_weak();
        let on_theme_changed = on_theme_changed.clone();
        Rc::new(move || {
            if let Some(app) = app_weak.upgrade() {
                let st = theme_settings.borrow();
                theme::apply_settings(&app, &st);
                on_theme_changed();
            }
        })
    };

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let current_backdrop = current_backdrop.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_scheme(move |scheme| {
            *current_scheme.borrow_mut() = scheme.to_string();
            let (os_accent, os_full_palette) = if scheme == "system" {
                let os_theme = origiri_theme::os::detect();
                let is_dark = os_theme.color_scheme == origiri_theme::os::ColorScheme::Dark;
                *current_is_dark.borrow_mut() = is_dark;
                (os_theme.accent, os_theme.full_palette)
            } else {
                (None, None)
            };
            let is_dark = *current_is_dark.borrow();
            let var = resolve_variant(&scheme, is_dark);
            let mut st = theme_settings.borrow_mut();
            st.variant = var.to_string();
            st.preset_override = os_full_palette;
            if let Some(accent) = os_accent {
                st.accent = Some(accent);
            }
            drop(st);
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_scheme(scheme);
                app.set_settings_variant(if is_dark {
                    "dark".into()
                } else {
                    "light".into()
                });
                if let Some(accent) = os_accent {
                    show_accent(&app, Some(accent), true);
                }
            }
            apply_fn();
            if let Some(b) = *current_backdrop.borrow() {
                apply_window_backdrop(&app_weak, Some(b), is_dark);
            }
        });
    }

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let current_backdrop = current_backdrop.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_variant(move |variant_type| {
            let var = if variant_type == "origiri-rice-card" {
                *current_is_dark.borrow_mut() = true;
                "origiri-rice-card"
            } else {
                let is_dark = variant_type == "dark";
                *current_is_dark.borrow_mut() = is_dark;
                resolve_variant(&current_scheme.borrow(), is_dark)
            };
            theme_settings.borrow_mut().variant = var.to_string();
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_variant(variant_type);
            }
            apply_fn();
            if let Some(b) = *current_backdrop.borrow() {
                apply_window_backdrop(&app_weak, Some(b), *current_is_dark.borrow());
            }
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_accent(move |hex| {
            let hex_str = hex.as_str();
            let accent = if hex_str.is_empty() {
                None
            } else {
                RgbColor::from_hex(hex_str)
            };
            theme_settings.borrow_mut().accent = accent;
            if let Some(app) = app_weak.upgrade() {
                show_accent(&app, accent, false);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_accent_system(move || {
            // No-op when the OS has no single accent (e.g. macOS's
            // "Multicolor") -- keep whatever accent was already in effect
            // rather than clearing it.
            if let Some(accent) = origiri_theme::os::detect().accent {
                theme_settings.borrow_mut().accent = Some(accent);
                if let Some(app) = app_weak.upgrade() {
                    show_accent(&app, Some(accent), true);
                }
                apply_fn();
            } else if let Some(app) = app_weak.upgrade() {
                // The picker already shows "system": show the accent kept.
                show_accent(&app, theme_settings.borrow().accent, false);
            }
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_corner_radius(move |radius| {
            let r = match radius.as_str() {
                "none" => CornerRadius::Disabled,
                "small" => CornerRadius::Small,
                "medium" => CornerRadius::Medium,
                "large" => CornerRadius::Large,
                "full" => CornerRadius::Circle,
                _ => CornerRadius::Small,
            };
            theme_settings.borrow_mut().corner_radius = r;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_corner_radius(radius);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_border_width(move |width| {
            let w = match width.as_str() {
                "none" => BorderWidth::Disabled,
                "thin" => BorderWidth::Thin,
                "default" => BorderWidth::Default,
                "thick" => BorderWidth::Thick,
                _ => BorderWidth::Default,
            };
            theme_settings.borrow_mut().border_width = w;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_border_width(width);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_ui_scale(move |scale| {
            theme_settings.borrow_mut().ui_scale = scale.parse().unwrap_or(1.0);
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_ui_scale(scale);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_anim_speed(move |speed| {
            let (speed_enum, enabled) = match speed.as_str() {
                "none" => (AnimationSpeed::Normal, false),
                "fast" => (AnimationSpeed::Fast, true),
                "normal" => (AnimationSpeed::Normal, true),
                "slow" => (AnimationSpeed::Slow, true),
                _ => (AnimationSpeed::Normal, true),
            };
            {
                let mut st = theme_settings.borrow_mut();
                st.animation_speed = speed_enum;
                st.animations_enabled = enabled;
            }
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_anim_speed(speed);
            }
            apply_fn();
        });
    }

    {
        let current_is_dark = current_is_dark.clone();
        let current_backdrop = current_backdrop.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_backdrop(move |mode| {
            let material = parse_backdrop(mode.as_str());
            *current_backdrop.borrow_mut() = material;
            theme_settings.borrow_mut().backdrop = material.is_some();
            if let Some(app) = app_weak.upgrade() {
                app.set_platform_backdrop(mode);
            }
            apply_fn();
            apply_window_backdrop(&app_weak, material, *current_is_dark.borrow());
        });
    }

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let current_backdrop = current_backdrop.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_reset_settings_defaults(move || {
            *current_scheme.borrow_mut() = "origiri".to_string();
            *current_is_dark.borrow_mut() = true;
            *current_backdrop.borrow_mut() = None;
            *theme_settings.borrow_mut() = ThemeSettings::default();
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_scheme("origiri".into());
                app.set_settings_variant("dark".into());
                show_accent(&app, None, false);
                app.set_settings_corner_radius("small".into());
                app.set_settings_border_width("default".into());
                app.set_settings_ui_scale("1.0".into());
                app.set_settings_anim_speed("normal".into());
                app.set_platform_backdrop("none".into());
            }
            apply_fn();
            apply_window_backdrop(&app_weak, None, true);
        });
    }
}

struct KeyboardDemoState {
    preset_id: String,
    selected_key_id: Option<String>,
    sample_states: bool,
}

fn short_qmk_label(code: &str, fallback: Option<&str>) -> String {
    match code {
        "KC_NO" | "KC_TRNS" => String::new(),
        "KC_SPC" => "Spc".to_string(),
        "KC_BSPC" => "Bsp".to_string(),
        "KC_ENT" => "Ret".to_string(),
        "KC_TAB" => "Tab".to_string(),
        "KC_ESC" => "Esc".to_string(),
        "KC_CAPS" => "Caps".to_string(),
        "KC_LCTL" | "KC_RCTL" => "Ctrl".to_string(),
        "KC_LSFT" | "KC_RSFT" => "Shift".to_string(),
        "KC_LALT" | "KC_RALT" => "Alt".to_string(),
        "KC_LGUI" | "KC_RGUI" => "Gui".to_string(),
        "KC_DEL" => "Del".to_string(),
        "KC_MINS" => "-".to_string(),
        "KC_EQL" => "=".to_string(),
        "KC_LBRC" => "[".to_string(),
        "KC_RBRC" => "]".to_string(),
        "KC_BSLS" => "\\".to_string(),
        "KC_SCLN" => ";".to_string(),
        "KC_QUOT" => "'".to_string(),
        "KC_GRV" => "`".to_string(),
        "KC_COMM" => ",".to_string(),
        "KC_DOT" => ".".to_string(),
        "KC_SLSH" => "/".to_string(),
        "KC_INT1" => "Ro".to_string(),
        "KC_INT2" => "Kana".to_string(),
        "KC_INT3" => "Yen".to_string(),
        "KC_INT4" => "Henk".to_string(),
        "KC_INT5" => "Mhen".to_string(),
        _ => {
            if let Some(rest) = code.strip_prefix("KC_") {
                rest.to_string()
            } else if let Some(lbl) = fallback {
                lbl.to_string()
            } else {
                code.to_string()
            }
        }
    }
}

fn sample_key_decoration(code: &str) -> (&'static str, bool, bool) {
    match code {
        "KC_LCTL" | "KC_CAPS" => ("Esc", true, false),
        "KC_SPC" => ("Nav", true, false),
        "KC_ENT" => ("Sym", true, false),
        "KC_TAB" | "KC_LGUI" | "KC_RGUI" | "KC_RALT" | "KC_RCTL" | "KC_NO" => ("", false, true),
        _ => ("", false, false),
    }
}

fn sync_keyboard_view(state: &KeyboardDemoState, app: &AppWindow) {
    let presets = origiri_keyboard::builtin_presets();
    let preset = origiri_keyboard::find_builtin_preset(&state.preset_id).unwrap_or(&presets[0]);
    let layouts = match preset.parse_layouts() {
        Ok(l) if !l.is_empty() => l,
        _ => return,
    };
    let layout = &layouts[0];
    let keymap = preset.parse_keymap().ok();
    let base_layer = keymap
        .as_ref()
        .and_then(origiri_keyboard::QmkKeymapJson::base_layer);

    let mut selected_summary: Option<String> = None;
    let keys: Vec<KeyboardKey> = layout
        .keys
        .iter()
        .enumerate()
        .map(|(idx, geom)| {
            let id = format!("k{idx}");
            let code = base_layer
                .and_then(|layer| layer.get(idx))
                .map(String::as_str)
                .unwrap_or("");
            let label = if !code.is_empty() {
                short_qmk_label(code, geom.label.as_deref())
            } else {
                geom.label.clone().unwrap_or_else(|| format!("K{idx}"))
            };
            let (sub_label, highlighted, muted) = if state.sample_states {
                sample_key_decoration(code)
            } else {
                ("", false, false)
            };
            let selected = state.selected_key_id.as_deref() == Some(id.as_str());
            if selected {
                let code_info = if code.is_empty() {
                    String::new()
                } else {
                    format!(" [{code}]")
                };
                selected_summary = Some(format!(
                    "Selected {id}: \"{label}\"{code_info} at ({:.2}u, {:.2}u), size {:.2}u x {:.2}u",
                    geom.x, geom.y, geom.w, geom.h
                ));
            }
            KeyboardKey {
                id: SharedString::from(id),
                label: SharedString::from(label),
                sub_label: SharedString::from(sub_label),
                x: geom.x,
                y: geom.y,
                w: geom.w,
                h: geom.h,
                selected,
                highlighted,
                muted,
            }
        })
        .collect();

    app.set_keyboard_active_preset(SharedString::from(preset.id));
    app.set_keyboard_active_preset_name(SharedString::from(preset.display_name));
    app.set_keyboard_width_u(layout.width_u);
    app.set_keyboard_height_u(layout.height_u);
    app.set_keyboard_key_count(keys.len() as i32);
    app.set_keyboard_keys(ModelRc::from(Rc::new(VecModel::from(keys))));
    app.set_keyboard_selected_info(SharedString::from(selected_summary.unwrap_or_else(|| {
        format!(
            "{} ({} keys) - click any keycap to inspect it.",
            preset.display_name,
            layout.keys.len()
        )
    })));
}

fn setup_keyboard(app: &AppWindow) {
    let presets = origiri_keyboard::builtin_presets();
    let initial_id = presets
        .first()
        .map(|p| p.id.to_string())
        .unwrap_or_else(|| "corne_6col".to_string());

    let state = Rc::new(RefCell::new(KeyboardDemoState {
        preset_id: initial_id,
        selected_key_id: Some("k14".to_string()),
        sample_states: true,
    }));

    sync_keyboard_view(&state.borrow(), app);

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_select_preset(move |preset_id| {
            let mut st = state.borrow_mut();
            st.preset_id = preset_id.to_string();
            st.selected_key_id = None;
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_key_clicked(move |key_id| {
            let mut st = state.borrow_mut();
            let clicked = key_id.to_string();
            if st.selected_key_id.as_deref() == Some(clicked.as_str()) {
                st.selected_key_id = None;
            } else {
                st.selected_key_id = Some(clicked);
            }
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_toggle_sample_states(move |enabled| {
            let mut st = state.borrow_mut();
            st.sample_states = enabled;
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }
}

struct OverlayDemoState {
    mode: i32,
    // RadialMenu state
    sector_count: usize,
    show_icons: bool,
    icon_only: bool,
    center_radius: f32,
    inner_radius: f32,
    outer_radius: f32,
    sector_gap: f32,
    compact_threshold: f32,
    hovered_index: Option<usize>,
    radial_pointer: Option<(f32, f32)>,
    last_clicked: Option<String>,
    // PieMenu state
    pie_sector_count: usize,
    pie_show_icons: bool,
    pie_center_radius: f32,
    pie_orbit_radius: f32,
    pie_item_width: f32,
    pie_item_height: f32,
    pie_item_gap: f32,
    pie_hovered_index: Option<usize>,
    pie_pointer: Option<(f32, f32)>,
    pie_last_clicked: Option<String>,
    // RadialPalette state
    palette_slot_count: usize,
    palette_inner_radius: f32,
    palette_slot_radius: f32,
    palette_slot_gap: f32,
    palette_active_index: usize,
    palette_hovered_index: Option<usize>,
    palette_center_enabled: bool,
    palette_center_value: f32,
}

const OVERLAY_DEMO_ITEMS: [(&str, &str); 10] = [
    ("Home", "Local PC"),
    ("Peers", "2 online"),
    ("Shortcuts", "Key chords"),
    ("Remap", "Active"),
    ("Display", "Monitor 1"),
    ("Copy", "Ctrl+C"),
    ("Pin HUD", "Floating"),
    ("Settings", "Config"),
    ("Timer", "Focus"),
    ("Metrics", "Live RTT"),
];

const PIE_DEMO_SHORTCUTS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

impl OverlayDemoState {
    fn geometry(&self) -> origiri_overlay::RadialGeometry {
        origiri_overlay::RadialGeometry::from_radii(
            self.center_radius,
            self.inner_radius,
            self.outer_radius,
            self.sector_gap,
        )
    }

    fn pie_geometry(&self) -> origiri_overlay::PieGeometry {
        origiri_overlay::PieGeometry::new(
            self.pie_center_radius,
            self.pie_orbit_radius,
            self.pie_item_width,
            self.pie_item_height,
        )
        .with_gap(self.pie_item_gap)
    }

    fn palette_geometry(&self) -> origiri_overlay::PaletteGeometry {
        origiri_overlay::PaletteGeometry::new(
            self.palette_inner_radius,
            self.palette_slot_radius,
            self.palette_slot_gap,
        )
    }
}

fn sync_overlay_view(state: &OverlayDemoState, app: &AppWindow) {
    app.set_overlay_mode(state.mode);
    let icon_palette = app.global::<OverlayDemoIcons>().get_palette();

    // --- RadialMenu ---
    let geom = state.geometry();
    let count = state.sector_count.clamp(1, OVERLAY_DEMO_ITEMS.len());
    let label_width = geom.item_label_width(count);

    let items: Vec<RadialItemData> = (0..count)
        .map(|i| {
            let (label, subtitle) = OVERLAY_DEMO_ITEMS[i];
            let (cx, cy) = geom.item_center(i, count);
            let icon = icon_palette.row_data(i).unwrap_or_default();
            RadialItemData {
                label: SharedString::from(label),
                subtitle: SharedString::from(subtitle),
                icon,
                has_icon: state.show_icons,
                cx,
                cy,
                label_width,
                wedge_path: SharedString::from(geom.sector_wedge_svg(i, count)),
                selected: state.hovered_index == Some(i),
            }
        })
        .collect();

    let (hovered_label, hovered_subtitle) = state
        .hovered_index
        .and_then(|i| OVERLAY_DEMO_ITEMS.get(i).copied())
        .unwrap_or(("", ""));

    let is_compact = state.show_icons && geom.is_compact(count, state.compact_threshold);

    let radial_arc = state
        .radial_pointer
        .map(|(dx, dy)| geom.indicator_arc_svg(dx, dy, count))
        .unwrap_or_default();

    app.set_overlay_items(ModelRc::from(Rc::new(VecModel::from(items))));
    app.set_overlay_hovered_label(SharedString::from(hovered_label));
    app.set_overlay_hovered_subtitle(SharedString::from(hovered_subtitle));
    app.set_overlay_has_selection(state.hovered_index.is_some());
    app.set_overlay_current(state.hovered_index.map_or(-1, |i| i as i32));
    app.set_overlay_indicator_arc_path(SharedString::from(radial_arc));
    app.set_overlay_center_radius(geom.center_radius);
    app.set_overlay_outer_radius(geom.outer_wedge_radius);
    app.set_overlay_canvas_size(geom.window_size);
    app.set_overlay_sector_count(count as i32);
    app.set_overlay_show_icons(state.show_icons);
    app.set_overlay_icon_only(state.icon_only);
    app.set_overlay_is_compact(is_compact);
    app.set_overlay_center_radius_val(state.center_radius);
    app.set_overlay_inner_radius_val(state.inner_radius);
    app.set_overlay_outer_radius_val(state.outer_radius);
    app.set_overlay_sector_gap_val(state.sector_gap);
    app.set_overlay_compact_threshold_val(state.compact_threshold);

    // --- PieMenu ---
    let pie_geom = state.pie_geometry();
    let pie_count = state.pie_sector_count.clamp(1, PIE_DEMO_SHORTCUTS.len());
    let (pie_cw, pie_ch) = pie_geom.canvas_size_for(pie_count);
    let pie_centers = pie_geom.item_centers(pie_count);
    let pie_items: Vec<PieItemData> = pie_centers
        .into_iter()
        .enumerate()
        .map(|(i, (cx, cy))| {
            let (label, _) = OVERLAY_DEMO_ITEMS[i];
            let icon = icon_palette.row_data(i).unwrap_or_default();
            PieItemData {
                label: SharedString::from(label),
                shortcut: SharedString::from(PIE_DEMO_SHORTCUTS[i]),
                icon,
                has_icon: state.pie_show_icons,
                cx,
                cy,
                selected: state.pie_hovered_index == Some(i),
            }
        })
        .collect();
    let pie_arc = state
        .pie_pointer
        .map(|(dx, dy)| pie_geom.indicator_arc_svg_for(dx, dy, pie_count))
        .unwrap_or_default();

    app.set_overlay_pie_items(ModelRc::from(Rc::new(VecModel::from(pie_items))));
    app.set_overlay_pie_has_selection(state.pie_hovered_index.is_some());
    app.set_overlay_pie_current(state.pie_hovered_index.map_or(-1, |i| i as i32));
    app.set_overlay_pie_center_radius(pie_geom.center_radius);
    app.set_overlay_pie_item_width(pie_geom.item_width);
    app.set_overlay_pie_item_height(pie_geom.item_height);
    app.set_overlay_pie_canvas_width(pie_cw);
    app.set_overlay_pie_canvas_height(pie_ch);
    app.set_overlay_pie_indicator_arc_path(SharedString::from(pie_arc));
    app.set_overlay_pie_sector_count(pie_count as i32);
    app.set_overlay_pie_show_icons(state.pie_show_icons);
    app.set_overlay_pie_center_radius_val(state.pie_center_radius);
    app.set_overlay_pie_orbit_radius_val(state.pie_orbit_radius);
    app.set_overlay_pie_item_width_val(state.pie_item_width);
    app.set_overlay_pie_item_gap_val(state.pie_item_gap);

    // --- RadialPalette ---
    let pal_geom = state.palette_geometry();
    let pal_count = state.palette_slot_count.clamp(4, 40);
    let pal_active = state.palette_active_index.min(pal_count - 1);
    let pal_rings = pal_geom.ring_count(pal_count);
    let pal_outer = pal_geom.outer_backing_radius(pal_count);
    let pal_canvas = pal_geom.canvas_size_for(pal_count);
    let icon_count = icon_palette.row_count().max(1);
    let slot_label = |i: usize| -> String {
        OVERLAY_DEMO_ITEMS
            .get(i)
            .map(|(l, _)| (*l).to_string())
            .unwrap_or_else(|| format!("Preset {}", i + 1))
    };
    let pal_slots: Vec<PaletteSlotData> = pal_geom
        .slot_positions(pal_count)
        .into_iter()
        .enumerate()
        .map(|(i, pos)| {
            let icon = icon_palette.row_data(i % icon_count).unwrap_or_default();
            PaletteSlotData {
                label: SharedString::from(slot_label(i)),
                icon,
                has_icon: true,
                cx: pos.cx,
                cy: pos.cy,
                active: i == pal_active,
            }
        })
        .collect();

    app.set_overlay_palette_slots(ModelRc::from(Rc::new(VecModel::from(pal_slots))));
    app.set_overlay_palette_inner_radius(pal_geom.inner_radius);
    app.set_overlay_palette_outer_radius(pal_outer);
    app.set_overlay_palette_slot_radius(pal_geom.slot_radius);
    app.set_overlay_palette_canvas_size(pal_canvas);
    app.set_overlay_palette_slot_count(pal_count as i32);
    app.set_overlay_palette_current(pal_active as i32);
    app.set_overlay_palette_ring_count(pal_rings as i32);
    app.set_overlay_palette_inner_radius_val(state.palette_inner_radius);
    app.set_overlay_palette_slot_gap_val(state.palette_slot_gap);
    app.set_overlay_palette_slot_radius_val(state.palette_slot_radius);
    app.set_overlay_palette_active_label(SharedString::from(slot_label(pal_active)));
    app.set_overlay_palette_center_enabled(state.palette_center_enabled);
    app.set_overlay_palette_center_value(state.palette_center_value);

    // --- StatusBar ---
    let status = match state.mode {
        1 => match (&state.pie_last_clicked, state.pie_hovered_index) {
            (Some(clicked), Some(idx)) => format!(
                "Pie Menu | Last clicked: {clicked} | Hovering: {} [{}]",
                OVERLAY_DEMO_ITEMS[idx].0, PIE_DEMO_SHORTCUTS[idx]
            ),
            (Some(clicked), None) => {
                format!("Pie Menu | Last clicked: {clicked} | Center hub dead-zone")
            }
            (None, Some(idx)) => format!(
                "Pie Menu | Hovering: {} [{}] | Click to confirm",
                OVERLAY_DEMO_ITEMS[idx].0, PIE_DEMO_SHORTCUTS[idx]
            ),
            (None, None) => {
                "Pie Menu | Move pointer outside the hub to aim; click to confirm.".to_string()
            }
        },
        2 => {
            let active_name = slot_label(pal_active);
            let enabled_str = if state.palette_center_enabled {
                "ON"
            } else {
                "OFF"
            };
            match state.palette_hovered_index {
                Some(idx) if idx < pal_count => format!(
                    "Radial Palette | Active: {active_name} ({enabled_str}, {:.0}%) | Hovering slot: {}",
                    state.palette_center_value,
                    slot_label(idx)
                ),
                _ => format!(
                    "Radial Palette | Active: {active_name} ({enabled_str}, {:.0}%) | Click outer slots or interact with center controls.",
                    state.palette_center_value
                ),
            }
        }
        _ => match (&state.last_clicked, state.hovered_index) {
            (Some(clicked), Some(idx)) => format!(
                "Last clicked: {clicked} | Hovering: {} | label_width: {label_width:.0}px",
                OVERLAY_DEMO_ITEMS[idx].0
            ),
            (Some(clicked), None) => format!(
                "Last clicked: {clicked} | Center dead-zone | label_width: {label_width:.0}px"
            ),
            (None, Some(idx)) => format!(
                "Hovering: {} ({}) | label_width: {label_width:.0}px",
                OVERLAY_DEMO_ITEMS[idx].0, OVERLAY_DEMO_ITEMS[idx].1
            ),
            (None, None) => format!(
                "Hover sectors to preview; click to confirm. (label_width: {label_width:.0}px)"
            ),
        },
    };
    app.set_overlay_status_text(SharedString::from(status));
}

/// Shows the accent in effect on the settings page: its hex (empty: the
/// theme's own), its color (for the swatches), and whether it is the OS's.
fn show_accent(app: &AppWindow, accent: Option<RgbColor>, is_system: bool) {
    let mode = match (is_system, accent) {
        (true, _) => "system",
        (false, Some(_)) => "custom",
        (false, None) => "default",
    };
    app.set_settings_accent_mode(mode.into());
    app.set_settings_accent_color(accent.map_or(slint::Color::default(), |a| {
        slint::Color::from_rgb_u8(a.r, a.g, a.b)
    }));
}

fn setup_overlay(app: &AppWindow) {
    let pie_default = origiri_overlay::PieGeometry::default();
    let pal_default = origiri_overlay::PaletteGeometry::default();
    let state = Rc::new(RefCell::new(OverlayDemoState {
        mode: 0,
        sector_count: 6,
        show_icons: true,
        icon_only: false,
        center_radius: 44.0,
        inner_radius: 48.0,
        outer_radius: 170.0,
        sector_gap: 4.0,
        compact_threshold: origiri_overlay::DEFAULT_COMPACT_LABEL_THRESHOLD,
        hovered_index: Some(0),
        radial_pointer: Some((0.0, -100.0)),
        last_clicked: None,
        pie_sector_count: 6,
        pie_show_icons: true,
        pie_center_radius: pie_default.center_radius,
        pie_orbit_radius: pie_default.orbit_radius,
        pie_item_width: pie_default.item_width,
        pie_item_height: pie_default.item_height,
        pie_item_gap: pie_default.item_gap,
        pie_hovered_index: Some(0),
        pie_pointer: Some((0.0, -100.0)),
        pie_last_clicked: None,
        palette_slot_count: 20,
        palette_inner_radius: pal_default.inner_radius,
        palette_slot_radius: pal_default.slot_radius,
        palette_slot_gap: pal_default.slot_gap,
        palette_active_index: 0,
        palette_hovered_index: None,
        palette_center_enabled: true,
        palette_center_value: 80.0,
    }));

    sync_overlay_view(&state.borrow(), app);

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_mode(move |mode| {
            let mut st = state.borrow_mut();
            st.mode = mode.clamp(0, 2);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_sector_count(move |count| {
            let mut st = state.borrow_mut();
            st.sector_count = (count.max(1) as usize).min(OVERLAY_DEMO_ITEMS.len());
            if st.hovered_index.is_some_and(|i| i >= st.sector_count) {
                st.hovered_index = None;
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_show_icons(move |show| {
            let mut st = state.borrow_mut();
            st.show_icons = show;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_icon_only(move |only| {
            let mut st = state.borrow_mut();
            st.icon_only = only;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_center_radius(move |val| {
            let mut st = state.borrow_mut();
            st.center_radius = val.round().clamp(16.0, 120.0);
            if st.inner_radius < st.center_radius {
                st.inner_radius = st.center_radius.max(20.0);
            }
            if st.outer_radius < st.inner_radius + 32.0 {
                st.outer_radius = (st.inner_radius + 32.0).min(240.0);
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_inner_radius(move |val| {
            let mut st = state.borrow_mut();
            st.inner_radius = val.round().clamp(20.0, 160.0);
            if st.center_radius > st.inner_radius {
                st.center_radius = st.inner_radius;
            }
            if st.outer_radius < st.inner_radius + 32.0 {
                st.outer_radius = (st.inner_radius + 32.0).min(240.0);
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_outer_radius(move |val| {
            let mut st = state.borrow_mut();
            st.outer_radius = val.round().clamp(80.0, 240.0);
            if st.outer_radius < st.inner_radius + 32.0 {
                st.inner_radius = (st.outer_radius - 32.0).max(20.0);
                if st.center_radius > st.inner_radius {
                    st.center_radius = st.inner_radius;
                }
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_sector_gap(move |val| {
            let mut st = state.borrow_mut();
            st.sector_gap = val.round().clamp(0.0, 24.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_set_compact_threshold(move |val| {
            let mut st = state.borrow_mut();
            st.compact_threshold = val.round().clamp(32.0, 120.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pointer_moved(move |dx, dy| {
            let mut st = state.borrow_mut();
            st.radial_pointer = Some((dx, dy));
            let geom = st.geometry();
            let count = st.sector_count.clamp(1, OVERLAY_DEMO_ITEMS.len());
            let hit = geom.sector_at(dx, dy, count);
            if let Some(app) = app_weak.upgrade() {
                if st.hovered_index != hit {
                    st.hovered_index = hit;
                    sync_overlay_view(&st, &app);
                } else {
                    let arc = geom.indicator_arc_svg(dx, dy, count);
                    app.set_overlay_indicator_arc_path(SharedString::from(arc));
                }
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pointer_clicked(move |dx, dy| {
            let mut st = state.borrow_mut();
            let hit = st.geometry().sector_at(dx, dy, st.sector_count);
            st.hovered_index = hit;
            st.last_clicked = Some(match hit {
                Some(idx) => OVERLAY_DEMO_ITEMS[idx].0.to_string(),
                None => "Center (Cancel)".to_string(),
            });
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    // Keyboard: the arrows move the selection (no pointer, so no aiming
    // arc), Return / Space confirm it.
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_moved(move |index| {
            let mut st = state.borrow_mut();
            st.hovered_index = Some(index as usize);
            st.radial_pointer = None;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_activated(move |index| {
            let mut st = state.borrow_mut();
            let index = index as usize;
            st.hovered_index = Some(index);
            st.last_clicked = Some(OVERLAY_DEMO_ITEMS[index].0.to_string());
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    // --- PieMenu callbacks ---
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_sector_count(move |count| {
            let mut st = state.borrow_mut();
            st.pie_sector_count = (count.max(1) as usize).min(PIE_DEMO_SHORTCUTS.len());
            if st
                .pie_hovered_index
                .is_some_and(|i| i >= st.pie_sector_count)
            {
                st.pie_hovered_index = None;
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_show_icons(move |show| {
            let mut st = state.borrow_mut();
            st.pie_show_icons = show;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_center_radius(move |val| {
            let mut st = state.borrow_mut();
            st.pie_center_radius = val.round().clamp(14.0, 60.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_orbit_radius(move |val| {
            let mut st = state.borrow_mut();
            st.pie_orbit_radius = val.round().clamp(36.0, 160.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_item_width(move |val| {
            let mut st = state.borrow_mut();
            st.pie_item_width = val.round().clamp(84.0, 180.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_set_item_gap(move |val| {
            let mut st = state.borrow_mut();
            st.pie_item_gap = val.round().clamp(0.0, 20.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_pointer_moved(move |dx, dy| {
            let mut st = state.borrow_mut();
            st.pie_pointer = Some((dx, dy));
            let geom = st.pie_geometry();
            let count = st.pie_sector_count.clamp(1, PIE_DEMO_SHORTCUTS.len());
            let hit = geom.sector_at(dx, dy, count);
            if let Some(app) = app_weak.upgrade() {
                if st.pie_hovered_index != hit {
                    st.pie_hovered_index = hit;
                    sync_overlay_view(&st, &app);
                } else {
                    let arc = geom.indicator_arc_svg_for(dx, dy, count);
                    app.set_overlay_pie_indicator_arc_path(SharedString::from(arc));
                }
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_pointer_clicked(move |dx, dy| {
            let mut st = state.borrow_mut();
            let hit = st.pie_geometry().sector_at(dx, dy, st.pie_sector_count);
            st.pie_hovered_index = hit;
            st.pie_last_clicked = Some(match hit {
                Some(idx) => OVERLAY_DEMO_ITEMS[idx].0.to_string(),
                None => "Hub (Cancel)".to_string(),
            });
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_moved(move |index| {
            let mut st = state.borrow_mut();
            st.pie_hovered_index = Some(index as usize);
            st.pie_pointer = None;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    // Confirms the pie item at `index` (Return / Space, or its shortcut).
    fn pie_activate(st: &mut OverlayDemoState, index: usize) {
        st.pie_hovered_index = Some(index);
        st.pie_pointer = None;
        st.pie_last_clicked = Some(OVERLAY_DEMO_ITEMS[index].0.to_string());
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_activated(move |index| {
            let mut st = state.borrow_mut();
            pie_activate(&mut st, index as usize);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_pie_shortcut(move |text| {
            let mut st = state.borrow_mut();
            let count = st.pie_sector_count.min(PIE_DEMO_SHORTCUTS.len());
            let Some(index) = PIE_DEMO_SHORTCUTS[..count]
                .iter()
                .position(|shortcut| *shortcut == text.as_str())
            else {
                return false;
            };
            pie_activate(&mut st, index);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
            true
        });
    }

    // --- RadialPalette callbacks ---
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_set_slot_count(move |count| {
            let mut st = state.borrow_mut();
            st.palette_slot_count = (count.max(4) as usize).min(40);
            if st.palette_active_index >= st.palette_slot_count {
                st.palette_active_index = 0;
            }
            if st
                .palette_hovered_index
                .is_some_and(|i| i >= st.palette_slot_count)
            {
                st.palette_hovered_index = None;
            }
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_set_inner_radius(move |val| {
            let mut st = state.borrow_mut();
            st.palette_inner_radius = val.round().clamp(64.0, 140.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_set_slot_gap(move |val| {
            let mut st = state.borrow_mut();
            st.palette_slot_gap = val.round().clamp(2.0, 20.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_set_slot_radius(move |val| {
            let mut st = state.borrow_mut();
            st.palette_slot_radius = val.round().clamp(14.0, 28.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_slot_clicked(move |idx| {
            let mut st = state.borrow_mut();
            let idx = idx as usize;
            if idx < st.palette_slot_count {
                st.palette_active_index = idx;
                if let Some(app) = app_weak.upgrade() {
                    sync_overlay_view(&st, &app);
                }
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_slot_hovered(move |idx| {
            let mut st = state.borrow_mut();
            let idx = idx as usize;
            if idx < st.palette_slot_count && st.palette_hovered_index != Some(idx) {
                st.palette_hovered_index = Some(idx);
                if let Some(app) = app_weak.upgrade() {
                    sync_overlay_view(&st, &app);
                }
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_center_toggled(move |enabled| {
            let mut st = state.borrow_mut();
            st.palette_center_enabled = enabled;
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_overlay_palette_center_value_changed(move |val| {
            let mut st = state.borrow_mut();
            st.palette_center_value = val.round().clamp(1.0, 100.0);
            if let Some(app) = app_weak.upgrade() {
                sync_overlay_view(&st, &app);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Explorer (file picker) demo
// ---------------------------------------------------------------------------

struct ExplorerDemo {
    mode_id: String,
    picker: origiri_explorer::FilePicker,
    result: String,
    message: String,
    /// A save over this existing file awaits a second OK.
    pending_overwrite: Option<std::path::PathBuf>,
}

fn explorer_picker(mode_id: &str, start: std::path::PathBuf) -> origiri_explorer::FilePicker {
    use origiri_explorer::{FilePicker, Filter, PickerMode, StdFs};
    let mode = match mode_id {
        "open-files" => PickerMode::OpenFiles,
        "folder" => PickerMode::PickFolder,
        "save" => PickerMode::Save,
        _ => PickerMode::OpenFile,
    };
    let filters = vec![
        Filter::all(),
        Filter::new("Images", ["png", "jpg", "jpeg", "svg"]),
        Filter::new("Text", ["txt", "md", "toml", "rs"]),
    ];
    FilePicker::new(Rc::new(StdFs), mode, start, filters)
}

fn sync_explorer(d: &mut ExplorerDemo, app: &AppWindow) {
    use origiri_explorer::{PickerMode, PlaceGroup, ViewMode, format_modified, format_size};

    let mut last_group: Option<PlaceGroup> = None;
    let current_dir = d.picker.current_dir().to_path_buf();
    let places: Vec<ExplorerPlace> = d
        .picker
        .places()
        .iter()
        .map(|p| {
            let header = if last_group != Some(p.group) {
                last_group = Some(p.group);
                p.group.header()
            } else {
                ""
            };
            ExplorerPlace {
                name: p.name.as_str().into(),
                path: p.path.to_string_lossy().as_ref().into(),
                header: header.into(),
                can_remove: p.can_remove(),
                active: p.path == current_dir,
            }
        })
        .collect();

    let (tree_rows, grid_cells, cursor) = match d.picker.view_mode() {
        ViewMode::Tree => {
            let tree = d.picker.tree_rows();
            let cursor = d.picker.tree_cursor_index(&tree).map_or(-1, |i| i as i32);
            let rows = tree
                .into_iter()
                .map(|r| ExplorerTreeRow {
                    path: r.path.to_string_lossy().as_ref().into(),
                    name: r.name.into(),
                    depth: r.depth as i32,
                    is_dir: r.is_dir,
                    is_symlink: r.is_symlink,
                    is_broken_link: r.is_broken_link,
                    size_text: if r.is_dir {
                        "".into()
                    } else {
                        format_size(r.size).into()
                    },
                    modified_text: format_modified(r.modified).into(),
                    expanded: r.expanded,
                    selected: d.picker.is_selected(&r.path),
                })
                .collect();
            (rows, Vec::new(), cursor)
        }
        ViewMode::Grid => {
            let entries = d.picker.list();
            let cursor = d.picker.cursor_index(&entries).map_or(-1, |i| i as i32);
            let cells = entries
                .iter()
                .map(|e| FileGridCell {
                    name: e.name.as_str().into(),
                    path: e.path.to_string_lossy().as_ref().into(),
                    is_dir: e.is_dir,
                    thumbnail: slint::Image::default(),
                    has_thumbnail: false,
                    is_symlink: e.is_symlink,
                    is_broken_symlink: e.is_broken_link,
                    selected: d.picker.is_selected(&e.path),
                })
                .collect();
            (Vec::new(), cells, cursor)
        }
    };

    let segments: Vec<BreadcrumbSegment> = d
        .picker
        .segments()
        .into_iter()
        .map(|s| BreadcrumbSegment {
            label: s.label.into(),
            path: s.path.to_string_lossy().as_ref().into(),
        })
        .collect();

    let labels: Vec<SharedString> =
        d.picker.filters().iter().map(|f| f.display_label().into()).collect();
    let (name_label, confirm_text) = match d.picker.mode() {
        PickerMode::PickFolder => ("Folder", "Select"),
        PickerMode::Save => ("Name", "Save"),
        _ => ("Name", "Open"),
    };
    let view_mode = match d.picker.view_mode() {
        ViewMode::Tree => "tree",
        ViewMode::Grid => "grid",
    };

    let list_error = d.picker.error();
    let shown_message = if d.message.is_empty() {
        list_error.unwrap_or_default()
    } else {
        d.message.clone()
    };

    app.set_explorer_mode_id(d.mode_id.as_str().into());
    app.set_explorer_places(ModelRc::from(Rc::new(VecModel::from(places))));
    app.set_explorer_tree_rows(ModelRc::from(Rc::new(VecModel::from(tree_rows))));
    app.set_explorer_grid_cells(ModelRc::from(Rc::new(VecModel::from(grid_cells))));
    app.set_explorer_cursor(cursor);
    app.set_explorer_view_mode(view_mode.into());
    app.set_explorer_segments(ModelRc::from(Rc::new(VecModel::from(segments))));
    app.set_explorer_can_back(d.picker.can_back());
    app.set_explorer_can_forward(d.picker.can_forward());
    app.set_explorer_can_up(d.picker.can_up());
    app.set_explorer_show_hidden(d.picker.show_hidden());
    app.set_explorer_filter_labels(ModelRc::from(Rc::new(VecModel::from(labels))));
    app.set_explorer_filter_index(d.picker.filter_index() as i32);
    app.set_explorer_name_label(name_label.into());
    app.set_explorer_confirm_text(confirm_text.into());
    app.set_explorer_message(shown_message.as_str().into());
    app.set_explorer_result(d.result.as_str().into());
    app.set_explorer_file_name(d.picker.file_name().into());
}

/// Handles what OK came to; `overwrite_ok` is the second OK of a save over an existing file.
fn explorer_confirm(d: &mut ExplorerDemo) {
    use origiri_explorer::{Outcome, Reject};
    let outcome = match d.picker.confirm() {
        Outcome::ConfirmOverwrite(p) if d.pending_overwrite.as_ref() == Some(&p) => {
            Outcome::Done(vec![p])
        }
        other => other,
    };
    d.pending_overwrite = None;
    d.message.clear();
    match outcome {
        Outcome::Done(paths) => {
            d.result = paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n");
        }
        Outcome::Navigated => {}
        Outcome::ConfirmOverwrite(p) => {
            d.message = format!("{} exists: press Save again to overwrite.", p.display());
            d.pending_overwrite = Some(p);
        }
        Outcome::Rejected(Reject::NothingSelected) => d.message = "Nothing is selected.".into(),
        Outcome::Rejected(Reject::NotFound(p)) => d.message = format!("{} does not exist.", p.display()),
        Outcome::Rejected(Reject::NotAFolder(p)) => d.message = format!("{} is not a folder.", p.display()),
        Outcome::Rejected(Reject::ParentNotFound(p)) => d.message = format!("Folder {} does not exist.", p.display()),
        Outcome::Rejected(Reject::MixedSelection) => d.message = "Cannot open files and folders together.".into(),
        Outcome::Cancelled => d.result = "Cancelled.".into(),
    }
}

fn setup_explorer(app: &AppWindow) {
    let start = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| std::path::PathBuf::from("/"));
    let state = Rc::new(RefCell::new(ExplorerDemo {
        mode_id: "open-file".into(),
        picker: explorer_picker("open-file", start),
        result: "Nothing picked yet.".into(),
        message: String::new(),
        pending_overwrite: None,
    }));
    sync_explorer(&mut state.borrow_mut(), app);

    // Runs `f` on the model, then redraws; any action but OK drops a pending overwrite.
    fn run(
        state: &Rc<RefCell<ExplorerDemo>>,
        app: &slint::Weak<AppWindow>,
        keep_pending: bool,
        f: impl FnOnce(&mut ExplorerDemo),
    ) {
        let Some(app) = app.upgrade() else { return };
        let mut d = state.borrow_mut();
        if !keep_pending {
            d.pending_overwrite = None;
            d.message.clear();
        }
        f(&mut d);
        sync_explorer(&mut d, &app);
    }

    macro_rules! bind {
        ($on:ident, $keep:expr, |$d:ident $(, $arg:ident)*| $body:expr) => {{
            let s = state.clone();
            let w = app.as_weak();
            app.$on(move |$($arg),*| run(&s, &w, $keep, |$d| { $body; }));
        }};
    }
    use std::path::Path;

    bind!(on_explorer_set_mode, false, |d, id| {
        let start = d.picker.current_dir().to_path_buf();
        let view_mode = d.picker.view_mode();
        d.mode_id = id.to_string();
        d.picker = explorer_picker(&d.mode_id, start);
        d.picker.set_view_mode(view_mode);
    });
    bind!(on_explorer_back, false, |d| d.picker.back());
    bind!(on_explorer_forward, false, |d| d.picker.forward());
    bind!(on_explorer_up, false, |d| d.picker.up());
    bind!(on_explorer_refresh, false, |d| d.picker.refresh());
    bind!(on_explorer_segment_clicked, false, |d, path| d.picker.navigate(path.as_str()));
    bind!(on_explorer_place_opened, false, |d, path| d.picker.navigate(path.as_str()));
    bind!(on_explorer_add_bookmark, false, |d| { d.picker.add_bookmark(); });
    bind!(on_explorer_remove_bookmark, false, |d, path| {
        d.picker.remove_bookmark(Path::new(path.as_str()));
    });
    bind!(on_explorer_view_mode_changed, false, |d, mode| {
        use origiri_explorer::ViewMode;
        d.picker.set_view_mode(if mode.as_str() == "grid" {
            ViewMode::Grid
        } else {
            ViewMode::Tree
        });
    });
    bind!(on_explorer_show_hidden_toggled, false, |d, on| d.picker.set_show_hidden(on));
    bind!(on_explorer_create_folder, false, |d, name| {
        if let Err(err) = d.picker.create_folder(name.as_str()) {
            d.message = err;
        }
    });
    bind!(on_explorer_filter_picked, false, |d, i| d.picker.set_filter(i.max(0) as usize));
    bind!(on_explorer_name_edited, false, |d, text| d.picker.set_file_name(text.as_str()));
    bind!(on_explorer_tree_toggled, false, |d, path| d.picker.tree_toggle(Path::new(path.as_str())));
    bind!(on_explorer_tree_key_left, false, |d, path| d.picker.tree_key_left(Path::new(path.as_str())));
    bind!(on_explorer_tree_key_right, false, |d, path| d.picker.tree_key_right(Path::new(path.as_str())));
    bind!(on_explorer_row_clicked, false, |d, index, ctrl, shift| {
        if let Some(p) = d.picker.visible_paths().get(index.max(0) as usize) {
            d.picker.click(Path::new(p), ctrl, shift);
        }
    });
    bind!(on_explorer_row_activated, true, |d, index| {
        if let Some(p) = d.picker.visible_paths().get(index.max(0) as usize) {
            let path = std::path::PathBuf::from(p);
            match d.picker.activate(&path) {
                origiri_explorer::Outcome::Done(paths) => {
                    d.result = paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                origiri_explorer::Outcome::Navigated => {}
                origiri_explorer::Outcome::ConfirmOverwrite(p) => {
                    d.message = format!("{} exists: press Save again to overwrite.", p.display());
                    d.pending_overwrite = Some(p);
                }
                origiri_explorer::Outcome::Rejected(r) => {
                    use origiri_explorer::Reject;
                    d.message = match r {
                        Reject::NothingSelected => "Nothing is selected.".into(),
                        Reject::NotFound(p) => format!("{} does not exist.", p.display()),
                        Reject::NotAFolder(p) => format!("{} is not a folder.", p.display()),
                        Reject::ParentNotFound(p) => format!("Folder {} does not exist.", p.display()),
                        Reject::MixedSelection => "Cannot open files and folders together.".into(),
                    };
                }
                origiri_explorer::Outcome::Cancelled => d.result = "Cancelled.".into(),
            }
        }
    });
    bind!(on_explorer_select_all, false, |d| d.picker.select_all());
    bind!(on_explorer_confirmed, true, |d| explorer_confirm(d));
    bind!(on_explorer_cancelled, false, |d| {
        if matches!(d.picker.cancel(), origiri_explorer::Outcome::Cancelled) {
            d.result = "Cancelled.".into();
        }
    });
}

const RICHTEXT_EL_TAG_INLINE: origiri_richtext_flow::ElementId = 1;
const RICHTEXT_EL_TAG_ATOM: origiri_richtext_flow::ElementId = 2;
const RICHTEXT_EL_ACTION_PING: origiri_richtext_flow::ElementId = 3;
const RICHTEXT_EL_ACTION_INSPECT: origiri_richtext_flow::ElementId = 4;
const RICHTEXT_EL_TALL_CARD_A: origiri_richtext_flow::ElementId = 5;
const RICHTEXT_EL_TALL_CARD_B: origiri_richtext_flow::ElementId = 6;

#[derive(Clone)]
enum DemoElementSpec {
    Tag { label: String, variant: String },
    Action { label: String, count: i32 },
    TallCard { heading: String, subtitle: String },
}

fn default_demo_elements() -> std::collections::HashMap<origiri_richtext_flow::ElementId, DemoElementSpec> {
    let mut map = std::collections::HashMap::new();
    map.insert(
        RICHTEXT_EL_TAG_INLINE,
        DemoElementSpec::Tag {
            label: "#inline".into(),
            variant: "accent".into(),
        },
    );
    map.insert(
        RICHTEXT_EL_TAG_ATOM,
        DemoElementSpec::Tag {
            label: "atomic".into(),
            variant: "neutral".into(),
        },
    );
    map.insert(
        RICHTEXT_EL_ACTION_PING,
        DemoElementSpec::Action {
            label: "Ping".into(),
            count: 0,
        },
    );
    map.insert(
        RICHTEXT_EL_ACTION_INSPECT,
        DemoElementSpec::Action {
            label: "Inspect".into(),
            count: 0,
        },
    );
    map.insert(
        RICHTEXT_EL_TALL_CARD_A,
        DemoElementSpec::TallCard {
            heading: "Embed Card A".into(),
            subtitle: "44px tall".into(),
        },
    );
    map.insert(
        RICHTEXT_EL_TALL_CARD_B,
        DemoElementSpec::TallCard {
            heading: "Embed Card B".into(),
            subtitle: "44px tall".into(),
        },
    );
    map
}

fn measure_demo_spec(spec: &DemoElementSpec) -> (f32, f32) {
    match spec {
        DemoElementSpec::Tag { label, variant } => {
            if let Ok(chip) = RichTextTagChip::new() {
                chip.set_label(label.as_str().into());
                chip.set_variant(variant.as_str().into());
                return (
                    chip.get_intrinsic_width().ceil(),
                    chip.get_intrinsic_height().ceil(),
                );
            }
            (56.0, 20.0)
        }
        DemoElementSpec::Action { label, count } => {
            if let Ok(chip) = RichTextActionChip::new() {
                chip.set_label(label.as_str().into());
                chip.set_count(*count);
                return (
                    chip.get_intrinsic_width().ceil(),
                    chip.get_intrinsic_height().ceil(),
                );
            }
            (72.0, 28.0)
        }
        DemoElementSpec::TallCard { heading, subtitle } => {
            if let Ok(card) = RichTextTallCard::new() {
                card.set_heading(heading.as_str().into());
                card.set_subtitle(subtitle.as_str().into());
                return (
                    card.get_intrinsic_width().ceil(),
                    card.get_intrinsic_height().ceil(),
                );
            }
            (116.0, 44.0)
        }
    }
}

struct RichTextDemoState {
    engine: origiri_richtext::RichTextEngine,
    doc: origiri_richtext_flow::EditorDocument,
    preset: String,
    wrap_width: f32,
    font_size: f32,
    elements_model: Rc<VecModel<PlacedElement>>,
    active_element_ids: Vec<origiri_richtext_flow::ElementId>,
    element_specs: std::collections::HashMap<origiri_richtext_flow::ElementId, DemoElementSpec>,
    element_sizes: std::collections::HashMap<origiri_richtext_flow::ElementId, (f32, f32)>,
    next_element_id: origiri_richtext_flow::ElementId,
}

impl RichTextDemoState {
    fn size_of(&mut self, id: origiri_richtext_flow::ElementId) -> (f32, f32) {
        if let Some(&sz) = self.element_sizes.get(&id) {
            return sz;
        }
        let measured = self
            .element_specs
            .get(&id)
            .map(measure_demo_spec)
            .unwrap_or((64.0, 24.0));
        self.element_sizes.insert(id, measured);
        measured
    }
}

fn richtext_text(
    content: &str,
    style: origiri_richtext_flow::TextStyle,
) -> origiri_richtext_flow::Inline {
    origiri_richtext_flow::Inline::Text {
        content: content.to_owned(),
        style: style.to_style_id(),
    }
}

fn build_richtext_blocks(preset: &str) -> Vec<origiri_richtext_flow::Block> {
    use origiri_richtext_flow::{Block, Inline, TextStyle};

    let plain = TextStyle::default();
    let bold = TextStyle {
        bold: true,
        ..plain
    };
    let italic = TextStyle {
        italic: true,
        ..plain
    };
    let mark = TextStyle {
        mark: true,
        ..plain
    };
    let strikeout = TextStyle {
        strikeout: true,
        ..plain
    };
    let bold_italic = TextStyle {
        bold: true,
        italic: true,
        ..plain
    };
    let mark_bold = TextStyle {
        bold: true,
        mark: true,
        ..plain
    };

    match preset {
        "prose" => vec![
            Block {
                kind: "heading",
                content: vec![richtext_text(
                    "Parley ベースの構造化リッチテキスト描画",
                    plain,
                )],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text(
                        "日本語の文章は英語のように単語の間にスペースが入らないため、単純な空白分割では自然な折り返しができません。",
                        plain,
                    ),
                    richtext_text("Parley の Unicode Line Breaking", bold),
                    richtext_text(
                        " を使うことで、日本語と English prose が混在する長文でも、句読点や約物を考慮した自然な位置で折り返されます。さらに ",
                        plain,
                    ),
                    richtext_text("強調ハイライト（mark）", mark),
                    richtext_text(" や ", plain),
                    richtext_text("取り消し線（strikeout）", strikeout),
                    richtext_text("、", plain),
                    richtext_text("italic & bold", bold_italic),
                    richtext_text(" といった装飾も正確なフォントメトリクスに基づいて描画されます。", plain),
                ],
            },
            Block {
                kind: "subheading",
                content: vec![richtext_text("Typography & Multi-Paragraph Flow", plain)],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text(
                        "A real document editor routinely displays multi-paragraph technical notes, design specifications, and bilingual annotations at comfortable reading sizes (16px to 28px). ",
                        plain,
                    ),
                    richtext_text(
                        "Unlike splitting every word into a separate Slint Text element inside a HorizontalLayout, ",
                        italic,
                    ),
                    richtext_text(
                        "rasterizing shaped glyph runs preserves kerning, ligatures, system font fallback, and consistent baseline rhythm across lines. ",
                        plain,
                    ),
                    richtext_text("Marked bold callouts", mark_bold),
                    richtext_text(
                        " stand out cleanly without shifting line height or colliding with adjacent glyphs.",
                        plain,
                    ),
                ],
            },
        ],
        "tall" => vec![
            Block {
                kind: "heading",
                content: vec![richtext_text(
                    "背の高いインライン要素とリサイズ耐性の検証",
                    plain,
                )],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text(
                        "文字サイズ（16px〜28px）より明らかに背が高い 44px のインラインカード",
                        plain,
                    ),
                    Inline::Element {
                        id: RICHTEXT_EL_TALL_CARD_A,
                    },
                    richtext_text("を文章の途中に埋め込んでも、Parley の ", plain),
                    richtext_text("VerticalAlign::MIDDLE", bold),
                    richtext_text(
                        " がその行の高さを自動拡張し、前後のテキストと垂直中央で揃えます。要素が下に突き出たり、リサイズ時に",
                        plain,
                    ),
                    Inline::Element {
                        id: RICHTEXT_EL_ACTION_PING,
                    },
                    richtext_text("や", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TALL_CARD_B,
                    },
                    richtext_text(
                        "と順序が入れ替わったりすることはありません。ボタンやカードをクリックして状態を変えたまま、ウィンドウ幅を変えて確認してみてください。",
                        plain,
                    ),
                ],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text("さらにコンパクトなタグ", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TAG_INLINE,
                    },
                    richtext_text("と", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TAG_ATOM,
                    },
                    richtext_text("、インタラクティブな", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_ACTION_INSPECT,
                    },
                    richtext_text(
                        "を混在させても、すべての要素が実測幅の固定順オーバーレイとして座標のみ更新されるため、左右余白・状態・並び順が完全に保たれます。",
                        plain,
                    ),
                ],
            },
        ],
        _ => vec![
            Block {
                kind: "heading",
                content: vec![richtext_text(
                    "Mixed Bilingual Text & Real Embedded Widgets",
                    plain,
                )],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text("ドキュメント本文の途中に", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TAG_INLINE,
                    },
                    richtext_text("や", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TAG_ATOM,
                    },
                    richtext_text(
                        "のようなインライン要素を自然に流し込みつつ、クリック可能な実 Slint ウィジェット",
                        plain,
                    ),
                    Inline::Element {
                        id: RICHTEXT_EL_ACTION_PING,
                    },
                    richtext_text("や背の高いカード", plain),
                    Inline::Element {
                        id: RICHTEXT_EL_TALL_CARD_A,
                    },
                    richtext_text(
                        "を同じ段落に混在させることができます。行の高さは要素に合わせて自動調整され、テキストは常に中央揃えで追従します。",
                        plain,
                    ),
                ],
            },
            Block {
                kind: "paragraph",
                content: vec![
                    richtext_text("Because each embedded widget sits in a ", plain),
                    richtext_text("stable-order overlay", bold),
                    richtext_text(
                        " driven by Parley's InlineBox coordinates, resizing the window only moves",
                        plain,
                    ),
                    Inline::Element {
                        id: RICHTEXT_EL_ACTION_INSPECT,
                    },
                    richtext_text(
                        "smoothly across lines -- its click counter never resets, and neighboring elements never swap places. Styled runs like ",
                        plain,
                    ),
                    richtext_text("highlighted notes", mark),
                    richtext_text(", ", plain),
                    richtext_text("italicized remarks", italic),
                    richtext_text(", and ", plain),
                    richtext_text("deprecated spans", strikeout),
                    richtext_text(" stay crisp at any width or theme.", plain),
                ],
            },
        ],
    }
}

fn make_richtext_factory(
    id: origiri_richtext_flow::ElementId,
    spec: DemoElementSpec,
    weak: slint::Weak<AppWindow>,
    state: Rc<RefCell<RichTextDemoState>>,
) -> slint::ComponentFactory {
    match spec {
        DemoElementSpec::Tag { label, variant } => slint::ComponentFactory::new(move |_ctx| {
            let chip = RichTextTagChip::new().ok()?;
            chip.set_label(label.as_str().into());
            chip.set_variant(variant.as_str().into());
            Some(chip)
        }),
        DemoElementSpec::Action { label, count } => slint::ComponentFactory::new(move |_ctx| {
            let chip = RichTextActionChip::new().ok()?;
            chip.set_label(label.as_str().into());
            chip.set_count(count);
            let weak = weak.clone();
            let state = state.clone();
            let label_for_cb = label.clone();
            chip.on_activated(move |new_count| {
                {
                    let mut s = state.borrow_mut();
                    let updated = DemoElementSpec::Action {
                        label: label_for_cb.clone(),
                        count: new_count,
                    };
                    let new_size = measure_demo_spec(&updated);
                    s.element_specs.insert(id, updated);
                    s.element_sizes.insert(id, new_size);
                }
                if let Some(app) = weak.upgrade() {
                    app.set_richtext_status_text(
                        format!("Clicked '{label_for_cb}' widget ({new_count}x).").into(),
                    );
                    sync_richtext(&app, &state);
                }
            });
            Some(chip)
        }),
        DemoElementSpec::TallCard { heading, subtitle } => {
            slint::ComponentFactory::new(move |_ctx| {
                let card = RichTextTallCard::new().ok()?;
                card.set_heading(heading.as_str().into());
                card.set_subtitle(subtitle.as_str().into());
                let weak = weak.clone();
                let heading_for_cb = heading.clone();
                card.on_toggled(move |active| {
                    if let Some(app) = weak.upgrade() {
                        let st = if active { "active" } else { "inactive" };
                        app.set_richtext_status_text(
                            format!("Toggled '{heading_for_cb}' -> {st}.").into(),
                        );
                    }
                });
                Some(card)
            })
        }
    }
}

fn color_to_rgba(c: slint::Color) -> [u8; 4] {
    [c.red(), c.green(), c.blue(), c.alpha()]
}

fn sync_richtext(app: &AppWindow, state: &Rc<RefCell<RichTextDemoState>>) {
    let tokens = app.global::<Tokens>();
    let text_color = color_to_rgba(tokens.get_text_primary());
    let mark_color = color_to_rgba(tokens.get_on_surface().accent_soft);
    let accent = tokens.get_accent();
    let selection_color = [accent.red(), accent.green(), accent.blue(), 96];

    let (
        rendered,
        same_elements,
        elements_model,
        specs_snapshot,
        active_style,
        block_kind,
        can_undo,
        can_redo,
    ) = {
        let mut s = state.borrow_mut();
        let blocks_snapshot = s.doc.blocks.clone();
        for block in &blocks_snapshot {
            for inline in &block.content {
                if let origiri_richtext_flow::Inline::Element { id } = inline {
                    let _ = s.size_of(*id);
                }
            }
        }
        let sizes = s.element_sizes.clone();
        let inner_width = (s.wrap_width - 32.0).max(120.0);
        let font_size = s.font_size;
        let selection = s.doc.selection;
        let rendered = s.engine.render_with_selection(
            &blocks_snapshot,
            Some(selection),
            origiri_richtext::RenderOptions {
                max_width: inner_width,
                font_size,
                scale: 2.0,
                text_color,
                mark_color,
                selection_color,
            },
            |id| sizes.get(&id).copied().unwrap_or((64.0, 24.0)),
        );
        let new_ids: Vec<_> = rendered.placed_elements.iter().map(|p| p.id).collect();
        let same = new_ids == s.active_element_ids;
        if !same {
            s.active_element_ids = new_ids;
        }
        (
            rendered,
            same,
            s.elements_model.clone(),
            s.element_specs.clone(),
            s.doc.active_style,
            s.doc.current_block_kind(),
            s.doc.can_undo(),
            s.doc.can_redo(),
        )
    };

    let pixel_buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        &rendered.rgba,
        rendered.pixel_width,
        rendered.pixel_height,
    );
    app.set_richtext_text_layer(slint::Image::from_rgba8(pixel_buf));
    app.set_richtext_content_width(rendered.logical_width);
    app.set_richtext_content_height(rendered.logical_height);
    app.set_richtext_line_count(rendered.line_count as i32);
    app.set_richtext_block_count(rendered.block_count as i32);

    if let Some(caret) = rendered.caret {
        app.set_richtext_show_caret(true);
        app.set_richtext_caret_x(caret.x);
        app.set_richtext_caret_y(caret.y);
        app.set_richtext_caret_height(caret.height);
    } else {
        app.set_richtext_show_caret(false);
    }

    app.set_richtext_style_bold(active_style.bold);
    app.set_richtext_style_italic(active_style.italic);
    app.set_richtext_style_mark(active_style.mark);
    app.set_richtext_style_strikeout(active_style.strikeout);
    app.set_richtext_block_kind(block_kind.into());
    app.set_richtext_can_undo(can_undo);
    app.set_richtext_can_redo(can_redo);

    if same_elements && elements_model.row_count() == rendered.placed_elements.len() {
        for (idx, placed) in rendered.placed_elements.iter().enumerate() {
            if let Some(mut row) = elements_model.row_data(idx) {
                row.x = placed.x;
                row.y = placed.y;
                row.width = placed.width;
                row.height = placed.height;
                elements_model.set_row_data(idx, row);
            }
        }
    } else {
        let weak = app.as_weak();
        let rows: Vec<PlacedElement> = rendered
            .placed_elements
            .iter()
            .map(|placed| {
                let spec = specs_snapshot
                    .get(&placed.id)
                    .cloned()
                    .unwrap_or(DemoElementSpec::Tag {
                        label: "#tag".into(),
                        variant: "neutral".into(),
                    });
                PlacedElement {
                    x: placed.x,
                    y: placed.y,
                    width: placed.width,
                    height: placed.height,
                    factory: make_richtext_factory(placed.id, spec, weak.clone(), state.clone()),
                }
            })
            .collect();
        elements_model.set_vec(rows);
    }
}

fn setup_richtext(app: &AppWindow) -> Rc<dyn Fn()> {
    let elements_model = Rc::new(VecModel::<PlacedElement>::default());
    app.set_richtext_elements(ModelRc::from(elements_model.clone()));

    let state = Rc::new(RefCell::new(RichTextDemoState {
        engine: origiri_richtext::RichTextEngine::new(),
        doc: origiri_richtext_flow::EditorDocument::new(build_richtext_blocks("mixed")),
        preset: "mixed".to_owned(),
        wrap_width: 720.0,
        font_size: 18.0,
        elements_model,
        active_element_ids: Vec::new(),
        element_specs: default_demo_elements(),
        element_sizes: std::collections::HashMap::new(),
        next_element_id: 100,
    }));

    sync_richtext(app, &state);

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_select_preset(move |id| {
        {
            let mut s = st.borrow_mut();
            s.preset = id.to_string();
            s.doc = origiri_richtext_flow::EditorDocument::new(build_richtext_blocks(&s.preset));
            s.element_specs = default_demo_elements();
            s.element_sizes.clear();
            s.active_element_ids.clear();
        }
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_set_wrap_width(move |width| {
        {
            let mut s = st.borrow_mut();
            if (s.wrap_width - width).abs() < 0.5 {
                return;
            }
            s.wrap_width = width;
        }
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_select_font_size(move |id| {
        let parsed = id.parse::<f32>().unwrap_or(18.0);
        st.borrow_mut().font_size = parsed;
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_pointer_pressed(move |x, y| {
        let pos = {
            let mut s = st.borrow_mut();
            let hit = s.engine.hit_test(x, y);
            s.doc.set_cursor(hit, false);
            s.doc.selection.focus
        };
        if let Some(app) = weak.upgrade() {
            app.set_richtext_status_text(
                format!("Cursor: block {}, offset {}", pos.block + 1, pos.offset).into(),
            );
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_pointer_moved(move |x, y| {
        {
            let mut s = st.borrow_mut();
            let hit = s.engine.hit_test(x, y);
            if hit == s.doc.selection.focus {
                return;
            }
            s.doc.set_cursor(hit, true);
        }
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_text_committed(move |text| {
        st.borrow_mut().doc.insert_text(&text);
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_key_command(move |cmd, shift, _ctrl| {
        use origiri_richtext_flow::StyleToggle;
        {
            let mut s = st.borrow_mut();
            match cmd.as_str() {
                "left" => s.doc.move_left(shift),
                "right" => s.doc.move_right(shift),
                "up" => {
                    let focus = s.doc.selection.focus;
                    let next = s.engine.move_vertical(focus, -1);
                    s.doc.set_cursor(next, shift);
                }
                "down" => {
                    let focus = s.doc.selection.focus;
                    let next = s.engine.move_vertical(focus, 1);
                    s.doc.set_cursor(next, shift);
                }
                "home" => s.doc.move_to_block_start(shift),
                "end" => s.doc.move_to_block_end(shift),
                "backspace" => s.doc.delete_backward(),
                "delete" => s.doc.delete_forward(),
                "enter" => s.doc.split_block(),
                "undo" => {
                    s.doc.undo();
                }
                "redo" => {
                    s.doc.redo();
                }
                "select-all" => s.doc.select_all(),
                "bold" => s.doc.toggle_style(StyleToggle::Bold),
                "italic" => s.doc.toggle_style(StyleToggle::Italic),
                "mark" => s.doc.toggle_style(StyleToggle::Mark),
                "strikeout" => s.doc.toggle_style(StyleToggle::Strikeout),
                _ => {}
            }
        }
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_toggle_style(move |kind| {
        use origiri_richtext_flow::StyleToggle;
        let toggle = match kind.as_str() {
            "bold" => StyleToggle::Bold,
            "italic" => StyleToggle::Italic,
            "mark" => StyleToggle::Mark,
            "strikeout" => StyleToggle::Strikeout,
            _ => return,
        };
        st.borrow_mut().doc.toggle_style(toggle);
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_set_block_kind(move |kind| {
        let block_kind = match kind.as_str() {
            "heading" => "heading",
            "subheading" => "subheading",
            _ => "paragraph",
        };
        st.borrow_mut().doc.set_block_kind(block_kind);
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_insert_element(move |kind| {
        let label = {
            let mut s = st.borrow_mut();
            let id = s.next_element_id;
            s.next_element_id += 1;
            let (spec, label) = match kind.as_str() {
                "action" => (
                    DemoElementSpec::Action {
                        label: format!("Run #{id}"),
                        count: 0,
                    },
                    "Action widget",
                ),
                "card" => (
                    DemoElementSpec::TallCard {
                        heading: format!("Card #{id}"),
                        subtitle: "inserted".into(),
                    },
                    "Tall card widget",
                ),
                _ => (
                    DemoElementSpec::Tag {
                        label: format!("#tag-{id}"),
                        variant: "accent".into(),
                    },
                    "Tag chip",
                ),
            };
            s.element_specs.insert(id, spec);
            s.doc.insert_element(id);
            label
        };
        if let Some(app) = weak.upgrade() {
            app.set_richtext_status_text(format!("Inserted {label} at cursor.").into());
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_undo(move || {
        st.borrow_mut().doc.undo();
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    app.on_richtext_redo(move || {
        st.borrow_mut().doc.redo();
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    });

    let weak = app.as_weak();
    let st = state.clone();
    Rc::new(move || {
        st.borrow_mut().element_sizes.clear();
        if let Some(app) = weak.upgrade() {
            sync_richtext(&app, &st);
        }
    })
}
