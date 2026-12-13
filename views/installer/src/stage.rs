//! The package-independent vocabulary of installation progress.

/// A coarse phase of installing or removing, shown to the user while a backend works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Prepare,
    /// Stopping running processes or services.
    Stop,
    /// Removing previous files and registrations.
    Remove,
    Copy,
    /// Shortcuts, registry entries, file associations, PATH.
    Configure,
    /// Registering tasks, services, firewall rules.
    Register,
    Verify,
}

impl Stage {
    /// A plausible overall fraction for backends that cannot measure progress (previews).
    pub const fn fallback_fraction(self, uninstall: bool) -> f32 {
        if uninstall {
            match self {
                Self::Prepare => 0.15,
                Self::Stop => 0.35,
                Self::Remove => 0.75,
                Self::Verify => 0.95,
                _ => 0.55,
            }
        } else {
            match self {
                Self::Prepare => 0.10,
                Self::Stop => 0.22,
                Self::Remove => 0.34,
                Self::Copy => 0.52,
                Self::Configure => 0.68,
                Self::Register => 0.80,
                Self::Verify => 0.94,
            }
        }
    }
}

/// Maps a package-specific action name (for MSI, a custom action id) to a [`Stage`].
/// Applications declare their own actions; backends supply the defaults.
pub fn stage_for_action(custom: &[(String, Stage)], action: &str) -> Option<Stage> {
    custom
        .iter()
        .find(|(name, _)| name == action)
        .map(|(_, stage)| *stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_actions_are_looked_up_by_exact_name() {
        let custom = vec![("StopApp".to_string(), Stage::Stop)];
        assert_eq!(stage_for_action(&custom, "StopApp"), Some(Stage::Stop));
        assert_eq!(stage_for_action(&custom, "stopapp"), None);
    }

    #[test]
    fn install_fractions_increase_with_stage_order() {
        let order = [
            Stage::Prepare,
            Stage::Stop,
            Stage::Remove,
            Stage::Copy,
            Stage::Configure,
            Stage::Register,
            Stage::Verify,
        ];
        let f: Vec<f32> = order.iter().map(|s| s.fallback_fraction(false)).collect();
        assert!(f.windows(2).all(|w| w[0] < w[1]));
    }
}
