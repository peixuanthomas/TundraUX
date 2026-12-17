use std::collections::HashSet;
use tundra_sdk::dashboard::{CheckStatus, RepairTarget};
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

pub fn diagnostics_summary(
    checks: impl IntoIterator<Item = CheckStatus>,
    has_warnings: bool,
    log_count: usize,
    incident_count: usize,
) -> [Text; 4] {
    let (mut pass, mut unsupported, mut warning, mut fail) = (0_usize, 0_usize, 0_usize, 0_usize);
    for status in checks {
        match status {
            CheckStatus::Pass => pass += 1,
            CheckStatus::Unsupported => unsupported += 1,
            CheckStatus::Warning => warning += 1,
            CheckStatus::Fail => fail += 1,
        }
    }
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
