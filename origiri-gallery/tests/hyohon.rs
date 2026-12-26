//! Specimen suite: every observation over every origiri specimen under every
//! theme x scale factor, plus edge-case args and interaction probes
//! (hover, pressed, focus). Specimens live in
//! `crates/origiri/specimens/`; every component `widgets.slint` exports
//! must appear in one (coverage).
//!
//! - `HYOHON_UPDATE=1` rewrites the per-frame goldens in `tests/specimens/`.
//! - `HYOHON_UPDATE_BASELINE=1` accepts the current findings into
//!   `tests/hyohon.baseline`.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::path::PathBuf;

use origiri_appearance::NamedToken;

use origiri_hyohon::{
    Condition, EdgeCases, Hyohon, Interaction, Keys, Matrix, Only, Scale, Size, Stage, Value,
    observe,
};
use origiri_theme::palette::presets::origiri;
use origiri_theme::{ColorScheme, Environment, Look, ThemeSettings};
use slint::platform::Key;
use slint::{Brush, Color};

mod compiled {
    pub mod action_button {
        include!(concat!(env!("OUT_DIR"), "/specimen_action_button.rs"));
    }
    pub mod toggle_group {
        include!(concat!(env!("OUT_DIR"), "/specimen_toggle_group.rs"));
    }
    pub mod text_field {
        include!(concat!(env!("OUT_DIR"), "/specimen_text_field.rs"));
    }
}

/// The default Origiri look, light or dark, pushed onto the specimen's exported
/// `Tokens`.
struct OrigiriTheme {
    color_scheme: ColorScheme,
}

impl OrigiriTheme {
    fn light_and_dark() -> [OrigiriTheme; 2] {
        [
            OrigiriTheme {
                color_scheme: ColorScheme::Dark,
            },
            OrigiriTheme {
                color_scheme: ColorScheme::Light,
            },
        ]
    }
}

impl Condition for OrigiriTheme {
    fn label(&self) -> String {
        scheme_label(self.color_scheme).to_string()
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        let settings = ThemeSettings {
            look: Look::Fixed(origiri(self.color_scheme).into()),
            ..ThemeSettings::default()
        };
        let resolved = origiri_theme::resolve(&settings, &Environment::default());
        for (name, token) in origiri_appearance::named_tokens(&resolved) {
            stage.set_global("Tokens", &name, token_value(token))?;
        }
        Ok(())
    }
}

/// An origiri-mobile theme: the default Origiri look, light or dark pushed onto the
/// specimen's exported `ThemeColors` (with `Theme.use-custom` on), or the
/// OS palette the widgets follow by default.
enum MobileTheme {
    Custom(ColorScheme),
    System,
}

impl MobileTheme {
    fn all() -> [MobileTheme; 3] {
        [
            MobileTheme::Custom(ColorScheme::Dark),
            MobileTheme::Custom(ColorScheme::Light),
            MobileTheme::System,
        ]
    }
}

impl Condition for MobileTheme {
    fn label(&self) -> String {
        match self {
            MobileTheme::Custom(scheme) => scheme_label(*scheme).to_string(),
            MobileTheme::System => "system".to_string(),
        }
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        let MobileTheme::Custom(scheme) = self else {
            return stage.set_global("Theme", "use-custom", Value::Bool(false));
        };
        let settings = ThemeSettings {
            look: Look::Fixed(origiri(*scheme).into()),
            ..ThemeSettings::default()
        };
        let resolved = origiri_theme::resolve(&settings, &Environment::default());
        for (name, rgba) in origiri_mobile::mobile_color_tokens_by_name!(resolved.colors) {
            stage.set_global(
                "ThemeColors",
                &name,
                Value::Brush(Brush::SolidColor(slint_color(rgba))),
            )?;
        }
        stage.set_global("Theme", "use-custom", Value::Bool(true))
    }
}

/// Drag-only affordances: the keyboard reaches their function another way
/// (window and pane commands, list keys), so they need no role or focus.
const POINTER_ONLY: &[&str] = &[
    // Window edge / corner resize handles.
    "ResizeEdges",
    // Drag-to-move title bar of a floating window.
    "FloatingWindow::header-touch",
    // Drag-select rectangle over a content area.
    "RubberBandArea",
    // Splitter / column-resize grips.
    "PaneHeader::grip",
    "PaneHost::group-grip",
    "PaneHost::divider",
    "PaneHost::toolbar-grip",
    // The edge of a pane shown over the others.
    "PaneOverlay::edge",
    // Clicking a pane header activates the pane; the keyboard activates
    // panes from the pane list.
    "PaneHeader::header-click",
    // So it does with a tab, or a pane on a drawer's rail.
    "PaneHost::label-touch",
    "PaneHost::rail-touch",
    "TableView::grip",
    // A reorderable item's grip; the keyboard reorders with Alt+Up/Down.
    "ReorderHandle",
    // Slint's own std-widgets ScrollBar (the list scrolls with keys).
    "ScrollBar",
];

/// Pointer targets thinner than the 24px minimum by design: they sit on a
/// border, where a wider target would steal clicks from the content next
/// to it. Their function stays reachable (window commands, column menus,
/// list keys).
const THIN_BY_DESIGN: &[&str] = &[
    // Window edge / corner resize handles (6px).
    "ResizeEdges",
    // The edge of a pane shown over the others, and the gap between two.
    "PaneOverlay::edge",
    "PaneHost::divider",
    // Column-resize handle on a header cell's right border.
    "TableView::grip",
    // Slint's own std-widgets ScrollBar: not an origiri part.
    "ScrollBar",
];

/// Elements that animate for as long as they are shown.
const ALWAYS_ANIMATED: &[&str] = &[
    // The indeterminate fill sweeps forever.
    "ProgressBar",
];

/// Widgets that must shrink (elide, wrap) into a narrow slot, or stretch
/// into a wide one, without spilling out: probed at these widths.
fn slot_widths() -> Vec<Only<Size>> {
    const SHRINKING: &[&str] = &[
        "ActionButton",
        "AdaptiveActionGroup",
        "ColorGrid",
        "ColorSwatchRow",
        "CheckCard",
        "Slider",
        "ToggleGroup",
        "ValueSlider",
    ];
    [240.0, 480.0]
        .into_iter()
        .map(|w| Only::specimens(SHRINKING.iter().copied(), Size::Width(w)))
        .collect()
}

/// An app toolbar at narrow and wide window widths (820px is natural).
fn toolbar_widths() -> Vec<Only<Size>> {
    [640.0, 1040.0]
        .into_iter()
        .map(|w| Only::specimens(["ToolBarFit"], Size::Width(w)))
        .collect()
}

/// Widgets placed in a taller-than-natural slot: verifies they do not stretch
/// vertically and leave asymmetric bottom padding.
fn tall_heights() -> Vec<Only<Size>> {
    vec![Only::specimens(
        ["VerticalTabBar", "ToggleGroup", "TabBar"],
        Size::Height(320.0),
    )]
}

/// Overrides `Tokens.border-width` to `BorderWidth::Thick` (2px).
struct ThickBorders;

impl Condition for ThickBorders {
    fn label(&self) -> String {
        "border-thick".to_string()
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        stage.set_global("Tokens", "border-width", Value::Number(2.0))
    }
}

/// Tight-inset widgets verified under `BorderWidth::Thick` (2px) so inner
/// fills and pills never collide with or get crushed by the outer border.
fn thick_borders() -> Vec<Only<ThickBorders>> {
    const TIGHT_INSET: &[&str] = &[
        "ProgressBar",
        "ToggleGroup",
        "ToggleSwitch",
        "AdaptiveActionGroup",
        "ValueSlider",
        "NumberInput",
    ];
    vec![Only::specimens(TIGHT_INSET.iter().copied(), ThickBorders)]
}

/// Content that must stay inside its container's padding, in every frame.
fn containment() -> observe::Contained {
    observe::Contained::default()
        // ToolBar padding: `Tokens.spacing-medium` left/right,
        // `Tokens.spacing-small` top/bottom. It clips, so an item that does
        // not fit would be cut off silently.
        .within_padding(
            "ToolBar",
            8.0,
            4.0,
            [
                "ActionButton",
                "ActionIconButton",
                "ToolBarSeparator",
                "Text",
            ],
        )
}

/// Keyboard walks through menus (WAI-ARIA menubar keys).
fn menu_keys() -> Vec<Only<Keys>> {
    use Key::{DownArrow, RightArrow, Tab};
    vec![
        // The open menu has focus; walking past the cap scrolls the cursor
        // into view.
        Only::specimens(["PopupMenuLong"], Keys::new("keys-scroll", [DownArrow; 8])),
        // Down opens the focused menu on its first entry, Down moves on,
        // Right opens the submenu on its first entry.
        Only::specimens(
            ["MenuBarNested"],
            Keys::new("keys-submenu", [Tab, DownArrow, DownArrow, RightArrow]),
        ),
        // Right on an entry without a submenu opens the next menu.
        Only::specimens(
            ["MenuBarNested"],
            Keys::new("keys-next-menu", [Tab, DownArrow, RightArrow]),
        ),
        // Right walks the titles onto "..." (and stops there), Down opens
        // its list on the first hidden title.
        Only::specimens(
            ["HeaderMenuBarOverflow"],
            Keys::new(
                "keys-overflow",
                [
                    Tab, RightArrow, RightArrow, RightArrow, RightArrow, RightArrow, RightArrow,
                    DownArrow,
                ],
            ),
        ),
        // Right walks the bar onto "...", Down opens it on the first hidden
        // menu, Right opens that menu's entries.
        Only::specimens(
            ["MenuBarOverflow"],
            Keys::new(
                "keys-overflow",
                [
                    Tab, RightArrow, RightArrow, RightArrow, DownArrow, RightArrow,
                ],
            ),
        ),
    ]
}

/// Keyboard use of the behaviors: Space presses, arrows move through a
/// collection, Left folds a header.
fn behavior_keys() -> Vec<Only<Keys>> {
    use Key::{DownArrow, LeftArrow, RightArrow, Space, Tab};
    vec![
        Only::specimens(["CheckBoxSpecimen"], Keys::new("keys-space", [Tab, Space])),
        Only::specimens(
            ["TabBarSpecimen", "ToggleGroupSpecimen"],
            Keys::new("keys-right", [Tab, RightArrow]),
        ),
        Only::specimens(
            ["SectionCollapsible"],
            Keys::new("keys-fold", [Tab, LeftArrow]),
        ),
        // The color parts move their pick with the arrows.
        Only::specimens(
            [
                "HueRingSpecimen",
                "SaturationValueSquareSpecimen",
                "SaturationValueTriangleSpecimen",
                "ColorChannelSliderSpecimen",
            ],
            Keys::new("keys-right", [Tab, RightArrow]),
        ),
        // Down moves a whole laid-out row (eight cells, seven swatches here), and to the
        // next tab of a column.
        Only::specimens(
            [
                "ColorGridSpecimen",
                "ColorSwatchRowSpecimen",
                "VerticalTabBarSpecimen",
            ],
            Keys::new("keys-down", [Tab, DownArrow]),
        ),
    ]
}

/// Parts that must sit vertically centered in their container (and clear
/// of its border, where an inset is given), in every frame.
fn centering() -> observe::Centered {
    observe::Centered::default()
        // Bars: mixed-height controls share one centre line.
        .within("Bar", ["MenuButton", "IconStack", "Text"])
        .within_inset(
            "ToolBar",
            1.0,
            ["ActionButton", "ToolBarSeparator::line", "Text"],
        )
        .within(
            "FloatingWindow::header",
            [
                "FloatingWindow::min-btn",
                "FloatingWindow::max-btn",
                "FloatingWindow::close-btn",
            ],
        )
        .within("ActionIconButton", ["ActionIconButton::glyph"])
        .within("ToggleIconButton", ["ToggleIconButton::glyph"])
        // Banners stay centered when the message wraps (long-text edge case).
        .within("IoErrorBanner", ["IoErrorBanner::label"])
        .within_inset(
            "IoErrorBanner",
            1.0,
            ["IoErrorBanner::badge", "IoErrorBanner::close-btn"],
        )
        .within("IoErrorBanner::badge", ["IoErrorBanner::badge-text"])
        .within("ToastNotification::banner", ["ToastNotification::label"])
        .within_inset(
            "ToastNotification::banner",
            1.0,
            ["ToastNotification::close-btn"],
        )
        .within(
            "NumberInput::step-down-rect",
            ["NumberInput::step-down-text"],
        )
        .within("NumberInput::step-up-rect", ["NumberInput::step-up-text"])
        .within_inset(
            "NumberInput",
            1.0,
            ["NumberInput::step-down-text", "NumberInput::step-up-text"],
        )
        .within("CheckBox", ["CheckBox::box"])
        .within("LabeledCheckBox", ["LabeledCheckBox::box"])
        .within("RadioButton", ["RadioButton::circle"])
        .within_inset("Chip::frame", 1.0, ["Chip::label"])
        .within("SearchField", ["TextEntry::input"])
        .within_inset("SearchField", 1.0, ["SearchField::search-icon"])
        .within("CheckCard", ["CheckCard::text-col"])
        .within_inset("CheckCard", 2.0, ["CheckCard::check-circle"])
}

/// Containers whose list items must have equal top and bottom padding
/// when not scrolled.
fn symmetric_padding() -> observe::SymmetricPadding {
    observe::SymmetricPadding::default()
        .vertical("MenuColumn", ["MenuColumn::row"])
        .vertical("OverflowColumn", ["OverflowColumn::row"])
        .vertical("PopupMenu::flick", ["PopupMenu::row-rect"])
        .vertical("HeaderMenuBar::titles", ["HeaderMenuBar::entry"])
        .vertical("VerticalTabBar", ["VerticalTabBar::tab-touch"])
        .vertical("ToggleGroup", ["ToggleGroup::item-btn"])
        .vertical("TabBar", ["TabBar::tab-touch"])
}

#[test]
fn specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("crates/origiri/ui/widgets.slint"),
        &library_paths,
    )
    .expect("widgets.slint exports");

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("crates/origiri/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        // A segmented control holds a handful of options by contract (see
        // the AdaptiveActionGroup docs): thirty segments cannot fit any row.
        // A column of tabs is as tall as its tabs (a row cannot elide like a
        // title): a shorter space scrolls it in its parent.
        .edge_cases(
            EdgeCases::default()
                .unsupported("AdaptiveActionGroup", "items=x10")
                .unsupported("VerticalTabBar", "tabs=x10"),
        )
        .probes(Interaction::all())
        .probes(slot_widths())
        .probes(toolbar_widths())
        .probes(tall_heights())
        .probes(thick_borders())
        .probes(menu_keys())
        .probes(behavior_keys())
        .observe_all(observe::Standard {
            accessibility: observe::Accessibility::default().pointer_only(POINTER_ONLY),
            hit_target: observe::HitTarget::default().exempt(THIN_BY_DESIGN.iter().copied()),
            determinism: observe::Determinism::default().animated(ALWAYS_ANIMATED.iter().copied()),
            ..observe::Standard::default()
        })
        .observe(centering())
        .observe(containment())
        .observe(symmetric_padding())
        // Overlays and states that must not move what is around them.
        .observe(observe::LayoutNeutral::default().arg("CheckCard", "checked"))
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon.baseline")
        .parity(
            "ActionButtonSpecimen",
            compiled::action_button::ActionButtonSpecimen::new,
        )
        .parity(
            "ToggleGroupSpecimen",
            compiled::toggle_group::ToggleGroupSpecimen::new,
        )
        .parity(
            "TextFieldSpecimen",
            compiled::text_field::TextFieldSpecimen::new,
        )
        .run()
        .assert_clean();
}

/// The origiri-mobile suite: its specimens under its themes, at phone
/// densities, with touch-sized hit targets.
#[test]
fn mobile_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("crates/origiri-mobile/ui/widgets.slint"),
        &library_paths,
    )
    .expect("mobile widgets.slint exports");

    // Pointer-only parts of the mobile widgets: the keyboard reaches their
    // function another way.
    const MOBILE_POINTER_ONLY: &[&str] = &[
        // Tap outside a dialog / sheet to dismiss: its Cancel does it.
        "ModalShell::scrim-touch",
        // Slint's own std-widgets Button: it forwards focus to a zero-size
        // FocusScope, which the overlap check cannot see; Tab and Space work.
        "Button::i-touch-area",
    ];

    // `Metrics.touch`: the library's own touch-target minimum (about 48dp).
    let mut hit_target = observe::HitTarget::default();
    hit_target.min = 48.0;

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("crates/origiri-mobile/specimens")
        .conditions(
            Matrix::new()
                .axis(MobileTheme::all())
                .axis(Scale::of([1.0, 2.0, 3.0])),
        )
        // A segmented control holds a handful of options by contract.
        .edge_cases(EdgeCases::default().unsupported("SegmentedControl", "options=x10"))
        .probes(Interaction::all())
        .observe_all(observe::Standard {
            hit_target,
            accessibility: observe::Accessibility::default().pointer_only(MOBILE_POINTER_ONLY),
            ..observe::Standard::default()
        })
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-mobile",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-mobile.baseline")
        .run()
        .assert_clean();
}

/// The origiri-keyboard suite: `KeyboardView` specimens under origiri's dark
/// and light themes across desktop scale factors.
#[test]
fn keyboard_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("views/keyboard/ui/keyboard_view.slint"),
        &library_paths,
    )
    .expect("keyboard_view.slint exports");

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/keyboard/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .observe_all(observe::Standard::default())
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-keyboard",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-keyboard.baseline")
        .run()
        .assert_clean();
}

/// Keyboard use of the overlays: the arrows step around the ring, wrapping
/// past the ends.
fn overlay_keys() -> Vec<Only<Keys>> {
    use Key::{LeftArrow, RightArrow, Tab};
    vec![
        Only::specimens(
            ["PieMenuSpecimen"],
            Keys::new("keys-right", [Tab, RightArrow]),
        ),
        Only::specimens(
            ["RadialMenuSpecimen", "RadialPaletteSpecimen"],
            Keys::new("keys-left-wraps", [Tab, LeftArrow]),
        ),
    ]
}

/// The origiri-overlay suite: the radial menu, pie menu and radial palette
/// specimens under origiri's dark and light themes across desktop scale
/// factors.
#[test]
fn overlay_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let mut widgets = Vec::new();
    for file in ["pie_menu", "radial_menu", "radial_palette"] {
        widgets.extend(
            origiri_hyohon_lint::exported_components(
                &workspace_root.join(format!("views/overlay/ui/{file}.slint")),
                &library_paths,
            )
            .unwrap_or_else(|e| panic!("{e}")),
        );
    }

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/overlay/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .probes(overlay_keys())
        .observe_all(observe::Standard::default())
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-overlay",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-overlay.baseline")
        .run()
        .assert_clean();
}

/// Keyboard use of the file picker: navigating the tree and list, toggling
/// folders, and dismissing with Escape.
fn explorer_keys() -> Vec<Only<Keys>> {
    use Key::{DownArrow, Escape, LeftArrow, Return, RightArrow, Tab, UpArrow};
    vec![
        Only::specimens(
            ["ExplorerTreeViewSpecimen"],
            Keys::new(
                "keys-tree-nav",
                [Tab, UpArrow, DownArrow, LeftArrow, RightArrow, Return],
            ),
        ),
        Only::specimens(
            ["FilePickerViewSpecimen"],
            Keys::new("keys-escape", [Tab, Escape]),
        ),
    ]
}

/// The origiri-explorer suite: the file picker under origiri's dark and light
/// themes across desktop scale factors.
#[test]
fn explorer_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("views/explorer/ui/file_picker.slint"),
        &library_paths,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/explorer/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .probes(explorer_keys())
        .observe_all(observe::Standard {
            accessibility: observe::Accessibility::default().pointer_only([
                "FilePickerView::splitter-area",
                "ExplorerTreeView::size-grip",
                "ExplorerTreeView::modified-grip",
            ]),
            ..observe::Standard::default()
        })
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-explorer",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-explorer.baseline")
        .run()
        .assert_clean();
}

/// The origiri-settings suite: the parts of a settings screen under origiri's
/// dark and light themes across desktop scale factors.
#[test]
fn settings_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let mut widgets = Vec::new();
    for file in ["settings", "layout"] {
        widgets.extend(
            origiri_hyohon_lint::exported_components(
                &workspace_root.join(format!("views/settings/ui/{file}.slint")),
                &library_paths,
            )
            .unwrap_or_else(|e| panic!("{e}")),
        );
    }

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/settings/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .observe_all(observe::Standard::default())
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-settings",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-settings.baseline")
        .run()
        .assert_clean();
}

/// The origiri-timeline suite: the shared timeline parts under origiri's dark
/// and light themes across desktop scale factors.
#[test]
fn timeline_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("views/timeline/ui/timeline.slint"),
        &library_paths,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/timeline/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .observe_all(observe::Standard {
            accessibility: observe::Accessibility::default().pointer_only([
                // Positions in time; the application has keys for the playhead.
                "TimeRuler::ruler-touch",
                // Scrolls and zooms, like a scroll bar.
                "TimeRangeBar::range-touch",
                // The header itself has the role and the action.
                "TrackHeader::header-touch",
                // Its `accessible-action-expand` does the same.
                "TrackHeader::fold-touch",
            ]),
            ..observe::Standard::default()
        })
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-timeline",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-timeline.baseline")
        .run()
        .assert_clean();
}

/// The origiri-keyframes suite: `KeyframeView` under origiri's dark
/// and light themes across desktop scale factors.
#[test]
fn keyframes_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("views/keyframes/ui/keyframes.slint"),
        &library_paths,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/keyframes/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .observe_all(observe::Standard {
            accessibility: observe::Accessibility::default().pointer_only([
                // Positions in time; the application has keys for the playhead.
                "TimeRuler::ruler-touch",
                // Scrolls and zooms, like a scroll bar.
                "TimeRangeBar::range-touch",
                // The header itself has the role and the action.
                "TrackHeader::header-touch",
                // Its `accessible-action-expand` does the same.
                "TrackHeader::fold-touch",
                // The canvas; the application has keys for the selected key frames.
                "KeyframeView::lanes-touch",
                // Scrolls the rows.
                "KeyframeView::headers-touch",
            ]),
            ..observe::Standard::default()
        })
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-keyframes",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-keyframes.baseline")
        .run()
        .assert_clean();
}

/// The origiri-installer suite: `InstallerView` specimens under origiri's dark
/// and light themes across desktop scale factors.
#[test]
fn installer_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("views/installer/ui/installer_view.slint"),
        &library_paths,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("views/installer/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .probes(Interaction::all())
        .observe_all(observe::Standard {
            accessibility: observe::Accessibility::default().pointer_only(POINTER_ONLY),
            hit_target: observe::HitTarget::default().exempt(THIN_BY_DESIGN.iter().copied()),
            determinism: observe::Determinism::default().animated(ALWAYS_ANIMATED.iter().copied()),
            ..observe::Standard::default()
        })
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens-installer",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon-installer.baseline")
        .run()
        .assert_clean();
}

/// A theme condition's label, which names its golden files (`@dark`, `@light`).
fn scheme_label(scheme: ColorScheme) -> &'static str {
    match scheme {
        ColorScheme::Dark => "dark",
        ColorScheme::Light => "light",
    }
}

fn slint_color(rgba: origiri_theme::Rgba) -> Color {
    Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
}

/// A named token as the value a specimen stage takes.
fn token_value(token: NamedToken) -> Value {
    let brush = |rgba| Value::Brush(Brush::SolidColor(slint_color(rgba)));
    match token {
        NamedToken::Color(rgba) => brush(rgba),
        NamedToken::Ground(colors) => Value::Struct(
            colors
                .into_iter()
                .map(|(field, rgba)| (field, brush(rgba)))
                .collect(),
        ),
        NamedToken::Number(value) => Value::Number(value),
    }
}
