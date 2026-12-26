slint::include_modules!();
origiri_workspace::layout_settings!(AppWindow);
origiri_workspace::pane_window!(AppWindow, |window, view| window
    .global::<PaneIcons>()
    .invoke_view(view.into()));

pub mod gallery;
pub mod keyframes;
pub mod snapshot;
pub mod theme;
pub mod viewport_demo;
