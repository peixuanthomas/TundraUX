use crate::DiagnosticsViewModel;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LogsCategory {
    #[default]
    Ux,
    Linux,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogsEventViewModel {
    pub id: String,
    pub timestamp: String,
    pub time_label: String,
    pub level: String,
    pub level_order: u8,
    pub status: crate::DiagnosticsStatus,
    pub module: String,
    pub operation: String,
    pub summary: String,
    pub detail: String,
    pub incident_id: Option<String>,
}

pub struct LogsEventFields<'a> {
    pub run_id: Option<&'a str>,
    pub operation_id: Option<&'a str>,
    pub task_id: Option<&'a str>,
    pub phase: tundra_sdk::Text,
    pub error_code: Option<&'a str>,
    pub os_error_code: Option<i64>,
    pub error_chain: &'a [String],
    pub source_path: Option<&'a std::path::Path>,
    pub target_path: Option<&'a std::path::Path>,
    pub repeat_count: u64,
    pub retry_count: u64,
    pub timestamp_note: Option<&'a str>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogsViewModel {
    pub show_title: bool,
    pub category: LogsCategory,
    pub sort: Option<crate::TableSort>,
    pub diagnostics: DiagnosticsViewModel,
    pub events: Vec<LogsEventViewModel>,
    pub selected_event: usize,
    pub scroll_offset: usize,
    pub detail_scroll: usize,
    pub linux_available: bool,
    pub can_view_system: bool,
    pub loading: bool,
    pub filter_summary: String,
    pub level_filter: String,
    pub following: bool,
    pub new_events: usize,
    pub expert_open: bool,
    pub expert_focus: Option<usize>,
    pub more_selected: Option<usize>,
    pub filter_form: Option<crate::ManagementForm>,
    pub selected_file: bool,
}

impl LogsViewModel {
    pub const TABLE_COLUMNS: usize = 5;
}
