//! Pluggable installer execution backends.
//!
//! - [`PreviewBackend`]: cross-platform simulation backend for inspecting and
//!   testing the wizard UI on Linux/macOS without touching the host system.
//! - [`windows_msi::MsiBackend`] (Windows only): drives Windows Installer
//!   through an elevated `--msi-worker` self-process using `MsiSetExternalUIW`
//!   and streams real-time progress back over an overlapped Named Pipe.

use std::io;
use std::path::Path;
use std::time::Duration;

use crate::msi::{InstallOperation, MsiProgressStage};
use crate::spec::{InstallerSpec, LaunchSpec, UserDataSpec};
use crate::wizard::{FeatureSelection, InstalledState};

#[cfg(target_os = "windows")]
pub mod windows_msi;

/// Real-time progress notification emitted during [`InstallerBackend::execute`].
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressEvent {
    WaitingForElevation,
    Stage(MsiProgressStage),
    /// Normalized progress in `0.0..=1.0`.
    Progress(f32),
    /// Free-form localized status message (e.g. post-install verification).
    Status(String),
    Error(String),
}

/// Terminal outcome of [`InstallerBackend::execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecuteResult {
    Succeeded,
    SucceededRebootRequired,
    Cancelled,
    Failed {
        exit_code: Option<u32>,
        message: Option<String>,
    },
}

/// Abstraction over how an installer inspects the machine, applies changes,
/// deletes optional user data, and launches the installed application.
pub trait InstallerBackend {
    /// Detects any existing installation of `spec` on the host.
    fn detect(&self, spec: &InstallerSpec) -> Option<InstalledState>;

    /// Executes `operation` for `spec`, emitting [`ProgressEvent`] updates to `on_event`.
    fn execute(
        &self,
        spec: &InstallerSpec,
        operation: &InstallOperation,
        install_dir: &Path,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult;

    /// Deletes the optional user-data directory described by `data`.
    fn remove_user_data(&self, data: &UserDataSpec) -> io::Result<()> {
        let Some(path) = data.resolve_path() else {
            return Ok(());
        };
        if !path.exists() {
            return Ok(());
        }
        std::fs::remove_dir_all(&path)
    }

    /// Launches the post-install executable inside `install_dir`.
    fn launch_app(&self, install_dir: &Path, launch: &LaunchSpec) -> io::Result<()>;
}

/// Scenario simulated by [`PreviewBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewScenario {
    #[default]
    Fresh,
    Update,
    Maintenance,
}

impl PreviewScenario {
    pub fn from_name(name: &str) -> Self {
        match name {
            "update" | "upgrade" => Self::Update,
            "maintenance" | "maint" => Self::Maintenance,
            _ => Self::Fresh,
        }
    }
}

/// Cross-platform dry-run backend that simulates detection and smooth progress.
#[derive(Debug, Clone)]
pub struct PreviewBackend {
    pub scenario: PreviewScenario,
    pub step_delay: Duration,
}

impl Default for PreviewBackend {
    fn default() -> Self {
        Self {
            scenario: PreviewScenario::Fresh,
            step_delay: Duration::from_millis(260),
        }
    }
}

impl PreviewBackend {
    pub fn new(scenario: PreviewScenario) -> Self {
        Self {
            scenario,
            ..Self::default()
        }
    }
}

impl InstallerBackend for PreviewBackend {
    fn detect(&self, spec: &InstallerSpec) -> Option<InstalledState> {
        let install_dir = spec.destination.default_path().clone();
        match self.scenario {
            PreviewScenario::Fresh => None,
            PreviewScenario::Update => Some(InstalledState {
                version: Some("0.0.9".to_string()),
                product_code: Some("{00000000-0000-0000-0000-000000000001}".to_string()),
                install_dir,
                features: FeatureSelection::from_defaults(&spec.components),
            }),
            PreviewScenario::Maintenance => Some(InstalledState {
                version: Some(spec.version.clone()),
                product_code: Some("{00000000-0000-0000-0000-000000000002}".to_string()),
                install_dir,
                features: FeatureSelection::from_defaults(&spec.components),
            }),
        }
    }

    fn execute(
        &self,
        _spec: &InstallerSpec,
        operation: &InstallOperation,
        _install_dir: &Path,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult {
        let is_uninstall = matches!(operation, InstallOperation::Uninstall { .. });
        let stages: &[MsiProgressStage] = if is_uninstall {
            &[
                MsiProgressStage::Preparing,
                MsiProgressStage::StoppingServices,
                MsiProgressStage::RemovingTasks,
                MsiProgressStage::RemovingOldFiles,
            ]
        } else {
            &[
                MsiProgressStage::Preparing,
                MsiProgressStage::StoppingServices,
                MsiProgressStage::CopyingFiles,
                MsiProgressStage::ConfiguringShortcuts,
                MsiProgressStage::ConfiguringFirewall,
                MsiProgressStage::RegisteringTasks,
            ]
        };

        for &stage in stages {
            on_event(ProgressEvent::Stage(stage));
            on_event(ProgressEvent::Progress(stage.fraction(is_uninstall)));
            if !self.step_delay.is_zero() {
                std::thread::sleep(self.step_delay);
            }
        }
        on_event(ProgressEvent::Progress(1.0));
        ExecuteResult::Succeeded
    }

    fn remove_user_data(&self, _data: &UserDataSpec) -> io::Result<()> {
        Ok(())
    }

    fn launch_app(&self, _install_dir: &Path, _launch: &LaunchSpec) -> io::Result<()> {
        Ok(())
    }
}
