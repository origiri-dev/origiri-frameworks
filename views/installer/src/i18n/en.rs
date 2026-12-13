//! English wording.

use super::Msg;
use crate::plan::{Action, Situation};
use crate::stage::Stage;

pub(super) fn text(msg: &Msg<'_>) -> String {
    match *msg {
        Msg::WindowTitle { app } => format!("{app} Setup"),
        Msg::LanguageLabel => "Installer language".into(),
        Msg::Cancel => "Cancel".into(),
        Msg::Back => "Back".into(),
        Msg::Next => "Next".into(),
        Msg::Finish => "Finish".into(),
        Msg::Close => "Close".into(),
        Msg::Browse => "Browse...".into(),

        Msg::StepWelcome => "Welcome".into(),
        Msg::StepMaintenance => "Maintenance".into(),
        Msg::StepComponents => "Features".into(),
        Msg::StepConfirm => "Confirm".into(),
        Msg::StepFinish => "Finish".into(),
        Msg::StepRun(action) => match action {
            Action::Install | Action::Reinstall => "Install",
            Action::Update => "Update",
            Action::Downgrade => "Downgrade",
            Action::Change => "Apply",
            Action::Repair => "Repair",
            Action::Uninstall => "Uninstall",
        }
        .into(),
        Msg::SidebarInstalled { version } => format!("Installed v{version}"),
        Msg::SidebarVersionChange { from, to } => format!("v{from} -> v{to}"),

        Msg::WelcomeTitle { situation, app, version, installed } => match situation {
            Situation::Fresh => format!("Install {app} v{version}"),
            Situation::Upgrade => format!("Update {app} (v{installed} -> v{version})"),
            Situation::Downgrade => format!("Downgrade {app} (v{installed} -> v{version})"),
            Situation::Reinstall | Situation::Maintenance => format!("Reinstall {app} v{version}"),
        },
        Msg::WelcomeBody { situation, app } => match situation {
            Situation::Fresh => format!("This wizard will install {app} on your PC."),
            Situation::Upgrade => {
                format!("A newer version of {app} is ready to install. Your settings will be kept.")
            }
            Situation::Downgrade => "This installer is older than the installed version. Continuing replaces the installed files and keeps your settings.".into(),
            Situation::Reinstall | Situation::Maintenance => {
                format!("This build of {app} will replace the existing installation and keep your settings.")
            }
        },
        Msg::InstallFolder => "Install folder".into(),
        Msg::License => "License".into(),

        Msg::MaintenanceTitle { app } => format!("Modify, repair, or remove {app}"),
        Msg::MaintenanceSubtitle => "Choose what you want to do with the existing installation.".into(),
        Msg::MaintenanceChange => "Change installation".into(),
        Msg::MaintenanceChangeDesc { app } => format!("Add or remove optional features of {app}."),
        Msg::MaintenanceRepair => "Repair installation".into(),
        Msg::MaintenanceRepairDesc { app } => format!("Reinstall the program files and settings of {app}."),
        Msg::MaintenanceUninstall { app } => format!("Uninstall {app}"),
        Msg::MaintenanceUninstallDesc { app, has_data } => {
            if has_data {
                format!("Remove {app} from this PC. You can choose whether to keep your data on the next step.")
            } else {
                format!("Remove {app} from this PC.")
            }
        }

        Msg::ComponentsTitle => "Choose features".into(),
        Msg::ComponentsSubtitle => "Select what to install. You can change this later.".into(),
        Msg::Required => "Required".into(),

        Msg::ConfirmTitle(action) => match action {
            Action::Install => "Ready to install",
            Action::Update => "Ready to update",
            Action::Downgrade => "Ready to downgrade",
            Action::Reinstall => "Ready to reinstall",
            Action::Change => "Ready to apply changes",
            Action::Repair => "Ready to repair",
            Action::Uninstall => "Ready to uninstall",
        }
        .into(),
        Msg::ConfirmButton(action) => match action {
            Action::Install => "Install",
            Action::Update => "Update",
            Action::Downgrade => "Downgrade",
            Action::Reinstall => "Reinstall",
            Action::Change => "Apply",
            Action::Repair => "Repair",
            Action::Uninstall => "Uninstall",
        }
        .into(),
        Msg::ConfirmSubtitle { uninstall } => if uninstall {
            "Review what will be removed before continuing."
        } else {
            "Review your choices below before starting."
        }
        .into(),
        Msg::LabelAction => "Action".into(),
        Msg::LabelComponents => "Features".into(),
        Msg::LabelRemoving => "Removing".into(),
        Msg::LabelWillDelete => "Deleting".into(),
        Msg::ActionSummary { action, app, version, installed } => match action {
            Action::Install => format!("Install {app} v{version}"),
            Action::Update => format!("Update {app} v{installed} -> v{version}"),
            Action::Downgrade => format!("Downgrade {app} v{installed} -> v{version}"),
            Action::Reinstall => format!("Reinstall {app} v{version}"),
            Action::Change => format!("Modify {app} v{version}"),
            Action::Repair => format!("Repair {app} v{version}"),
            Action::Uninstall => format!("Uninstall {app} v{version}"),
        },
        Msg::ElevationNote { uninstall } => if uninstall {
            "Windows will ask for administrator permission (UAC) to remove files."
        } else {
            "Windows will ask for administrator permission (UAC) to install files."
        }
        .into(),
        Msg::RemoveDataLabel => "Also delete my data".into(),
        Msg::RemoveDataDesc { summary } => format!("Permanently delete {summary}."),
        Msg::DataKeptNote => "Your data will be kept.".into(),
        Msg::DataRemovedNote => "Your data will be permanently deleted.".into(),
        Msg::CacheRemovedNote => "Caches are removed in either case.".into(),
        Msg::ListSeparator => ", ".into(),

        Msg::RunningTitle { app } => format!("{app} is running"),
        Msg::RunningBody { app, exes } => format!("Close {app} ({exes}) to continue. Unsaved work in it will not be changed by the installer."),
        Msg::RunningRecheck => "Check again".into(),
        Msg::RunningCloseAutomatically => "Close automatically".into(),
        Msg::RunningStillOpen => "It is still running. Close it yourself and check again.".into(),

        Msg::CancelDialogTitle { app } => format!("Exit {app} Setup?"),
        Msg::CancelDialogMessage => "Setup has not finished yet. Are you sure you want to exit?".into(),
        Msg::CancelDialogConfirm => "Exit Setup".into(),
        Msg::CancelDialogKeep => "Continue".into(),

        Msg::ProgressHeading { action, app } => match action {
            Action::Install => format!("Installing {app}..."),
            Action::Update => format!("Updating {app}..."),
            Action::Downgrade => format!("Downgrading {app}..."),
            Action::Reinstall => format!("Reinstalling {app}..."),
            Action::Change => format!("Updating the features of {app}..."),
            Action::Repair => format!("Repairing {app}..."),
            Action::Uninstall => format!("Uninstalling {app}..."),
        },
        Msg::ProgressWaitNote => "This may take a moment. Please keep this window open until it finishes.".into(),
        Msg::WaitingForElevation => "Waiting for administrator permission (UAC)...".into(),
        Msg::StageLabel { stage, app } => match stage {
            Stage::Prepare => "Preparing...".to_string(),
            Stage::Stop => format!("Stopping running {app} processes..."),
            Stage::Remove => "Removing previous files...".to_string(),
            Stage::Copy => "Copying program files...".to_string(),
            Stage::Configure => "Creating shortcuts and settings...".to_string(),
            Stage::Register => "Registering components...".to_string(),
            Stage::Verify => "Verifying the installation...".to_string(),
        },

        Msg::BadgeDone => "Completed".into(),
        Msg::BadgeFailed => "Failed".into(),
        Msg::BadgeCancelled => "Cancelled".into(),
        Msg::BadgeDelete => "Delete".into(),
        Msg::BadgeKeep => "Keep".into(),
        Msg::BadgeRemoved => "Deleted".into(),
        Msg::BadgeAbsent => "Not present".into(),
        Msg::LabelDataResults => "User data".into(),
        Msg::DoneTitle { action, app, version } => match action {
            Action::Uninstall => format!("{app} has been uninstalled."),
            Action::Repair => format!("{app} v{version} has been repaired."),
            Action::Change => format!("The features of {app} were updated."),
            _ => format!("{app} v{version} is installed."),
        },
        Msg::RebootRequired => "Restart Windows to finish replacing files that were in use.".into(),
        Msg::FailedTitle { code } => match code {
            Some(code) => format!("The operation failed (code {code})."),
            None => "The operation failed.".into(),
        },
        Msg::CancelledTitle => "The operation was cancelled.".into(),
        Msg::CancelledDetail => "Administrator approval or Windows Installer was cancelled before it finished.".into(),
        Msg::DataKeptDetail => "Your data was kept.".into(),
        Msg::DataRemovedDetail => "Your data was also deleted.".into(),
        Msg::DataRemoveFailed { detail } => format!("Some data could not be deleted: {detail}"),
    }
}
