use crate::diagnostics_summary;
use tundra_sdk::{Text, dashboard::CheckStatus, msg};

#[derive(Debug, Clone, Copy)]
pub enum Category {
    Environment,
    Paths,
    Storage,
    Assets,
}

pub fn public_summary(category: Category, status: CheckStatus) -> Text {
    match (category, status) {
        (Category::Environment, CheckStatus::Pass) => {
            msg!("app-system-status-environment-check-passed")
        }
        (Category::Environment, CheckStatus::Unsupported) => {
            msg!("app-system-status-environment-capability-is-unsupported")
        }
        (Category::Environment, CheckStatus::Warning) => {
            msg!("app-system-status-environment-check-needs-review")
        }
        (Category::Environment, CheckStatus::Fail) => {
            msg!("app-system-status-environment-check-failed")
        }
        (Category::Paths, CheckStatus::Pass) => {
            msg!("app-system-status-application-path-is-accessible")
        }
        (Category::Paths, CheckStatus::Unsupported) => {
            msg!("app-system-status-application-path-capability-is-unsupported")
        }
        (Category::Paths, CheckStatus::Warning) => {
            msg!("app-system-status-application-path-needs-attention")
        }
        (Category::Paths, CheckStatus::Fail) => {
            msg!("app-system-status-application-path-check-failed")
        }
        (Category::Storage, CheckStatus::Pass) => {
            msg!("app-system-status-storage-document-is-healthy")
        }
        (Category::Storage, CheckStatus::Unsupported) => {
            msg!("app-system-status-storage-capability-is-unsupported")
        }
        (Category::Storage, CheckStatus::Warning) => {
            msg!("app-system-status-storage-document-needs-attention")
        }
        (Category::Storage, CheckStatus::Fail) => {
            msg!("app-system-status-storage-document-check-failed")
        }
        (Category::Assets, CheckStatus::Pass) => {
            msg!("app-system-status-required-asset-is-available")
        }
        (Category::Assets, CheckStatus::Unsupported) => {
            msg!("app-system-status-required-asset-capability-is-unsupported")
        }
        (Category::Assets, CheckStatus::Warning) => {
            msg!("app-system-status-required-asset-needs-attention")
        }
        (Category::Assets, CheckStatus::Fail) => {
            msg!("app-system-status-required-asset-check-failed")
        }
    }
    .into()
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

/// Only authorized details and incident rows are supplied by the host.
pub fn copied_report<'a>(
    checks: &[Check<'_>],
    warnings: bool,
    log_count: usize,
    incident_count: usize,
    incidents: impl Iterator<Item = Incident<'a>>,
) -> String {
    let summary = diagnostics_summary(
        checks.iter().map(|check| check.status),
        warnings,
        log_count,
        incident_count,
    );
    let mut lines = vec![msg!("app-system-status-report-title").render_current()];
    lines.extend(summary.into_iter().map(|line| line.render_current()));
    for check in checks {
        let detail = check
            .detail
            .map(str::to_owned)
            .unwrap_or_else(|| public_summary(check.category, check.status).render_current());
        lines.push(format!(
            "[{}] {}: {detail}",
            check.status_label, check.label
        ));
    }
    for incident in incidents {
        lines.push(format!(
            "[{}] {} {}: {}",
            incident.severity, incident.time, incident.id, incident.summary
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_summaries_cover_each_category_and_outcome_in_both_languages() {
        for language in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(language, || {
                    for category in [
                        Category::Environment,
                        Category::Paths,
                        Category::Storage,
                        Category::Assets,
                    ] {
                        let mut summaries = std::collections::HashSet::new();
                        for status in [
                            CheckStatus::Pass,
                            CheckStatus::Unsupported,
                            CheckStatus::Warning,
                            CheckStatus::Fail,
                        ] {
                            let text = public_summary(category, status).render_current();
                            assert!(!text.is_empty() && !text.contains("app-system-status-"));
                            assert!(summaries.insert(text));
                        }
                    }
                })
                .unwrap();
        }
    }
}
