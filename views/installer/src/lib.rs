//! A reusable desktop installer: a declarative [`InstallerSpec`], a package-independent
//! [`Plan`], a headless [`Session`] and [`WizardState`], built-in translations, a
//! cross-platform preview backend, and composable Slint pages
//! (`@origiri-installer/installer_view.slint`).
//!
//! The crate knows nothing about a package technology. Backends (for Windows
//! Installer, see `origiri-installer-msi`) execute a [`Plan`] and report [`Stage`]s.
//! It contains no `unsafe` code. Like `origiri-explorer`, it does not run `slint-build`:
//! the generated Slint types belong to the consuming application, and `build.rs`
//! exports `ui/` via `links = "origiri_installer"` (`DEP_ORIGIRI_INSTALLER_UI_DIR`),
//! which `origiri-build::configure()` registers as the `@origiri-installer` library path.

#![forbid(unsafe_code)]

/// Absolute path to this crate's Slint UI library directory (`@origiri-installer`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub mod backend;
pub mod component;
pub mod data;
pub mod i18n;
pub mod lang;
pub mod plan;
pub mod preview;
pub mod session;
pub mod spec;
pub mod stage;
pub mod view_model;
pub mod wizard;

pub use backend::{Backend, Detected, ExecuteResult, ProgressEvent};
pub use component::{Component, ComponentId, ComponentSet, Group, GroupId, Kind, Selection};
pub use data::{
    DataLocation, DataRole, EnvFolders, FixedFolders, FolderResolver, KnownFolder, RemoveOutcome,
    RemoveStatus, UserData, remove_user_data,
};
pub use i18n::{Catalog, Msg, builtin, builtin_languages, lang_from_env};
pub use lang::{Lang, Text};
pub use plan::{
    Action, DataPolicy, MaintenanceChoice, Plan, ProductState, Situation, compare_versions,
};
pub use preview::{PreviewBackend, PreviewScenario};
pub use session::{NextAction, PAGE_RUNNING, Session};
pub use spec::{CustomStep, Destination, InstallerSpec, Launch, License, RunningGuard, SpecError};
pub use stage::{Stage, stage_for_action};
pub use view_model::{
    ComponentGroupView, ComponentRowView, DataLocationRowView, DataOutcomeRowView, LanguageOption,
    RunningBlockView, SummaryRowView, ViewModel,
};
pub use wizard::{StepId, StepKind, StepState, StepView, WizardState};
