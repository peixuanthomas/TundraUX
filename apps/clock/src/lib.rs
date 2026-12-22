#![doc = include_str!("../README.md")]

mod help;
mod input;
pub use help::help;
pub use input::TimeInput;

use tundra_sdk::clock::{ClockTemplate, Effect, Entry, Event, Kind, Mutation, Page};
use tundra_sdk::{App, Close, Instance, Launch, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/clock.ftl"),
    chinese: include_str!("../locales/zh-CN/clock.ftl"),
};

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
}

const SNOOZE_MINUTES: u64 = 5;
const FIELD_LIMITS: [u8; 3] = [23, 59, 59];

fn entry_label(entry: &Entry) -> Text {
    match entry.kind {
        Kind::Alarm if entry.snoozed => msg!("app-clock-snoozed", time = &entry.time).into(),
        Kind::Alarm => msg!("app-clock-daily", time = &entry.time).into(),
        Kind::Countdown => msg!("app-clock-time-left", time = &entry.time).into(),
    }
}

fn can_snooze(entry: &Entry) -> bool {
    entry.kind == Kind::Alarm && entry.strong
}

fn reminders(entries: Vec<Entry>) -> Vec<Effect> {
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
                    return Effect::Invalid(msg!("app-clock-entry-no-longer-exists").into());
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
            Event::Due(entries) => return reminders(entries),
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
                return vec![Effect::Invalid(
                    msg!("app-clock-guest-clock-is-read-only").into(),
                )];
            }
            Event::SnoozeFailed(id) => {
                return self
                    .entry(id)
                    .filter(|entry| can_snooze(entry))
                    .map_or_else(Vec::new, |entry| reminders(vec![entry.clone()]));
            }
            Event::Snooze(id) => {
                let Some(entry) = self.entry(id) else {
                    return vec![Effect::Invalid(
                        msg!("app-clock-entry-no-longer-exists").into(),
                    )];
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
                    return vec![Effect::Invalid(
                        msg!("app-clock-entry-no-longer-exists").into(),
                    )];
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
