//! Cross-platform dry-run [`Backend`] for developing and testing installer UIs on
//! any host OS without touching the machine.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::backend::{Backend, Detected, ExecuteResult, ProgressEvent};
use crate::component::Selection;
use crate::data::{FixedFolders, FolderResolver, RemoveOutcome, RemoveStatus, UserData};
use crate::plan::{DataPolicy, Plan, ProductState};
use crate::spec::{InstallerSpec, Launch, RunningGuard};
use crate::stage::Stage;

/// Scenario simulated by [`PreviewBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewScenario {
    #[default]
    Fresh,
    Upgrade,
    Downgrade,
    Reinstall,
    Maintenance,
    /// Fresh install that initially reports `spec.running_guard` executables as running
    /// on Confirm; clicking "Close automatically" clears them.
    Running,
    /// Fails partway through [`Stage::Copy`] with code `1603`.
    Error,
}

impl PreviewScenario {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "update" | "upgrade" => Self::Upgrade,
            "downgrade" => Self::Downgrade,
            "reinstall" => Self::Reinstall,
            "maintenance" | "maint" => Self::Maintenance,
            "running" | "guard" => Self::Running,
            "error" | "fail" => Self::Error,
            _ => Self::Fresh,
        }
    }

    /// Parses `--preview <scenario>` or `--preview=<scenario>` from `args`.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Option<Self> {
        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            let val = if arg == "--preview" {
                iter.next()
            } else {
                arg.strip_prefix("--preview=").map(str::to_string)
            };
            if let Some(raw) = val {
                return Some(Self::parse(&raw));
            }
        }
        None
    }

    /// Parses `--preview` from `std::env::args()`, defaulting to [`Self::Fresh`]
    /// automatically on non-Windows hosts so desktop developer builds preview cleanly.
    pub fn from_env_or_non_windows() -> Option<Self> {
        Self::from_args(std::env::args()).or({
            if cfg!(target_os = "windows") {
                None
            } else {
                Some(Self::Fresh)
            }
        })
    }
}

/// Cross-platform dry-run backend simulating detection, running-process guard,
/// stage progression, and user-data cleanup.
#[derive(Debug)]
pub struct PreviewBackend {
    pub scenario: PreviewScenario,
    pub step_delay: Duration,
    folders: FixedFolders,
    running_active: AtomicBool,
}

impl Default for PreviewBackend {
    fn default() -> Self {
        Self::new(PreviewScenario::Fresh)
    }
}

impl PreviewBackend {
    pub fn new(scenario: PreviewScenario) -> Self {
        Self {
            scenario,
            step_delay: Duration::from_millis(260),
            folders: FixedFolders {
                roaming: Some(PathBuf::from(r"C:\Users\Preview\AppData\Roaming")),
                local: Some(PathBuf::from(r"C:\Users\Preview\AppData\Local")),
                documents: Some(PathBuf::from(r"C:\Users\Preview\Documents")),
            },
            running_active: AtomicBool::new(scenario == PreviewScenario::Running),
        }
    }

    pub fn with_step_delay(mut self, delay: Duration) -> Self {
        self.step_delay = delay;
        self
    }

    pub fn with_folders(mut self, folders: FixedFolders) -> Self {
        self.folders = folders;
        self
    }
}

impl Backend for PreviewBackend {
    fn detect(&self, spec: &InstallerSpec) -> Detected {
        let install_dir = spec.destination.default_path().clone();
        let defaults = Selection::defaults(&spec.components);
        match self.scenario {
            PreviewScenario::Fresh | PreviewScenario::Running | PreviewScenario::Error => {
                Detected::fresh()
            }
            PreviewScenario::Upgrade => Detected {
                installed: Some(ProductState {
                    version: Some("0.0.1".into()),
                    product_code: Some("{00000000-0000-0000-0000-000000000001}".into()),
                    install_dir,
                    selection: defaults,
                }),
                same_package: false,
            },
            PreviewScenario::Downgrade => Detected {
                installed: Some(ProductState {
                    version: Some("99.0.0".into()),
                    product_code: Some("{00000000-0000-0000-0000-000000000099}".into()),
                    install_dir,
                    selection: defaults,
                }),
                same_package: false,
            },
            PreviewScenario::Reinstall => Detected {
                installed: Some(ProductState {
                    version: Some(spec.version.clone()),
                    product_code: Some("{00000000-0000-0000-0000-000000000002}".into()),
                    install_dir,
                    selection: defaults,
                }),
                same_package: false,
            },
            PreviewScenario::Maintenance => Detected {
                installed: Some(ProductState {
                    version: Some(spec.version.clone()),
                    product_code: Some("{00000000-0000-0000-0000-000000000003}".into()),
                    install_dir,
                    selection: defaults,
                }),
                same_package: true,
            },
        }
    }

    fn running_processes(&self, guard: &RunningGuard, _install_dir: &Path) -> Vec<String> {
        if !self.running_active.load(Ordering::Relaxed) {
            return Vec::new();
        }
        if guard.exe_names.is_empty() {
            vec!["app.exe".into()]
        } else {
            guard.exe_names.clone()
        }
    }

    fn can_close_running(&self) -> bool {
        true
    }

    fn close_running(&self, _guard: &RunningGuard, _install_dir: &Path) -> Vec<String> {
        if !self.step_delay.is_zero() {
            std::thread::sleep(self.step_delay);
        }
        self.running_active.store(false, Ordering::Relaxed);
        Vec::new()
    }

    fn folders(&self) -> &dyn FolderResolver {
        &self.folders
    }

    fn remove_data(&self, data: &UserData, policy: DataPolicy) -> Vec<RemoveOutcome> {
        data.removed_by(policy)
            .into_iter()
            .map(|loc| {
                let path = self
                    .folders
                    .resolve(loc.root)
                    .map(|root| root.join(&loc.path))
                    .unwrap_or_else(|| loc.path.clone());
                RemoveOutcome {
                    path,
                    status: RemoveStatus::Removed,
                }
            })
            .collect()
    }

    fn execute(
        &self,
        _spec: &InstallerSpec,
        plan: &Plan,
        _installed: Option<&ProductState>,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult {
        let uninstall = plan.is_uninstall();
        let stages: &[Stage] = if uninstall {
            &[Stage::Prepare, Stage::Stop, Stage::Remove, Stage::Verify]
        } else {
            &[
                Stage::Prepare,
                Stage::Copy,
                Stage::Configure,
                Stage::Register,
                Stage::Verify,
            ]
        };

        for &stage in stages {
            on_event(ProgressEvent::Stage(stage));
            on_event(ProgressEvent::Progress(stage.fallback_fraction(uninstall)));
            if !self.step_delay.is_zero() {
                std::thread::sleep(self.step_delay);
            }
            if self.scenario == PreviewScenario::Error && stage == Stage::Copy {
                let msg = "Simulated installer error (--preview error).".to_string();
                on_event(ProgressEvent::Error(msg.clone()));
                return ExecuteResult::Failed {
                    code: Some(1603),
                    detail: Some(msg),
                };
            }
        }
        on_event(ProgressEvent::Progress(1.0));
        ExecuteResult::Succeeded
    }

    fn launch(&self, _install_dir: &Path, _launch: &Launch) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::Component;
    use crate::data::{DataLocation, DataRole, KnownFolder};
    use crate::lang::Text;
    use crate::plan::Situation;
    use crate::spec::Destination;

    fn spec() -> InstallerSpec {
        let mut s = InstallerSpec::new(
            "Nitium",
            "1.0.0",
            Destination::Fixed(PathBuf::from(r"C:\Program Files\Nitium")),
        );
        s.tagline = Text::en("Browser");
        s.components
            .components
            .push(Component::required("core", Text::en("Core")));
        s.running_guard = Some(RunningGuard {
            exe_names: vec!["nitium.exe".into()],
        });
        s.user_data = Some(UserData::new(vec![
            DataLocation::new(
                KnownFolder::Roaming,
                "origiri/nitium",
                DataRole::Settings,
                Text::en("settings"),
            ),
            DataLocation::new(
                KnownFolder::Local,
                "origiri/nitium",
                DataRole::Cache,
                Text::en("cache"),
            ),
        ]));
        s
    }

    #[test]
    fn cli_parser_recognizes_every_preview_flag() {
        assert_eq!(
            PreviewScenario::from_args(["bin".into(), "--preview".into(), "maint".into()]),
            Some(PreviewScenario::Maintenance)
        );
        assert_eq!(
            PreviewScenario::from_args(["bin".into(), "--preview=downgrade".into()]),
            Some(PreviewScenario::Downgrade)
        );
        assert_eq!(
            PreviewScenario::from_args(["bin".into(), "--preview=running".into()]),
            Some(PreviewScenario::Running)
        );
        assert_eq!(
            PreviewScenario::from_args(["bin".into(), "--preview=error".into()]),
            Some(PreviewScenario::Error)
        );
        assert_eq!(PreviewScenario::from_args(["bin".into()]), None);
    }

    #[test]
    fn scenarios_produce_matching_situations_and_execution_outcomes() {
        let s = spec();
        for (scenario, expected) in [
            (PreviewScenario::Fresh, Situation::Fresh),
            (PreviewScenario::Upgrade, Situation::Upgrade),
            (PreviewScenario::Downgrade, Situation::Downgrade),
            (PreviewScenario::Reinstall, Situation::Reinstall),
            (PreviewScenario::Maintenance, Situation::Maintenance),
        ] {
            let backend = PreviewBackend::new(scenario).with_step_delay(Duration::ZERO);
            assert_eq!(backend.detect(&s).situation(&s.version), expected);
        }

        let running_backend =
            PreviewBackend::new(PreviewScenario::Running).with_step_delay(Duration::ZERO);
        let guard = s.running_guard.as_ref().unwrap();
        assert_eq!(
            running_backend.running_processes(guard, Path::new("/x")),
            vec!["nitium.exe"]
        );
        assert!(
            running_backend
                .close_running(guard, Path::new("/x"))
                .is_empty()
        );
        assert!(
            running_backend
                .running_processes(guard, Path::new("/x"))
                .is_empty()
        );

        let err_backend =
            PreviewBackend::new(PreviewScenario::Error).with_step_delay(Duration::ZERO);
        let mut events = Vec::new();
        let res = err_backend.execute(&s, &Plan::Repair, None, &mut |ev| events.push(ev));
        assert!(matches!(
            res,
            ExecuteResult::Failed {
                code: Some(1603),
                ..
            }
        ));

        let ok_backend =
            PreviewBackend::new(PreviewScenario::Fresh).with_step_delay(Duration::ZERO);
        assert_eq!(
            ok_backend.execute(&s, &Plan::Repair, None, &mut |_| {}),
            ExecuteResult::Succeeded
        );
        let removed = ok_backend.remove_data(s.user_data.as_ref().unwrap(), DataPolicy::Purge);
        assert_eq!(removed.len(), 2);
        assert!(removed.iter().all(|o| o.status == RemoveStatus::Removed));
    }
}
