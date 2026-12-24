use std::collections::HashSet;
use tundra_sdk::dashboard::{
    CheckStatus, RepairTarget, Severity,
    diagnostics::{DiagnosticOverview, DiagnosticRules, Jobs, RepairNotice, RepairOutcome},
};
use tundra_sdk::{Text, msg};

/// Return indices from this scan only. The service retains the actual repair actions.
pub fn repair_plan(
    targets: &[Option<RepairTarget<'_>>],
    selected: Option<usize>,
) -> Result<Vec<usize>, Text> {
    if let Some(index) = selected {
        return match targets.get(index) {
            Some(Some(_)) => Ok(vec![index]),
            _ => Err(msg!("app-system-status-check-no-repair").into()),
        };
    }
    let mut seen = HashSet::new();
    let mut plan = targets
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(index, target)| {
            target
                .filter(|target| seen.insert(*target))
                .map(|target| (index, target))
        })
        .collect::<Vec<_>>();
    if plan.is_empty() {
        return Err(msg!("app-system-status-no-repairs").into());
    }
    // Create missing directories first. Storage repairs can require a restart.
    plan.sort_by_cached_key(|&(_, target)| match target {
        RepairTarget::Directory(path) => (0, path.to_path_buf()),
        RepairTarget::Theme(root, file) => (1, root.join(file)),
        RepairTarget::Storage(kind) => (2, std::path::PathBuf::from(kind)),
    });
    Ok(plan.into_iter().map(|(index, _)| index).collect())
}

#[derive(Default)]
pub struct CheckSummary {
    pass: usize,
    unsupported: usize,
    warning: usize,
    fail: usize,
    pub preview: Vec<usize>,
}

impl FromIterator<CheckStatus> for CheckSummary {
    fn from_iter<T: IntoIterator<Item = CheckStatus>>(checks: T) -> Self {
        let mut result = Self::default();
        for (index, status) in checks.into_iter().enumerate() {
            match status {
                CheckStatus::Pass => result.pass += 1,
                CheckStatus::Unsupported => result.unsupported += 1,
                CheckStatus::Warning => result.warning += 1,
                CheckStatus::Fail => result.fail += 1,
            }
            if status != CheckStatus::Pass && result.preview.len() < 3 {
                result.preview.push(index);
            }
        }
        result
    }
}

impl CheckSummary {
    pub fn severity(&self) -> Severity {
        if self.fail > 0 {
            Severity::Critical
        } else if self.warning > 0 {
            Severity::Warning
        } else {
            Severity::Healthy
        }
    }

    pub fn headline(&self) -> Text {
        if self.severity() == Severity::Healthy {
            msg!("app-system-status-no-issues").into()
        } else {
            msg!(
                "app-system-status-issues",
                failures = self.fail,
                warnings = self.warning
            )
            .into()
        }
    }
}

pub fn diagnostics_summary(
    checks: impl IntoIterator<Item = CheckStatus>,
    has_warnings: bool,
    log_count: usize,
    incident_count: usize,
) -> [Text; 4] {
    let CheckSummary {
        pass,
        unsupported,
        warning,
        fail,
        ..
    } = checks.into_iter().collect();
    let status = if fail > 0 {
        msg!("app-system-status-report-fail")
    } else if warning > 0 || has_warnings {
        msg!("app-system-status-report-warning")
    } else if unsupported > 0 {
        msg!("app-system-status-report-unsupported")
    } else {
        msg!("app-system-status-report-pass")
    };
    [
        status.into(),
        msg!(
            "app-system-status-report-checks",
            pass = pass,
            unsupported = unsupported,
            warning = warning,
            fail = fail
        )
        .into(),
        msg!("app-system-status-report-logs", count = log_count).into(),
        msg!("app-system-status-report-incidents", count = incident_count).into(),
    ]
}

pub fn queue_scan(jobs: &mut Jobs) {
    jobs.queued_scan = true;
}

pub fn request_scan(jobs: &mut Jobs) -> Result<(), Text> {
    if jobs.busy {
        queue_scan(jobs);
        return Err(msg!("app-system-status-scan-queued").into());
    }
    Ok(())
}

pub fn scanning(jobs: &mut Jobs) -> Text {
    jobs.busy = true;
    msg!("app-system-status-scanning").into()
}

pub fn starting_repairs(jobs: &mut Jobs, count: usize) {
    jobs.busy = true;
    jobs.progress = Some(msg!("app-system-status-repair-start", arg1 = count).into());
}

pub fn repairing(jobs: &mut Jobs, completed: usize, total: usize, label: Text) {
    jobs.progress = Some(
        msg!(
            "app-system-status-repair-progress",
            arg1 = completed.saturating_add(1),
            arg2 = total,
            label = label
        )
        .into(),
    );
}

/// Return true if one deferred scan should be submitted.
pub fn finish(jobs: &mut Jobs, cancelled: bool, restart_required: bool) -> bool {
    let previous = std::mem::take(jobs);
    previous.queued_scan && !cancelled && !restart_required
}
pub fn repair_outcome(
    results: impl Iterator<Item = (bool, bool)>,
    restart_required: bool,
    cancelled: bool,
) -> RepairOutcome {
    let (mut succeeded, mut failed, mut backups) = (0usize, 0usize, 0usize);
    for (success, backup) in results {
        succeeded += usize::from(success);
        failed += usize::from(!success);
        backups += usize::from(backup);
    }
    let summary = msg!(
        "app-system-status-repair-summary",
        succeeded = succeeded,
        failed = failed,
        arg1 = if backups == 0 {
            Text::from("")
        } else {
            Text::from(msg!("app-system-status-repair-backups", backups = backups))
        }
    )
    .into();
    let notice = if restart_required {
        RepairNotice::Restart(msg!("app-system-status-repair-restart").into())
    } else if failed > 0 {
        RepairNotice::Failed(msg!("app-system-status-repair-failed", failed = failed).into())
    } else if cancelled {
        RepairNotice::Cancelled
    } else {
        RepairNotice::Completed(msg!("app-system-status-repair-completed").into())
    };
    RepairOutcome { summary, notice }
}

pub const RULES: DiagnosticRules = DiagnosticRules {
    overview: |checks| {
        let summary: CheckSummary = checks.collect();
        DiagnosticOverview {
            severity: summary.severity(),
            headline: summary.headline(),
            preview: summary.preview,
        }
    },
    repair_plan,
    repair_outcome: |results, restart, cancelled| repair_outcome(results, restart, cancelled),
    queue_scan,
    request_scan,
    scanning,
    starting_repairs,
    repairing,
    finish,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_scans_coalesce_and_stop_after_cancellation_or_restart() {
        for (cancelled, restart, ready) in [
            (false, false, true),
            (true, false, false),
            (false, true, false),
        ] {
            let mut jobs = Jobs::default();
            request_scan(&mut jobs).unwrap();
            scanning(&mut jobs);
            assert!(jobs.busy());
            assert!(request_scan(&mut jobs).is_err());
            assert!(request_scan(&mut jobs).is_err());
            assert_eq!(finish(&mut jobs, cancelled, restart), ready);
            assert!(!finish(&mut jobs, false, false));
            assert_eq!(jobs, Jobs::default());
        }
    }

    #[test]
    fn repair_status_counts_backups_and_prioritizes_restart_then_failures() {
        let mut jobs = Jobs::default();
        starting_repairs(&mut jobs, 3);
        repairing(&mut jobs, 1, 3, Text::from("storage"));
        let results = [(true, true), (true, false), (false, false)];
        let outcome = repair_outcome(results.into_iter(), false, true);
        assert!(matches!(outcome.notice, RepairNotice::Failed(_)));
        assert!(matches!(
            repair_outcome(results.into_iter(), true, true).notice,
            RepairNotice::Restart(_)
        ));
        assert!(matches!(
            repair_outcome([].into_iter(), false, true).notice,
            RepairNotice::Cancelled
        ));
        let successful = repair_outcome([(true, false)].into_iter(), false, false);
        assert!(matches!(successful.notice, RepairNotice::Completed(_)));
        for (language, summary, backup) in [
            ("en-US", "2 succeeded, 1 failed, 1 backup", "backup"),
            ("zh-CN", "2 项成功，1 项失败，已创建 1 份备份", "备份"),
        ] {
            crate::RESOURCES
                .with_language(language, || {
                    assert!(
                        jobs.progress
                            .as_ref()
                            .unwrap()
                            .render_current()
                            .contains("2/3")
                    );
                    assert!(outcome.summary.render_current().contains(summary));
                    assert!(!successful.summary.render_current().contains(backup));
                })
                .unwrap();
        }
        queue_scan(&mut jobs);
        assert!(!finish(&mut jobs, true, false));
        assert_eq!(jobs, Jobs::default());
    }
}
