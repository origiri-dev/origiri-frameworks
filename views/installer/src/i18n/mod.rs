//! Built-in installer wording as typed messages.
//!
//! Every sentence the installer shows is a [`Msg`]. A [`Catalog`] renders it. The
//! built-in catalogs match on `Msg` exhaustively, so a message without a translation
//! does not compile. All sentence assembly happens in the catalog; the UI never
//! concatenates strings.

mod en;
mod ja;

use crate::lang::Lang;
use crate::plan::{Action, Situation};
use crate::stage::Stage;

/// One piece of installer wording with its parameters.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg<'a> {
    // Chrome
    WindowTitle {
        app: &'a str,
    },
    LanguageLabel,
    Cancel,
    Back,
    Next,
    Finish,
    Close,
    Browse,
    // Sidebar steps
    StepWelcome,
    StepMaintenance,
    StepComponents,
    StepConfirm,
    StepFinish,
    /// The step that runs the plan, named after the verb.
    StepRun(Action),
    SidebarInstalled {
        version: &'a str,
    },
    SidebarVersionChange {
        from: &'a str,
        to: &'a str,
    },
    // Welcome
    WelcomeTitle {
        situation: Situation,
        app: &'a str,
        version: &'a str,
        installed: &'a str,
    },
    WelcomeBody {
        situation: Situation,
        app: &'a str,
    },
    InstallFolder,
    License,
    // Maintenance
    MaintenanceTitle {
        app: &'a str,
    },
    MaintenanceSubtitle,
    MaintenanceChange,
    MaintenanceChangeDesc {
        app: &'a str,
    },
    MaintenanceRepair,
    MaintenanceRepairDesc {
        app: &'a str,
    },
    MaintenanceUninstall {
        app: &'a str,
    },
    MaintenanceUninstallDesc {
        app: &'a str,
        has_data: bool,
    },
    // Components page
    ComponentsTitle,
    ComponentsSubtitle,
    Required,
    // Confirm
    ConfirmTitle(Action),
    ConfirmButton(Action),
    ConfirmSubtitle {
        uninstall: bool,
    },
    LabelAction,
    LabelComponents,
    LabelRemoving,
    LabelWillDelete,
    ActionSummary {
        action: Action,
        app: &'a str,
        version: &'a str,
        installed: &'a str,
    },
    ElevationNote {
        uninstall: bool,
    },
    RemoveDataLabel,
    /// `summary` is what the user loses ("settings, bookmarks"), already joined.
    RemoveDataDesc {
        summary: &'a str,
    },
    DataKeptNote,
    DataRemovedNote,
    CacheRemovedNote,
    /// Separator between list items ("A, B" or "A / B").
    ListSeparator,
    // Running application
    RunningTitle {
        app: &'a str,
    },
    RunningBody {
        app: &'a str,
        exes: &'a str,
    },
    RunningRecheck,
    RunningCloseAutomatically,
    RunningStillOpen,
    // Cancel dialog
    CancelDialogTitle {
        app: &'a str,
    },
    CancelDialogMessage,
    CancelDialogConfirm,
    CancelDialogKeep,
    // Progress
    ProgressHeading {
        action: Action,
        app: &'a str,
    },
    ProgressWaitNote,
    WaitingForElevation,
    StageLabel {
        stage: Stage,
        app: &'a str,
    },
    // Finish
    BadgeDone,
    BadgeFailed,
    BadgeCancelled,
    BadgeDelete,
    BadgeKeep,
    BadgeRemoved,
    BadgeAbsent,
    LabelDataResults,
    DoneTitle {
        action: Action,
        app: &'a str,
        version: &'a str,
    },
    RebootRequired,
    FailedTitle {
        code: Option<u32>,
    },
    CancelledTitle,
    CancelledDetail,
    DataKeptDetail,
    DataRemovedDetail,
    DataRemoveFailed {
        detail: &'a str,
    },
}

/// Renders [`Msg`]s. Applications can wrap [`builtin`] to override single messages.
pub trait Catalog {
    fn text(&self, msg: &Msg<'_>) -> String;
}

struct English;
struct Japanese;

impl Catalog for English {
    fn text(&self, msg: &Msg<'_>) -> String {
        en::text(msg)
    }
}

impl Catalog for Japanese {
    fn text(&self, msg: &Msg<'_>) -> String {
        ja::text(msg)
    }
}

/// The languages the crate ships, as `(tag, native name)` for a language picker.
pub fn builtin_languages() -> [(Lang, &'static str); 2] {
    [(Lang::en(), "English"), (Lang::ja(), "日本語")]
}

/// The built-in catalog for `lang` (matched by primary language), English otherwise.
pub fn builtin(lang: &Lang) -> &'static dyn Catalog {
    match lang.primary() {
        "ja" => &Japanese,
        _ => &English,
    }
}

/// The UI language from `LC_ALL`, `LC_MESSAGES`, `LANG`; English when unset.
/// Windows applications should ask the OS instead (`origiri-installer-msi`).
pub fn lang_from_env() -> Lang {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let tag = value.split(['.', '@']).next().unwrap_or("").trim();
            if !tag.is_empty() && tag != "C" && tag != "POSIX" {
                return Lang::new(tag);
            }
        }
    }
    Lang::en()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Msg<'static>> {
        let mut out = vec![
            Msg::WindowTitle { app: "App" },
            Msg::LanguageLabel,
            Msg::Cancel,
            Msg::Back,
            Msg::Next,
            Msg::Finish,
            Msg::Close,
            Msg::Browse,
            Msg::StepWelcome,
            Msg::StepMaintenance,
            Msg::StepComponents,
            Msg::StepConfirm,
            Msg::StepFinish,
            Msg::SidebarInstalled { version: "1.0.0" },
            Msg::SidebarVersionChange {
                from: "0.9.0",
                to: "1.0.0",
            },
            Msg::InstallFolder,
            Msg::License,
            Msg::MaintenanceTitle { app: "App" },
            Msg::MaintenanceSubtitle,
            Msg::MaintenanceChange,
            Msg::MaintenanceChangeDesc { app: "App" },
            Msg::MaintenanceRepair,
            Msg::MaintenanceRepairDesc { app: "App" },
            Msg::MaintenanceUninstall { app: "App" },
            Msg::MaintenanceUninstallDesc {
                app: "App",
                has_data: true,
            },
            Msg::MaintenanceUninstallDesc {
                app: "App",
                has_data: false,
            },
            Msg::ComponentsTitle,
            Msg::ComponentsSubtitle,
            Msg::Required,
            Msg::ConfirmSubtitle { uninstall: true },
            Msg::ConfirmSubtitle { uninstall: false },
            Msg::LabelAction,
            Msg::LabelComponents,
            Msg::LabelRemoving,
            Msg::LabelWillDelete,
            Msg::ElevationNote { uninstall: true },
            Msg::ElevationNote { uninstall: false },
            Msg::RemoveDataLabel,
            Msg::RemoveDataDesc {
                summary: "settings",
            },
            Msg::DataKeptNote,
            Msg::DataRemovedNote,
            Msg::CacheRemovedNote,
            Msg::ListSeparator,
            Msg::RunningTitle { app: "App" },
            Msg::RunningBody {
                app: "App",
                exes: "app.exe",
            },
            Msg::RunningRecheck,
            Msg::RunningCloseAutomatically,
            Msg::RunningStillOpen,
            Msg::CancelDialogTitle { app: "App" },
            Msg::CancelDialogMessage,
            Msg::CancelDialogConfirm,
            Msg::CancelDialogKeep,
            Msg::ProgressWaitNote,
            Msg::WaitingForElevation,
            Msg::BadgeDone,
            Msg::BadgeFailed,
            Msg::BadgeCancelled,
            Msg::BadgeDelete,
            Msg::BadgeKeep,
            Msg::BadgeRemoved,
            Msg::BadgeAbsent,
            Msg::LabelDataResults,
            Msg::RebootRequired,
            Msg::FailedTitle { code: Some(1603) },
            Msg::FailedTitle { code: None },
            Msg::CancelledTitle,
            Msg::CancelledDetail,
            Msg::DataKeptDetail,
            Msg::DataRemovedDetail,
            Msg::DataRemoveFailed { detail: "denied" },
        ];
        for situation in [
            Situation::Fresh,
            Situation::Upgrade,
            Situation::Downgrade,
            Situation::Reinstall,
            Situation::Maintenance,
        ] {
            out.push(Msg::WelcomeTitle {
                situation,
                app: "App",
                version: "1.0.0",
                installed: "0.9.0",
            });
            out.push(Msg::WelcomeBody {
                situation,
                app: "App",
            });
        }
        for action in [
            Action::Install,
            Action::Update,
            Action::Downgrade,
            Action::Reinstall,
            Action::Change,
            Action::Repair,
            Action::Uninstall,
        ] {
            out.push(Msg::StepRun(action));
            out.push(Msg::ConfirmTitle(action));
            out.push(Msg::ConfirmButton(action));
            out.push(Msg::ActionSummary {
                action,
                app: "App",
                version: "1.0.0",
                installed: "0.9.0",
            });
            out.push(Msg::ProgressHeading { action, app: "App" });
            out.push(Msg::DoneTitle {
                action,
                app: "App",
                version: "1.0.0",
            });
        }
        for stage in [
            Stage::Prepare,
            Stage::Stop,
            Stage::Remove,
            Stage::Copy,
            Stage::Configure,
            Stage::Register,
            Stage::Verify,
        ] {
            out.push(Msg::StageLabel { stage, app: "App" });
        }
        out
    }

    #[test]
    fn every_message_renders_in_every_language() {
        for (lang, _) in builtin_languages() {
            let catalog = builtin(&lang);
            for msg in samples() {
                let text = catalog.text(&msg);
                assert!(!text.trim().is_empty(), "{lang}: {msg:?} rendered empty");
            }
        }
    }

    #[test]
    fn parameters_reach_the_text() {
        let en = builtin(&Lang::en());
        let ja = builtin(&Lang::ja());
        let title = Msg::WelcomeTitle {
            situation: Situation::Upgrade,
            app: "Zed",
            version: "2.0",
            installed: "1.0",
        };
        for catalog in [en, ja] {
            let text = catalog.text(&title);
            assert!(
                text.contains("Zed") && text.contains("2.0") && text.contains("1.0"),
                "{text}"
            );
        }
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        let fr = builtin(&Lang::new("fr")).text(&Msg::Next);
        assert_eq!(fr, builtin(&Lang::en()).text(&Msg::Next));
        assert_ne!(builtin(&Lang::new("ja-JP")).text(&Msg::Next), fr);
    }
}
