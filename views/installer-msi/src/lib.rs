//! Windows Installer (MSI) backend for `origiri-installer`.
//!
//! Everything specific to MSI lives here: mapping a [`Plan`] to MSI properties,
//! parsing external-UI progress, the elevated `--msi-worker` protocol, product and
//! feature state detection via `MsiQueryFeatureStateW`, graceful process shutdown
//! via Windows Restart Manager, and KnownFolder user-data cleanup.
//!
//! Pure logic (`config`, `plan`, `progress`, `protocol`) is platform-independent
//! and unit-tested on every host; only the `win32` module uses `unsafe`.

pub mod config;
pub mod plan;
pub mod progress;
pub mod protocol;
#[cfg(target_os = "windows")]
pub mod win32;

use std::io;
use std::path::Path;
#[cfg(target_os = "windows")]
use std::time::{SystemTime, UNIX_EPOCH};

use origiri_installer::{
    Backend, Detected, ExecuteResult, FolderResolver, InstallerSpec, Lang, Launch, Plan,
    ProductState, ProgressEvent, RunningGuard,
};

pub use config::{MsiConfig, MsiConfigError};
pub use plan::{MsiOperation, translate_plan};
pub use progress::{
    MSI_REBOOT_INITIATED, MSI_REBOOT_REQUIRED, MSI_SUCCESS, MSI_USER_EXIT, MsiProgressTracker,
    parse_action_start_stage,
};
pub use protocol::{
    WorkerAction, WorkerArgs, WorkerEvent, format_msi_property, quote_windows_arg, stage_from_key,
    stage_to_key,
};

/// Checks `std::env::args()` for `--msi-worker`. When present on Windows, runs the
/// elevated MSI worker synchronously and returns `Some(exit_code)` so `main()` can
/// exit before initializing any UI.
pub fn maybe_run_worker_from_env() -> Option<i32> {
    #[cfg(target_os = "windows")]
    {
        let args = WorkerArgs::parse_from_args(std::env::args())?;
        Some(win32::run_msi_worker(&args) as i32)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = WorkerArgs::parse_from_args(std::env::args())?;
        Some(1)
    }
}

/// Returns the active OS UI language (Windows locale on Windows, environment variables elsewhere).
pub fn system_ui_language() -> Lang {
    #[cfg(target_os = "windows")]
    {
        win32::system_ui_language()
    }
    #[cfg(not(target_os = "windows"))]
    {
        origiri_installer::lang_from_env()
    }
}

/// Windows Installer [`Backend`] driving an embedded `.msi` payload through an
/// elevated `--msi-worker` self-process.
#[derive(Debug, Clone)]
pub struct MsiBackend {
    config: MsiConfig,
    #[cfg(target_os = "windows")]
    folders: win32::WinFolders,
    #[cfg(not(target_os = "windows"))]
    folders: origiri_installer::EnvFolders,
}

impl MsiBackend {
    pub fn new(config: MsiConfig) -> Self {
        Self {
            config,
            #[cfg(target_os = "windows")]
            folders: win32::WinFolders,
            #[cfg(not(target_os = "windows"))]
            folders: origiri_installer::EnvFolders,
        }
    }

    pub fn config(&self) -> &MsiConfig {
        &self.config
    }
}

impl Backend for MsiBackend {
    fn ui_language(&self) -> Lang {
        system_ui_language()
    }

    fn detect(&self, spec: &InstallerSpec) -> Detected {
        #[cfg(target_os = "windows")]
        {
            win32::detect_product(&self.config, spec)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = spec;
            Detected::fresh()
        }
    }

    fn running_processes(&self, guard: &RunningGuard, install_dir: &Path) -> Vec<String> {
        #[cfg(target_os = "windows")]
        {
            win32::running_processes(guard, install_dir)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (guard, install_dir);
            Vec::new()
        }
    }

    fn can_close_running(&self) -> bool {
        cfg!(target_os = "windows")
    }

    fn close_running(&self, guard: &RunningGuard, install_dir: &Path) -> Vec<String> {
        #[cfg(target_os = "windows")]
        {
            win32::close_running(guard, install_dir)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (guard, install_dir);
            Vec::new()
        }
    }

    fn folders(&self) -> &dyn FolderResolver {
        &self.folders
    }

    fn execute(
        &self,
        spec: &InstallerSpec,
        plan: &Plan,
        installed: Option<&ProductState>,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (spec, plan, installed, on_event);
            ExecuteResult::Failed {
                code: None,
                detail: Some("Windows Installer (MSI) can only execute on Windows.".into()),
            }
        }

        #[cfg(target_os = "windows")]
        {
            if self.config.msi_bytes.is_empty() {
                return ExecuteResult::Failed {
                    code: None,
                    detail: Some("No MSI package is embedded in this installer build.".into()),
                };
            }

            let prefix = if self.config.pipe_prefix.trim().is_empty() {
                "origiri-installer"
            } else {
                self.config.pipe_prefix.trim()
            };
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let pid = std::process::id();
            let temp_dir = std::env::temp_dir().join(format!("{prefix}-{pid}-{stamp}"));
            if let Err(err) = std::fs::create_dir_all(&temp_dir) {
                return ExecuteResult::Failed {
                    code: None,
                    detail: Some(format!("Failed to prepare temporary folder: {err}")),
                };
            }
            let msi_path = temp_dir.join(&self.config.msi_filename);
            if let Err(err) = std::fs::write(&msi_path, self.config.msi_bytes) {
                let _ = std::fs::remove_dir_all(&temp_dir);
                return ExecuteResult::Failed {
                    code: None,
                    detail: Some(format!("Failed to extract MSI payload: {err}")),
                };
            }

            let (operation, mut extra_properties) = translate_plan(&self.config, plan, installed);
            if let Some(user_prop) = &self.config.install_user_property
                && let Some(user) = win32::current_user_sam_name()
            {
                extra_properties.push((user_prop.clone(), user));
            }

            let pipe_name = format!(r"\\.\pipe\{prefix}-{pid}-{stamp}");
            let worker_args = WorkerArgs::from_operation(
                pipe_name,
                msi_path,
                &operation,
                extra_properties,
                spec.custom_actions.clone(),
            );

            on_event(ProgressEvent::WaitingForElevation);

            let result = win32::run_elevated_worker(&worker_args, |ev| match ev {
                WorkerEvent::Stage(stage) => on_event(ProgressEvent::Stage(stage)),
                WorkerEvent::Progress(milli) => {
                    on_event(ProgressEvent::Progress(f32::from(milli) / 1000.0));
                }
                WorkerEvent::Error(msg) => on_event(ProgressEvent::Error(msg)),
                WorkerEvent::Done(_) => {}
            });

            let _ = std::fs::remove_dir_all(&temp_dir);

            match result {
                Err(win32::ElevateError::Cancelled) => ExecuteResult::Cancelled,
                Err(win32::ElevateError::Io(err)) => ExecuteResult::Failed {
                    code: None,
                    detail: Some(err.to_string()),
                },
                Ok((MSI_SUCCESS, _)) => ExecuteResult::Succeeded,
                Ok((MSI_REBOOT_REQUIRED | MSI_REBOOT_INITIATED, _)) => {
                    ExecuteResult::SucceededRebootRequired
                }
                Ok((MSI_USER_EXIT, _)) => ExecuteResult::Cancelled,
                Ok((code, detail)) => ExecuteResult::Failed {
                    code: Some(code),
                    detail,
                },
            }
        }
    }

    fn launch(&self, install_dir: &Path, launch: &Launch) -> io::Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32::launch_exe(install_dir, &launch.exe_name)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (install_dir, launch);
            Ok(())
        }
    }
}
