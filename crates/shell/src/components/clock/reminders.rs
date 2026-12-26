use super::SNOOZE_MINUTES;
use tundra_sdk::clock::{Effect, Entry, Kind};
use tundra_sdk::{Text, msg};

pub(super) fn can_snooze(entry: &Entry) -> bool {
    entry.kind == Kind::Alarm && entry.strong
}

pub(super) fn due(entries: Vec<Entry>) -> Vec<Effect> {
    let mut effects = Vec::new();
    let mut ordinary = Vec::new();
    for entry in entries {
        let snooze =
            can_snooze(&entry).then(|| msg!("app-clock-snooze", minutes = SNOOZE_MINUTES).into());
        let message = match entry.kind {
            Kind::Alarm => msg!("app-clock-alarm-due", time = entry.time),
            Kind::Countdown => msg!("app-clock-countdown-finished"),
        };
        if !entry.strong {
            ordinary.push(message);
            continue;
        }
        let title = match entry.kind {
            Kind::Alarm => msg!("app-clock-alarm-reminder"),
            Kind::Countdown => msg!("app-clock-countdown-reminder"),
        };
        effects.push(Effect::Remind {
            id: entry.id,
            title: title.into(),
            message: message.into(),
            snooze,
            dismiss: msg!("app-clock-dismiss").into(),
        });
    }
    match ordinary.len() {
        0 => {}
        1 => effects.push(Effect::Toast(ordinary.pop().unwrap().into())),
        count => effects.push(Effect::Toast(
            msg!("app-clock-due-count", count = count).into(),
        )),
    }
    effects
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingReminders(Option<Text>);

impl PendingReminders {
    pub fn remember(&mut self, summary: Text) {
        self.0 = Some(match self.0.take() {
            Some(previous) if previous != summary => msg!("app-clock-multiple-due").into(),
            _ => summary,
        });
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn save_failed(&self, reason: Text) -> Text {
        let storage_error = Text::from(msg!("app-clock-save-failed", reason = reason));
        match &self.0 {
            Some(due) => msg!(
                "app-clock-due-storage-error",
                due = due.clone(),
                storage_error = storage_error
            )
            .into(),
            None => storage_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_keep_the_summary_until_saved_and_only_merge_distinct_reminders() {
        let mut pending = PendingReminders::default();
        pending.remember(msg!("app-clock-countdown-finished").into());
        pending.remember(msg!("app-clock-countdown-finished").into());
        let first = pending.save_failed("read-only".into());
        pending.remember(msg!("app-clock-alarm-due", time = "07:00").into());
        let retry = pending.save_failed("full".into());
        pending.clear();
        let later = pending.save_failed("full".into());
        for (code, single, multiple) in [
            ("en-US", "Countdown finished", "Multiple reminders are due"),
            ("zh-CN", "倒计时", "多项提醒已到时间"),
        ] {
            super::super::RESOURCES
                .with_language(code, || {
                    assert!(first.render_current().contains(single));
                    assert!(first.render_current().contains("read-only"));
                    assert!(retry.render_current().contains(multiple));
                    assert!(retry.render_current().contains("full"));
                    assert!(!later.render_current().contains(multiple));
                })
                .unwrap();
        }
    }
}
