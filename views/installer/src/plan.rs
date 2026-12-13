//! What the installer is asked to do ([`Plan`]), what is on the machine
//! ([`ProductState`]), and how the two relate ([`Situation`]).

use std::cmp::Ordering;
use std::path::PathBuf;

use crate::component::Selection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataPolicy {
    /// Keep the user's data; only disposable data (caches) is removed.
    Keep,
    /// Remove all user data.
    Purge,
}

/// The intent of one run, independent of the package technology that carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Install, upgrade, downgrade or reinstall: the package decides which.
    Install {
        components: Selection,
        destination: PathBuf,
    },
    /// Reach `components` as the final state. The backend derives what to add and remove.
    Change {
        components: Selection,
    },
    Repair,
    Uninstall {
        data: DataPolicy,
    },
}

impl Plan {
    pub fn is_uninstall(&self) -> bool {
        matches!(self, Self::Uninstall { .. })
    }
}

/// An installation found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductState {
    pub version: Option<String>,
    /// Identifies the package that installed it (MSI `ProductCode`).
    pub product_code: Option<String>,
    pub install_dir: PathBuf,
    pub selection: Selection,
}

/// How this installer relates to what is installed. Only affects wording and which
/// steps are shown; the backend runs the same plan in every case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    Fresh,
    Upgrade,
    Downgrade,
    /// Same version, different package build.
    Reinstall,
    /// The very package that is installed: change, repair or uninstall.
    Maintenance,
}

impl Situation {
    pub fn detect(
        installed: Option<&ProductState>,
        bundled_version: &str,
        same_package: bool,
    ) -> Self {
        let Some(state) = installed else {
            return Self::Fresh;
        };
        let ordering = state
            .version
            .as_deref()
            .map_or(Ordering::Equal, |v| compare_versions(v, bundled_version));
        match ordering {
            Ordering::Less => Self::Upgrade,
            Ordering::Greater => Self::Downgrade,
            Ordering::Equal if same_package => Self::Maintenance,
            Ordering::Equal => Self::Reinstall,
        }
    }
}

/// What the user chose on the maintenance page of the installed package.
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

    /// Parses the id used by the Slint view; unknown ids mean `Change`.
    pub fn from_id(id: &str) -> Self {
        match id {
            "repair" => Self::Repair,
            "uninstall" => Self::Uninstall,
            _ => Self::Change,
        }
    }
}

/// The verb of a run, used for wording. Derived from the situation and the maintenance choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Downgrade,
    Reinstall,
    Change,
    Repair,
    Uninstall,
}

impl Action {
    pub fn of(situation: Situation, choice: MaintenanceChoice) -> Self {
        match situation {
            Situation::Fresh => Self::Install,
            Situation::Upgrade => Self::Update,
            Situation::Downgrade => Self::Downgrade,
            Situation::Reinstall => Self::Reinstall,
            Situation::Maintenance => match choice {
                MaintenanceChoice::Change => Self::Change,
                MaintenanceChoice::Repair => Self::Repair,
                MaintenanceChoice::Uninstall => Self::Uninstall,
            },
        }
    }

    pub fn is_destructive(self) -> bool {
        self == Self::Uninstall
    }
}

/// Compares dotted numeric versions (`0.1.0`, `0.2.10`, `v1.2.3`); a missing part is 0.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['.', '-'])
            .map_while(|part| part.parse::<u64>().ok())
            .collect()
    };
    let (va, vb) = (parse(a), parse(b));
    (0..va.len().max(vb.len()))
        .map(|i| {
            va.get(i)
                .copied()
                .unwrap_or(0)
                .cmp(&vb.get(i).copied().unwrap_or(0))
        })
        .find(|o| *o != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(version: Option<&str>) -> ProductState {
        ProductState {
            version: version.map(str::to_string),
            product_code: None,
            install_dir: PathBuf::from("/x"),
            selection: Selection::default(),
        }
    }

    #[test]
    fn situation_follows_version_and_package() {
        assert_eq!(Situation::detect(None, "1.0.0", false), Situation::Fresh);
        assert_eq!(
            Situation::detect(Some(&state(Some("0.9.0"))), "1.0.0", true),
            Situation::Upgrade
        );
        assert_eq!(
            Situation::detect(Some(&state(Some("2.0.0"))), "1.0.0", false),
            Situation::Downgrade
        );
        assert_eq!(
            Situation::detect(Some(&state(Some("1.0.0"))), "1.0.0", true),
            Situation::Maintenance
        );
        assert_eq!(
            Situation::detect(Some(&state(Some("1.0.0"))), "1.0.0", false),
            Situation::Reinstall
        );
        assert_eq!(
            Situation::detect(Some(&state(None)), "1.0.0", false),
            Situation::Reinstall
        );
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("0.10.0", "0.2.0"), Ordering::Greater);
        assert_eq!(compare_versions("v0.1.2", "0.1.10"), Ordering::Less);
        assert_eq!(compare_versions("1.0", "1.0.0"), Ordering::Equal);
    }
}
