//! Built-in bilingual (English / Japanese) string catalog for `origiri-installer`.
//!
//! All generic wizard copy is parameterized by [`InstallerSpec`] so consuming
//! apps get consistent EN/JA phrasing out of the box and can switch languages
//! on the first step without restarting.

use crate::msi::MsiProgressStage;
use crate::spec::InstallerSpec;
use crate::wizard::{FeatureSelection, InstallMode, MaintenanceChoice, StepId};

/// Supported built-in installer UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Ja,
}

impl Language {
    pub fn from_code(code: &str) -> Self {
        if code.eq_ignore_ascii_case("ja") {
            Self::Ja
        } else {
            Self::En
        }
    }

    pub const fn as_code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ja => "ja",
        }
    }

    /// Standard `(id, native_label)` pairs for binding to `LanguagePicker`.
    pub const fn picker_items() -> [(&'static str, &'static str); 2] {
        [("en", "English"), ("ja", "日本語")]
    }

    /// Detects the initial UI language from the host OS locale.
    pub fn detect_system() -> Self {
        #[cfg(target_os = "windows")]
        {
            if crate::backend::windows_msi::is_japanese_ui_language() {
                return Self::Ja;
            }
            Self::En
        }
        #[cfg(not(target_os = "windows"))]
        {
            for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Ok(val) = std::env::var(key)
                    && !val.trim().is_empty()
                {
                    if val.to_ascii_lowercase().starts_with("ja") {
                        return Self::Ja;
                    }
                    return Self::En;
                }
            }
            Self::En
        }
    }
}

/// Resolved localized strings for one [`InstallerSpec`] and [`Language`].
#[derive(Debug, Clone)]
pub struct InstallerStrings {
    pub window_title: String,
    pub language_label: String,
    pub btn_cancel: String,
    pub btn_back: String,
    pub btn_next: String,
    pub btn_finish: String,
    pub btn_close: String,
    pub btn_browse: String,

    // Welcome
    pub welcome_subtitle: String,
    pub welcome_body_fresh: String,
    pub welcome_body_update: String,
    pub welcome_body_downgrade: String,
    pub welcome_body_reinstall: String,
    pub label_install_folder: String,
    pub label_license: String,
    pub license_value: String,

    // Maintenance
    pub maint_title: String,
    pub maint_subtitle: String,
    pub maint_change_title: String,
    pub maint_change_desc: String,
    pub maint_repair_title: String,
    pub maint_repair_desc: String,
    pub maint_uninstall_title: String,
    pub maint_uninstall_desc: String,

    // Components
    pub comp_title: String,
    pub comp_subtitle: String,
    pub comp_required: String,

    // Confirm
    pub confirm_subtitle_install: String,
    pub confirm_subtitle_uninstall: String,
    pub label_action: String,
    pub label_components: String,
    pub label_removing: String,
    pub note_install_primary: String,
    pub note_uninstall_primary: String,
    pub note_data_kept: String,
    pub note_data_removed: String,
    pub uninstall_remove_data_label: String,
    pub uninstall_remove_data_desc: String,

    // Cancel confirmation dialog
    pub cancel_dialog_title: String,
    pub cancel_dialog_message: String,
    pub cancel_dialog_confirm: String,
    pub cancel_dialog_keep: String,

    // Progress
    pub progress_wait_note: String,
    pub progress_waiting_uac: String,

    // Finish
    pub finish_badge_ok: String,
    pub finish_badge_err: String,
    pub finish_launch_label: String,
    pub finish_launch_desc: String,
}

impl InstallerStrings {
    pub fn for_spec(spec: &InstallerSpec, lang: Language) -> Self {
        let app = &spec.app_name;
        let data_path = spec
            .user_data
            .as_ref()
            .map(|d| d.display_path.as_str())
            .unwrap_or("");
        let data_contents = spec
            .user_data
            .as_ref()
            .map(|d| d.contents_summary.get(lang))
            .unwrap_or("");

        let (launch_label, launch_desc) = match &spec.launch {
            Some(l) => (
                l.label.get(lang).to_string(),
                l.description.get(lang).to_string(),
            ),
            None => (String::new(), String::new()),
        };

        match lang {
            Language::En => Self {
                window_title: format!("{app} Setup"),
                language_label: "Installer language".to_string(),
                btn_cancel: "Cancel".to_string(),
                btn_back: "Back".to_string(),
                btn_next: "Next".to_string(),
                btn_finish: "Finish".to_string(),
                btn_close: "Close".to_string(),
                btn_browse: "Browse...".to_string(),

                welcome_subtitle: spec.tagline.get(lang).to_string(),
                welcome_body_fresh: spec
                    .welcome_fresh_body
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| format!("This wizard will install {app} on your PC.")),
                welcome_body_update: format!(
                    "A newer version of {app} is ready to install. Your settings and previous component selections will be preserved."
                ),
                welcome_body_downgrade:
                    "This installer is older than the currently installed version. Continuing will replace the installed binaries while keeping your settings."
                        .to_string(),
                welcome_body_reinstall: format!(
                    "This build of {app} will replace the existing installation while keeping your settings."
                ),
                label_install_folder: "Install folder".to_string(),
                label_license: "License".to_string(),
                license_value: spec.license_detail.get(lang).to_string(),

                maint_title: format!("Modify, repair, or remove {app}"),
                maint_subtitle: "Choose what you want to do with the existing installation."
                    .to_string(),
                maint_change_title: "Change components".to_string(),
                maint_change_desc: spec
                    .maintenance_change_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        format!("Add or remove optional components of {app}.")
                    }),
                maint_repair_title: "Repair installation".to_string(),
                maint_repair_desc: spec
                    .maintenance_repair_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        format!("Reinstall program files and shortcuts for {app}.")
                    }),
                maint_uninstall_title: format!("Uninstall {app}"),
                maint_uninstall_desc: spec
                    .maintenance_uninstall_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        if spec.user_data.is_some() {
                            format!(
                                "Remove {app} from this PC. You can choose whether to keep or delete user data on the next step."
                            )
                        } else {
                            format!("Remove {app} from this PC.")
                        }
                    }),

                comp_title: "Choose components".to_string(),
                comp_subtitle: format!("Select the optional components to install with {app}."),
                comp_required: "Required".to_string(),

                confirm_subtitle_install: "Review your choices below before starting.".to_string(),
                confirm_subtitle_uninstall: "Review what will be removed before continuing."
                    .to_string(),
                label_action: "Action".to_string(),
                label_components: "Components".to_string(),
                label_removing: "Removing".to_string(),
                note_install_primary: spec
                    .confirm_install_note
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        "Windows will prompt for administrator permission (UAC) to install files."
                            .to_string()
                    }),
                note_uninstall_primary: spec
                    .confirm_uninstall_note
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        "Windows will prompt for administrator permission (UAC) to remove installed files."
                            .to_string()
                    }),
                note_data_kept: if spec.user_data.is_some() {
                    format!("Your user data in {data_path} will be preserved.")
                } else {
                    String::new()
                },
                note_data_removed: if spec.user_data.is_some() {
                    format!("{data_path} ({data_contents}) will be permanently deleted.")
                } else {
                    String::new()
                },
                uninstall_remove_data_label: "Remove user settings and data".to_string(),
                uninstall_remove_data_desc: if spec.user_data.is_some() {
                    format!("Permanently delete {data_path} ({data_contents})")
                } else {
                    String::new()
                },

                cancel_dialog_title: format!("Exit {app} Setup?"),
                cancel_dialog_message:
                    "Setup has not finished yet. Are you sure you want to exit?".to_string(),
                cancel_dialog_confirm: "Exit Setup".to_string(),
                cancel_dialog_keep: "Continue".to_string(),

                progress_wait_note:
                    "This may take a moment. Please keep this window open until it finishes."
                        .to_string(),
                progress_waiting_uac: "Waiting for administrator permission (UAC)...".to_string(),

                finish_badge_ok: "Completed".to_string(),
                finish_badge_err: "Failed".to_string(),
                finish_launch_label: launch_label,
                finish_launch_desc: launch_desc,
            },
            Language::Ja => Self {
                window_title: format!("{app} セットアップ"),
                language_label: "インストーラーの表示言語".to_string(),
                btn_cancel: "キャンセル".to_string(),
                btn_back: "戻る".to_string(),
                btn_next: "次へ".to_string(),
                btn_finish: "完了".to_string(),
                btn_close: "閉じる".to_string(),
                btn_browse: "参照...".to_string(),

                welcome_subtitle: spec.tagline.get(lang).to_string(),
                welcome_body_fresh: spec
                    .welcome_fresh_body
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        format!("このウィザードでは、{app} をこの PC にインストールします。")
                    }),
                welcome_body_update: format!(
                    "新しいバージョンの {app} をインストールします。設定と前回のコンポーネント選択はそのまま引き継がれます。"
                ),
                welcome_body_downgrade:
                    "現在インストールされているバージョンより古いインストーラーです。続行すると設定を残したまま置き換えます。"
                        .to_string(),
                welcome_body_reinstall: format!(
                    "既存の {app} インストールをこのビルドで置き換えます。設定はそのまま保持されます。"
                ),
                label_install_folder: "インストール先".to_string(),
                label_license: "ライセンス".to_string(),
                license_value: spec.license_detail.get(lang).to_string(),

                maint_title: format!("{app} の変更・修復・アンインストール"),
                maint_subtitle: "既存のインストールに対して行う操作を選んでください。".to_string(),
                maint_change_title: "コンポーネントの変更".to_string(),
                maint_change_desc: spec
                    .maintenance_change_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| format!("{app} のオプション機能を追加または削除します。")),
                maint_repair_title: "インストールの修復".to_string(),
                maint_repair_desc: spec
                    .maintenance_repair_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        format!("{app} のプログラムファイルとショートカットを再構成します。")
                    }),
                maint_uninstall_title: "アンインストール".to_string(),
                maint_uninstall_desc: spec
                    .maintenance_uninstall_desc
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        if spec.user_data.is_some() {
                            format!(
                                "この PC から {app} を削除します。次の画面でユーザーデータを残すか削除するか選べます。"
                            )
                        } else {
                            format!("この PC から {app} を削除します。")
                        }
                    }),

                comp_title: "コンポーネントの選択".to_string(),
                comp_subtitle: format!("{app} と一緒にインストールする機能を選んでください。"),
                comp_required: "必須".to_string(),

                confirm_subtitle_install: "以下の内容で実行します。問題なければ開始してください。"
                    .to_string(),
                confirm_subtitle_uninstall: "以下の内容で削除します。問題なければ開始してください。"
                    .to_string(),
                label_action: "操作".to_string(),
                label_components: "コンポーネント".to_string(),
                label_removing: "削除する機能".to_string(),
                note_install_primary: spec
                    .confirm_install_note
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        "開始時に管理者権限（UAC）の確認が表示されます。".to_string()
                    }),
                note_uninstall_primary: spec
                    .confirm_uninstall_note
                    .as_ref()
                    .map(|t| t.get(lang).to_string())
                    .unwrap_or_else(|| {
                        "ファイル削除のため、管理者権限（UAC）の確認が表示されます。".to_string()
                    }),
                note_data_kept: if spec.user_data.is_some() {
                    format!("{data_path} のユーザーデータは削除されずに残ります。")
                } else {
                    String::new()
                },
                note_data_removed: if spec.user_data.is_some() {
                    format!("{data_path}（{data_contents}）も完全に削除されます。")
                } else {
                    String::new()
                },
                uninstall_remove_data_label: "ユーザー設定とデータも削除する".to_string(),
                uninstall_remove_data_desc: if spec.user_data.is_some() {
                    format!("{data_path}（{data_contents}）を完全に削除します")
                } else {
                    String::new()
                },

                cancel_dialog_title: "セットアップを終了しますか？".to_string(),
                cancel_dialog_message:
                    "セットアップはまだ完了していません。終了してもよろしいですか？".to_string(),
                cancel_dialog_confirm: "終了する".to_string(),
                cancel_dialog_keep: "続ける".to_string(),

                progress_wait_note:
                    "環境によっては完了までしばらくかかる場合があります。ウィンドウを閉じずにお待ちください。"
                        .to_string(),
                progress_waiting_uac: "管理者権限（UAC）の確認を待っています...".to_string(),

                finish_badge_ok: "完了".to_string(),
                finish_badge_err: "エラー".to_string(),
                finish_launch_label: launch_label,
                finish_launch_desc: launch_desc,
            },
        }
    }
}

pub fn step_label(
    lang: Language,
    step: StepId,
    mode: InstallMode,
    maint: MaintenanceChoice,
    same_pkg: bool,
) -> &'static str {
    match (lang, step) {
        (Language::En, StepId::Welcome) => "Welcome",
        (Language::Ja, StepId::Welcome) => "ようこそ",
        (Language::En, StepId::Maintenance) => "Maintenance",
        (Language::Ja, StepId::Maintenance) => "メンテナンス",
        (Language::En, StepId::Components) => "Components",
        (Language::Ja, StepId::Components) => "コンポーネント",
        (Language::En, StepId::Confirm) => "Confirm",
        (Language::Ja, StepId::Confirm) => "確認",
        (Language::En, StepId::Progress) => match (mode, same_pkg, maint) {
            (InstallMode::Upgrade, _, _) => "Update",
            (InstallMode::Downgrade, _, _) => "Downgrade",
            (InstallMode::SameVersion, true, MaintenanceChoice::Change) => "Apply",
            (InstallMode::SameVersion, true, MaintenanceChoice::Repair) => "Repair",
            (InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => "Uninstall",
            _ => "Install",
        },
        (Language::Ja, StepId::Progress) => match (mode, same_pkg, maint) {
            (InstallMode::Upgrade, _, _) => "アップデート実行",
            (InstallMode::Downgrade, _, _) => "ダウングレード実行",
            (InstallMode::SameVersion, true, MaintenanceChoice::Change) => "変更を適用",
            (InstallMode::SameVersion, true, MaintenanceChoice::Repair) => "修復を実行",
            (InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => "削除を実行",
            _ => "インストール実行",
        },
        (Language::En, StepId::Finish) => "Finish",
        (Language::Ja, StepId::Finish) => "完了",
    }
}

pub fn welcome_title(
    lang: Language,
    app_name: &str,
    mode: InstallMode,
    installed_ver: Option<&str>,
    bundled_ver: &str,
) -> String {
    match (lang, mode) {
        (Language::En, InstallMode::FreshInstall) => format!("Install {app_name} v{bundled_ver}"),
        (Language::Ja, InstallMode::FreshInstall) => {
            format!("{app_name} v{bundled_ver} のインストール")
        }
        (Language::En, InstallMode::Upgrade) => format!(
            "Update {app_name} (v{} -> v{bundled_ver})",
            installed_ver.unwrap_or("?")
        ),
        (Language::Ja, InstallMode::Upgrade) => format!(
            "{app_name} のアップデート (v{} -> v{bundled_ver})",
            installed_ver.unwrap_or("?")
        ),
        (Language::En, InstallMode::Downgrade) => format!(
            "Downgrade {app_name} (v{} -> v{bundled_ver})",
            installed_ver.unwrap_or("?")
        ),
        (Language::Ja, InstallMode::Downgrade) => format!(
            "{app_name} のダウングレード (v{} -> v{bundled_ver})",
            installed_ver.unwrap_or("?")
        ),
        (Language::En, InstallMode::SameVersion) => format!("Reinstall {app_name} v{bundled_ver}"),
        (Language::Ja, InstallMode::SameVersion) => {
            format!("{app_name} v{bundled_ver} の再インストール")
        }
    }
}

pub fn confirm_title_and_button(
    lang: Language,
    mode: InstallMode,
    same_pkg: bool,
    maint: MaintenanceChoice,
) -> (&'static str, &'static str, bool) {
    match (lang, mode, same_pkg, maint) {
        (Language::En, InstallMode::FreshInstall, _, _) => ("Ready to install", "Install", false),
        (Language::Ja, InstallMode::FreshInstall, _, _) => {
            ("インストールの確認", "インストール", false)
        }
        (Language::En, InstallMode::Upgrade, _, _) => ("Ready to update", "Update", false),
        (Language::Ja, InstallMode::Upgrade, _, _) => ("アップデートの確認", "アップデート", false),
        (Language::En, InstallMode::Downgrade, _, _) => ("Ready to downgrade", "Downgrade", false),
        (Language::Ja, InstallMode::Downgrade, _, _) => {
            ("ダウングレードの確認", "ダウングレード", false)
        }
        (Language::En, InstallMode::SameVersion, false, _) => {
            ("Ready to reinstall", "Reinstall", false)
        }
        (Language::Ja, InstallMode::SameVersion, false, _) => {
            ("再インストールの確認", "再インストール", false)
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            ("Ready to apply changes", "Apply", false)
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            ("変更内容の確認", "変更を適用", false)
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            ("Ready to repair", "Repair", false)
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            ("修復の確認", "修復を開始", false)
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            ("Ready to uninstall", "Uninstall", true)
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            ("アンインストールの確認", "アンインストール", true)
        }
    }
}

pub fn action_summary_text(
    lang: Language,
    app_name: &str,
    mode: InstallMode,
    same_pkg: bool,
    maint: MaintenanceChoice,
    installed_ver: Option<&str>,
    bundled_ver: &str,
) -> String {
    match (lang, mode, same_pkg, maint) {
        (Language::En, InstallMode::FreshInstall, _, _) => {
            format!("Install {app_name} v{bundled_ver}")
        }
        (Language::Ja, InstallMode::FreshInstall, _, _) => {
            format!("{app_name} v{bundled_ver} を新規インストール")
        }
        (Language::En, InstallMode::Upgrade, _, _) => format!(
            "Update {app_name} v{} -> v{bundled_ver}",
            installed_ver.unwrap_or("?")
        ),
        (Language::Ja, InstallMode::Upgrade, _, _) => format!(
            "{app_name} を v{} から v{bundled_ver} へアップデート",
            installed_ver.unwrap_or("?")
        ),
        (Language::En, InstallMode::Downgrade, _, _) => format!(
            "Downgrade {app_name} v{} -> v{bundled_ver}",
            installed_ver.unwrap_or("?")
        ),
        (Language::Ja, InstallMode::Downgrade, _, _) => format!(
            "{app_name} を v{} から v{bundled_ver} へダウングレード",
            installed_ver.unwrap_or("?")
        ),
        (Language::En, InstallMode::SameVersion, false, _) => {
            format!("Reinstall {app_name} v{bundled_ver}")
        }
        (Language::Ja, InstallMode::SameVersion, false, _) => {
            format!("{app_name} v{bundled_ver} を再インストール")
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            format!("Change installed components of {app_name} v{bundled_ver}")
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            format!("{app_name} v{bundled_ver} のコンポーネント構成を変更")
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            format!("Repair {app_name} v{bundled_ver}")
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            format!("{app_name} v{bundled_ver} を修復")
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            format!("Uninstall {app_name} v{bundled_ver}")
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            format!("{app_name} v{bundled_ver} をアンインストール")
        }
    }
}

pub fn progress_heading(
    lang: Language,
    app_name: &str,
    mode: InstallMode,
    same_pkg: bool,
    maint: MaintenanceChoice,
) -> String {
    match (lang, mode, same_pkg, maint) {
        (Language::En, InstallMode::Upgrade, _, _) => format!("Updating {app_name}..."),
        (Language::Ja, InstallMode::Upgrade, _, _) => {
            format!("{app_name} をアップデートしています...")
        }
        (Language::En, InstallMode::Downgrade, _, _) => format!("Downgrading {app_name}..."),
        (Language::Ja, InstallMode::Downgrade, _, _) => {
            format!("{app_name} をダウングレードしています...")
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            "Applying component changes...".to_string()
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Change) => {
            "コンポーネントの変更を適用しています...".to_string()
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            format!("Repairing {app_name}...")
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Repair) => {
            format!("{app_name} を修復しています...")
        }
        (Language::En, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            format!("Uninstalling {app_name}...")
        }
        (Language::Ja, InstallMode::SameVersion, true, MaintenanceChoice::Uninstall) => {
            format!("{app_name} をアンインストールしています...")
        }
        (Language::En, _, _, _) => format!("Installing {app_name}..."),
        (Language::Ja, _, _, _) => format!("{app_name} をインストールしています..."),
    }
}

pub fn msi_stage_label(lang: Language, app_name: &str, stage: MsiProgressStage) -> String {
    match (lang, stage) {
        (Language::En, MsiProgressStage::Preparing) => "Preparing Windows Installer...".to_string(),
        (Language::Ja, MsiProgressStage::Preparing) => "インストールの準備をしています...".to_string(),
        (Language::En, MsiProgressStage::StoppingServices) => {
            format!("Stopping running {app_name} services...")
        }
        (Language::Ja, MsiProgressStage::StoppingServices) => {
            format!("実行中の {app_name} サービスを停止しています...")
        }
        (Language::En, MsiProgressStage::RemovingOldFiles) => {
            "Removing previous program files...".to_string()
        }
        (Language::Ja, MsiProgressStage::RemovingOldFiles) => {
            "古いプログラムファイルを削除しています...".to_string()
        }
        (Language::En, MsiProgressStage::CopyingFiles) => "Copying program files...".to_string(),
        (Language::Ja, MsiProgressStage::CopyingFiles) => {
            "プログラムファイルをコピーしています...".to_string()
        }
        (Language::En, MsiProgressStage::ConfiguringShortcuts) => {
            "Creating shortcuts and registry entries...".to_string()
        }
        (Language::Ja, MsiProgressStage::ConfiguringShortcuts) => {
            "ショートカットと設定情報を登録しています...".to_string()
        }
        (Language::En, MsiProgressStage::ConfiguringFirewall) => {
            "Configuring Windows Firewall rules...".to_string()
        }
        (Language::Ja, MsiProgressStage::ConfiguringFirewall) => {
            "Windows ファイアウォールを設定しています...".to_string()
        }
        (Language::En, MsiProgressStage::RegisteringTasks) => {
            "Registering and starting logon tasks...".to_string()
        }
        (Language::Ja, MsiProgressStage::RegisteringTasks) => {
            "自動起動タスクを登録・起動しています...".to_string()
        }
        (Language::En, MsiProgressStage::RemovingTasks) => {
            "Removing logon autostart tasks...".to_string()
        }
        (Language::Ja, MsiProgressStage::RemovingTasks) => {
            "自動起動タスクを削除しています...".to_string()
        }
    }
}

pub fn format_selected_components(
    lang: Language,
    spec: &InstallerSpec,
    selection: &FeatureSelection,
) -> String {
    let sep = match lang {
        Language::En => ", ",
        Language::Ja => " / ",
    };
    spec.components
        .iter()
        .filter(|c| c.required || selection.is_selected(&c.id))
        .map(|c| c.label.get(lang))
        .collect::<Vec<_>>()
        .join(sep)
}

pub fn format_removed_components(
    lang: Language,
    spec: &InstallerSpec,
    prev: &FeatureSelection,
    next: &FeatureSelection,
) -> String {
    let sep = match lang {
        Language::En => ", ",
        Language::Ja => " / ",
    };
    next.removed_components(prev, &spec.components)
        .into_iter()
        .map(|c| c.label.get(lang))
        .collect::<Vec<_>>()
        .join(sep)
}
