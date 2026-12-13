//! Stateful headless controller driving [`WizardState`], [`Selection`], running-process
//! guard transitions, live progress, user-data removal outcomes, and [`ViewModel`] assembly.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::backend::{Detected, ExecuteResult, ProgressEvent};
use crate::component::{Component, GroupId, Selection};
use crate::data::{FolderResolver, RemoveOutcome, RemoveStatus};
use crate::i18n::{Catalog, Msg, builtin, builtin_languages};
use crate::lang::Lang;
use crate::plan::{Action, DataPolicy, MaintenanceChoice, Plan, ProductState, Situation};
use crate::spec::{InstallerSpec, Launch};
use crate::view_model::{
    ComponentGroupView, ComponentRowView, DataLocationRowView, DataOutcomeRowView, LanguageOption,
    RunningBlockView, SummaryRowView, ViewModel,
};
use crate::wizard::{StepId, WizardState};

/// Page id rendered when [`RunningGuard`](crate::spec::RunningGuard) blocks execution.
pub const PAGE_RUNNING: &str = "running";

/// What the UI shell should do after the user presses the primary button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextAction {
    /// Moved to the next wizard page; update the UI.
    Advanced,
    /// Blocked on `Confirm` because the application is currently running.
    BlockedByRunning,
    /// Entered `Progress`; run this [`Plan`] on a worker thread.
    Execute(Plan),
    /// The user pressed Finish/Close on the final page.
    CloseWindow { launch: Option<(PathBuf, Launch)> },
}

#[derive(Debug, Clone)]
struct ActiveRunningBlock {
    processes: Vec<String>,
    still_open: bool,
}

#[derive(Debug, Clone, Default)]
struct LiveProgress {
    detail: String,
    fraction: Option<f32>,
}

#[derive(Debug, Clone)]
struct FinishOutcome {
    result: ExecuteResult,
    data_outcomes: Vec<RemoveOutcome>,
    extra_detail: Option<String>,
}

/// Complete mutable session state of one installer run.
#[derive(Debug, Clone)]
pub struct Session {
    spec: InstallerSpec,
    detected: Detected,
    wizard: WizardState,
    lang: Lang,
    destination: PathBuf,
    selection: Selection,
    collapsed_groups: BTreeSet<GroupId>,
    data_policy: DataPolicy,
    can_close_running: bool,
    running_block: Option<ActiveRunningBlock>,
    progress: LiveProgress,
    finish: Option<FinishOutcome>,
    launch_on_finish: bool,
}

impl Session {
    pub fn new(spec: InstallerSpec, detected: Detected, lang: Lang) -> Self {
        let situation = detected.situation(&spec.version);
        let destination = detected
            .installed
            .as_ref()
            .map(|st| st.install_dir.clone())
            .unwrap_or_else(|| spec.destination.default_path().clone());
        let selection = detected
            .installed
            .as_ref()
            .map(|st| st.selection.clone())
            .unwrap_or_else(|| Selection::defaults(&spec.components));
        let wizard = WizardState::new(&spec, situation);
        Self {
            spec,
            detected,
            wizard,
            lang,
            destination,
            selection,
            collapsed_groups: BTreeSet::new(),
            data_policy: DataPolicy::Keep,
            can_close_running: false,
            running_block: None,
            progress: LiveProgress::default(),
            finish: None,
            launch_on_finish: true,
        }
    }

    /// Configures whether the backend supports graceful automatic shutdown (Restart Manager).
    pub fn with_auto_close(mut self, supported: bool) -> Self {
        self.can_close_running = supported;
        self
    }

    pub fn spec(&self) -> &InstallerSpec {
        &self.spec
    }

    pub fn lang(&self) -> &Lang {
        &self.lang
    }

    pub fn installed(&self) -> Option<&ProductState> {
        self.detected.installed.as_ref()
    }

    pub fn wizard(&self) -> &WizardState {
        &self.wizard
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }

    pub fn data_policy(&self) -> DataPolicy {
        self.data_policy
    }

    pub fn is_busy(&self) -> bool {
        self.wizard.current == StepId::Progress
    }

    pub fn is_finished(&self) -> bool {
        self.wizard.current == StepId::Finish
    }

    pub fn finished_ok(&self) -> bool {
        self.finish.as_ref().is_some_and(|f| f.result.is_ok())
    }

    pub fn destination_editable(&self) -> bool {
        self.wizard.situation == Situation::Fresh && self.spec.destination.is_editable()
    }

    pub fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
    }

    pub fn set_destination(&mut self, path: impl Into<PathBuf>) {
        if self.destination_editable() {
            let candidate = path.into();
            if !candidate.as_os_str().is_empty() {
                self.destination = candidate;
            }
        }
    }

    pub fn set_maintenance(&mut self, choice: MaintenanceChoice) {
        if self.wizard.is_maintenance() {
            if choice == MaintenanceChoice::Change && !self.spec.has_change_steps() {
                return;
            }
            self.wizard.maintenance = choice;
            self.running_block = None;
        }
    }

    pub fn toggle_component(&mut self, id: &str, enabled: bool) {
        self.selection.set(&self.spec.components, id, enabled);
    }

    pub fn set_group_expanded(&mut self, group_id: &str, expanded: bool) {
        if expanded {
            self.collapsed_groups.remove(group_id);
        } else if let Some(group) = self.spec.components.group(group_id) {
            self.collapsed_groups.insert(group.id.clone());
        }
    }

    pub fn set_remove_user_data(&mut self, remove: bool) {
        self.data_policy = if remove {
            DataPolicy::Purge
        } else {
            DataPolicy::Keep
        };
    }

    pub fn set_launch_on_finish(&mut self, launch: bool) {
        self.launch_on_finish = launch;
    }

    /// Moves back one step. If currently blocked by `RunningGuard`, returns to `Confirm`.
    pub fn go_back(&mut self) {
        if self.running_block.is_some() {
            self.running_block = None;
            return;
        }
        let ok = self.finished_ok();
        self.wizard.go_back(ok);
    }

    /// Current plan produced from the user's choices.
    pub fn current_plan(&self) -> Plan {
        self.wizard.to_plan(
            &self.selection,
            self.detected.installed.as_ref(),
            self.destination.clone(),
            self.data_policy,
        )
    }

    /// Handles the primary button (`Next`, `Install`/`Apply`/`Repair`/`Uninstall`,
    /// `Check again`, or `Finish`/`Close`).
    ///
    /// Pass the list of running executables detected when `wizard.current == StepId::Confirm`
    /// (empty on earlier steps or when nothing is running).
    pub fn advance(&mut self, running_processes: Vec<String>) -> NextAction {
        if self.wizard.current == StepId::Finish {
            let launch = if self.finished_ok()
                && self.launch_on_finish
                && self.can_offer_launch()
                && let Some(spec_launch) = self.spec.launch.clone()
            {
                Some((self.destination.clone(), spec_launch))
            } else {
                None
            };
            return NextAction::CloseWindow { launch };
        }

        if self.wizard.current == StepId::Confirm && !running_processes.is_empty() {
            let was_blocked = self.running_block.is_some();
            self.running_block = Some(ActiveRunningBlock {
                processes: running_processes,
                still_open: was_blocked,
            });
            return NextAction::BlockedByRunning;
        }

        self.running_block = None;
        if self.wizard.advance() {
            self.reset_progress();
            NextAction::Execute(self.current_plan())
        } else {
            NextAction::Advanced
        }
    }

    /// Records the result of an automatic close attempt (`Close automatically`).
    ///
    /// When `remaining_processes` is empty, clears the block, moves into `Progress`,
    /// and returns the [`Plan`] to start immediately.
    pub fn finish_close_attempt(&mut self, remaining_processes: Vec<String>) -> Option<Plan> {
        if remaining_processes.is_empty() {
            self.running_block = None;
            if self.wizard.current == StepId::Confirm && self.wizard.advance() {
                self.reset_progress();
                return Some(self.current_plan());
            }
            None
        } else {
            self.running_block = Some(ActiveRunningBlock {
                processes: remaining_processes,
                still_open: true,
            });
            None
        }
    }

    fn reset_progress(&mut self) {
        self.finish = None;
        self.progress = LiveProgress::default();
    }

    /// Applies a [`ProgressEvent`] emitted by a backend during execution.
    pub fn apply_progress(&mut self, event: ProgressEvent, catalog: &dyn Catalog) {
        let is_uninstall = self.wizard.is_uninstall();
        match event {
            ProgressEvent::WaitingForElevation => {
                self.progress.detail = catalog.text(&Msg::WaitingForElevation);
                self.progress.fraction = None;
            }
            ProgressEvent::Stage(stage) => {
                self.progress.detail = catalog.text(&Msg::StageLabel {
                    stage,
                    app: &self.spec.app_name,
                });
                if self.progress.fraction.is_none() {
                    self.progress.fraction = Some(stage.fallback_fraction(is_uninstall));
                }
            }
            ProgressEvent::Progress(frac) => {
                self.progress.fraction = Some(frac.clamp(0.0, 1.0));
            }
            ProgressEvent::Error(_) => {}
        }
    }

    /// Sets custom progress text and fraction (for post-install app verification steps).
    pub fn set_progress_status(&mut self, detail: impl Into<String>, fraction: Option<f32>) {
        self.progress.detail = detail.into();
        self.progress.fraction = fraction.map(|f| f.clamp(0.0, 1.0));
    }

    /// Completes the `Progress` step and moves to `Finish`.
    pub fn complete(
        &mut self,
        result: ExecuteResult,
        data_outcomes: Vec<RemoveOutcome>,
        extra_detail: Option<String>,
    ) {
        self.finish = Some(FinishOutcome {
            result,
            data_outcomes,
            extra_detail,
        });
        self.wizard.current = StepId::Finish;
    }

    fn can_offer_launch(&self) -> bool {
        if self.wizard.is_uninstall() {
            return false;
        }
        let Some(launch) = &self.spec.launch else {
            return false;
        };
        launch
            .requires
            .as_deref()
            .is_none_or(|id| self.selection.contains(id))
    }

    /// Builds a [`ViewModel`] using the built-in catalog and built-in languages.
    pub fn view_model_builtin(&self, folders: &dyn FolderResolver) -> ViewModel {
        let langs = builtin_languages();
        self.view_model(builtin(&self.lang), &langs, folders)
    }

    /// Builds a complete [`ViewModel`] for the current state.
    pub fn view_model(
        &self,
        catalog: &dyn Catalog,
        languages: &[(Lang, &str)],
        folders: &dyn FolderResolver,
    ) -> ViewModel {
        let app = self.spec.app_name.as_str();
        let version = self.spec.version.as_str();
        let installed_ver = self
            .detected
            .installed
            .as_ref()
            .and_then(|s| s.version.as_deref())
            .unwrap_or(version);
        let action = self.wizard.action();
        let finished_ok = self.finished_ok();
        let blocking = self.wizard.current == StepId::Confirm && self.running_block.is_some();

        let sidebar_status = match (
            self.wizard.situation,
            self.detected
                .installed
                .as_ref()
                .and_then(|s| s.version.as_deref()),
        ) {
            (Situation::Maintenance | Situation::Reinstall, Some(v)) => {
                catalog.text(&Msg::SidebarInstalled { version: v })
            }
            (Situation::Upgrade | Situation::Downgrade, Some(v)) => {
                catalog.text(&Msg::SidebarVersionChange {
                    from: v,
                    to: version,
                })
            }
            _ => String::new(),
        };

        let steps = self.wizard.step_views(finished_ok, |step| match step {
            StepId::Welcome => catalog.text(&Msg::StepWelcome),
            StepId::Maintenance => catalog.text(&Msg::StepMaintenance),
            StepId::Components => catalog.text(&Msg::StepComponents),
            StepId::Custom(id) => self
                .spec
                .custom_step(id)
                .map(|s| s.label.get(&self.lang).to_string())
                .unwrap_or_else(|| id.clone()),
            StepId::Confirm => catalog.text(&Msg::StepConfirm),
            StepId::Progress => catalog.text(&Msg::StepRun(action)),
            StepId::Finish => catalog.text(&Msg::StepFinish),
        });

        let current_page = if blocking {
            PAGE_RUNNING.to_string()
        } else {
            self.wizard.current.page_id().to_string()
        };

        let (page_title, page_subtitle, primary_text, primary_destructive) = if blocking {
            (
                catalog.text(&Msg::RunningTitle { app }),
                String::new(),
                catalog.text(&Msg::RunningRecheck),
                false,
            )
        } else {
            match &self.wizard.current {
                StepId::Welcome => (
                    catalog.text(&Msg::WelcomeTitle {
                        situation: self.wizard.situation,
                        app,
                        version,
                        installed: installed_ver,
                    }),
                    self.spec.tagline.get(&self.lang).to_string(),
                    catalog.text(&Msg::Next),
                    false,
                ),
                StepId::Maintenance => (
                    catalog.text(&Msg::MaintenanceTitle { app }),
                    catalog.text(&Msg::MaintenanceSubtitle),
                    catalog.text(&Msg::Next),
                    false,
                ),
                StepId::Components => (
                    catalog.text(&Msg::ComponentsTitle),
                    catalog.text(&Msg::ComponentsSubtitle),
                    catalog.text(&Msg::Next),
                    false,
                ),
                StepId::Custom(id) => (
                    self.spec
                        .custom_step(id)
                        .map(|s| s.label.get(&self.lang).to_string())
                        .unwrap_or_else(|| id.clone()),
                    String::new(),
                    catalog.text(&Msg::Next),
                    false,
                ),
                StepId::Confirm => (
                    catalog.text(&Msg::ConfirmTitle(action)),
                    catalog.text(&Msg::ConfirmSubtitle {
                        uninstall: self.wizard.is_uninstall(),
                    }),
                    catalog.text(&Msg::ConfirmButton(action)),
                    action.is_destructive(),
                ),
                StepId::Progress => (
                    catalog.text(&Msg::StepRun(action)),
                    String::new(),
                    catalog.text(&Msg::Next),
                    false,
                ),
                StepId::Finish => (
                    catalog.text(&Msg::StepFinish),
                    String::new(),
                    if finished_ok {
                        catalog.text(&Msg::Finish)
                    } else {
                        catalog.text(&Msg::Close)
                    },
                    false,
                ),
            }
        };

        let welcome_body = match (self.wizard.situation, &self.spec.welcome_note) {
            (Situation::Fresh, Some(note)) => note.get(&self.lang).to_string(),
            _ => catalog.text(&Msg::WelcomeBody {
                situation: self.wizard.situation,
                app,
            }),
        };

        let license_detail = self.spec.license.detail.get(&self.lang);
        let license_value = if license_detail.is_empty() {
            self.spec.license.short.clone()
        } else {
            license_detail.to_string()
        };

        let component_groups = self.build_component_groups();
        let sep = catalog.text(&Msg::ListSeparator);
        let install_dir_display = self.destination.display().to_string();

        let confirm_summary_rows = self.build_summary_rows(
            catalog,
            action,
            app,
            version,
            installed_ver,
            &install_dir_display,
            &sep,
        );
        let (
            has_data_locations,
            show_remove_user_data,
            remove_data_desc,
            data_locations,
            confirm_notes,
        ) = self.build_confirm_data_and_notes(catalog, folders, &sep);

        let running = self.build_running_view(catalog, app, &sep);
        let (progress_detail, progress_percent_text, progress_value, progress_indeterminate) =
            self.build_progress_fields(catalog);
        let (finish_badge, finish_badge_variant, finish_title, finish_detail, finish_data_outcomes) =
            self.build_finish_fields(catalog, action, app, version, &sep);

        let (finish_launch_label, finish_launch_desc) = match &self.spec.launch {
            Some(l) => (
                l.label.get(&self.lang).to_string(),
                l.description.get(&self.lang).to_string(),
            ),
            None => (String::new(), String::new()),
        };

        let lang_options: Vec<LanguageOption> = languages
            .iter()
            .map(|(tag, label)| LanguageOption {
                id: tag.as_str().to_string(),
                label: (*label).to_string(),
            })
            .collect();
        let matched_lang_code = languages
            .iter()
            .find(|(tag, _)| *tag == self.lang)
            .or_else(|| {
                languages
                    .iter()
                    .find(|(tag, _)| tag.primary() == self.lang.primary())
            })
            .map(|(tag, _)| tag.as_str().to_string())
            .unwrap_or_else(|| self.lang.as_str().to_string());

        let has_user_owned_data = self
            .spec
            .user_data
            .as_ref()
            .is_some_and(|d| !d.user_owned().is_empty());

        ViewModel {
            window_title: catalog.text(&Msg::WindowTitle { app }),
            app_name: self.spec.app_name.clone(),
            version_badge: format!("v{version}"),
            sidebar_status,
            sidebar_footer: self.spec.license.short.clone(),
            steps,

            current_page,
            page_title,
            page_subtitle,
            cancel_text: catalog.text(&Msg::Cancel),
            back_text: catalog.text(&Msg::Back),
            primary_text,
            primary_destructive,
            can_go_back: blocking || self.wizard.can_go_back(finished_ok),
            show_cancel: self.wizard.current != StepId::Finish,
            is_busy: self.is_busy(),
            cancel_dialog_title: catalog.text(&Msg::CancelDialogTitle { app }),
            cancel_dialog_message: catalog.text(&Msg::CancelDialogMessage),
            cancel_dialog_confirm: catalog.text(&Msg::CancelDialogConfirm),
            cancel_dialog_keep: catalog.text(&Msg::CancelDialogKeep),

            show_language_picker: lang_options.len() > 1,
            language_label: catalog.text(&Msg::LanguageLabel),
            language_code: matched_lang_code,
            languages: lang_options,

            welcome_body,
            install_dir: install_dir_display,
            destination_editable: self.destination_editable(),
            browse_text: catalog.text(&Msg::Browse),
            install_folder_label: catalog.text(&Msg::InstallFolder),
            license_label: catalog.text(&Msg::License),
            license_value,

            show_maintenance_change: self.spec.has_change_steps(),
            maintenance_choice: self.wizard.maintenance.as_str().to_string(),
            maint_change_title: catalog.text(&Msg::MaintenanceChange),
            maint_change_desc: catalog.text(&Msg::MaintenanceChangeDesc { app }),
            maint_repair_title: catalog.text(&Msg::MaintenanceRepair),
            maint_repair_desc: catalog.text(&Msg::MaintenanceRepairDesc { app }),
            maint_uninstall_title: catalog.text(&Msg::MaintenanceUninstall { app }),
            maint_uninstall_desc: catalog.text(&Msg::MaintenanceUninstallDesc {
                app,
                has_data: has_user_owned_data,
            }),

            required_badge_text: catalog.text(&Msg::Required),
            component_groups,

            confirm_summary_rows,
            confirm_notes,
            has_data_locations,
            show_remove_user_data,
            remove_user_data: self.data_policy == DataPolicy::Purge,
            remove_data_label: catalog.text(&Msg::RemoveDataLabel),
            remove_data_desc,
            data_locations_label: catalog.text(&Msg::LabelWillDelete),
            data_locations,

            running,

            progress_heading: catalog.text(&Msg::ProgressHeading { action, app }),
            progress_detail,
            progress_percent_text,
            progress_value,
            progress_indeterminate,
            progress_wait_note: catalog.text(&Msg::ProgressWaitNote),

            finished_ok,
            finish_badge,
            finish_badge_variant,
            finish_title,
            finish_detail,
            data_results_label: catalog.text(&Msg::LabelDataResults),
            finish_data_outcomes,
            show_launch_option: finished_ok && self.can_offer_launch(),
            launch_on_finish: self.launch_on_finish,
            finish_launch_label,
            finish_launch_desc,
        }
    }

    fn map_component_row(&self, c: &Component) -> ComponentRowView {
        ComponentRowView {
            id: c.id.as_str().to_string(),
            label: c.label.get(&self.lang).to_string(),
            description: c.description.get(&self.lang).to_string(),
            required: c.is_required(),
            checked: self.selection.contains(c.id.as_str()),
        }
    }

    fn build_component_groups(&self) -> Vec<ComponentGroupView> {
        let mut groups = Vec::new();
        let ungrouped: Vec<ComponentRowView> = self
            .spec
            .components
            .components
            .iter()
            .filter(|c| c.group.is_none())
            .map(|c| self.map_component_row(c))
            .collect();
        if !ungrouped.is_empty() {
            groups.push(ComponentGroupView {
                id: String::new(),
                title: String::new(),
                description: String::new(),
                badge: String::new(),
                badge_accent: false,
                collapsible: false,
                expanded: true,
                items: ungrouped,
            });
        }

        for g in &self.spec.components.groups {
            let items: Vec<ComponentRowView> = self
                .spec
                .components
                .components
                .iter()
                .filter(|c| c.group.as_ref() == Some(&g.id))
                .map(|c| self.map_component_row(c))
                .collect();
            if items.is_empty() {
                continue;
            }
            let badge_accent = items.iter().any(|i| i.checked);
            groups.push(ComponentGroupView {
                id: g.id.as_str().to_string(),
                title: g.label.get(&self.lang).to_string(),
                description: g.description.get(&self.lang).to_string(),
                badge: g
                    .badge
                    .as_ref()
                    .map(|b| b.get(&self.lang).to_string())
                    .unwrap_or_default(),
                badge_accent,
                collapsible: true,
                expanded: !self.collapsed_groups.contains(g.id.as_str()),
                items,
            });
        }
        groups
    }

    #[allow(clippy::too_many_arguments)]
    fn build_summary_rows(
        &self,
        catalog: &dyn Catalog,
        action: Action,
        app: &str,
        version: &str,
        installed_ver: &str,
        install_dir: &str,
        sep: &str,
    ) -> Vec<SummaryRowView> {
        let mut rows = vec![
            SummaryRowView {
                label: catalog.text(&Msg::LabelAction),
                value: catalog.text(&Msg::ActionSummary {
                    action,
                    app,
                    version,
                    installed: installed_ver,
                }),
            },
            SummaryRowView {
                label: catalog.text(&Msg::InstallFolder),
                value: install_dir.to_string(),
            },
        ];

        if !self.wizard.is_uninstall() && action != Action::Repair {
            let selected: Vec<&str> = self
                .spec
                .components
                .components
                .iter()
                .filter(|c| self.selection.contains(c.id.as_str()))
                .map(|c| c.label.get(&self.lang))
                .collect();
            if !selected.is_empty() {
                rows.push(SummaryRowView {
                    label: catalog.text(&Msg::LabelComponents),
                    value: selected.join(sep),
                });
            }
        }

        if self.wizard.is_change()
            && let Some(installed) = &self.detected.installed
        {
            let removed: Vec<&str> = self
                .selection
                .removed_since(&installed.selection, &self.spec.components)
                .into_iter()
                .map(|c| c.label.get(&self.lang))
                .collect();
            if !removed.is_empty() {
                rows.push(SummaryRowView {
                    label: catalog.text(&Msg::LabelRemoving),
                    value: removed.join(sep),
                });
            }
        }
        rows
    }

    fn build_confirm_data_and_notes(
        &self,
        catalog: &dyn Catalog,
        folders: &dyn FolderResolver,
        sep: &str,
    ) -> (bool, bool, String, Vec<DataLocationRowView>, Vec<String>) {
        let uninstall = self.wizard.is_uninstall();
        let mut notes = vec![catalog.text(&Msg::ElevationNote { uninstall })];

        if !uninstall {
            for note in &self.spec.install_notes {
                let t = note.get(&self.lang);
                if !t.is_empty() {
                    notes.push(t.to_string());
                }
            }
            for comp in &self.spec.components.components {
                if self.selection.contains(comp.id.as_str())
                    && let Some(note) = &comp.confirm_note
                {
                    let t = note.get(&self.lang);
                    if !t.is_empty() {
                        notes.push(t.to_string());
                    }
                }
            }
            return (false, false, String::new(), Vec::new(), notes);
        }

        for note in &self.spec.uninstall_notes {
            let t = note.get(&self.lang);
            if !t.is_empty() {
                notes.push(t.to_string());
            }
        }

        let Some(data) = &self.spec.user_data else {
            return (false, false, String::new(), Vec::new(), notes);
        };
        if data.locations.is_empty() {
            return (false, false, String::new(), Vec::new(), notes);
        }

        let user_owned = data.user_owned();
        let has_cache = data.locations.iter().any(|l| l.role.is_disposable());
        let show_toggle = !user_owned.is_empty();
        let summaries: Vec<&str> = user_owned
            .iter()
            .map(|l| l.summary.get(&self.lang))
            .collect();
        let remove_desc = if show_toggle {
            catalog.text(&Msg::RemoveDataDesc {
                summary: &summaries.join(sep),
            })
        } else {
            String::new()
        };

        let delete_badge = catalog.text(&Msg::BadgeDelete);
        let keep_badge = catalog.text(&Msg::BadgeKeep);
        let locations: Vec<DataLocationRowView> = data
            .locations
            .iter()
            .map(|loc| {
                let resolved = folders
                    .resolve(loc.root)
                    .map(|root| root.join(&loc.path))
                    .unwrap_or_else(|| loc.path.clone());
                let will_delete = self.data_policy == DataPolicy::Purge || loc.role.is_disposable();
                DataLocationRowView {
                    path: resolved.display().to_string(),
                    summary: loc.summary.get(&self.lang).to_string(),
                    will_delete,
                    badge: if will_delete {
                        delete_badge.clone()
                    } else {
                        keep_badge.clone()
                    },
                }
            })
            .collect();

        if show_toggle {
            notes.push(if self.data_policy == DataPolicy::Purge {
                catalog.text(&Msg::DataRemovedNote)
            } else {
                catalog.text(&Msg::DataKeptNote)
            });
            if has_cache {
                notes.push(catalog.text(&Msg::CacheRemovedNote));
            }
        } else if has_cache {
            notes.push(catalog.text(&Msg::CacheRemovedNote));
        }

        (true, show_toggle, remove_desc, locations, notes)
    }

    fn build_running_view(&self, catalog: &dyn Catalog, app: &str, sep: &str) -> RunningBlockView {
        let Some(block) = &self.running_block else {
            return RunningBlockView::default();
        };
        let exes = block.processes.join(sep);
        RunningBlockView {
            active: true,
            body: catalog.text(&Msg::RunningBody { app, exes: &exes }),
            processes: block.processes.clone(),
            can_close_automatically: self.can_close_running,
            still_open: block.still_open,
            still_open_note: catalog.text(&Msg::RunningStillOpen),
            close_text: catalog.text(&Msg::RunningCloseAutomatically),
            recheck_text: catalog.text(&Msg::RunningRecheck),
        }
    }

    fn build_progress_fields(&self, catalog: &dyn Catalog) -> (String, String, f32, bool) {
        let detail = if self.progress.detail.is_empty() {
            catalog.text(&Msg::WaitingForElevation)
        } else {
            self.progress.detail.clone()
        };
        match self.progress.fraction {
            Some(frac) => {
                let clamped = frac.clamp(0.0, 1.0);
                let pct = format!("{}%", (clamped * 100.0).round() as u32);
                (detail, pct, clamped, false)
            }
            None => (detail, String::new(), 0.0, true),
        }
    }

    fn build_finish_fields(
        &self,
        catalog: &dyn Catalog,
        action: Action,
        app: &str,
        version: &str,
        sep: &str,
    ) -> (String, String, String, String, Vec<DataOutcomeRowView>) {
        let Some(fin) = &self.finish else {
            return (
                catalog.text(&Msg::BadgeDone),
                "success".into(),
                String::new(),
                String::new(),
                Vec::new(),
            );
        };

        let outcomes: Vec<DataOutcomeRowView> = fin
            .data_outcomes
            .iter()
            .map(|o| match &o.status {
                RemoveStatus::Removed => DataOutcomeRowView {
                    path: o.path.display().to_string(),
                    badge: catalog.text(&Msg::BadgeRemoved),
                    badge_variant: "success".into(),
                    error: String::new(),
                },
                RemoveStatus::Absent => DataOutcomeRowView {
                    path: o.path.display().to_string(),
                    badge: catalog.text(&Msg::BadgeAbsent),
                    badge_variant: "neutral".into(),
                    error: String::new(),
                },
                RemoveStatus::Failed(reason) => DataOutcomeRowView {
                    path: o.path.display().to_string(),
                    badge: catalog.text(&Msg::BadgeFailed),
                    badge_variant: "destructive".into(),
                    error: reason.clone(),
                },
            })
            .collect();

        match &fin.result {
            ExecuteResult::Succeeded | ExecuteResult::SucceededRebootRequired => {
                let title = catalog.text(&Msg::DoneTitle {
                    action,
                    app,
                    version,
                });
                let mut details = Vec::new();
                if self.wizard.is_uninstall() && self.spec.user_data.is_some() {
                    let failures: Vec<String> = fin
                        .data_outcomes
                        .iter()
                        .filter_map(|o| match &o.status {
                            RemoveStatus::Failed(err) => {
                                Some(format!("{} ({err})", o.path.display()))
                            }
                            _ => None,
                        })
                        .collect();
                    if !failures.is_empty() {
                        details.push(catalog.text(&Msg::DataRemoveFailed {
                            detail: &failures.join(sep),
                        }));
                    } else if !self
                        .spec
                        .user_data
                        .as_ref()
                        .is_none_or(|d| d.user_owned().is_empty())
                    {
                        details.push(if self.data_policy == DataPolicy::Purge {
                            catalog.text(&Msg::DataRemovedDetail)
                        } else {
                            catalog.text(&Msg::DataKeptDetail)
                        });
                    }
                }
                if let Some(extra) = &fin.extra_detail
                    && !extra.is_empty()
                {
                    details.push(extra.clone());
                }
                if fin.result.needs_reboot() {
                    details.push(catalog.text(&Msg::RebootRequired));
                }
                (
                    catalog.text(&Msg::BadgeDone),
                    "success".into(),
                    title,
                    details.join(" "),
                    outcomes,
                )
            }
            ExecuteResult::Cancelled => (
                catalog.text(&Msg::BadgeCancelled),
                "neutral".into(),
                catalog.text(&Msg::CancelledTitle),
                catalog.text(&Msg::CancelledDetail),
                outcomes,
            ),
            ExecuteResult::Failed { code, detail } => (
                catalog.text(&Msg::BadgeFailed),
                "destructive".into(),
                catalog.text(&Msg::FailedTitle { code: *code }),
                detail.clone().unwrap_or_default(),
                outcomes,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{Component, Group};
    use crate::data::{DataLocation, DataRole, FixedFolders, KnownFolder, UserData};
    use crate::lang::Text;
    use crate::spec::{Destination, License};
    use crate::stage::Stage;

    fn sample_spec() -> InstallerSpec {
        let mut spec = InstallerSpec::new(
            "Nitium",
            "1.2.0",
            Destination::Editable {
                default: PathBuf::from(r"C:\Program Files\Nitium"),
            },
        );
        spec.license = License {
            short: "GPL-3.0-or-later".into(),
            detail: Text::en_ja("GNU GPL v3 or later", "GNU GPL v3 以降"),
        };
        spec.tagline = Text::en_ja("A fast desktop browser.", "高速デスクトップブラウザー");
        spec.components.components = vec![
            Component::required("core", Text::en_ja("Core", "コア")),
            Component::optional(
                "browser",
                Text::en_ja("Browser integration", "ブラウザー統合"),
                true,
            )
            .noting(Text::en_ja(
                "Registers http/https and HTML associations.",
                "http/https と HTML 関連付けを登録します。",
            )),
            Component::optional("net", Text::en("Network"), false).in_group("lan"),
            Component::optional("clip", Text::en("Clipboard"), false)
                .requiring("net")
                .in_group("lan"),
        ];
        spec.components.groups =
            vec![Group::new("lan", Text::en("LAN")).badged(Text::en("Optional"))];
        spec.user_data = Some(UserData::new(vec![
            DataLocation::new(
                KnownFolder::Roaming,
                "origiri/nitium",
                DataRole::Settings,
                Text::en_ja("settings and bookmarks", "設定とブックマーク"),
            ),
            DataLocation::new(
                KnownFolder::Local,
                "origiri/nitium",
                DataRole::Cache,
                Text::en_ja("browser cache", "キャッシュ"),
            ),
        ]));
        spec.launch = Some(Launch {
            exe_name: "nitium.exe".into(),
            requires: Some("browser".into()),
            label: Text::en("Launch Nitium"),
            description: Text::en("Start after setup closes"),
        });
        spec.validate().unwrap();
        spec
    }

    fn sample_folders() -> FixedFolders {
        FixedFolders {
            roaming: Some(PathBuf::from("/roaming")),
            local: Some(PathBuf::from("/local")),
            documents: None,
        }
    }

    #[test]
    fn fresh_session_cascades_components_and_folds_groups() {
        let mut session = Session::new(sample_spec(), Detected::fresh(), Lang::en());
        let folders = sample_folders();

        let vm = session.view_model_builtin(&folders);
        assert_eq!(vm.current_page, "welcome");
        assert!(vm.destination_editable);
        assert_eq!(vm.component_groups.len(), 2);
        assert!(!vm.component_groups[1].badge_accent);

        session.set_destination("/opt/nitium");
        session.toggle_component("clip", true);
        session.set_group_expanded("lan", false);

        let vm = session.view_model_builtin(&folders);
        assert_eq!(vm.install_dir, "/opt/nitium");
        assert!(
            vm.component_groups[1].badge_accent,
            "enabling clip turns on net and highlights the group badge"
        );
        assert!(!vm.component_groups[1].expanded);
        assert!(vm.component_groups[1].items.iter().all(|i| i.checked));
        assert!(
            vm.confirm_notes.iter().any(|n| n.contains("http/https")),
            "selected component note reaches confirm notes"
        );
    }

    #[test]
    fn running_guard_blocks_confirm_and_resumes_when_closed() {
        let mut session =
            Session::new(sample_spec(), Detected::fresh(), Lang::ja()).with_auto_close(true);
        let folders = sample_folders();

        // Welcome -> Components -> Confirm
        assert_eq!(session.advance(vec![]), NextAction::Advanced);
        assert_eq!(session.advance(vec![]), NextAction::Advanced);
        assert_eq!(session.wizard().current, StepId::Confirm);

        // First attempt blocked by running nitium.exe
        assert_eq!(
            session.advance(vec!["nitium.exe".into()]),
            NextAction::BlockedByRunning
        );
        let vm = session.view_model_builtin(&folders);
        assert_eq!(vm.current_page, PAGE_RUNNING);
        assert!(vm.running.active && vm.running.can_close_automatically && !vm.running.still_open);
        assert!(vm.can_go_back);

        // Automatic close fails once -> still_open becomes true
        assert_eq!(
            session.finish_close_attempt(vec!["nitium.exe".into()]),
            None
        );
        assert!(session.view_model_builtin(&folders).running.still_open);

        // Automatic close succeeds -> moves directly into Progress and returns Plan
        let plan = session.finish_close_attempt(vec![]).expect("plan");
        assert!(matches!(plan, Plan::Install { .. }));
        assert_eq!(session.wizard().current, StepId::Progress);
        assert!(session.is_busy());

        session.apply_progress(ProgressEvent::Stage(Stage::Copy), builtin(&Lang::ja()));
        session.apply_progress(ProgressEvent::Progress(0.64), builtin(&Lang::ja()));
        let vm = session.view_model_builtin(&folders);
        assert_eq!(vm.progress_percent_text, "64%");
        assert!(!vm.progress_indeterminate);

        session.complete(ExecuteResult::Succeeded, vec![], None);
        let vm = session.view_model_builtin(&folders);
        assert_eq!(vm.current_page, "finish");
        assert!(vm.finished_ok && vm.show_launch_option);

        match session.advance(vec![]) {
            NextAction::CloseWindow {
                launch: Some((_, l)),
            } => {
                assert_eq!(l.exe_name, "nitium.exe");
            }
            other => panic!("expected CloseWindow with launch, got {other:?}"),
        }
    }

    #[test]
    fn uninstall_lists_locations_and_surfaces_removal_failures() {
        let spec = sample_spec();
        let installed = ProductState {
            version: Some("1.2.0".into()),
            product_code: Some("{CODE}".into()),
            install_dir: PathBuf::from(r"C:\Program Files\Nitium"),
            selection: Selection::defaults(&spec.components),
        };
        let mut session = Session::new(
            spec,
            Detected {
                installed: Some(installed),
                same_package: true,
            },
            Lang::en(),
        );
        let folders = sample_folders();

        assert!(!session.destination_editable());
        session.set_maintenance(MaintenanceChoice::Uninstall);
        assert_eq!(session.advance(vec![]), NextAction::Advanced);

        // Default policy is Keep: Roaming kept, Local cache deleted.
        let vm = session.view_model_builtin(&folders);
        assert!(vm.has_data_locations && vm.show_remove_user_data && !vm.remove_user_data);
        assert_eq!(vm.data_locations.len(), 2);
        assert!(!vm.data_locations[0].will_delete);
        assert!(vm.data_locations[1].will_delete);

        // Toggle Purge: both locations marked for deletion.
        session.set_remove_user_data(true);
        let vm = session.view_model_builtin(&folders);
        assert!(vm.data_locations.iter().all(|l| l.will_delete));

        assert_eq!(
            session.advance(vec![]),
            NextAction::Execute(Plan::Uninstall {
                data: DataPolicy::Purge
            })
        );

        session.complete(
            ExecuteResult::Succeeded,
            vec![
                RemoveOutcome {
                    path: PathBuf::from("/roaming/origiri/nitium"),
                    status: RemoveStatus::Failed("permission denied".into()),
                },
                RemoveOutcome {
                    path: PathBuf::from("/local/origiri/nitium"),
                    status: RemoveStatus::Removed,
                },
            ],
            None,
        );
        let vm = session.view_model_builtin(&folders);
        assert!(vm.finished_ok);
        assert!(!vm.show_launch_option);
        assert_eq!(vm.finish_data_outcomes.len(), 2);
        assert_eq!(vm.finish_data_outcomes[0].badge_variant, "destructive");
        assert!(vm.finish_detail.contains("permission denied"));
    }
}
