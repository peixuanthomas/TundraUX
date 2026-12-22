#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugDiagnosticsViewModel {
    pub tick_count: u64,
    pub last_key_event: Option<String>,
    pub last_mouse_event: Option<String>,
    pub last_resize_event: Option<String>,
    pub mouse_coordinates: Option<(u16, u16)>,
    pub scroll_direction: Option<String>,
    pub drag_direction: Option<String>,
    pub terminal_flags: Vec<String>,
    pub platform_capability_summary: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiagnosticsTab {
    #[default]
    Health,
    Logs,
    Incidents,
}

impl DiagnosticsTab {
    pub const ALL: [Self; 3] = [Self::Health, Self::Logs, Self::Incidents];

    pub fn label(self) -> String {
        match self {
            Self::Health => i18n::tr!("ui-diagnostics-health"),
            Self::Logs => i18n::tr!("ui-diagnostics-logs"),
            Self::Incidents => i18n::tr!("ui-diagnostics-incidents"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiagnosticsStatus {
    #[default]
    Pass,
    Unsupported,
    Warning,
    Fail,
}

impl From<DiagnosticsStatus> for tundra_sdk::dashboard::CheckStatus {
    fn from(status: DiagnosticsStatus) -> Self {
        match status {
            DiagnosticsStatus::Pass => Self::Pass,
            DiagnosticsStatus::Unsupported => Self::Unsupported,
            DiagnosticsStatus::Warning => Self::Warning,
            DiagnosticsStatus::Fail => Self::Fail,
        }
    }
}

impl DiagnosticsStatus {
    pub fn label(self) -> String {
        match self {
            Self::Pass => i18n::tr!("ui-diagnostics-pass"),
            Self::Unsupported => i18n::tr!("ui-diagnostics-unsupported"),
            Self::Warning => i18n::tr!("ui-diagnostics-warning"),
            Self::Fail => i18n::tr!("ui-diagnostics-failure"),
        }
    }

    pub const fn marker(self) -> &'static str {
        match self {
            Self::Pass => "✓",
            Self::Unsupported => "–",
            Self::Warning => "!",
            Self::Fail => "×",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsCheckViewModel {
    pub id: String,
    pub label: String,
    pub category: String,
    pub status: DiagnosticsStatus,
    pub summary: String,
    pub detail: String,
    pub remediation: String,
    pub repairable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsIncidentViewModel {
    pub id: String,
    pub occurred_at: String,
    pub app: String,
    pub severity: DiagnosticsStatus,
    pub recovery: String,
    pub summary: String,
    pub detail: String,
    pub report_path: String,
    pub restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsLogViewModel {
    pub relative_path: String,
    pub path: String,
    pub modified_at: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsRepairItemViewModel {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticsRepairDialogViewModel {
    pub items: Vec<DiagnosticsRepairItemViewModel>,
    pub selected: usize,
    pub confirm_selected: bool,
    pub scroll_offset: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticsViewModel {
    pub tab: DiagnosticsTab,
    pub sort: Option<crate::TableSort>,
    pub table_columns: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub checks: Vec<DiagnosticsCheckViewModel>,
    pub incidents: Vec<DiagnosticsIncidentViewModel>,
    pub logs: Vec<DiagnosticsLogViewModel>,
    pub selected_check: usize,
    pub selected_incident: usize,
    pub selected_log: usize,
    pub list_window_start: usize,
    /// Keeps a pointer-scrolled viewport from snapping back to the selected row.
    pub list_window_is_explicit: bool,
    pub detail_scroll: usize,
    pub scanning: bool,
    pub can_view_details: bool,
    pub can_repair: bool,
    pub restart_required: bool,
    pub repair_dialog: Option<DiagnosticsRepairDialogViewModel>,
    pub repair_progress: Option<String>,
    pub scanned_at: Option<String>,
}

impl DiagnosticsViewModel {
    pub fn table_data(&self) -> (Vec<String>, Vec<Vec<String>>) {
        if !self.table_columns.is_empty() {
            return (self.table_columns.clone(), self.table_rows.clone());
        }
        match self.tab {
            DiagnosticsTab::Health => (
                vec![
                    i18n::tr!("table-column-name"),
                    i18n::tr!("table-column-category"),
                    i18n::tr!("table-column-status"),
                ],
                self.checks
                    .iter()
                    .map(|r| {
                        vec![
                            r.label.clone(),
                            r.category.clone(),
                            format!("{} {}", r.status.marker(), r.status.label()),
                        ]
                    })
                    .collect(),
            ),
            DiagnosticsTab::Logs => (
                vec![
                    i18n::tr!("table-column-name"),
                    i18n::tr!("table-column-time"),
                    i18n::tr!("table-column-size"),
                ],
                self.logs
                    .iter()
                    .map(|r| {
                        vec![
                            r.relative_path.clone(),
                            r.modified_at.clone(),
                            r.size_bytes.to_string(),
                        ]
                    })
                    .collect(),
            ),
            DiagnosticsTab::Incidents => (
                vec![
                    i18n::tr!("table-column-time"),
                    i18n::tr!("table-column-app"),
                    i18n::tr!("table-column-status"),
                ],
                self.incidents
                    .iter()
                    .map(|r| vec![r.occurred_at.clone(), r.app.clone(), r.severity.label()])
                    .collect(),
            ),
        }
    }

    pub fn selected_check(&self) -> Option<&DiagnosticsCheckViewModel> {
        self.checks.get(self.selected_check)
    }

    pub fn selected_incident(&self) -> Option<&DiagnosticsIncidentViewModel> {
        self.incidents.get(self.selected_incident)
    }

    pub fn selected_log(&self) -> Option<&DiagnosticsLogViewModel> {
        self.logs.get(self.selected_log)
    }

    pub fn item_count(&self) -> usize {
        match self.tab {
            DiagnosticsTab::Health => self.checks.len(),
            DiagnosticsTab::Incidents => self.incidents.len(),
            DiagnosticsTab::Logs if self.can_view_details => self.logs.len(),
            DiagnosticsTab::Logs => 0,
        }
    }

    pub fn selected_index(&self) -> usize {
        match self.tab {
            DiagnosticsTab::Health => self.selected_check,
            DiagnosticsTab::Incidents => self.selected_incident,
            DiagnosticsTab::Logs => self.selected_log,
        }
    }
}
