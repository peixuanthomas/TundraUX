//! Authorized facts for the application's public summaries and copied reports.
use super::CheckStatus;
use crate::Text;

#[derive(Debug, Clone, Copy)]
pub enum Category {
    Environment,
    Paths,
    Storage,
    Assets,
}

pub struct Check<'a> {
    pub category: Category,
    pub status: CheckStatus,
    pub status_label: &'a str,
    pub label: &'a str,
    pub detail: Option<&'a str>,
}

pub struct Incident<'a> {
    pub severity: String,
    pub time: String,
    pub id: &'a str,
    pub summary: &'a str,
}

pub struct ReportRules {
    pub public_summary: fn(Category, CheckStatus) -> Text,
    pub copied_report: fn(
        checks: &[Check<'_>],
        warnings: bool,
        log_count: usize,
        incident_count: usize,
        incidents: &mut dyn Iterator<Item = Incident<'_>>,
    ) -> String,
}
