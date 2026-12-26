//! Draft recovery state and decisions. File leases and records stay in the host service.
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Unchanged,
    Edited,
    Saved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Wait,
    Write,
    Clear,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub dirty_since: Option<Instant>,
    pub last_write: Option<Instant>,
    pub retry_after: Option<Instant>,
}

impl Schedule {
    pub fn mark_dirty(&mut self, now: Instant) {
        self.dirty_since = Some(now);
    }

    pub fn mark_pending(&mut self, now: Instant) {
        self.dirty_since.get_or_insert(now);
    }

    pub fn last_write(&self) -> Option<Instant> {
        self.last_write
    }

    pub fn written(&mut self, now: Instant) {
        self.last_write = Some(now);
        self.retry_after = None;
    }
}
