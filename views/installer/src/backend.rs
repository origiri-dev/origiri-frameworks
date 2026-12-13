//! Pluggable execution boundary between the pure installer wizard and the host OS.

use std::io;
use std::path::Path;

use crate::data::{FolderResolver, RemoveOutcome, UserData, remove_user_data};
use crate::i18n::lang_from_env;
use crate::lang::Lang;
use crate::plan::{DataPolicy, Plan, ProductState, Situation};
use crate::spec::{InstallerSpec, Launch, RunningGuard};
use crate::stage::Stage;

/// What a [`Backend`] finds on the machine before the wizard opens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detected {
    pub installed: Option<ProductState>,
    /// `true` when the installed product comes from the very same package build
    /// this installer carries, entering [`Situation::Maintenance`].
    pub same_package: bool,
}

impl Detected {
    pub fn fresh() -> Self {
        Self::default()
    }

    pub fn situation(&self, bundled_version: &str) -> Situation {
        Situation::detect(self.installed.as_ref(), bundled_version, self.same_package)
    }
}

/// Live progress reported while [`Backend::execute`] runs.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressEvent {
    WaitingForElevation,
    Stage(Stage),
    /// Normalized progress in `0.0..=1.0`.
    Progress(f32),
    Error(String),
}

/// Terminal outcome of [`Backend::execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecuteResult {
    Succeeded,
    SucceededRebootRequired,
    Cancelled,
    Failed {
        code: Option<u32>,
        detail: Option<String>,
    },
}

impl ExecuteResult {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Succeeded | Self::SucceededRebootRequired)
    }

    pub fn needs_reboot(&self) -> bool {
        matches!(self, Self::SucceededRebootRequired)
    }
}

/// How an installer inspects the machine, guards against running processes,
/// carries out a [`Plan`], cleans up user data, and launches the installed program.
pub trait Backend {
    /// Initial UI language suggested by the host OS.
    fn ui_language(&self) -> Lang {
        lang_from_env()
    }

    /// Detects any existing installation of `spec`.
    fn detect(&self, spec: &InstallerSpec) -> Detected;

    /// Returns the names of processes from `guard` currently running inside `install_dir`.
    fn running_processes(&self, guard: &RunningGuard, install_dir: &Path) -> Vec<String>;

    /// Whether [`Self::close_running`] can ask running processes to exit gracefully.
    fn can_close_running(&self) -> bool {
        false
    }

    /// Requests graceful shutdown of processes from `guard` inside `install_dir`
    /// (never force-killing) and returns whichever ones are still running.
    fn close_running(&self, guard: &RunningGuard, install_dir: &Path) -> Vec<String> {
        self.running_processes(guard, install_dir)
    }

    /// Resolves [`crate::data::KnownFolder`]s for displaying and removing user data.
    fn folders(&self) -> &dyn FolderResolver;

    /// Deletes the user-data locations selected by `policy`.
    fn remove_data(&self, data: &UserData, policy: DataPolicy) -> Vec<RemoveOutcome> {
        remove_user_data(data, policy, self.folders())
    }

    /// Executes `plan`, streaming [`ProgressEvent`]s to `on_event`.
    fn execute(
        &self,
        spec: &InstallerSpec,
        plan: &Plan,
        installed: Option<&ProductState>,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult;

    /// Launches `launch` inside `install_dir` as the interactive user.
    fn launch(&self, install_dir: &Path, launch: &Launch) -> io::Result<()>;
}
