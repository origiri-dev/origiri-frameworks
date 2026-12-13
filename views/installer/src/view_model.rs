//! Complete, toolkit-independent snapshot of everything [`InstallerView`] displays.
//!
//! Built in one pass from [`crate::session::Session`] and pushed into Slint in one
//! call with [`slint_state!`], eliminating hand-written per-property UI sync code.

use crate::wizard::StepView;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageOption {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRowView {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentRowView {
    pub id: String,
    pub label: String,
    pub description: String,
    pub required: bool,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentGroupView {
    /// Empty string for the top ungrouped card; otherwise the `GroupId`.
    pub id: String,
    pub title: String,
    pub description: String,
    pub badge: String,
    pub badge_accent: bool,
    pub collapsible: bool,
    pub expanded: bool,
    pub items: Vec<ComponentRowView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLocationRowView {
    pub path: String,
    pub summary: String,
    pub will_delete: bool,
    pub badge: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataOutcomeRowView {
    pub path: String,
    pub badge: String,
    pub badge_variant: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunningBlockView {
    pub active: bool,
    pub body: String,
    pub processes: Vec<String>,
    pub can_close_automatically: bool,
    pub still_open: bool,
    pub still_open_note: String,
    pub close_text: String,
    pub recheck_text: String,
}

/// Complete display state of the wizard at one instant.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewModel {
    // Window & sidebar chrome
    pub window_title: String,
    pub app_name: String,
    pub version_badge: String,
    pub sidebar_status: String,
    pub sidebar_footer: String,
    pub steps: Vec<StepView>,

    // Navigation & cancel dialog
    pub current_page: String,
    pub page_title: String,
    pub page_subtitle: String,
    pub cancel_text: String,
    pub back_text: String,
    pub primary_text: String,
    pub primary_destructive: bool,
    pub can_go_back: bool,
    pub show_cancel: bool,
    pub is_busy: bool,
    pub cancel_dialog_title: String,
    pub cancel_dialog_message: String,
    pub cancel_dialog_confirm: String,
    pub cancel_dialog_keep: String,

    // Language picker
    pub show_language_picker: bool,
    pub language_label: String,
    pub language_code: String,
    pub languages: Vec<LanguageOption>,

    // Welcome page
    pub welcome_body: String,
    pub install_dir: String,
    pub destination_editable: bool,
    pub browse_text: String,
    pub install_folder_label: String,
    pub license_label: String,
    pub license_value: String,

    // Maintenance page
    pub show_maintenance_change: bool,
    pub maintenance_choice: String,
    pub maint_change_title: String,
    pub maint_change_desc: String,
    pub maint_repair_title: String,
    pub maint_repair_desc: String,
    pub maint_uninstall_title: String,
    pub maint_uninstall_desc: String,

    // Components page
    pub required_badge_text: String,
    pub component_groups: Vec<ComponentGroupView>,

    // Confirm page
    pub confirm_summary_rows: Vec<SummaryRowView>,
    pub confirm_notes: Vec<String>,
    pub has_data_locations: bool,
    pub show_remove_user_data: bool,
    pub remove_user_data: bool,
    pub remove_data_label: String,
    pub remove_data_desc: String,
    pub data_locations_label: String,
    pub data_locations: Vec<DataLocationRowView>,

    // Running-guard page
    pub running: RunningBlockView,

    // Progress page
    pub progress_heading: String,
    pub progress_detail: String,
    pub progress_percent_text: String,
    pub progress_value: f32,
    pub progress_indeterminate: bool,
    pub progress_wait_note: String,

    // Finish page
    pub finished_ok: bool,
    pub finish_badge: String,
    pub finish_badge_variant: String,
    pub finish_title: String,
    pub finish_detail: String,
    pub data_results_label: String,
    pub finish_data_outcomes: Vec<DataOutcomeRowView>,
    pub show_launch_option: bool,
    pub launch_on_finish: bool,
    pub finish_launch_label: String,
    pub finish_launch_desc: String,
}

/// Converts a [`ViewModel`] into the consuming application's Slint-generated
/// `InstallerState` struct in one expression.
///
/// The root `.slint` file compiled by the application must re-export the structs
/// from `@origiri-installer/installer_view.slint`:
/// `InstallerState`, `StepItem`, `ToggleItem`, `SummaryItem`, `ComponentItem`,
/// `ComponentGroupItem`, `DataLocationItem`, `DataOutcomeItem`, `RunningBlock`.
#[macro_export]
macro_rules! slint_state {
    ($vm:expr) => {{
        fn to_model<T: ::std::clone::Clone + 'static>(
            vec: ::std::vec::Vec<T>,
        ) -> ::slint::ModelRc<T> {
            ::slint::ModelRc::from(::std::rc::Rc::new(::slint::VecModel::from(vec)))
        }
        let vm: &$crate::ViewModel = &$vm;
        let s = |text: &str| ::slint::SharedString::from(text);

        let steps: ::std::vec::Vec<StepItem> = vm
            .steps
            .iter()
            .map(|st| StepItem {
                number: s(&st.number),
                label: s(&st.label),
                kind: s(st.kind.as_str()),
                state: s(st.state.as_str()),
                is_first: st.is_first,
                has_next: st.has_next,
                prev_connector_done: st.prev_connector_done,
                connector_done: st.connector_done,
            })
            .collect();

        let languages: ::std::vec::Vec<ToggleItem> = vm
            .languages
            .iter()
            .map(|lang| ToggleItem {
                id: s(&lang.id),
                label: s(&lang.label),
                icon: ::slint::Image::default(),
                has_icon: false,
            })
            .collect();

        let groups: ::std::vec::Vec<ComponentGroupItem> = vm
            .component_groups
            .iter()
            .map(|g| {
                let items: ::std::vec::Vec<ComponentItem> = g
                    .items
                    .iter()
                    .map(|item| ComponentItem {
                        id: s(&item.id),
                        label: s(&item.label),
                        description: s(&item.description),
                        required: item.required,
                        checked: item.checked,
                    })
                    .collect();
                ComponentGroupItem {
                    id: s(&g.id),
                    title: s(&g.title),
                    description: s(&g.description),
                    badge: s(&g.badge),
                    badge_accent: g.badge_accent,
                    collapsible: g.collapsible,
                    expanded: g.expanded,
                    items: to_model(items),
                }
            })
            .collect();

        let summary_rows: ::std::vec::Vec<SummaryItem> = vm
            .confirm_summary_rows
            .iter()
            .map(|row| SummaryItem {
                label: s(&row.label),
                value: s(&row.value),
            })
            .collect();

        let notes: ::std::vec::Vec<::slint::SharedString> =
            vm.confirm_notes.iter().map(|n| s(n)).collect();

        let locations: ::std::vec::Vec<DataLocationItem> = vm
            .data_locations
            .iter()
            .map(|loc| DataLocationItem {
                path: s(&loc.path),
                summary: s(&loc.summary),
                will_delete: loc.will_delete,
                badge: s(&loc.badge),
            })
            .collect();

        let outcomes: ::std::vec::Vec<DataOutcomeItem> = vm
            .finish_data_outcomes
            .iter()
            .map(|out| DataOutcomeItem {
                path: s(&out.path),
                badge: s(&out.badge),
                badge_variant: s(&out.badge_variant),
                error: s(&out.error),
            })
            .collect();

        let processes: ::std::vec::Vec<::slint::SharedString> =
            vm.running.processes.iter().map(|p| s(p)).collect();

        InstallerState {
            window_title: s(&vm.window_title),
            app_name: s(&vm.app_name),
            version_badge: s(&vm.version_badge),
            sidebar_status: s(&vm.sidebar_status),
            sidebar_footer: s(&vm.sidebar_footer),
            steps: to_model(steps),

            current_page: s(&vm.current_page),
            page_title: s(&vm.page_title),
            page_subtitle: s(&vm.page_subtitle),
            cancel_text: s(&vm.cancel_text),
            back_text: s(&vm.back_text),
            primary_text: s(&vm.primary_text),
            primary_destructive: vm.primary_destructive,
            can_go_back: vm.can_go_back,
            show_cancel: vm.show_cancel,
            is_busy: vm.is_busy,
            cancel_dialog_title: s(&vm.cancel_dialog_title),
            cancel_dialog_message: s(&vm.cancel_dialog_message),
            cancel_dialog_confirm: s(&vm.cancel_dialog_confirm),
            cancel_dialog_keep: s(&vm.cancel_dialog_keep),

            show_language_picker: vm.show_language_picker,
            language_label: s(&vm.language_label),
            language_code: s(&vm.language_code),
            language_items: to_model(languages),

            welcome_body: s(&vm.welcome_body),
            install_dir: s(&vm.install_dir),
            destination_editable: vm.destination_editable,
            browse_text: s(&vm.browse_text),
            install_folder_label: s(&vm.install_folder_label),
            license_label: s(&vm.license_label),
            license_value: s(&vm.license_value),

            show_maintenance_change: vm.show_maintenance_change,
            maintenance_choice: s(&vm.maintenance_choice),
            maint_change_title: s(&vm.maint_change_title),
            maint_change_desc: s(&vm.maint_change_desc),
            maint_repair_title: s(&vm.maint_repair_title),
            maint_repair_desc: s(&vm.maint_repair_desc),
            maint_uninstall_title: s(&vm.maint_uninstall_title),
            maint_uninstall_desc: s(&vm.maint_uninstall_desc),

            required_badge_text: s(&vm.required_badge_text),
            component_groups: to_model(groups),

            confirm_summary_rows: to_model(summary_rows),
            confirm_notes: to_model(notes),
            has_data_locations: vm.has_data_locations,
            show_remove_user_data: vm.show_remove_user_data,
            remove_user_data: vm.remove_user_data,
            remove_data_label: s(&vm.remove_data_label),
            remove_data_desc: s(&vm.remove_data_desc),
            data_locations_label: s(&vm.data_locations_label),
            data_locations: to_model(locations),

            running: RunningBlock {
                active: vm.running.active,
                body: s(&vm.running.body),
                processes: to_model(processes),
                can_close_automatically: vm.running.can_close_automatically,
                still_open: vm.running.still_open,
                still_open_note: s(&vm.running.still_open_note),
                close_text: s(&vm.running.close_text),
                recheck_text: s(&vm.running.recheck_text),
            },

            progress_heading: s(&vm.progress_heading),
            progress_detail: s(&vm.progress_detail),
            progress_percent_text: s(&vm.progress_percent_text),
            progress_value: vm.progress_value,
            progress_indeterminate: vm.progress_indeterminate,
            progress_wait_note: s(&vm.progress_wait_note),

            finished_ok: vm.finished_ok,
            finish_badge: s(&vm.finish_badge),
            finish_badge_variant: s(&vm.finish_badge_variant),
            finish_title: s(&vm.finish_title),
            finish_detail: s(&vm.finish_detail),
            data_results_label: s(&vm.data_results_label),
            finish_data_outcomes: to_model(outcomes),
            show_launch_option: vm.show_launch_option,
            launch_on_finish: vm.launch_on_finish,
            finish_launch_label: s(&vm.finish_launch_label),
            finish_launch_desc: s(&vm.finish_launch_desc),
        }
    }};
}
