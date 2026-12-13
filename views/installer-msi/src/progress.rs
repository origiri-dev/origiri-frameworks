//! External-UI progress math and MSI action-to-[`Stage`] mapping.
//!
//! Platform-independent so all installer progress calculations are unit-tested on
//! every host.

use origiri_installer::{Stage, stage_for_action};

/// Standard Windows Installer exit codes of interest.
pub const MSI_SUCCESS: u32 = 0;
pub const MSI_USER_EXIT: u32 = 1602;
pub const MSI_REBOOT_INITIATED: u32 = 1641;
pub const MSI_REBOOT_REQUIRED: u32 = 3010;

/// Maps an `INSTALLMESSAGE_ACTIONSTART` payload (e.g.
/// `"Action 04:00:01: InstallFiles. Copying new files"`) to a package-independent
/// [`Stage`].
///
/// Application-declared `custom_actions` take precedence over standard MSI action names.
pub fn parse_action_start_stage(
    custom_actions: &[(String, Stage)],
    message: &str,
) -> Option<Stage> {
    let after_colon = message.rsplit_once(": ").map_or(message, |(_, rest)| rest);
    let action = after_colon.split(['.', ' ']).next().unwrap_or("").trim();
    if action.is_empty() {
        return None;
    }
    if let Some(custom) = stage_for_action(custom_actions, action) {
        return Some(custom);
    }
    match action {
        "CostInitialize" | "FileCost" | "CostFinalize" | "InstallValidate"
        | "InstallInitialize" => Some(Stage::Prepare),
        "StopServices" => Some(Stage::Stop),
        "UnpublishFeatures"
        | "RemoveShortcuts"
        | "RemoveRegistryValues"
        | "RemoveEnvironmentStrings"
        | "DeleteServices"
        | "RemoveFiles"
        | "RemoveFolders"
        | "RemoveExistingProducts" => Some(Stage::Remove),
        "InstallFiles" | "PatchFiles" | "DuplicateFiles" => Some(Stage::Copy),
        "CreateFolders"
        | "CreateShortcuts"
        | "WriteRegistryValues"
        | "WriteEnvironmentStrings"
        | "WriteIniValues"
        | "RegisterClassInfo"
        | "RegisterProgIdInfo"
        | "RegisterMIMEInfo"
        | "RegisterExtensionInfo" => Some(Stage::Configure),
        "RegisterProduct" | "RegisterUser" | "PublishFeatures" | "PublishProduct"
        | "InstallServices" | "StartServices" => Some(Stage::Register),
        "InstallFinalize" => Some(Stage::Verify),
        _ => None,
    }
}

/// Tracks Windows Installer `INSTALLMESSAGE_PROGRESS` and `INSTALLMESSAGE_ACTIONDATA`
/// callbacks and produces normalized `[0.0, 1.0]` progress fractions.
#[derive(Debug, Default)]
pub struct MsiProgressTracker {
    initialized: bool,
    script_phase: bool,
    backward: bool,
    total: i64,
    current: i64,
    action_data_step: i64,
    high_water: f32,
}

impl MsiProgressTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes an `INSTALLMESSAGE_PROGRESS` string (`"1: <op> 2: <v2> 3: <v3> 4: <v4>"`)
    /// and returns an updated overall fraction in `[0.0, 0.92]` (or `[0.0, 0.98]`
    /// for uninstall) when progress has changed.
    pub fn handle_progress_message(&mut self, msg: &str, is_uninstall: bool) -> Option<f32> {
        let (f1, f2, f3, f4) = parse_msi_progress_fields(msg)?;
        match f1 {
            0 => {
                // Reset: f2 = total ticks, f3 = direction (0 fwd / 1 back), f4 = script (1) vs exec (0).
                self.initialized = true;
                self.total = f2.max(1);
                self.backward = f3 == 1;
                self.script_phase = f4 == 1;
                self.current = if self.backward { self.total } else { 0 };
                self.action_data_step = 0;
            }
            1 => {
                // ActionInfo: f2 = ticks per ActionData, f3 = 1 to enable.
                self.action_data_step = if f3 == 1 { f2.max(0) } else { 0 };
                return None;
            }
            2 => {
                if !self.initialized {
                    return None;
                }
                if self.backward {
                    self.current = (self.current - f2).max(0);
                } else {
                    self.current = (self.current + f2).min(self.total);
                }
            }
            3 => {
                if !self.initialized {
                    return None;
                }
                self.total = (self.total + f2).max(1);
            }
            _ => return None,
        }
        Some(self.normalized_fraction(is_uninstall))
    }

    /// Processes an `INSTALLMESSAGE_ACTIONDATA` callback when `ActionInfo`
    /// enabled per-record progress increments.
    pub fn handle_action_data(&mut self, is_uninstall: bool) -> Option<f32> {
        if !self.initialized || self.action_data_step <= 0 {
            return None;
        }
        if self.backward {
            self.current = (self.current - self.action_data_step).max(0);
        } else {
            self.current = (self.current + self.action_data_step).min(self.total);
        }
        Some(self.normalized_fraction(is_uninstall))
    }

    fn normalized_fraction(&mut self, is_uninstall: bool) -> f32 {
        let raw = (self.current as f32 / self.total.max(1) as f32).clamp(0.0, 1.0);
        let max_cap = if is_uninstall { 0.98 } else { 0.92 };
        let mapped = if self.script_phase {
            0.05 + raw * 0.15
        } else {
            0.20 + raw * (max_cap - 0.20)
        };
        if self.backward {
            self.high_water = mapped;
            mapped
        } else {
            if mapped > self.high_water {
                self.high_water = mapped;
            }
            self.high_water
        }
    }
}

fn parse_msi_progress_fields(msg: &str) -> Option<(i64, i64, i64, i64)> {
    let mut f1 = None;
    let mut f2 = 0i64;
    let mut f3 = 0i64;
    let mut f4 = 0i64;
    let mut tokens = msg.split_whitespace();
    while let Some(tok) = tokens.next() {
        let (key, inline_val) = match tok.split_once(':') {
            Some((k, v)) if !v.is_empty() => (k, Some(v)),
            Some((k, _)) => (k, None),
            None => continue,
        };
        let val_str = match inline_val {
            Some(v) => v,
            None => match tokens.next() {
                Some(v) => v,
                None => continue,
            },
        };
        let Ok(val) = val_str.parse::<i64>() else {
            continue;
        };
        match key {
            "1" => f1 = Some(val),
            "2" => f2 = val,
            "3" => f3 = val,
            "4" => f4 = val,
            _ => {}
        }
    }
    f1.map(|v1| (v1, f2, f3, f4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_tracker_maps_script_execute_and_rollback() {
        let mut tracker = MsiProgressTracker::new();
        let p0 = tracker
            .handle_progress_message("1: 0 2: 100 3: 0 4: 1", false)
            .unwrap();
        assert!((p0 - 0.05).abs() < 0.01);
        let p1 = tracker
            .handle_progress_message("1: 2 2: 50", false)
            .unwrap();
        assert!(p1 > p0 && p1 < 0.20);

        let p2 = tracker
            .handle_progress_message("1: 0 2: 1000 3: 0 4: 0", false)
            .unwrap();
        assert!(p2 >= 0.20);
        assert_eq!(
            tracker.handle_progress_message("1: 1 2: 100 3: 1", false),
            None
        );
        let p3 = tracker.handle_action_data(false).unwrap();
        assert!(p3 > p2);
        let p4 = tracker
            .handle_progress_message("1: 2 2: 500", false)
            .unwrap();
        assert!(p4 > p3 && p4 <= 0.92);

        // Rollback reset (f3 = 1) moves backward smoothly.
        let r0 = tracker
            .handle_progress_message("1: 0 2: 500 3: 1 4: 0", false)
            .unwrap();
        let r1 = tracker
            .handle_progress_message("1: 2 2: 250", false)
            .unwrap();
        assert!(r1 < r0);
    }

    #[test]
    fn standard_and_custom_actions_resolve_to_generic_stages() {
        let custom = vec![
            ("StopApp".to_string(), Stage::Stop),
            (
                "Wix4ExecFirewallExceptionsInstall_X64".to_string(),
                Stage::Register,
            ),
        ];
        assert_eq!(
            parse_action_start_stage(&custom, "Action 04:00:01: InstallFiles. Copying new files"),
            Some(Stage::Copy)
        );
        assert_eq!(
            parse_action_start_stage(&custom, "Action 04:00:02: WriteEnvironmentStrings."),
            Some(Stage::Configure)
        );
        assert_eq!(
            parse_action_start_stage(&custom, "Action 04:00:03: StopApp."),
            Some(Stage::Stop)
        );
        assert_eq!(
            parse_action_start_stage(
                &custom,
                "Action 04:00:04: Wix4ExecFirewallExceptionsInstall_X64."
            ),
            Some(Stage::Register)
        );
        assert_eq!(
            parse_action_start_stage(&[], "Action 04:00:05: UnknownCustomAction."),
            None
        );
    }
}
