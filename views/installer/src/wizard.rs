//! Headless wizard state machine, version comparison, and dynamic step list.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::msi::InstallOperation;
use crate::spec::{CustomStepSpec, FeatureSpec};

/// Discrete screens of the installer wizard.
///
/// Built-in screens cover the universal installer lifecycle (`Welcome` or
/// `Maintenance` -> optional `Custom` steps -> `Confirm` -> `Progress` ->
/// `Finish`). Applications may insert zero, one, or many [`StepId::Custom`]
/// steps without modifying `origiri-installer`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StepId {
    Welcome,
    Maintenance,
    Custom(String),
    Confirm,
    Progress,
    Finish,
}

impl StepId {
    pub fn as_page_id(&self) -> &str {
        match self {
            Self::Welcome => "welcome",
            Self::Maintenance => "maintenance",
            Self::Custom(id) => id.as_str(),
            Self::Confirm => "confirm",
            Self::Progress => "progress",
            Self::Finish => "finish",
        }
    }

    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(_))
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

/// Selected backend feature IDs keyed by [`FeatureSpec::id`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeatureSelection {
    selected: BTreeSet<String>,
}

impl FeatureSelection {
    /// Creates the default selection from `features` (all required + default-enabled).
    pub fn from_defaults(features: &[FeatureSpec]) -> Self {
        let selected = features
            .iter()
            .filter(|f| f.required || f.default_enabled)
            .map(|f| f.id.clone())
            .collect();
        Self { selected }
    }

    /// Creates a selection from an explicit list of feature IDs, always
    /// including every required feature.
    pub fn from_ids<'a>(
        ids: impl IntoIterator<Item = &'a str>,
        features: &[FeatureSpec],
    ) -> Self {
        let mut selected: BTreeSet<String> = ids.into_iter().map(str::to_string).collect();
        for f in features {
            if f.required {
                selected.insert(f.id.clone());
            }
        }
        Self { selected }
    }

    /// Detects which features exist inside `install_dir` via each feature's
    /// `probe_binary` (required features are always marked selected).
    pub fn detect_from_dir(install_dir: &Path, features: &[FeatureSpec]) -> Self {
        let mut selected = BTreeSet::new();
        for f in features {
            if f.required {
                selected.insert(f.id.clone());
            } else if let Some(bin) = f.probe_binary.as_deref()
                && install_dir.join(bin).is_file()
            {
                selected.insert(f.id.clone());
            }
        }
        Self { selected }
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.contains(id)
    }

    /// Updates a feature's selection state. Required features stay selected.
    pub fn set(&mut self, id: &str, enabled: bool, features: &[FeatureSpec]) {
        if let Some(feat) = features.iter().find(|f| f.id == id) {
            if feat.required || enabled {
                self.selected.insert(feat.id.clone());
            } else {
                self.selected.remove(&feat.id);
            }
        }
    }

    /// Returns the comma-separated MSI `ADDLOCAL` feature list in spec order
    /// (or `"ALL"` when `features` is empty).
    pub fn addlocal_csv(&self, features: &[FeatureSpec]) -> String {
        if features.is_empty() {
            return "ALL".to_string();
        }
        features
            .iter()
            .filter(|f| f.required || self.selected.contains(&f.id))
            .map(|f| f.msi_feature.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Returns features present in `previously_installed` that are unchecked in
    /// `self`, formatted for MSI's `REMOVE` property.
    pub fn removed_csv(
        &self,
        previously_installed: &Self,
        features: &[FeatureSpec],
    ) -> Option<String> {
        let removed: Vec<&str> = features
            .iter()
            .filter(|f| !f.required)
            .filter(|f| previously_installed.is_selected(&f.id) && !self.is_selected(&f.id))
            .map(|f| f.msi_feature.as_str())
            .collect();
        if removed.is_empty() {
            None
        } else {
            Some(removed.join(","))
        }
    }

    /// Returns non-required features removed relative to `previously_installed`.
    pub fn removed_features<'a>(
        &self,
        previously_installed: &Self,
        features: &'a [FeatureSpec],
    ) -> Vec<&'a FeatureSpec> {
        features
            .iter()
            .filter(|f| !f.required)
            .filter(|f| previously_installed.is_selected(&f.id) && !self.is_selected(&f.id))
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
    pub custom_steps: Vec<CustomStepSpec>,
    pub maintenance: MaintenanceChoice,
    pub current: StepId,
}

impl WizardState {
    pub fn new(mode: InstallMode, same_package: bool, custom_steps: Vec<CustomStepSpec>) -> Self {
        let has_change = custom_steps.iter().any(|s| s.show_on_change);
        let initial_step = if mode == InstallMode::SameVersion && same_package {
            StepId::Maintenance
        } else {
            StepId::Welcome
        };
        let default_maint = if has_change {
            MaintenanceChoice::Change
        } else {
            MaintenanceChoice::Repair
        };
        Self {
            mode,
            same_package,
            custom_steps,
            maintenance: default_maint,
            current: initial_step,
        }
    }

    /// Returns `true` when at least one custom step participates in Maintenance -> Change.
    pub fn has_change_steps(&self) -> bool {
        self.custom_steps.iter().any(|s| s.show_on_change)
    }

    /// Returns the ordered step list for the current mode and maintenance choice.
    /// Changing `maintenance` on Step 1 immediately updates the sidebar steps.
    pub fn steps(&self) -> Vec<StepId> {
        let mut out = Vec::with_capacity(self.custom_steps.len() + 4);
        if self.mode == InstallMode::SameVersion && self.same_package {
            out.push(StepId::Maintenance);
            if self.maintenance == MaintenanceChoice::Change {
                for step in &self.custom_steps {
                    if step.show_on_change {
                        out.push(StepId::Custom(step.id.clone()));
                    }
                }
            }
        } else {
            out.push(StepId::Welcome);
            for step in &self.custom_steps {
                if step.show_on_install {
                    out.push(StepId::Custom(step.id.clone()));
                }
            }
        }
        out.push(StepId::Confirm);
        out.push(StepId::Progress);
        out.push(StepId::Finish);
        out
    }

    /// Zero-based index of `self.current` inside `self.steps()`.
    pub fn current_index(&self) -> usize {
        self.steps()
            .iter()
            .position(|s| s == &self.current)
            .unwrap_or(0)
    }

    pub fn can_go_back(&self, finished_ok: bool) -> bool {
        match &self.current {
            StepId::Welcome | StepId::Maintenance | StepId::Progress => false,
            StepId::Custom(_) | StepId::Confirm => true,
            StepId::Finish => !finished_ok,
        }
    }

    /// Advances to the next step before `Progress`. Returns `true` if the next
    /// step is `Progress` (caller should start the installer backend).
    pub fn advance(&mut self) -> bool {
        let steps = self.steps();
        let idx = self.current_index();
        if let Some(next) = steps.get(idx + 1) {
            self.current = next.clone();
            return self.current == StepId::Progress;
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
            self.current = steps[idx - 1].clone();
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
            && self.has_change_steps()
            && self.maintenance == MaintenanceChoice::Change
    }

    /// Builds [`StepViewModel`] entries ready to bind to `StepIndicator`.
    pub fn step_view_models(
        &self,
        finished_ok: bool,
        mut label_for: impl FnMut(&StepId) -> String,
    ) -> Vec<StepViewModel> {
        let steps = self.steps();
        let active_idx = self.current_index();
        let last_idx = steps.len().saturating_sub(1);
        let is_uninstall = self.is_uninstall();
        let failed = self.current == StepId::Finish && !finished_ok;

        let step_state = |idx: usize, step: &StepId| -> StepVisualState {
            if self.current == StepId::Finish {
                if *step == StepId::Finish {
                    if finished_ok {
                        StepVisualState::Done
                    } else {
                        StepVisualState::Error
                    }
                } else if !finished_ok && *step == StepId::Progress {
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
            .map(|(idx, step)| {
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
                    step: step.clone(),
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
        features: &[FeatureSpec],
    ) -> InstallOperation {
        if self.mode == InstallMode::SameVersion && self.same_package {
            match self.maintenance {
                MaintenanceChoice::Change if self.has_change_steps() => {
                    let prev = installed
                        .map(|s| s.features.clone())
                        .unwrap_or_else(|| FeatureSelection::from_defaults(features));
                    if &prev == selection {
                        InstallOperation::Repair
                    } else {
                        InstallOperation::Modify {
                            addlocal: selection.addlocal_csv(features),
                            remove: selection.removed_csv(&prev, features),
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
                addlocal: selection.addlocal_csv(features),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::LocalizedText;

    fn sample_features() -> Vec<FeatureSpec> {
        vec![
            FeatureSpec::required("core", "Core", LocalizedText::new("Core", "コア")),
            FeatureSpec::optional("gui", "Gui", true, LocalizedText::new("GUI", "GUI")),
            FeatureSpec::optional("extra", "Extra", false, LocalizedText::new("Extra", "追加")),
        ]
    }

    fn one_custom_step() -> Vec<CustomStepSpec> {
        vec![CustomStepSpec::install_and_change(
            "options",
            LocalizedText::new("Options", "オプション"),
        )]
    }

    #[test]
    fn zero_custom_steps_runs_four_linear_steps() {
        let mut w = WizardState::new(InstallMode::FreshInstall, false, vec![]);
        assert_eq!(
            w.steps(),
            vec![
                StepId::Welcome,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish
            ]
        );
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Confirm);
        assert!(w.advance());
        assert_eq!(w.current, StepId::Progress);

        let wm = WizardState::new(InstallMode::SameVersion, true, vec![]);
        assert_eq!(wm.maintenance, MaintenanceChoice::Repair);
        assert!(!wm.has_change_steps());
        assert_eq!(
            wm.steps(),
            vec![
                StepId::Maintenance,
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish
            ]
        );
    }

    #[test]
    fn multiple_custom_steps_walk_in_declared_order() {
        let steps = vec![
            CustomStepSpec::install_only("license", LocalizedText::new("License", "ライセンス")),
            CustomStepSpec::install_and_change(
                "features",
                LocalizedText::new("Features", "機能選択"),
            ),
            CustomStepSpec::install_and_change(
                "network",
                LocalizedText::new("Network", "ネットワーク"),
            ),
        ];
        let mut w = WizardState::new(InstallMode::FreshInstall, false, steps.clone());
        assert_eq!(
            w.steps(),
            vec![
                StepId::Welcome,
                StepId::Custom("license".into()),
                StepId::Custom("features".into()),
                StepId::Custom("network".into()),
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish,
            ]
        );
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Custom("license".into()));
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Custom("features".into()));
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Custom("network".into()));
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Confirm);
        assert!(w.advance());
        assert_eq!(w.current, StepId::Progress);

        // Maintenance -> Change only includes `show_on_change` steps.
        let wm = WizardState::new(InstallMode::SameVersion, true, steps);
        assert_eq!(
            wm.steps(),
            vec![
                StepId::Maintenance,
                StepId::Custom("features".into()),
                StepId::Custom("network".into()),
                StepId::Confirm,
                StepId::Progress,
                StepId::Finish,
            ]
        );
    }

    #[test]
    fn maintenance_sidebar_changes_dynamically_with_choice() {
        let mut w = WizardState::new(InstallMode::SameVersion, true, one_custom_step());
        assert_eq!(w.current, StepId::Maintenance);

        w.maintenance = MaintenanceChoice::Change;
        assert_eq!(w.steps().len(), 5);
        assert!(w.steps().contains(&StepId::Custom("options".into())));

        w.maintenance = MaintenanceChoice::Repair;
        assert_eq!(w.steps().len(), 4);
        assert!(!w.steps().contains(&StepId::Custom("options".into())));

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
        let mut w = WizardState::new(InstallMode::FreshInstall, false, one_custom_step());
        w.current = StepId::Finish;
        assert!(!w.can_go_back(true));
        assert!(w.can_go_back(false));

        w.go_back(false);
        assert_eq!(w.current, StepId::Confirm);
    }

    #[test]
    fn feature_selection_computes_addlocal_and_removed_csv() {
        let feats = sample_features();
        let prev = FeatureSelection::from_ids(["gui"], &feats);
        assert_eq!(prev.addlocal_csv(&feats), "Core,Gui");

        let mut next = prev.clone();
        next.set("core", false, &feats); // required cannot be cleared
        next.set("gui", false, &feats);
        next.set("extra", true, &feats);
        assert!(next.is_selected("core"));
        assert_eq!(next.addlocal_csv(&feats), "Core,Extra");
        assert_eq!(next.removed_csv(&prev, &feats).as_deref(), Some("Gui"));

        // Empty feature list defaults to `"ALL"`.
        assert_eq!(FeatureSelection::default().addlocal_csv(&[]), "ALL");
    }

    #[test]
    fn version_comparison_handles_multi_digit_segments() {
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("0.10.0", "0.2.0"), Ordering::Greater);
        assert_eq!(compare_versions("v0.1.2", "0.1.10"), Ordering::Less);
    }
}
