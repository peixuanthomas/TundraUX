//! Query and document choices for a live event list.
use crate::{Template, Text};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub struct LogTemplate;

impl Template for LogTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Ux,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Started,
    Succeeded,
    Failed,
    Retry,
    Degraded,
    Recovered,
    Cancelled,
    Repeated,
    Incident,
    Observed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ServiceLink {
    pub unit: String,
    pub scope: String,
    pub boot_id: Option<String>,
    pub invocation_id: Option<String>,
    pub since_usec: Option<u64>,
}

pub struct ServiceLinkDraft<'a> {
    pub row: &'a str,
    pub scope: Option<&'a str>,
    pub attributes: &'a BTreeMap<String, String>,
}

/// Rules for combining authorized records and presenting their severity.
pub struct LogRules {
    pub link: fn(ServiceLinkDraft<'_>) -> ServiceLink,
    pub refresh_interval: Duration,
    pub newest_first: fn(SystemTime, SystemTime) -> Ordering,
    pub merge: for<'a> fn(LiveBatch<'a>, LiveBatch<'a>) -> LiveUpdate,
    pub level: fn(Level) -> LevelPresentation,
    pub phase: fn(Phase) -> Text,
}

pub struct LevelPresentation {
    pub label: Text,
    pub rank: u8,
    pub severity: crate::dashboard::Severity,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub source: Source,
    pub minimum: Option<Level>,
    pub module: Option<String>,
    pub hours: Option<u16>,
    pub incident: Option<String>,
    pub file: Option<PathBuf>,
    pub unit: Option<String>,
    pub scope: Option<String>,
    pub boot: Option<String>,
    pub invocation: Option<String>,
    pub since_usec: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub level: Level,
    pub module: String,
    pub operation: String,
    pub summary: String,
    pub incident: Option<String>,
    pub timestamp_usec: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub id: &'static str,
    pub label: Text,
    pub value: String,
    pub choices: &'static [&'static str],
}

/// Lightweight event identities and timestamps, without the log service's private payloads.
#[derive(Debug, Default)]
pub struct LiveBatch<'a> {
    pub rows: Vec<(&'a str, std::time::SystemTime)>,
    pub file: Option<(&'a str, u64)>,
}

#[derive(Debug, Default)]
pub struct LiveUpdate {
    /// Positions in the new batch followed by the previous batch.
    pub order: Vec<usize>,
    pub added: usize,
    pub truncated: bool,
    pub notices: Vec<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Ready,
    Partial,
    PermissionDenied,
    Unavailable,
    Unsupported,
    Cancelled,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriterHealth {
    pub dropped_events: u64,
    pub write_failures: u64,
    pub last_error: Option<String>,
}

pub enum Event {
    EditFilters,
    Refresh,
    Source(Source),
    Apply(Filters),
    ApplyForm(BTreeMap<String, String>),
    ApplyService(ServiceLink),
    Incidents(bool),
    NextLevel,
    NextTime,
    NextModule,
    Clear,
    Related(String),
    Records {
        records: Vec<Record>,
        added: usize,
    },
    Completed {
        state: SourceState,
        notices: Vec<String>,
        writer: Option<WriterHealth>,
        background: bool,
    },
    Follow(bool),
    OpenEvents,
    OpenIncident(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    EditFilters { title: Text, fields: Vec<Field> },
    Query { reset: bool },
    Invalid(Text),
    Notify(crate::Notification),
    OpenDocument { incident: Option<String> },
    FollowLatest,
}

pub struct Page<'a> {
    pub records: &'a [Record],
    pub level_filter: Text,
    pub summary: Text,
    pub filters: &'a Filters,
    pub modules: &'a [String],
    pub following: bool,
    pub unread: usize,
}
