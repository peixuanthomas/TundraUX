//! Diagnostic job state and decisions over the host's current scan.
use super::{CheckStatus, RepairTarget, Severity};
use crate::Text;

pub struct DiagnosticOverview {
    pub severity: Severity,
    pub headline: Text,
    pub preview: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Jobs {
    pub busy: bool,
    pub queued_scan: bool,
    pub progress: Option<Text>,
}

impl Jobs {
    pub fn busy(&self) -> bool {
        self.busy
    }
}

pub enum RepairNotice {
    Restart(Text),
    Failed(Text),
    Cancelled,
    Completed(Text),
}

pub struct RepairOutcome {
    pub summary: Text,
    pub notice: RepairNotice,
}

pub struct DiagnosticRules {
    pub overview: fn(&mut dyn Iterator<Item = CheckStatus>) -> DiagnosticOverview,
    pub repair_plan: fn(
        targets: &[Option<RepairTarget<'_>>],
        selected: Option<usize>,
    ) -> Result<Vec<usize>, Text>,
    pub repair_outcome: fn(
        results: &mut dyn Iterator<Item = (bool, bool)>,
        restart_required: bool,
        cancelled: bool,
    ) -> RepairOutcome,
    pub queue_scan: fn(&mut Jobs),
    pub request_scan: fn(&mut Jobs) -> Result<(), Text>,
    pub scanning: fn(&mut Jobs) -> Text,
    pub starting_repairs: fn(&mut Jobs, count: usize),
    pub repairing: fn(&mut Jobs, completed: usize, total: usize, label: Text),
    pub finish: fn(&mut Jobs, cancelled: bool, restart_required: bool) -> bool,
}
