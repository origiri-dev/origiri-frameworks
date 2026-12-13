//! Japanese wording.

use super::Msg;
use crate::plan::{Action, Situation};
use crate::stage::Stage;

pub(super) fn text(msg: &Msg<'_>) -> String {
    match *msg {
        Msg::WindowTitle { app } => format!("{app} セットアップ"),
        Msg::LanguageLabel => "インストーラーの表示言語".into(),
        Msg::Cancel => "キャンセル".into(),
        Msg::Back => "戻る".into(),
        Msg::Next => "次へ".into(),
        Msg::Finish => "完了".into(),
        Msg::Close => "閉じる".into(),
        Msg::Browse => "参照...".into(),

        Msg::StepWelcome => "ようこそ".into(),
        Msg::StepMaintenance => "メンテナンス".into(),
        Msg::StepComponents => "機能の選択".into(),
        Msg::StepConfirm => "確認".into(),
        Msg::StepFinish => "完了".into(),
        Msg::StepRun(action) => match action {
            Action::Install | Action::Reinstall => "インストール実行",
            Action::Update => "アップデート実行",
            Action::Downgrade => "ダウングレード実行",
            Action::Change => "変更を適用",
            Action::Repair => "修復を実行",
            Action::Uninstall => "削除を実行",
        }
        .into(),
        Msg::SidebarInstalled { version } => format!("インストール済み v{version}"),
        Msg::SidebarVersionChange { from, to } => format!("v{from} -> v{to}"),

        Msg::WelcomeTitle { situation, app, version, installed } => match situation {
            Situation::Fresh => format!("{app} v{version} のインストール"),
            Situation::Upgrade => format!("{app} のアップデート (v{installed} -> v{version})"),
            Situation::Downgrade => format!("{app} のダウングレード (v{installed} -> v{version})"),
            Situation::Reinstall | Situation::Maintenance => format!("{app} v{version} の再インストール"),
        },
        Msg::WelcomeBody { situation, app } => match situation {
            Situation::Fresh => format!("このウィザードでは、{app} をこの PC にインストールします。"),
            Situation::Upgrade => format!("新しいバージョンの {app} をインストールします。設定はそのまま引き継がれます。"),
            Situation::Downgrade => "現在インストールされているバージョンより古いインストーラーです。続行すると、設定を残したままファイルを置き換えます。".into(),
            Situation::Reinstall | Situation::Maintenance => {
                format!("既存の {app} をこのビルドで置き換えます。設定はそのまま保持されます。")
            }
        },
        Msg::InstallFolder => "インストール先".into(),
        Msg::License => "ライセンス".into(),

        Msg::MaintenanceTitle { app } => format!("{app} の変更・修復・アンインストール"),
        Msg::MaintenanceSubtitle => "既存のインストールに対して行う操作を選んでください。".into(),
        Msg::MaintenanceChange => "インストール構成の変更".into(),
        Msg::MaintenanceChangeDesc { app } => format!("{app} のオプション機能を追加または削除します。"),
        Msg::MaintenanceRepair => "インストールの修復".into(),
        Msg::MaintenanceRepairDesc { app } => format!("{app} のプログラムファイルと設定を再構成します。"),
        Msg::MaintenanceUninstall { app } => format!("{app} のアンインストール"),
        Msg::MaintenanceUninstallDesc { app, has_data } => {
            if has_data {
                format!("この PC から {app} を削除します。次の画面でデータを残すか削除するか選べます。")
            } else {
                format!("この PC から {app} を削除します。")
            }
        }

        Msg::ComponentsTitle => "機能の選択".into(),
        Msg::ComponentsSubtitle => "インストールする機能を選んでください。あとから変更できます。".into(),
        Msg::Required => "必須".into(),

        Msg::ConfirmTitle(action) => match action {
            Action::Install => "インストールの確認",
            Action::Update => "アップデートの確認",
            Action::Downgrade => "ダウングレードの確認",
            Action::Reinstall => "再インストールの確認",
            Action::Change => "変更内容の確認",
            Action::Repair => "修復の確認",
            Action::Uninstall => "アンインストールの確認",
        }
        .into(),
        Msg::ConfirmButton(action) => match action {
            Action::Install => "インストール",
            Action::Update => "アップデート",
            Action::Downgrade => "ダウングレード",
            Action::Reinstall => "再インストール",
            Action::Change => "変更を適用",
            Action::Repair => "修復を開始",
            Action::Uninstall => "アンインストール",
        }
        .into(),
        Msg::ConfirmSubtitle { uninstall } => if uninstall {
            "以下の内容を削除します。問題なければ開始してください。"
        } else {
            "以下の内容で実行します。問題なければ開始してください。"
        }
        .into(),
        Msg::LabelAction => "操作".into(),
        Msg::LabelComponents => "機能".into(),
        Msg::LabelRemoving => "削除する機能".into(),
        Msg::LabelWillDelete => "削除するデータ".into(),
        Msg::ActionSummary { action, app, version, installed } => match action {
            Action::Install => format!("{app} v{version} を新規インストール"),
            Action::Update => format!("{app} を v{installed} から v{version} へアップデート"),
            Action::Downgrade => format!("{app} を v{installed} から v{version} へダウングレード"),
            Action::Reinstall => format!("{app} v{version} を再インストール"),
            Action::Change => format!("{app} v{version} の構成を変更"),
            Action::Repair => format!("{app} v{version} を修復"),
            Action::Uninstall => format!("{app} v{version} をアンインストール"),
        },
        Msg::ElevationNote { uninstall } => if uninstall {
            "ファイル削除のため、管理者権限（UAC）の確認が表示されます。"
        } else {
            "ファイルのインストールのため、管理者権限（UAC）の確認が表示されます。"
        }
        .into(),
        Msg::RemoveDataLabel => "データも削除する".into(),
        Msg::RemoveDataDesc { summary } => format!("{summary}を完全に削除します。"),
        Msg::DataKeptNote => "データは削除されずに残ります。".into(),
        Msg::DataRemovedNote => "データも完全に削除されます。".into(),
        Msg::CacheRemovedNote => "キャッシュはどちらの場合も削除されます。".into(),
        Msg::ListSeparator => "・".into(),

        Msg::RunningTitle { app } => format!("{app} が起動しています"),
        Msg::RunningBody { app, exes } => format!("続行するには {app}（{exes}）を終了してください。インストーラーが作業中の内容を変更することはありません。"),
        Msg::RunningRecheck => "もう一度確認".into(),
        Msg::RunningCloseAutomatically => "自動で終了".into(),
        Msg::RunningStillOpen => "まだ起動しています。手動で終了してから、もう一度確認してください。".into(),

        Msg::CancelDialogTitle { app } => format!("{app} のセットアップを終了しますか？"),
        Msg::CancelDialogMessage => "セットアップはまだ完了していません。終了してもよろしいですか？".into(),
        Msg::CancelDialogConfirm => "終了する".into(),
        Msg::CancelDialogKeep => "続ける".into(),

        Msg::ProgressHeading { action, app } => match action {
            Action::Install => format!("{app} をインストールしています..."),
            Action::Update => format!("{app} をアップデートしています..."),
            Action::Downgrade => format!("{app} をダウングレードしています..."),
            Action::Reinstall => format!("{app} を再インストールしています..."),
            Action::Change => format!("{app} の機能を変更しています..."),
            Action::Repair => format!("{app} を修復しています..."),
            Action::Uninstall => format!("{app} をアンインストールしています..."),
        },
        Msg::ProgressWaitNote => "環境によっては完了までしばらくかかる場合があります。ウィンドウを閉じずにお待ちください。".into(),
        Msg::WaitingForElevation => "管理者権限（UAC）の確認を待っています...".into(),
        Msg::StageLabel { stage, app } => match stage {
            Stage::Prepare => "準備をしています...".to_string(),
            Stage::Stop => format!("実行中の {app} のプロセスを停止しています..."),
            Stage::Remove => "古いファイルを削除しています...".to_string(),
            Stage::Copy => "プログラムファイルをコピーしています...".to_string(),
            Stage::Configure => "ショートカットと設定を登録しています...".to_string(),
            Stage::Register => "コンポーネントを登録しています...".to_string(),
            Stage::Verify => "インストール結果を確認しています...".to_string(),
        },

        Msg::BadgeDone => "完了".into(),
        Msg::BadgeFailed => "エラー".into(),
        Msg::BadgeCancelled => "キャンセル".into(),
        Msg::BadgeDelete => "削除".into(),
        Msg::BadgeKeep => "保持".into(),
        Msg::BadgeRemoved => "削除済み".into(),
        Msg::BadgeAbsent => "なし".into(),
        Msg::LabelDataResults => "ユーザーデータ".into(),
        Msg::DoneTitle { action, app, version } => match action {
            Action::Uninstall => format!("{app} をアンインストールしました。"),
            Action::Repair => format!("{app} v{version} を修復しました。"),
            Action::Change => format!("{app} の機能を変更しました。"),
            _ => format!("{app} v{version} のセットアップが完了しました。"),
        },
        Msg::RebootRequired => "使用中だったファイルの置き換えを完了するため、Windows を再起動してください。".into(),
        Msg::FailedTitle { code } => match code {
            Some(code) => format!("処理に失敗しました（コード {code}）。"),
            None => "処理に失敗しました。".into(),
        },
        Msg::CancelledTitle => "キャンセルされました。".into(),
        Msg::CancelledDetail => "管理者権限（UAC）の確認、またはインストーラーの処理が完了前にキャンセルされました。".into(),
        Msg::DataKeptDetail => "データは残されています。".into(),
        Msg::DataRemovedDetail => "データも削除しました。".into(),
        Msg::DataRemoveFailed { detail } => format!("一部のデータを削除できませんでした: {detail}"),
    }
}
