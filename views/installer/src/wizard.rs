//! Headless wizard state machine, version comparison, and dynamic step list.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::msi::InstallOperation;
use crate::spec::ComponentSpec;

/// Discrete screens of the installer wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepId {
    Welcome,
    Maintenance,
    Components,
    Confirm,
    Progress,
    Finish,
}

impl StepId {
    pub const fn as_page_id(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Maintenance => "maintenance",
            Self::Components => "components",
            Self::Confirm => "confirm",
            Self::Progress => "progress",
            Self::Finish => "finish",
        }
    }
}

/// Visual role of a step entry in `StepIndicator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    Normal,
    Action,
    Destructive,
    Finish,
}

impl StepKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Action => "action",
            Self::Destructive => "destructive",
            Self::Finish => "finish",
        }
    }
}

/// Visual state of a step entry in `StepIndicator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepVisualState {
    Pending,
    Active,
    Done,
    Error,
}

impl StepVisualState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Done => "done",
            Self::Error => "error",
        }
    }
}

/// Slint-agnostic view model matching `@origiri/widgets/step_indicator.slint`'s `StepItem`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepViewModel {
    pub step: StepId,
    pub number: String,
    pub label: String,
    pub kind: StepKind,
    pub state: StepVisualState,
    pub is_first: bool,
    pub has_next: bool,
    pub prev_connector_done: bool,
    pub connector_done: bool,
}

/// Action chosen on the Maintenance screen when the same package is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaintenanceChoice {
    #[default]
    Change,
    Repair,
    Uninstall,
}

impl MaintenanceChoice {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Repair => "repair",
            Self::Uninstall => "uninstall",
        }
    }

    pub fn from_str_id(s: &str) -> Self {
        match s {
            "repair" => Self::Repair,
            "uninstall" => Self::Uninstall,
            _ => Self::Change,
        }
    }
}

/// Selected component IDs keyed by [`ComponentSpec::id`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeatureSelection {
    selected: BTreeSet<String>,
}

impl FeatureSelection {
    /// Creates the default selection from `components` (all required + default-enabled).
    pub fn from_defaults(components: &[ComponentSpec]) -> Self {
        let selected = components
            .iter()
            .filter(|c| c.required || c.default_enabled)
            .map(|c| c.id.clone())
            .collect();
        Self { selected }
    }

    /// Creates a selection from an explicit list of component IDs, always
    /// including every required component.
    pub fn from_ids<'a>(
        ids: impl IntoIterator<Item = &'a str>,
        components: &[ComponentSpec],
    ) -> Self {
        let mut selected: BTreeSet<String> = ids.into_iter().map(str::to_string).collect();
        for c in components {
            if c.required {
                selected.insert(c.id.clone());
            }
        }
        Self { selected }
    }

    /// Detects which components exist inside `install_dir` via each component's
    /// `probe_binary` (required components are always marked selected).
    pub fn detect_from_dir(install_dir: &Path, components: &[ComponentSpec]) -> Self {
        let mut selected = BTreeSet::new();
        for c in components {
            if c.required {
                selected.insert(c.id.clone());
            } else if let Some(bin) = c.probe_binary.as_deref()
                && install_dir.join(bin).is_file()
            {
                selected.insert(c.id.clone());
            }
        }
        Self { selected }
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.contains(id)
    }

    /// Updates a component's selection state. Required components stay selected.
    pub fn set(&mut self, id: &str, enabled: bool, components: &[ComponentSpec]) {
        if let Some(comp) = components.iter().find(|c| c.id == id) {
            if comp.required || enabled {
                self.selected.insert(comp.id.clone());
            } else {
                self.selected.remove(&comp.id);
            }
        }
    }

    /// Returns the comma-separated MSI `ADDLOCAL` feature list in spec order.
    pub fn addlocal_csv(&self, components: &[ComponentSpec]) -> String {
        components
            .iter()
            .filter(|c| c.required || self.selected.contains(&c.id))
            .map(|c| c.msi_feature.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Returns features present in `previously_installed` that are unchecked in
    /// `self`, formatted for MSI's `REMOVE` property.
    pub fn removed_csv(
        &self,
        previously_installed: &Self,
        components: &[ComponentSpec],
    ) -> Option<String> {
        let removed: Vec<&str> = components
            .iter()
            .filter(|c| !c.required)
            .filter(|c| previously_installed.is_selected(&c.id) && !self.is_selected(&c.id))
            .map(|c| c.msi_feature.as_str())
            .collect();
        if removed.is_empty() {
            None
        } else {
            Some(removed.join(","))
        }
    }

    /// Returns IDs of non-required components removed relative to `previously_installed`.
    pub fn removed_components<'a>(
        &self,
        previously_installed: &Self,
        components: &'a [ComponentSpec],
    ) -> Vec<&'a ComponentSpec> {
        components
            .iter()
            .filter(|c| !c.required)
            .filter(|c| previously_installed.is_selected(&c.id) && !self.is_selected(&c.id))
            .collect()
    }
}

/// Snapshot of an existing installation on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledState {
    pub version: Option<String>,
    pub product_code: Option<String>,
    pub install_dir: PathBuf,
    pub features: FeatureSelection,
}

/// Relationship between the bundled version and any existing installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    FreshInstall,
    SameVersion,
    Upgrade,
    Downgrade,
}

impl InstallMode {
    pub fn detect(installed: Option<&InstalledState>, bundled_version: &str) -> Self {
        let Some(state) = installed else {
            return Self::FreshInstall;
        };
        let Some(installed_ver) = state.version.as_deref() else {
            return Self::SameVersion;
        };
        match compare_versions(installed_ver, bundled_version) {
            Ordering::Less => Self::Upgrade,
            Ordering::Equal => Self::SameVersion,
            Ordering::Greater => Self::Downgrade,
        }
    }
}

/// Compares dotted numeric versions (`0.1.0`, `0.2.10`, `v1.2.3`, etc.).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['.', '-'])
            .map_while(|part| part.parse::<u64>().ok())
            .collect()
    };
    let va = parse(a);
    let vb = parse(b);
    let len = va.len().max(vb.len());
    for i in 0..len {
        let lhs = va.get(i).copied().unwrap_or(0);
        let rhs = vb.get(i).copied().unwrap_or(0);
        match lhs.cmp(&rhs) {
            Ordering::Equal => {}
            ord => return ord,
        }
    }
    Ordering::Equal
}

/// Complete wizard navigation state.
#[derive(Debug, Clone)]
pub struct WizardState {
    pub mode: InstallMode,
    pub same_package: bool,
    pub has_optional_components: bool,
    pub maintenance: MaintenanceChoice,
    pub current: StepId,
}

impl WizardState {
    pub fn new(mode: InstallMode, same_package: bool, has_optional_components: bool) -> Self {
        let initial_step = if mode == InstallMode::SameVersion && same_package {
            StepId::Maintenance
        } else {
            StepId::Welcome
        };
        let default_maint = if has_optional_components {
            MaintenanceChoice::Change
        } else {
            MaintenanceChoice::Repair
        };
        Self {
            mode,
            same_package,
            has_optional_components,
            maintenance: default_maint,
            current: initial_step,
        }
    }

    /// Returns the ordered step list for the current mode and maintenance choice.
    /// Changing `maintenance` on Step 1 immediately updates the sidebar steps.
    pub fn steps(&self) -> Vec<StepId> {
        if self.mode == InstallMode::SameVersion && self.same_package {
            match self.maintenance {
                MaintenanceChoice::Change if self.has_optional_components => vec![
                    StepId::Maintenance,
                    StepId::Components,
                    StepId::Confirm,
                    StepId::Progress,
                    StepId::Finish,
                ],
                _ => vec![
                    StepId::Maintenance,
                    StepId::Confirm,
                    StepId::Progress,
                    StepId::Finish,
                ],
            }
        } else if self.has_optional_components {
            vec![
                StepId::Welcome,
                StepId::Components,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish,
            ]
        } else {
            vec![
                StepId::Welcome,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish,
            ]
        }
    }

    /// Zero-based index of `self.current` inside `self.steps()`.
    pub fn current_index(&self) -> usize {
        self.steps()
            .iter()
            .position(|&s| s == self.current)
            .unwrap_or(0)
    }

    pub fn can_go_back(&self, finished_ok: bool) -> bool {
        match self.current {
            StepId::Welcome | StepId::Maintenance | StepId::Progress => false,
            StepId::Components | StepId::Confirm => true,
            StepId::Finish => !finished_ok,
        }
    }

    /// Advances to the next step before `Progress`. Returns `true` if the next
    /// step is `Progress` (caller should start the installer backend).
    pub fn advance(&mut self) -> bool {
        let steps = self.steps();
        let idx = self.current_index();
        if let Some(&next) = steps.get(idx + 1) {
            self.current = next;
            return next == StepId::Progress;
        }
        false
    }

    /// Moves one step backward (from `Finish` on error, returns to `Confirm`).
    pub fn go_back(&mut self, finished_ok: bool) {
        if !self.can_go_back(finished_ok) {
            return;
        }
        if self.current == StepId::Finish {
            self.current = StepId::Confirm;
            return;
        }
        let steps = self.steps();
        let idx = self.current_index();
        if idx > 0 {
            self.current = steps[idx - 1];
        }
    }

    pub fn is_uninstall(&self) -> bool {
        self.mode == InstallMode::SameVersion
            && self.same_package
            && self.maintenance == MaintenanceChoice::Uninstall
    }

    pub fn is_change_flow(&self) -> bool {
        self.mode == InstallMode::SameVersion
            && self.same_package
            && self.has_optional_components
            && self.maintenance == MaintenanceChoice::Change
    }

    /// Builds [`StepViewModel`] entries ready to bind to `StepIndicator`.
    pub fn step_view_models(
        &self,
        finished_ok: bool,
        mut label_for: impl FnMut(StepId) -> String,
    ) -> Vec<StepViewModel> {
        let steps = self.steps();
        let active_idx = self.current_index();
        let last_idx = steps.len().saturating_sub(1);
        let is_uninstall = self.is_uninstall();
        let failed = self.current == StepId::Finish && !finished_ok;

        let step_state = |idx: usize, step: StepId| -> StepVisualState {
            if self.current == StepId::Finish {
                if step == StepId::Finish {
                    if finished_ok {
                        StepVisualState::Done
                    } else {
                        StepVisualState::Error
                    }
                } else if !finished_ok && step == StepId::Progress {
                    StepVisualState::Error
                } else {
                    StepVisualState::Done
                }
            } else if idx < active_idx {
                StepVisualState::Done
            } else if idx == active_idx {
                StepVisualState::Active
            } else {
                StepVisualState::Pending
            }
        };

        let connector_done = |idx: usize| -> bool {
            if self.current == StepId::Finish {
                if failed {
                    idx < last_idx.saturating_sub(1)
                } else {
                    true
                }
            } else {
                idx < active_idx
            }
        };

        steps
            .iter()
            .enumerate()
            .map(|(idx, &step)| {
                let kind = match step {
                    StepId::Progress => {
                        if is_uninstall {
                            StepKind::Destructive
                        } else {
                            StepKind::Action
                        }
                    }
                    StepId::Finish => StepKind::Finish,
                    _ => StepKind::Normal,
                };
                StepViewModel {
                    step,
                    number: (idx + 1).to_string(),
                    label: label_for(step),
                    kind,
                    state: step_state(idx, step),
                    is_first: idx == 0,
                    has_next: idx < last_idx,
                    prev_connector_done: idx > 0 && connector_done(idx - 1),
                    connector_done: idx < last_idx && connector_done(idx),
                }
            })
            .collect()
    }

    /// Builds the [`InstallOperation`] corresponding to the current wizard path.
    pub fn to_operation(
        &self,
        selection: &FeatureSelection,
        installed: Option<&InstalledState>,
        components: &[ComponentSpec],
    ) -> InstallOperation {
        if self.mode == InstallMode::SameVersion && self.same_package {
            match self.maintenance {
                MaintenanceChoice::Change if self.has_optional_components => {
                    let prev = installed
                        .map(|s| s.features.clone())
                        .unwrap_or_else(|| FeatureSelection::from_defaults(components));
                    if &prev == selection {
                        InstallOperation::Repair
                    } else {
                        InstallOperation::Modify {
                            addlocal: selection.addlocal_csv(components),
                            remove: selection.removed_csv(&prev, components),
                        }
                    }
                }
                MaintenanceChoice::Change | MaintenanceChoice::Repair => InstallOperation::Repair,
                MaintenanceChoice::Uninstall => InstallOperation::Uninstall {
                    product_code: installed.and_then(|s| s.product_code.clone()),
                },
            }
        } else {
            InstallOperation::InstallOrUpgrade {
                addlocal: selection.addlocal_csv(components),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::LocalizedText;

    fn sample_components() -> Vec<ComponentSpec> {
        vec![
            ComponentSpec::required(
                "core",
                "Core",
                LocalizedText::new("Core", "コア"),
                LocalizedText::new("Core daemon", "コアデーモン"),
            ),
            ComponentSpec::optional(
                "gui",
                "Gui",
                true,
                LocalizedText::new("GUI", "GUI"),
                LocalizedText::new("Settings UI", "設定画面"),
            ),
            ComponentSpec::optional(
                "extra",
                "Extra",
                false,
                LocalizedText::new("Extra", "追加機能"),
                LocalizedText::new("Optional module", "オプション"),
            ),
        ]
    }

    #[test]
    fn fresh_install_walks_five_linear_steps() {
        let mut w = WizardState::new(InstallMode::FreshInstall, false, true);
        assert_eq!(w.current, StepId::Welcome);
        assert_eq!(
            w.steps(),
            vec![
                StepId::Welcome,
                StepId::Components,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish
            ]
        );
        assert!(!w.can_go_back(false));

        assert!(!w.advance());
        assert_eq!(w.current, StepId::Components);
        assert!(w.can_go_back(false));

        assert!(!w.advance());
        assert_eq!(w.current, StepId::Confirm);

        assert!(w.advance());
        assert_eq!(w.current, StepId::Progress);
        assert!(!w.can_go_back(false));
    }

    #[test]
    fn single_component_app_skips_components_step() {
        let w = WizardState::new(InstallMode::FreshInstall, false, false);
        assert_eq!(
            w.steps(),
            vec![
                StepId::Welcome,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish
            ]
        );
        let wm = WizardState::new(InstallMode::SameVersion, true, false);
        assert_eq!(wm.maintenance, MaintenanceChoice::Repair);
        assert!(!wm.steps().contains(&StepId::Components));
    }

    #[test]
    fn maintenance_sidebar_changes_dynamically_with_choice() {
        let mut w = WizardState::new(InstallMode::SameVersion, true, true);
        assert_eq!(w.current, StepId::Maintenance);

        w.maintenance = MaintenanceChoice::Change;
        assert_eq!(w.steps().len(), 5);
        assert!(w.steps().contains(&StepId::Components));

        w.maintenance = MaintenanceChoice::Repair;
        assert_eq!(w.steps().len(), 4);
        assert!(!w.steps().contains(&StepId::Components));

        w.maintenance = MaintenanceChoice::Uninstall;
        assert_eq!(w.steps().len(), 4);
        assert!(w.is_uninstall());

        assert!(!w.advance());
        assert_eq!(w.current, StepId::Confirm);
        w.go_back(false);
        assert_eq!(w.current, StepId::Maintenance);
    }

    #[test]
    fn error_on_finish_allows_back_to_confirm_while_success_does_not() {
        let mut w = WizardState::new(InstallMode::FreshInstall, false, true);
        w.current = StepId::Finish;
        assert!(!w.can_go_back(true));
        assert!(w.can_go_back(false));

        w.go_back(false);
        assert_eq!(w.current, StepId::Confirm);
    }

    #[test]
    fn feature_selection_computes_addlocal_and_removed_csv() {
        let comps = sample_components();
        let prev = FeatureSelection::from_ids(["gui"], &comps);
        assert_eq!(prev.addlocal_csv(&comps), "Core,Gui");

        let mut next = prev.clone();
        next.set("core", false, &comps); // required cannot be cleared
        next.set("gui", false, &comps);
        next.set("extra", true, &comps);
        assert!(next.is_selected("core"));
        assert_eq!(next.addlocal_csv(&comps), "Core,Extra");
        assert_eq!(next.removed_csv(&prev, &comps).as_deref(), Some("Gui"));
    }

    #[test]
    fn version_comparison_handles_multi_digit_segments() {
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("0.10.0", "0.2.0"), Ordering::Greater);
        assert_eq!(compare_versions("v0.1.2", "0.1.10"), Ordering::Less);
    }
}
