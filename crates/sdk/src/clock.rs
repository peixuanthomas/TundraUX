//! Alarm and timer forms. The scheduler keeps running after the window closes.
use crate::{RequestId, Template, Text};

pub const TIME_LIMITS: [u8; 3] = [23, 59, 59];
pub const ALARM_KEY: u8 = 3;
pub const TIMER_KEY: u8 = 4;

pub enum ServiceError {
    Load(String),
    ReadOnly,
    NoIds,
    EntryMissing,
}

pub struct ClockTemplate;

impl Template for ClockTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Alarm,
    Countdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    pub time: String,
    pub strong: bool,
    pub snoozed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutation {
    Create(Kind, [u8; 3]),
    Delete(u64),
    ToggleStrong(u64),
}

pub enum Event {
    Due(Vec<Entry>),
    RememberReminder(Text),
    RemindersSaved,
    ReminderSaveFailed(Text),
    Snooze(u64),
    SnoozeFailed(u64),
    Snapshot { entries: Vec<Entry>, writable: bool },
    Select(u64),
    Manage(u64),
    Submit(Mutation),
    Saved(RequestId, Result<Option<u64>, Text>),
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Remind {
        id: u64,
        title: Text,
        message: Text,
        snooze: Option<Text>,
        dismiss: Text,
    },
    Snooze {
        duration: std::time::Duration,
        message: Text,
    },
    Toast(Text),
    ReminderSaveError(Text),
    Manage {
        id: u64,
        title: Text,
        message: Text,
        toggle: Text,
    },
    Write(RequestId, Mutation),
    Invalid(Text),
    Saved(Text),
}

pub struct Page<'a> {
    /// Time values can change between snapshots while a countdown runs.
    pub label: fn(&Entry) -> Text,
    pub field_limits: [u8; 3],
    pub entries: &'a [Entry],
    pub selected: Option<u64>,
    pub writable: bool,
    pub saving: bool,
}
