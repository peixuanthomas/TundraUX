use std::time::{Duration, Instant};
use tundra_sdk::{Text, msg};

const IDLE: Duration = Duration::from_secs(2);
pub const INTERVAL: Duration = Duration::from_secs(10);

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
    dirty_since: Option<Instant>,
    last_write: Option<Instant>,
    retry_after: Option<Instant>,
}

impl Schedule {
    pub fn update(&mut self, change: Change, dirty: bool, now: Instant) -> Action {
        if dirty {
            if change != Change::Unchanged {
                self.mark_dirty(now);
            }
            return if change == Change::Saved {
                Action::Write
            } else {
                Action::Wait
            };
        }
        // Returning to the saved checkpoint can invalidate a draft this session wrote.
        if change == Change::Saved || (change == Change::Edited && self.last_write.is_some()) {
            return Action::Clear;
        }
        self.dirty_since = None;
        self.retry_after = None;
        Action::Wait
    }

    pub fn mark_dirty(&mut self, now: Instant) {
        self.dirty_since = Some(now);
    }

    pub fn mark_pending(&mut self, now: Instant) {
        self.dirty_since.get_or_insert(now);
    }

    pub fn deadline(&self) -> Option<Instant> {
        let mut at = self.dirty_since? + IDLE;
        if let Some(last) = self.last_write {
            at = at.max(last + INTERVAL);
        }
        if let Some(retry) = self.retry_after {
            at = at.max(retry);
        }
        Some(at)
    }

    pub fn due(&mut self, now: Instant) -> bool {
        self.mark_pending(now);
        self.deadline().is_some_and(|at| now >= at)
    }

    pub fn last_write(&self) -> Option<Instant> {
        self.last_write
    }

    pub fn written(&mut self, now: Instant) {
        self.last_write = Some(now);
        self.retry_after = None;
    }

    pub fn write_failed(&mut self, now: Instant, error: String) -> Text {
        self.retry_after = Some(now + INTERVAL);
        msg!("app-editor-recovery-write-failed", error = error).into()
    }
}

pub fn read_failed(error: String) -> Text {
    msg!("app-editor-recovery-read-failed", error = error).into()
}

pub fn clear_failed(error: String) -> Text {
    msg!("app-editor-recovery-clear-failed", error = error).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_waits_for_idle_the_write_interval_and_any_later_retry() {
        let now = Instant::now();
        let at = |seconds| now + Duration::from_secs(seconds);
        let mut schedule = Schedule::default();
        assert!(!schedule.due(now));
        assert_eq!(schedule.deadline(), Some(at(2)));
        schedule.written(at(2));
        schedule.mark_dirty(at(3));
        assert_eq!(schedule.deadline(), Some(at(12)));
        schedule.write_failed(at(12), "disk full".into());
        schedule.mark_dirty(at(14));
        assert!(!schedule.due(at(21)));
        assert!(schedule.due(at(22)));
        schedule.written(at(22));
        schedule.mark_dirty(at(31));
        assert_eq!(schedule.deadline(), Some(at(33)));
    }

    #[test]
    fn only_save_or_undo_to_a_written_checkpoint_clears_recovery() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        assert_eq!(schedule.update(Change::Edited, false, now), Action::Wait);
        assert_eq!(schedule.update(Change::Edited, true, now), Action::Wait);
        schedule.written(now);
        assert_eq!(schedule.update(Change::Unchanged, false, now), Action::Wait);
        assert_eq!(schedule.update(Change::Edited, false, now), Action::Clear);
        assert_eq!(schedule.update(Change::Saved, true, now), Action::Write);
        assert_eq!(schedule.update(Change::Saved, false, now), Action::Clear);
    }
}
