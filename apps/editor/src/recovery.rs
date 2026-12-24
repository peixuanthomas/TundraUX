use std::time::{Duration, Instant};
use tundra_sdk::{
    Text,
    document::recovery::{Action, Change, Policy, Schedule},
    msg,
};

const IDLE: Duration = Duration::from_secs(2);
const INTERVAL: Duration = Duration::from_secs(10);

pub const POLICY: Policy = Policy {
    retry_interval: INTERVAL,
    update,
    deadline,
    due,
    write_failed,
    read_failed,
    clear_failed,
};

fn update(schedule: &mut Schedule, change: Change, dirty: bool, now: Instant) -> Action {
    if dirty {
        if change != Change::Unchanged {
            schedule.mark_dirty(now);
        }
        return if change == Change::Saved {
            Action::Write
        } else {
            Action::Wait
        };
    }
    // Returning to the saved checkpoint can invalidate a draft this session wrote.
    if change == Change::Saved || (change == Change::Edited && schedule.last_write.is_some()) {
        return Action::Clear;
    }
    schedule.dirty_since = None;
    schedule.retry_after = None;
    Action::Wait
}

fn deadline(schedule: &Schedule) -> Option<Instant> {
    let mut at = schedule.dirty_since? + IDLE;
    if let Some(last) = schedule.last_write {
        at = at.max(last + INTERVAL);
    }
    if let Some(retry) = schedule.retry_after {
        at = at.max(retry);
    }
    Some(at)
}

fn due(schedule: &mut Schedule, now: Instant) -> bool {
    schedule.mark_pending(now);
    deadline(schedule).is_some_and(|at| now >= at)
}

fn write_failed(schedule: &mut Schedule, now: Instant, error: String) -> Text {
    schedule.retry_after = Some(now + INTERVAL);
    msg!("app-editor-recovery-write-failed", error = error).into()
}

fn read_failed(error: String) -> Text {
    msg!("app-editor-recovery-read-failed", error = error).into()
}

fn clear_failed(error: String) -> Text {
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
        assert!(!due(&mut schedule, now));
        assert_eq!(deadline(&schedule), Some(at(2)));
        schedule.written(at(2));
        schedule.mark_dirty(at(3));
        assert_eq!(deadline(&schedule), Some(at(12)));
        write_failed(&mut schedule, at(12), "disk full".into());
        schedule.mark_dirty(at(14));
        assert!(!due(&mut schedule, at(21)));
        assert!(due(&mut schedule, at(22)));
        schedule.written(at(22));
        schedule.mark_dirty(at(31));
        assert_eq!(deadline(&schedule), Some(at(33)));
    }

    #[test]
    fn only_save_or_undo_to_a_written_checkpoint_clears_recovery() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        assert_eq!(
            update(&mut schedule, Change::Edited, false, now),
            Action::Wait
        );
        assert_eq!(
            update(&mut schedule, Change::Edited, true, now),
            Action::Wait
        );
        schedule.written(now);
        assert_eq!(
            update(&mut schedule, Change::Unchanged, false, now),
            Action::Wait
        );
        assert_eq!(
            update(&mut schedule, Change::Edited, false, now),
            Action::Clear
        );
        assert_eq!(
            update(&mut schedule, Change::Saved, true, now),
            Action::Write
        );
        assert_eq!(
            update(&mut schedule, Change::Saved, false, now),
            Action::Clear
        );
    }
}
