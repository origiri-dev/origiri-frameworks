//! The declarative description of an application's installer.

use std::fmt;
use std::path::PathBuf;

use crate::component::ComponentSet;
use crate::data::UserData;
use crate::lang::Text;
use crate::stage::Stage;

/// Page ids the wizard reserves; application steps must not use them.
pub const RESERVED_STEP_IDS: &[&str] = &[
    "welcome",
    "maintenance",
    "components",
    "confirm",
    "progress",
    "finish",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    EmptyAppName,
    EmptyVersion,
    MissingEnglish(String),
    DuplicateComponent(String),
    DuplicateGroup(String),
    UnknownDependency { component: String, requires: String },
    UnknownGroup { component: String, group: String },
    DependencyCycle(String),
    RequiredNeedsOptional { component: String, requires: String },
    DuplicateStep(String),
    ReservedStep(String),
    UnknownLaunchComponent(String),
    UnsafeDataPath(String),
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyAppName => f.write_str("the application name is empty"),
            Self::EmptyVersion => f.write_str("the version is empty"),
            Self::MissingEnglish(what) => write!(f, "{what} has no English text"),
            Self::DuplicateComponent(id) => write!(f, "component `{id}` is declared twice"),
            Self::DuplicateGroup(id) => write!(f, "group `{id}` is declared twice"),
            Self::UnknownDependency {
                component,
                requires,
            } => {
                write!(
                    f,
                    "component `{component}` requires unknown component `{requires}`"
                )
            }
            Self::UnknownGroup { component, group } => {
                write!(f, "component `{component}` is in unknown group `{group}`")
            }
            Self::DependencyCycle(id) => {
                write!(f, "component `{id}` is part of a dependency cycle")
            }
            Self::RequiredNeedsOptional {
                component,
                requires,
            } => write!(
                f,
                "required component `{component}` requires optional component `{requires}`"
            ),
            Self::DuplicateStep(id) => write!(f, "step `{id}` is declared twice"),
            Self::ReservedStep(id) => write!(f, "step id `{id}` is reserved"),
            Self::UnknownLaunchComponent(id) => {
                write!(f, "the launch target needs unknown component `{id}`")
            }
            Self::UnsafeDataPath(path) => write!(
                f,
                "user data path `{path}` is empty or leaves its base folder"
            ),
        }
    }
}

impl std::error::Error for SpecError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct License {
    /// SPDX-style short name shown in the sidebar (`GPL-3.0-or-later`).
    pub short: String,
    pub detail: Text,
}

/// Whether the user may choose the install folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    Fixed(PathBuf),
    /// New installs may change it; upgrades and maintenance keep the installed folder.
    Editable {
        default: PathBuf,
    },
}

impl Destination {
    pub fn default_path(&self) -> &PathBuf {
        match self {
            Self::Fixed(p) | Self::Editable { default: p } => p,
        }
    }

    pub fn is_editable(&self) -> bool {
        matches!(self, Self::Editable { .. })
    }
}

/// An application-defined wizard page rendered through `@children`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomStep {
    pub id: String,
    pub label: Text,
    pub show_on_install: bool,
    pub show_on_change: bool,
}

impl CustomStep {
    pub fn install_and_change(id: impl Into<String>, label: Text) -> Self {
        Self {
            id: id.into(),
            label,
            show_on_install: true,
            show_on_change: true,
        }
    }

    pub fn install_only(id: impl Into<String>, label: Text) -> Self {
        Self {
            show_on_change: false,
            ..Self::install_and_change(id, label)
        }
    }
}

/// The program offered on the finish page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub exe_name: String,
    /// Offered only when this component was installed.
    pub requires: Option<String>,
    pub label: Text,
    pub description: Text,
}

/// Processes that must not run while files are replaced or removed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunningGuard {
    /// Executable file names, e.g. `nitium.exe`. Only processes running from the
    /// install folder count.
    pub exe_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerSpec {
    pub app_name: String,
    pub version: String,
    pub license: License,
    pub tagline: Text,
    /// Replaces the default welcome sentence of a fresh install.
    pub welcome_note: Option<Text>,
    /// Extra sentences on the confirm page of install, change and repair.
    pub install_notes: Vec<Text>,
    /// Extra sentences on the confirm page of uninstall.
    pub uninstall_notes: Vec<Text>,
    pub destination: Destination,
    pub components: ComponentSet,
    pub custom_steps: Vec<CustomStep>,
    pub user_data: Option<UserData>,
    pub launch: Option<Launch>,
    pub running_guard: Option<RunningGuard>,
    /// Application-specific package actions and the stage each one belongs to.
    pub custom_actions: Vec<(String, Stage)>,
}

impl InstallerSpec {
    pub fn new(
        app_name: impl Into<String>,
        version: impl Into<String>,
        destination: Destination,
    ) -> Self {
        Self {
            app_name: app_name.into(),
            version: version.into(),
            license: License {
                short: String::new(),
                detail: Text::default(),
            },
            tagline: Text::default(),
            welcome_note: None,
            install_notes: Vec::new(),
            uninstall_notes: Vec::new(),
            destination,
            components: ComponentSet::default(),
            custom_steps: Vec::new(),
            user_data: None,
            launch: None,
            running_guard: None,
            custom_actions: Vec::new(),
        }
    }

    pub fn custom_step(&self, id: &str) -> Option<&CustomStep> {
        self.custom_steps.iter().find(|s| s.id == id)
    }

    /// Whether a Maintenance -> Change run has anything to show.
    pub fn has_change_steps(&self) -> bool {
        self.components.has_optional() || self.custom_steps.iter().any(|s| s.show_on_change)
    }

    /// Checks the whole spec. Run it once at startup; the rest of the crate assumes it passed.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.app_name.trim().is_empty() {
            return Err(SpecError::EmptyAppName);
        }
        if self.version.trim().is_empty() {
            return Err(SpecError::EmptyVersion);
        }
        if !self.tagline.has_en() {
            return Err(SpecError::MissingEnglish("the tagline".into()));
        }
        self.components.validate()?;

        let mut seen = Vec::new();
        for step in &self.custom_steps {
            if RESERVED_STEP_IDS.contains(&step.id.as_str()) {
                return Err(SpecError::ReservedStep(step.id.clone()));
            }
            if seen.contains(&step.id.as_str()) {
                return Err(SpecError::DuplicateStep(step.id.clone()));
            }
            seen.push(step.id.as_str());
            if !step.label.has_en() {
                return Err(SpecError::MissingEnglish(format!(
                    "step `{}` label",
                    step.id
                )));
            }
        }
        if let Some(data) = &self.user_data {
            for location in &data.locations {
                location.validate()?;
                if !location.summary.has_en() {
                    return Err(SpecError::MissingEnglish("a user data summary".into()));
                }
            }
        }
        if let Some(launch) = &self.launch
            && let Some(id) = &launch.requires
            && self.components.get(id).is_none()
        {
            return Err(SpecError::UnknownLaunchComponent(id.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::Component;
    use crate::data::{DataLocation, DataRole, KnownFolder};

    fn valid() -> InstallerSpec {
        let mut spec =
            InstallerSpec::new("App", "1.0.0", Destination::Fixed(PathBuf::from("/app")));
        spec.tagline = Text::en("An app");
        spec.components
            .components
            .push(Component::required("core", Text::en("Core")));
        spec
    }

    #[test]
    fn a_complete_spec_is_valid() {
        assert_eq!(valid().validate(), Ok(()));
    }

    #[test]
    fn basic_fields_are_required() {
        let mut spec = valid();
        spec.app_name = " ".into();
        assert_eq!(spec.validate(), Err(SpecError::EmptyAppName));
        let mut spec = valid();
        spec.tagline = Text::default();
        assert!(matches!(spec.validate(), Err(SpecError::MissingEnglish(_))));
    }

    #[test]
    fn custom_steps_cannot_shadow_builtin_pages_or_repeat() {
        let mut spec = valid();
        spec.custom_steps
            .push(CustomStep::install_only("confirm", Text::en("x")));
        assert_eq!(
            spec.validate(),
            Err(SpecError::ReservedStep("confirm".into()))
        );
        let mut spec = valid();
        spec.custom_steps
            .push(CustomStep::install_only("a", Text::en("x")));
        spec.custom_steps
            .push(CustomStep::install_only("a", Text::en("y")));
        assert_eq!(spec.validate(), Err(SpecError::DuplicateStep("a".into())));
    }

    #[test]
    fn data_and_launch_references_are_checked() {
        let mut spec = valid();
        spec.user_data = Some(UserData::new(vec![DataLocation::new(
            KnownFolder::Local,
            "../x",
            DataRole::Cache,
            Text::en("c"),
        )]));
        assert!(matches!(spec.validate(), Err(SpecError::UnsafeDataPath(_))));

        let mut spec = valid();
        spec.launch = Some(Launch {
            exe_name: "a.exe".into(),
            requires: Some("gui".into()),
            label: Text::en("l"),
            description: Text::en("d"),
        });
        assert_eq!(
            spec.validate(),
            Err(SpecError::UnknownLaunchComponent("gui".into()))
        );
    }
}
