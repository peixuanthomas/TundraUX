#![doc = include_str!("README.md")]

mod help;
mod reminders;
pub use help::help;
use reminders::{can_snooze, due};

use tundra_sdk::clock::{ClockTemplate, Effect, Entry, Event, Kind, Mutation, Page, ServiceError};
use tundra_sdk::{App, Close, Instance, Launch, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("locales/en-US/clock.ftl"),
    chinese: include_str!("locales/zh-CN/clock.ftl"),
};

pub fn service_error(error: ServiceError) -> Text {
    match error {
        ServiceError::Load(reason) => msg!("app-clock-load-failed", reason = reason),
        ServiceError::ReadOnly => msg!("app-clock-guest-clock-is-read-only"),
        ServiceError::NoIds => msg!("app-clock-input-exhausted"),
        ServiceError::EntryMissing => msg!("app-clock-entry-no-longer-exists"),
    }
    .into()
}

pub fn create() -> Instance<ClockTemplate> {
    Instance::new(Clock::default())
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Clock {
    entries: Vec<Entry>,
    selected: Option<u64>,
    writable: bool,
    request: RequestId,
    pending: Option<Text>,
    pending_reminders: reminders::PendingReminders,
}

const SNOOZE_MINUTES: u64 = 5;
use tundra_sdk::clock::TIME_LIMITS as FIELD_LIMITS;

fn entry_label(entry: &Entry) -> Text {
    match entry.kind {
        Kind::Alarm if entry.snoozed => msg!("app-clock-snoozed", time = &entry.time).into(),
        Kind::Alarm => msg!("app-clock-daily", time = &entry.time).into(),
        Kind::Countdown => msg!("app-clock-time-left", time = &entry.time).into(),
    }
}

impl Clock {
    fn entry(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn submit(&mut self, mutation: Mutation) -> Effect {
        let success = match mutation {
            Mutation::Create(kind, [hours, minutes, seconds]) => {
                if hours > FIELD_LIMITS[0] {
                    return Effect::Invalid(msg!("app-clock-input-hour").into());
                }
                if minutes > FIELD_LIMITS[1] {
                    return Effect::Invalid(msg!("app-clock-input-minute").into());
                }
                if seconds > FIELD_LIMITS[2] {
                    return Effect::Invalid(msg!("app-clock-input-second").into());
                }
                match kind {
                    Kind::Countdown if [hours, minutes, seconds] == [0; 3] => {
                        return Effect::Invalid(msg!("app-clock-input-zero").into());
                    }
                    Kind::Countdown => msg!("app-clock-countdown-created"),
                    Kind::Alarm => msg!("app-clock-daily-alarm-created"),
                }
            }
            Mutation::Delete(id) | Mutation::ToggleStrong(id) => {
                let Some(entry) = self.entry(id) else {
                    return Effect::Invalid(service_error(ServiceError::EntryMissing));
                };
                if matches!(mutation, Mutation::Delete(_)) {
                    msg!("app-clock-entry-deleted")
                } else if entry.strong {
                    msg!("app-clock-strong-notification-disabled")
                } else {
                    msg!("app-clock-strong-notification-enabled")
                }
            }
        };
        self.request += 1;
        self.pending = Some(success.into());
        Effect::Write(self.request, mutation)
    }
}

impl App<ClockTemplate> for Clock {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Due(entries) => return due(entries),
            Event::RememberReminder(summary) => self.pending_reminders.remember(summary),
            Event::RemindersSaved => self.pending_reminders.clear(),
            Event::ReminderSaveFailed(reason) => {
                return vec![Effect::ReminderSaveError(
                    self.pending_reminders.save_failed(reason),
                )];
            }
            Event::Snapshot { entries, writable } => {
                self.entries = entries;
                self.writable = writable;
                if !writable {
                    self.pending = None;
                }
                if self.selected.is_none_or(|id| self.entry(id).is_none()) {
                    self.selected = self.entries.first().map(|entry| entry.id);
                }
            }
            Event::Select(id) if self.entry(id).is_some() => self.selected = Some(id),
            Event::Manage(_) | Event::Submit(_) | Event::Snooze(_) if !self.writable => {
                return vec![Effect::Invalid(service_error(ServiceError::ReadOnly))];
            }
            Event::SnoozeFailed(id) => {
                return self
                    .entry(id)
                    .filter(|entry| can_snooze(entry))
                    .map_or_else(Vec::new, |entry| due(vec![entry.clone()]));
            }
            Event::Snooze(id) => {
                let Some(entry) = self.entry(id) else {
                    return vec![Effect::Invalid(service_error(ServiceError::EntryMissing))];
                };
                if !can_snooze(entry) {
                    return vec![Effect::Invalid(msg!("app-clock-snooze-unavailable").into())];
                }
                return vec![Effect::Snooze {
                    duration: std::time::Duration::from_secs(SNOOZE_MINUTES * 60),
                    message: msg!("app-clock-snooze-saved", minutes = SNOOZE_MINUTES).into(),
                }];
            }
            Event::Manage(id) => {
                let Some(entry) = self.entry(id) else {
                    return vec![Effect::Invalid(service_error(ServiceError::EntryMissing))];
                };
                let (title, kind_label) = match entry.kind {
                    Kind::Alarm => (
                        msg!("app-clock-manage-alarm"),
                        msg!("app-clock-daily-alarm"),
                    ),
                    Kind::Countdown => (
                        msg!("app-clock-manage-countdown"),
                        msg!("app-clock-countdown"),
                    ),
                };
                let message = msg!(
                    "app-clock-entry-label",
                    kind_label = kind_label,
                    arg1 = &entry.time
                );
                let toggle = if entry.strong {
                    msg!("app-clock-turn-strong-off")
                } else {
                    msg!("app-clock-turn-strong-on")
                };
                self.selected = Some(id);
                return vec![Effect::Manage {
                    id,
                    title: title.into(),
                    message: message.into(),
                    toggle: toggle.into(),
                }];
            }
            Event::Submit(mutation) if self.pending.is_none() => {
                return vec![self.submit(mutation)];
            }
            Event::Saved(id, result) if id == self.request => {
                let Some(success) = self.pending.take() else {
                    return Vec::new();
                };
                match result {
                    Ok(selected) => {
                        if let Some(selected) = selected {
                            self.selected = Some(selected);
                        }
                        return vec![Effect::Saved(success)];
                    }
                    Err(error) => {
                        return vec![Effect::Invalid(
                            msg!("app-clock-could-not-save-error", error = error).into(),
                        )];
                    }
                }
            }
            Event::Cancel => self.pending = None,
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            label: entry_label,
            field_limits: FIELD_LIMITS,
            entries: &self.entries,
            selected: self.selected,
            writable: self.writable,
            saving: self.pending.is_some(),
        }
    }

    fn request_close(&mut self) -> Close {
        if self.pending.is_some() {
            Close::Wait
        } else {
            Close::Allow
        }
    }
}

#[cfg(test)]
mod tests;
