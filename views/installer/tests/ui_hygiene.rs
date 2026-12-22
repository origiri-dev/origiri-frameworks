//! UI lint, hyohon specimen suite, and `slint_state!` structural verification for
//! `@origiri-installer/installer_view.slint`.

use std::path::PathBuf;

use origiri::NamedColorToken;
use origiri_hyohon::{Condition, Hyohon, Interaction, Matrix, Scale, Stage, Value, observe};
use origiri_hyohon_lint::{Lint, rules};
use origiri_installer::{
    Component, DataLocation, DataRole, Destination, InstallerSpec, KnownFolder, Lang,
    PreviewBackend, PreviewScenario, Session, Text, UserData, slint_state,
};
use origiri_theme::{Environment, Mode, ResolvedTheme, ThemeSettings};
use slint::{Brush, Color, Model};

const UI_CONTROL_GLYPHS: [char; 13] = [
    '×', '✕', '✖', '‹', '›', '▾', '▸', '▼', '▲', '—', '□', '▢', '❐',
];

const POINTER_ONLY: &[&str] = &[
    "ResizeEdges",
    "FloatingWindow::header-touch",
    "RubberBandArea",
    "PaneHost::grip",
    "PaneHost::header-click",
    "TableView::grip",
    "ReorderHandle",
    "ScrollBar",
];

const THIN_BY_DESIGN: &[&str] = &["ResizeEdges", "TableView::grip", "ScrollBar"];
const ALWAYS_ANIMATED: &[&str] = &["ProgressBar"];

struct OrigiriTheme {
    mode: Mode,
}

impl OrigiriTheme {
    fn light_and_dark() -> [OrigiriTheme; 2] {
        [
            OrigiriTheme { mode: Mode::Dark },
            OrigiriTheme { mode: Mode::Light },
        ]
    }
}

fn rgba_color(c: origiri_theme::Rgba) -> Color {
    Color::from_argb_u8(c.a, c.r, c.g, c.b)
}

fn scalar_tokens(theme: &ResolvedTheme) -> [(&'static str, f32); 9] {
    [
        ("corner-radius", theme.shape.corner_radius_px),
        ("border-width", theme.shape.border_width_px),
        ("spacing-small", theme.spacing.small_px),
        ("spacing-medium", theme.spacing.medium_px),
        ("spacing-large", theme.spacing.large_px),
        ("anim-very-short", theme.animation.very_short_ms as f32),
        ("anim-short", theme.animation.short_ms as f32),
        ("anim-long", theme.animation.long_ms as f32),
        ("anim-very-long", theme.animation.very_long_ms as f32),
    ]
}

impl Condition for OrigiriTheme {
    fn label(&self) -> String {
        mode_label(self.mode).to_string()
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        let settings = ThemeSettings {
            mode: self.mode,
            ..ThemeSettings::default()
        };
        let resolved = origiri_theme::resolve(&settings, &Environment::default());
        let brush = |rgba| Value::Brush(Brush::SolidColor(rgba_color(rgba)));
        for (name, token) in origiri::color_tokens_by_name!(resolved.colors) {
            let value = match token {
                NamedColorToken::Color(rgba) => brush(rgba),
                NamedColorToken::Ground(colors) => Value::Struct(
                    colors
                        .into_iter()
                        .map(|(field, rgba)| (field, brush(rgba)))
                        .collect(),
                ),
            };
            stage.set_global("Tokens", &name, value)?;
        }
        for (name, value) in scalar_tokens(&resolved) {
            stage.set_global("Tokens", name, Value::Number(f64::from(value)))?;
        }
        Ok(())
    }
}

#[test]
fn installer_slint_lint_and_specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    Lint::new(&workspace_root)
        .sources(["crates/origiri/ui", "views/installer/ui"])
        .rule(
            rules::LengthLiterals::new(
                "spacing-tokens",
                [
                    "padding",
                    "padding-left",
                    "padding-right",
                    "padding-top",
                    "padding-bottom",
                    "spacing",
                ],
            )
            .hint("use `Tokens.spacing-*`"),
        )
        .rule(
            rules::LengthLiterals::new("border-width-tokens", ["border-width"])
                .hint("use `Tokens.border-width*` or `0px`")
                .declarations(false),
        )
        .rule(rules::FractionalPx)
        .rule(rules::RoundedCentering)
        .rule(rules::ParentSizeInPaddedLayout)
        .rule(
            rules::HorizontalLayoutCentering::default().fixed_widgets_in(
                ["BarStart", "BarCenter", "BarEnd", "ToolBar"],
                ["ActionButton"],
            ),
        )
        .rule(rules::ClippedTextElides)
        .rule(rules::CenteredTextHeight)
        .rule(rules::ForbiddenGlyphs::new(UI_CONTROL_GLYPHS))
        .rule(
            rules::LayerImports::new("@origiri", "crates/origiri/ui")
                .layer(["crates/origiri/ui/tokens.slint"])
                .layer(["crates/origiri/ui/paint", "crates/origiri/ui/behavior"])
                .layer(["crates/origiri/ui/assembly"])
                .layer(["crates/origiri/ui/widgets"])
                .layer(["crates/origiri/ui/templates"])
                .layer(["views"])
                .entries(["crates/origiri/ui/widgets.slint"]),
        )
        .rule(
            rules::ForbiddenProperties::new(
                "ground-colors",
                "Tokens",
                ["on-background", "on-surface", "on-raised"],
            )
            .hint("read a ground's colors through `Tokens.on(ground)`"),
        )
        .run()
        .assert_clean();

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

#[test]
fn slint_state_macro_populates_every_field() {
    #[derive(Clone, Debug, PartialEq)]
    struct StepItem {
        number: slint::SharedString,
        label: slint::SharedString,
        kind: slint::SharedString,
        state: slint::SharedString,
        is_first: bool,
        has_next: bool,
        prev_connector_done: bool,
        connector_done: bool,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct ToggleItem {
        id: slint::SharedString,
        label: slint::SharedString,
        icon: slint::Image,
        has_icon: bool,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct SummaryItem {
        label: slint::SharedString,
        value: slint::SharedString,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct ComponentItem {
        id: slint::SharedString,
        label: slint::SharedString,
        description: slint::SharedString,
        required: bool,
        checked: bool,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct ComponentGroupItem {
        id: slint::SharedString,
        title: slint::SharedString,
        description: slint::SharedString,
        badge: slint::SharedString,
        badge_accent: bool,
        collapsible: bool,
        expanded: bool,
        items: slint::ModelRc<ComponentItem>,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct DataLocationItem {
        path: slint::SharedString,
        summary: slint::SharedString,
        will_delete: bool,
        badge: slint::SharedString,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct DataOutcomeItem {
        path: slint::SharedString,
        badge: slint::SharedString,
        badge_variant: slint::SharedString,
        error: slint::SharedString,
    }
    #[derive(Clone, Debug, PartialEq)]
    struct RunningBlock {
        active: bool,
        body: slint::SharedString,
        processes: slint::ModelRc<slint::SharedString>,
        can_close_automatically: bool,
        still_open: bool,
        still_open_note: slint::SharedString,
        close_text: slint::SharedString,
        recheck_text: slint::SharedString,
    }
    #[allow(dead_code)]
    struct InstallerState {
        window_title: slint::SharedString,
        app_name: slint::SharedString,
        version_badge: slint::SharedString,
        sidebar_status: slint::SharedString,
        sidebar_footer: slint::SharedString,
        steps: slint::ModelRc<StepItem>,
        current_page: slint::SharedString,
        page_title: slint::SharedString,
        page_subtitle: slint::SharedString,
        cancel_text: slint::SharedString,
        back_text: slint::SharedString,
        primary_text: slint::SharedString,
        primary_destructive: bool,
        can_go_back: bool,
        show_cancel: bool,
        is_busy: bool,
        cancel_dialog_title: slint::SharedString,
        cancel_dialog_message: slint::SharedString,
        cancel_dialog_confirm: slint::SharedString,
        cancel_dialog_keep: slint::SharedString,
        show_language_picker: bool,
        language_label: slint::SharedString,
        language_code: slint::SharedString,
        language_items: slint::ModelRc<ToggleItem>,
        welcome_body: slint::SharedString,
        install_dir: slint::SharedString,
        destination_editable: bool,
        browse_text: slint::SharedString,
        install_folder_label: slint::SharedString,
        license_label: slint::SharedString,
        license_value: slint::SharedString,
        show_maintenance_change: bool,
        maintenance_choice: slint::SharedString,
        maint_change_title: slint::SharedString,
        maint_change_desc: slint::SharedString,
        maint_repair_title: slint::SharedString,
        maint_repair_desc: slint::SharedString,
        maint_uninstall_title: slint::SharedString,
        maint_uninstall_desc: slint::SharedString,
        required_badge_text: slint::SharedString,
        component_groups: slint::ModelRc<ComponentGroupItem>,
        confirm_summary_rows: slint::ModelRc<SummaryItem>,
        confirm_notes: slint::ModelRc<slint::SharedString>,
        has_data_locations: bool,
        show_remove_user_data: bool,
        remove_user_data: bool,
        remove_data_label: slint::SharedString,
        remove_data_desc: slint::SharedString,
        data_locations_label: slint::SharedString,
        data_locations: slint::ModelRc<DataLocationItem>,
        running: RunningBlock,
        progress_heading: slint::SharedString,
        progress_detail: slint::SharedString,
        progress_percent_text: slint::SharedString,
        progress_value: f32,
        progress_indeterminate: bool,
        progress_wait_note: slint::SharedString,
        finished_ok: bool,
        finish_badge: slint::SharedString,
        finish_badge_variant: slint::SharedString,
        finish_title: slint::SharedString,
        finish_detail: slint::SharedString,
        data_results_label: slint::SharedString,
        finish_data_outcomes: slint::ModelRc<DataOutcomeItem>,
        show_launch_option: bool,
        launch_on_finish: bool,
        finish_launch_label: slint::SharedString,
        finish_launch_desc: slint::SharedString,
    }

    let mut spec = InstallerSpec::new(
        "Nitium",
        "0.1.0",
        Destination::Editable {
            default: PathBuf::from(r"C:\Program Files\Nitium"),
        },
    );
    spec.tagline = Text::en("Browser");
    spec.components
        .components
        .push(Component::required("core", Text::en("Core")));
    spec.user_data = Some(UserData::new(vec![DataLocation::new(
        KnownFolder::Roaming,
        "origiri/nitium",
        DataRole::Settings,
        Text::en("settings"),
    )]));

    let backend = PreviewBackend::new(PreviewScenario::Maintenance);
    let detected = origiri_installer::Backend::detect(&backend, &spec);
    let session = Session::new(spec, detected, Lang::en());
    let vm = session.view_model_builtin(origiri_installer::Backend::folders(&backend));
    let state = slint_state!(vm);
    assert_eq!(state.app_name.as_str(), "Nitium");
    assert_eq!(state.current_page.as_str(), "maintenance");
    assert_eq!(state.steps.row_count(), 4);
}

/// A theme condition's label, which names its golden files (`@dark`, `@light`).
fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Dark => "dark",
        Mode::Light => "light",
        Mode::System => "system",
    }
}
