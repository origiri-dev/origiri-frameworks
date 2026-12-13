//! The headless wizard state machine: which steps exist, how the user moves between
//! them, and which [`Plan`] the finished wizard produces.

use std::path::PathBuf;

use crate::component::Selection;
use crate::plan::{Action, DataPolicy, MaintenanceChoice, Plan, ProductState, Situation};
use crate::spec::{CustomStep, InstallerSpec};

/// Pages of the wizard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StepId {
    Welcome,
    Maintenance,
    /// The generated page listing the optional components.
    Components,
    /// An application-defined page rendered through `@children`.
    Custom(String),
    Confirm,
    Progress,
    Finish,
}

impl StepId {
    /// The page id the Slint view switches on.
    pub fn page_id(&self) -> &str {
        match self {
            Self::Welcome => "welcome",
            Self::Maintenance => "maintenance",
            Self::Components => "components",
            Self::Custom(id) => id,
            Self::Confirm => "confirm",
            Self::Progress => "progress",
            Self::Finish => "finish",
        }
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Active,
    Done,
    Error,
}

impl StepState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Done => "done",
            Self::Error => "error",
        }
    }
}

/// One sidebar entry, shaped for `StepIndicator`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepView {
    pub step: StepId,
    pub number: String,
    pub label: String,
    pub kind: StepKind,
    pub state: StepState,
    pub is_first: bool,
    pub has_next: bool,
    pub prev_connector_done: bool,
    pub connector_done: bool,
}

#[derive(Debug, Clone)]
pub struct WizardState {
    pub situation: Situation,
    pub maintenance: MaintenanceChoice,
    pub current: StepId,
    has_components: bool,
    custom_steps: Vec<CustomStep>,
}

impl WizardState {
    pub fn new(spec: &InstallerSpec, situation: Situation) -> Self {
        let maintenance = if spec.has_change_steps() {
            MaintenanceChoice::Change
        } else {
            MaintenanceChoice::Repair
        };
        Self {
            situation,
            maintenance,
            current: if situation == Situation::Maintenance {
                StepId::Maintenance
            } else {
                StepId::Welcome
            },
            has_components: spec.components.has_optional(),
            custom_steps: spec.custom_steps.clone(),
        }
    }

    pub fn is_maintenance(&self) -> bool {
        self.situation == Situation::Maintenance
    }

    pub fn is_uninstall(&self) -> bool {
        self.is_maintenance() && self.maintenance == MaintenanceChoice::Uninstall
    }

    /// Maintenance -> Change.
    pub fn is_change(&self) -> bool {
        self.is_maintenance() && self.maintenance == MaintenanceChoice::Change
    }

    pub fn action(&self) -> Action {
        Action::of(self.situation, self.maintenance)
    }

    /// The steps for the current situation and maintenance choice, in order.
    pub fn steps(&self) -> Vec<StepId> {
        let mut out = Vec::with_capacity(self.custom_steps.len() + 5);
        if self.is_maintenance() {
            out.push(StepId::Maintenance);
            if self.is_change() {
                if self.has_components {
                    out.push(StepId::Components);
                }
                out.extend(
                    self.custom_steps
                        .iter()
                        .filter(|s| s.show_on_change)
                        .map(|s| StepId::Custom(s.id.clone())),
                );
            }
        } else {
            out.push(StepId::Welcome);
            if self.has_components {
                out.push(StepId::Components);
            }
            out.extend(
                self.custom_steps
                    .iter()
                    .filter(|s| s.show_on_install)
                    .map(|s| StepId::Custom(s.id.clone())),
            );
        }
        out.extend([StepId::Confirm, StepId::Progress, StepId::Finish]);
        out
    }

    pub fn current_index(&self) -> usize {
        self.steps()
            .iter()
            .position(|s| *s == self.current)
            .unwrap_or(0)
    }

    pub fn can_go_back(&self, finished_ok: bool) -> bool {
        match self.current {
            StepId::Welcome | StepId::Maintenance | StepId::Progress => false,
            StepId::Components | StepId::Custom(_) | StepId::Confirm => true,
            StepId::Finish => !finished_ok,
        }
    }

    /// Moves to the next step. Returns `true` when that step is `Progress`, i.e. the
    /// caller must start the backend.
    pub fn advance(&mut self) -> bool {
        let steps = self.steps();
        if let Some(next) = steps.get(self.current_index() + 1) {
            self.current = next.clone();
            return self.current == StepId::Progress;
        }
        false
    }

    /// Moves one step back; from a failed `Finish` it returns to `Confirm`.
    pub fn go_back(&mut self, finished_ok: bool) {
        if !self.can_go_back(finished_ok) {
            return;
        }
        if self.current == StepId::Finish {
            self.current = StepId::Confirm;
            return;
        }
        let steps = self.steps();
        let index = self.current_index();
        if index > 0 {
            self.current = steps[index - 1].clone();
        }
    }

    /// The plan this wizard run asks the backend to carry out.
    pub fn to_plan(
        &self,
        selection: &Selection,
        installed: Option<&ProductState>,
        destination: PathBuf,
        data: DataPolicy,
    ) -> Plan {
        if !self.is_maintenance() {
            return Plan::Install {
                components: selection.clone(),
                destination,
            };
        }
        match self.maintenance {
            MaintenanceChoice::Uninstall => Plan::Uninstall { data },
            MaintenanceChoice::Repair => Plan::Repair,
            MaintenanceChoice::Change => match installed {
                Some(state) if state.selection == *selection => Plan::Repair,
                _ => Plan::Change {
                    components: selection.clone(),
                },
            },
        }
    }

    /// Sidebar entries; `label_for` supplies the localized label of each step.
    pub fn step_views(
        &self,
        finished_ok: bool,
        mut label_for: impl FnMut(&StepId) -> String,
    ) -> Vec<StepView> {
        let steps = self.steps();
        let active = self.current_index();
        let last = steps.len().saturating_sub(1);
        let failed = self.current == StepId::Finish && !finished_ok;

        let state_of = |index: usize, step: &StepId| -> StepState {
            if self.current == StepId::Finish {
                match step {
                    StepId::Finish if finished_ok => StepState::Done,
                    StepId::Finish => StepState::Error,
                    StepId::Progress if !finished_ok => StepState::Error,
                    _ => StepState::Done,
                }
            } else if index < active {
                StepState::Done
            } else if index == active {
                StepState::Active
            } else {
                StepState::Pending
            }
        };
        let connector_done = |index: usize| -> bool {
            if self.current == StepId::Finish {
                !failed || index < last.saturating_sub(1)
            } else {
                index < active
            }
        };

        steps
            .iter()
            .enumerate()
            .map(|(index, step)| StepView {
                step: step.clone(),
                number: (index + 1).to_string(),
                label: label_for(step),
                kind: match step {
                    StepId::Progress if self.is_uninstall() => StepKind::Destructive,
                    StepId::Progress => StepKind::Action,
                    StepId::Finish => StepKind::Finish,
                    _ => StepKind::Normal,
                },
                state: state_of(index, step),
                is_first: index == 0,
                has_next: index < last,
                prev_connector_done: index > 0 && connector_done(index - 1),
                connector_done: index < last && connector_done(index),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::Component;
    use crate::lang::Text;
    use crate::spec::Destination;

    fn spec(optional: bool, custom: Vec<CustomStep>) -> InstallerSpec {
        let mut spec =
            InstallerSpec::new("App", "1.0.0", Destination::Fixed(PathBuf::from("/app")));
        spec.tagline = Text::en("t");
        spec.components
            .components
            .push(Component::required("core", Text::en("Core")));
        if optional {
            spec.components
                .components
                .push(Component::optional("gui", Text::en("GUI"), true));
        }
        spec.custom_steps = custom;
        spec
    }

    fn ids(w: &WizardState) -> Vec<&'static str> {
        w.steps()
            .iter()
            .map(|s| match s {
                StepId::Welcome => "welcome",
                StepId::Maintenance => "maintenance",
                StepId::Components => "components",
                StepId::Custom(_) => "custom",
                StepId::Confirm => "confirm",
                StepId::Progress => "progress",
                StepId::Finish => "finish",
            })
            .collect()
    }

    #[test]
    fn without_choices_the_wizard_is_four_linear_steps() {
        let mut w = WizardState::new(&spec(false, vec![]), Situation::Fresh);
        assert_eq!(ids(&w), ["welcome", "confirm", "progress", "finish"]);
        assert!(!w.advance());
        assert_eq!(w.current, StepId::Confirm);
        assert!(w.advance());
        assert_eq!(w.current, StepId::Progress);

        let m = WizardState::new(&spec(false, vec![]), Situation::Maintenance);
        assert_eq!(
            m.maintenance,
            MaintenanceChoice::Repair,
            "nothing to change"
        );
        assert_eq!(ids(&m), ["maintenance", "confirm", "progress", "finish"]);
    }

    #[test]
    fn components_and_custom_steps_appear_in_order() {
        let steps = vec![
            CustomStep::install_only("license", Text::en("License")),
            CustomStep::install_and_change("extra", Text::en("Extra")),
        ];
        let spec = spec(true, steps);
        let fresh = WizardState::new(&spec, Situation::Fresh);
        assert_eq!(
            ids(&fresh),
            [
                "welcome",
                "components",
                "custom",
                "custom",
                "confirm",
                "progress",
                "finish"
            ]
        );
        let mut m = WizardState::new(&spec, Situation::Maintenance);
        assert_eq!(m.maintenance, MaintenanceChoice::Change);
        assert_eq!(
            ids(&m),
            [
                "maintenance",
                "components",
                "custom",
                "confirm",
                "progress",
                "finish"
            ]
        );
        m.maintenance = MaintenanceChoice::Repair;
        assert_eq!(ids(&m), ["maintenance", "confirm", "progress", "finish"]);
        m.maintenance = MaintenanceChoice::Uninstall;
        assert!(m.is_uninstall());
        assert_eq!(m.action(), Action::Uninstall);
    }

    #[test]
    fn back_rules() {
        let mut w = WizardState::new(&spec(true, vec![]), Situation::Fresh);
        assert!(!w.can_go_back(false));
        w.advance();
        assert!(w.can_go_back(false));
        w.go_back(false);
        assert_eq!(w.current, StepId::Welcome);

        w.current = StepId::Finish;
        assert!(!w.can_go_back(true));
        assert!(w.can_go_back(false));
        w.go_back(false);
        assert_eq!(w.current, StepId::Confirm);
    }

    #[test]
    fn plans_follow_the_wizard_path() {
        let spec = spec(true, vec![]);
        let defaults = Selection::defaults(&spec.components);
        let dest = PathBuf::from("/new");

        let fresh = WizardState::new(&spec, Situation::Fresh);
        assert_eq!(
            fresh.to_plan(&defaults, None, dest.clone(), DataPolicy::Keep),
            Plan::Install {
                components: defaults.clone(),
                destination: dest.clone()
            }
        );

        let installed = ProductState {
            version: Some("1.0.0".into()),
            product_code: None,
            install_dir: PathBuf::from("/app"),
            selection: defaults.clone(),
        };
        let mut m = WizardState::new(&spec, Situation::Maintenance);
        assert_eq!(
            m.to_plan(&defaults, Some(&installed), dest.clone(), DataPolicy::Keep),
            Plan::Repair
        );

        let mut changed = defaults.clone();
        changed.deselect(&spec.components, "gui");
        assert_eq!(
            m.to_plan(&changed, Some(&installed), dest.clone(), DataPolicy::Keep),
            Plan::Change {
                components: changed.clone()
            }
        );

        m.maintenance = MaintenanceChoice::Uninstall;
        assert_eq!(
            m.to_plan(&defaults, Some(&installed), dest, DataPolicy::Purge),
            Plan::Uninstall {
                data: DataPolicy::Purge
            }
        );
    }

    #[test]
    fn sidebar_marks_progress_and_failure() {
        let mut w = WizardState::new(&spec(false, vec![]), Situation::Fresh);
        let views = w.step_views(false, |s| s.page_id().to_string());
        assert_eq!(views[0].state, StepState::Active);
        assert_eq!(views[1].state, StepState::Pending);
        assert!(views[0].is_first && !views[3].has_next);
        assert_eq!(views[2].kind, StepKind::Action);

        w.current = StepId::Finish;
        let failed = w.step_views(false, |s| s.page_id().to_string());
        assert_eq!(failed[2].state, StepState::Error);
        assert_eq!(failed[3].state, StepState::Error);
        let ok = w.step_views(true, |s| s.page_id().to_string());
        assert!(ok.iter().all(|v| v.state == StepState::Done));
    }
}
