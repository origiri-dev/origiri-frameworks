//! Reusable desktop installer wizard view crate: a data-driven specification,
//! headless wizard state machine supporting arbitrary app-defined intermediate
//! steps, built-in EN/JA copy, pluggable installer backends (including a
//! Windows MSI External UI worker and an offline preview backend), and
//! composable Slint page views (`@origiri-installer/installer_view.slint`).
//!
//! Like `origiri-explorer` and `origiri-overlay`, this crate has no `slint`
//! dependency and does not run `slint-build`: Slint's generated types belong to
//! the consuming application's compilation unit. `build.rs` exports `ui/` via
//! `links = "origiri_installer"` (`DEP_ORIGIRI_INSTALLER_UI_DIR`), which
//! `origiri-build::configure()` registers as the `@origiri-installer` import
//! library path.

/// Absolute path to this crate's Slint UI library directory (`@origiri-installer`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub mod backend;
pub mod i18n;
pub mod msi;
pub mod spec;
pub mod wizard;

pub use backend::{ExecuteResult, InstallerBackend, PreviewBackend, PreviewScenario, ProgressEvent};
#[cfg(target_os = "windows")]
pub use backend::windows_msi::MsiBackend;
pub use i18n::{InstallerStrings, Language};
pub use msi::{
    InstallOperation, MSI_REBOOT_INITIATED, MSI_REBOOT_REQUIRED, MSI_SUCCESS, MSI_USER_EXIT,
    MsiProgressStage, MsiProgressTracker, WorkerArgs, WorkerEvent,
};
pub use spec::{
    CustomStepSpec, DestinationPolicy, FeatureSpec, InstallerSpec, LaunchSpec, LocalizedText,
    MsiSpec, UserDataSpec,
};
pub use wizard::{
    FeatureSelection, InstallMode, InstalledState, MaintenanceChoice, StepId, StepKind,
    StepViewModel, StepVisualState, WizardState, compare_versions,
};
