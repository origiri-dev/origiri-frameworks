//! Source-level checks over every `.slint` file of the gallery and the
//! origiri widget library (`origiri-hyohon-lint`). Suppress a finding with
//! `// lint-allow: <reason>` on its line.

use std::path::PathBuf;

use origiri_hyohon_lint::{Lint, rules};

/// Glyphs that stand in for UI controls; use an `Icon` instead.
const UI_CONTROL_GLYPHS: [char; 13] = [
    '×', '✕', '✖', '‹', '›', '▾', '▸', '▼', '▲', '—', '□', '▢', '❐',
];

#[test]
fn slint_sources() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    Lint::new(workspace_root)
        .sources([
            "origiri-gallery/ui",
            "crates/origiri/ui",
            "views/keyboard/ui",
            "views/keyframes/ui",
            "views/explorer/ui",
            "views/installer/ui",
            "views/overlay/ui",
            "views/richtext/ui",
            "views/settings/ui",
            "views/timeline/ui",
        ])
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
        // origiri's layers, lowest first (see ui/widgets.slint). Views sit on
        // top of the templates and widgets so view crates can reuse templates
        // like `WizardLayout` and `LanguagePicker`.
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
            rules::ForbiddenElements::new(
                "behavior-draws-nothing",
                ["crates/origiri/ui/behavior"],
                ["Rectangle", "Text", "StyledText", "Image", "Path", "Icon"],
            )
            .hint("behavior turns input into state; paint draws it"),
        )
        .rule(
            rules::ForbiddenElements::new(
                "paint-takes-no-input",
                ["crates/origiri/ui/paint"],
                [
                    "TouchArea",
                    "FocusScope",
                    "TextInput",
                    "Flickable",
                    "DropArea",
                    "SwipeGestureHandler",
                    "ScaleRotateGestureHandler",
                    "ContextMenuArea",
                ],
            )
            .hint("paint draws state; behavior takes input"),
        )
        .rule(
            rules::ForbiddenBindings::new(
                "a11y-in-assembly",
                ["crates/origiri/ui/paint", "crates/origiri/ui/behavior"],
                ["accessible-"],
            )
            .hint("the accessible role belongs to the assembly that joins paint and behavior"),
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
}

/// Whatever opens over the window closes the same way, in every view too.
#[test]
fn popups_are_popovers() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let sources = ["origiri-gallery/ui", "crates/origiri/ui", "views"];
    Lint::new(workspace_root)
        .sources(sources)
        .rule(
            rules::ForbiddenElements::new("popups-are-popovers", sources, ["PopupWindow"])
                .itself_only()
                .hint("use `Popover`, or `PopoverWindow` without its surface"),
        )
        .run()
        .assert_clean();
}

/// The same checks over origiri-mobile's widget library, with its own
/// tokens (`Metrics`; it has no border-width token).
#[test]
fn mobile_slint_sources() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    Lint::new(workspace_root)
        .sources(["crates/origiri-mobile/ui"])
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
            .hint("use `Metrics.spacing-*`"),
        )
        .rule(rules::FractionalPx)
        .rule(rules::RoundedCentering)
        .rule(rules::ParentSizeInPaddedLayout)
        .rule(rules::HorizontalLayoutCentering::default())
        .rule(rules::ClippedTextElides)
        .rule(rules::CenteredTextHeight)
        .rule(rules::ForbiddenGlyphs::new(UI_CONTROL_GLYPHS))
        .run()
        .assert_clean();
}
