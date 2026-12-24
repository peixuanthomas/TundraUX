//! Draft recovery state and decisions. File leases and records stay in the host service.
use crate::Text;
use std::time::{Duration, Instant};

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

pub struct Policy {
    pub retry_interval: Duration,
    pub update: fn(&mut Schedule, Change, bool, Instant) -> Action,
    pub deadline: fn(&Schedule) -> Option<Instant>,
    pub due: fn(&mut Schedule, Instant) -> bool,
    pub write_failed: fn(&mut Schedule, Instant, String) -> Text,
    pub read_failed: fn(String) -> Text,
    pub clear_failed: fn(String) -> Text,
}
