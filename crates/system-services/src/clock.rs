use chrono::{
    DateTime, Days, LocalResult, NaiveDate, NaiveTime, TimeDelta, TimeZone, Timelike, Utc,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::time::{Duration, Instant};
use storage::{ClockEntryRecord, ClockProfile};
use time::ClockSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEntryKind {
    DailyAlarm,
    Countdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockEntryView {
    pub id: u64,
    pub kind: ClockEntryKind,
    pub strong: bool,
    pub display_time: String,
    pub snoozed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueEvent {
    pub id: u64,
    pub kind: ClockEntryKind,
    pub strong: bool,
    pub display_time: String,
}

impl DueEvent {
    fn alarm(id: u64, time: NaiveTime, strong: bool) -> Self {
        Self {
            id,
            kind: ClockEntryKind::DailyAlarm,
            strong,
            display_time: format_time(time),
        }
    }

    fn countdown(id: u64, strong: bool) -> Self {
        Self {
            id,
            kind: ClockEntryKind::Countdown,
            strong,
            display_time: "00:00:00".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockSchedulerError {
    IdSpaceExhausted,
    EntryNotFound,
}

impl fmt::Display for ClockSchedulerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IdSpaceExhausted => formatter.write_str("No clock entry IDs remain"),
            Self::EntryNotFound => formatter.write_str("Clock entry no longer exists"),
        }
    }
}

impl std::error::Error for ClockSchedulerError {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RuntimeDeadline {
    anchor: Instant,
    duration: Duration,
}

impl RuntimeDeadline {
    fn new(anchor: Instant, duration: Duration) -> Self {
        Self { anchor, duration }
    }

    fn from_utc(deadline: DateTime<Utc>, snapshot: &ClockSnapshot, now: Instant) -> Option<Self> {
        let duration = deadline.signed_duration_since(snapshot.utc).to_std().ok()?;
        (!duration.is_zero()).then_some(Self::new(now, duration))
    }

    fn elapsed(&self, now: Instant) -> Duration {
        now.checked_duration_since(self.anchor).unwrap_or_default()
    }

    fn remaining(&self, now: Instant) -> Duration {
        self.duration.saturating_sub(self.elapsed(now))
    }

    fn is_due(&self, now: Instant) -> bool {
        self.elapsed(now) >= self.duration
    }

    fn projected_epoch_ms(&self, snapshot: &ClockSnapshot, now: Instant) -> u64 {
        let remaining = TimeDelta::from_std(self.remaining(now)).unwrap_or(TimeDelta::MAX);
        let deadline = snapshot
            .utc
            .checked_add_signed(remaining)
            .unwrap_or(DateTime::<Utc>::MAX_UTC);
        epoch_millis(deadline)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RuntimeEntry {
    DailyAlarm {
        id: u64,
        time: NaiveTime,
        strong: bool,
        next_date: NaiveDate,
        snooze: Option<RuntimeDeadline>,
    },
    Countdown {
        id: u64,
        strong: bool,
        deadline: RuntimeDeadline,
    },
}

impl RuntimeEntry {
    fn id(&self) -> u64 {
        match self {
            Self::DailyAlarm { id, .. } | Self::Countdown { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockScheduler {
    next_id: u64,
    entries: Vec<RuntimeEntry>,
}

impl Default for ClockScheduler {
    fn default() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
        }
    }
}

impl ClockScheduler {
    #[cfg(test)]
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn restore(
        profile: ClockProfile,
        snapshot: &ClockSnapshot,
        now: Instant,
    ) -> (Self, Vec<DueEvent>) {
        Self::from_profile(profile, snapshot, now)
    }

    pub fn from_profile(
        profile: ClockProfile,
        snapshot: &ClockSnapshot,
        now: Instant,
    ) -> (Self, Vec<DueEvent>) {
        Self::read_profile(&profile, snapshot, now, false)
    }

    fn read_profile(
        profile: &ClockProfile,
        snapshot: &ClockSnapshot,
        now: Instant,
        keep_due: bool,
    ) -> (Self, Vec<DueEvent>) {
        let mut due = Vec::new();
        let mut entries = Vec::with_capacity(profile.entries.len());
        let mut used_ids = HashSet::with_capacity(profile.entries.len());

        for record in &profile.entries {
            match *record {
                ClockEntryRecord::DailyAlarm {
                    id,
                    hour,
                    minute,
                    second,
                    strong,
                    snooze_deadline_epoch_ms,
                } => {
                    let Some(time) = NaiveTime::from_hms_opt(
                        u32::from(hour),
                        u32::from(minute),
                        u32::from(second),
                    ) else {
                        continue;
                    };
                    let Some(id) = normalize_record_id(id, &mut used_ids) else {
                        continue;
                    };
                    let snooze = snooze_deadline_epoch_ms
                        .and_then(utc_from_epoch_millis)
                        .and_then(|deadline| read_deadline(deadline, snapshot, now, keep_due));
                    entries.push(RuntimeEntry::DailyAlarm {
                        id,
                        time,
                        strong,
                        next_date: next_alarm_date(snapshot, time),
                        snooze,
                    });
                }
                ClockEntryRecord::Countdown {
                    id,
                    deadline_epoch_ms,
                    strong,
                } => {
                    let Some(deadline) = utc_from_epoch_millis(deadline_epoch_ms) else {
                        continue;
                    };
                    let Some(id) = normalize_record_id(id, &mut used_ids) else {
                        continue;
                    };
                    if !keep_due && deadline <= snapshot.utc {
                        due.push(DueEvent::countdown(id, strong));
                        continue;
                    }
                    if let Some(deadline) = read_deadline(deadline, snapshot, now, keep_due) {
                        entries.push(RuntimeEntry::Countdown {
                            id,
                            strong,
                            deadline,
                        });
                    }
                }
            }
        }

        let next_id = if is_allocatable_id(profile.next_id) && !used_ids.contains(&profile.next_id)
        {
            profile.next_id
        } else {
            first_available_id(|candidate| used_ids.contains(&candidate)).unwrap_or(u64::MAX)
        };
        (Self { next_id, entries }, due)
    }

    /// Applies changes from another window without restarting existing alarms or timers.
    pub fn synchronize_profile(
        &mut self,
        previous: Option<&ClockProfile>,
        profile: &ClockProfile,
        alarm_dates: &BTreeMap<u64, NaiveDate>,
        snapshot: &ClockSnapshot,
        now: Instant,
    ) {
        let (mut next, _) = Self::read_profile(profile, snapshot, now, true);
        for entry in &mut next.entries {
            if let RuntimeEntry::DailyAlarm { id, next_date, .. } = entry
                && let Some(date) = alarm_dates.get(id)
            {
                *next_date = *date;
            }
        }
        if let Some(previous) = previous {
            let previous_records = records_by_id(previous);
            let next_records = records_by_id(profile);
            let running: HashMap<_, _> = self
                .entries
                .iter()
                .map(|entry| (entry.id(), entry))
                .collect();
            for entry in &mut next.entries {
                let id = entry.id();
                let same_deadline = previous_records
                    .get(&id)
                    .zip(next_records.get(&id))
                    .is_some_and(|(old, new)| {
                        clock_record_deadline(old) == clock_record_deadline(new)
                    });
                match (entry, running.get(&id)) {
                    (
                        RuntimeEntry::DailyAlarm {
                            time,
                            next_date,
                            snooze,
                            ..
                        },
                        Some(RuntimeEntry::DailyAlarm {
                            time: old_time,
                            next_date: old_date,
                            snooze: old_snooze,
                            ..
                        }),
                    ) if time == old_time => {
                        *next_date = alarm_dates
                            .get(&id)
                            .map_or(*old_date, |date| (*date).max(*old_date));
                        if same_deadline {
                            snooze.clone_from(old_snooze);
                        }
                    }
                    (
                        RuntimeEntry::Countdown { deadline, .. },
                        Some(RuntimeEntry::Countdown {
                            deadline: old_deadline,
                            ..
                        }),
                    ) if same_deadline => deadline.clone_from(old_deadline),
                    _ => {}
                }
            }
        }
        *self = next;
    }

    /// Daily alarm dates changed by an edit or by advancing a reminder.
    pub fn changed_alarm_dates(&self, previous: &Self) -> BTreeMap<u64, NaiveDate> {
        let dates = |scheduler: &Self| {
            scheduler
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    RuntimeEntry::DailyAlarm { id, next_date, .. } => Some((*id, *next_date)),
                    RuntimeEntry::Countdown { .. } => None,
                })
                .collect::<BTreeMap<_, _>>()
        };
        let previous = dates(previous);
        let mut current = dates(self);
        current.retain(|id, date| previous.get(id) != Some(date));
        current
    }

    pub fn add_daily_alarm(
        &mut self,
        time: NaiveTime,
        snapshot: &ClockSnapshot,
    ) -> Result<u64, ClockSchedulerError> {
        let id = self.allocate_id()?;
        self.entries.push(RuntimeEntry::DailyAlarm {
            id,
            time,
            strong: false,
            next_date: next_alarm_date(snapshot, time),
            snooze: None,
        });
        Ok(id)
    }

    pub fn add_countdown(
        &mut self,
        duration: Duration,
        now: Instant,
    ) -> Result<u64, ClockSchedulerError> {
        let id = self.allocate_id()?;
        self.entries.push(RuntimeEntry::Countdown {
            id,
            strong: false,
            deadline: RuntimeDeadline::new(now, duration),
        });
        Ok(id)
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let previous_len = self.entries.len();
        self.entries.retain(|entry| entry.id() != id);
        self.entries.len() != previous_len
    }

    pub fn toggle_strong(&mut self, id: u64) -> Option<bool> {
        self.entries.iter_mut().find_map(|entry| match entry {
            RuntimeEntry::DailyAlarm {
                id: entry_id,
                strong,
                ..
            }
            | RuntimeEntry::Countdown {
                id: entry_id,
                strong,
                ..
            } if *entry_id == id => {
                *strong = !*strong;
                Some(*strong)
            }
            _ => None,
        })
    }

    pub fn snooze(
        &mut self,
        id: u64,
        duration: Duration,
        now: Instant,
    ) -> Result<(), ClockSchedulerError> {
        let Some(RuntimeEntry::DailyAlarm { snooze, .. }) =
            self.entries.iter_mut().find(|entry| entry.id() == id)
        else {
            return Err(ClockSchedulerError::EntryNotFound);
        };
        *snooze = Some(RuntimeDeadline::new(now, duration));
        Ok(())
    }

    pub fn entries(&self, now: Instant) -> Vec<ClockEntryView> {
        self.entries
            .iter()
            .map(|entry| match entry {
                RuntimeEntry::DailyAlarm {
                    id,
                    time,
                    strong,
                    snooze,
                    ..
                } => ClockEntryView {
                    id: *id,
                    kind: ClockEntryKind::DailyAlarm,
                    strong: *strong,
                    display_time: format_time(*time),
                    snoozed: snooze.is_some(),
                },
                RuntimeEntry::Countdown {
                    id,
                    strong,
                    deadline,
                } => ClockEntryView {
                    id: *id,
                    kind: ClockEntryKind::Countdown,
                    strong: *strong,
                    display_time: format_duration_ceil(deadline.remaining(now)),
                    snoozed: false,
                },
            })
            .collect()
    }

    pub fn advance(&mut self, snapshot: &ClockSnapshot, now: Instant) -> Vec<DueEvent> {
        let current_local = snapshot.date.and_time(snapshot.time);
        let mut due = Vec::new();
        let mut index = 0;
        while index < self.entries.len() {
            match &mut self.entries[index] {
                RuntimeEntry::DailyAlarm {
                    id,
                    time,
                    strong,
                    next_date,
                    snooze,
                } => {
                    if snooze.as_ref().is_some_and(|deadline| deadline.is_due(now)) {
                        due.push(DueEvent::alarm(*id, *time, *strong));
                        *snooze = None;
                    }

                    let target = next_date.and_time(*time);
                    if current_local >= target {
                        due.push(DueEvent::alarm(*id, *time, *strong));
                        *next_date = next_alarm_date(snapshot, *time);
                    }
                    index += 1;
                }
                RuntimeEntry::Countdown {
                    id,
                    strong,
                    deadline,
                } if deadline.is_due(now) => {
                    due.push(DueEvent::countdown(*id, *strong));
                    self.entries.remove(index);
                }
                RuntimeEntry::Countdown { .. } => index += 1,
            }
        }
        due
    }

    pub fn export_profile(&self, snapshot: &ClockSnapshot, now: Instant) -> ClockProfile {
        let entries = self
            .entries
            .iter()
            .map(|entry| match entry {
                RuntimeEntry::DailyAlarm {
                    id,
                    time,
                    strong,
                    snooze,
                    ..
                } => ClockEntryRecord::DailyAlarm {
                    id: *id,
                    hour: time.hour() as u8,
                    minute: time.minute() as u8,
                    second: time.second() as u8,
                    strong: *strong,
                    snooze_deadline_epoch_ms: snooze
                        .as_ref()
                        .map(|deadline| deadline.projected_epoch_ms(snapshot, now)),
                },
                RuntimeEntry::Countdown {
                    id,
                    strong,
                    deadline,
                } => ClockEntryRecord::Countdown {
                    id: *id,
                    deadline_epoch_ms: deadline.projected_epoch_ms(snapshot, now),
                    strong: *strong,
                },
            })
            .collect();
        ClockProfile {
            next_id: self.next_id,
            entries,
        }
    }

    /// Keeps absolute deadlines unchanged when a concurrent window edits unrelated fields.
    pub fn export_profile_mutation(
        &self,
        previous: &Self,
        stored: &ClockProfile,
        snapshot: &ClockSnapshot,
        now: Instant,
    ) -> ClockProfile {
        let before = previous.export_profile(snapshot, now);
        let before = records_by_id(&before);
        let stored = records_by_id(stored);
        let mut profile = self.export_profile(snapshot, now);
        for record in &mut profile.entries {
            let id = clock_record_id(record);
            let (Some(before), Some(stored)) = (before.get(&id), stored.get(&id)) else {
                continue;
            };
            if clock_record_deadline(record) != clock_record_deadline(before) {
                continue;
            }
            match (record, *stored) {
                (
                    ClockEntryRecord::DailyAlarm {
                        snooze_deadline_epoch_ms,
                        ..
                    },
                    ClockEntryRecord::DailyAlarm {
                        snooze_deadline_epoch_ms: saved,
                        ..
                    },
                ) => *snooze_deadline_epoch_ms = *saved,
                (
                    ClockEntryRecord::Countdown {
                        deadline_epoch_ms, ..
                    },
                    ClockEntryRecord::Countdown {
                        deadline_epoch_ms: saved,
                        ..
                    },
                ) => *deadline_epoch_ms = *saved,
                _ => {}
            }
        }
        profile
    }

    fn allocate_id(&mut self) -> Result<u64, ClockSchedulerError> {
        let id = if is_allocatable_id(self.next_id)
            && !self.entries.iter().any(|entry| entry.id() == self.next_id)
        {
            self.next_id
        } else {
            first_available_id(|candidate| self.entries.iter().any(|entry| entry.id() == candidate))
                .ok_or(ClockSchedulerError::IdSpaceExhausted)?
        };
        self.next_id = id.saturating_add(1);
        Ok(id)
    }
}

fn read_deadline(
    deadline: DateTime<Utc>,
    snapshot: &ClockSnapshot,
    now: Instant,
    keep_due: bool,
) -> Option<RuntimeDeadline> {
    RuntimeDeadline::from_utc(deadline, snapshot, now)
        .or_else(|| keep_due.then(|| RuntimeDeadline::new(now, Duration::ZERO)))
}

fn clock_record_id(record: &ClockEntryRecord) -> u64 {
    match *record {
        ClockEntryRecord::DailyAlarm { id, .. } | ClockEntryRecord::Countdown { id, .. } => id,
    }
}

fn records_by_id(profile: &ClockProfile) -> HashMap<u64, &ClockEntryRecord> {
    profile
        .entries
        .iter()
        .map(|record| (clock_record_id(record), record))
        .collect()
}

fn clock_record_deadline(record: &ClockEntryRecord) -> Option<u64> {
    match *record {
        ClockEntryRecord::DailyAlarm {
            snooze_deadline_epoch_ms,
            ..
        } => snooze_deadline_epoch_ms,
        ClockEntryRecord::Countdown {
            deadline_epoch_ms, ..
        } => Some(deadline_epoch_ms),
    }
}

fn next_alarm_date(snapshot: &ClockSnapshot, alarm: NaiveTime) -> NaiveDate {
    let fires_later_today = snapshot.timezone.and_then(|timezone| {
        daily_trigger_utc(snapshot.date, alarm, timezone).map(|target| snapshot.utc < target)
    });
    if fires_later_today.unwrap_or(snapshot.time < alarm) {
        snapshot.date
    } else {
        snapshot
            .date
            .checked_add_days(Days::new(1))
            .unwrap_or(snapshot.date)
    }
}

fn daily_trigger_utc(
    date: NaiveDate,
    alarm: NaiveTime,
    timezone: chrono_tz::Tz,
) -> Option<DateTime<Utc>> {
    let mut local = date.and_time(alarm);
    for _ in 0..=2 * 24 * 60 * 60 {
        match timezone.from_local_datetime(&local) {
            LocalResult::Single(value) => return Some(value.with_timezone(&Utc)),
            LocalResult::Ambiguous(first, second) => {
                return Some(first.min(second).with_timezone(&Utc));
            }
            LocalResult::None => {
                local = local.checked_add_signed(TimeDelta::seconds(1))?;
            }
        }
    }
    None
}

fn normalize_record_id(raw_id: u64, used_ids: &mut HashSet<u64>) -> Option<u64> {
    if is_allocatable_id(raw_id) && used_ids.insert(raw_id) {
        return Some(raw_id);
    }

    let candidate = first_available_id(|candidate| used_ids.contains(&candidate))?;
    used_ids.insert(candidate);
    Some(candidate)
}

fn is_allocatable_id(id: u64) -> bool {
    id > 0 && id < u64::MAX
}

fn first_available_id(mut is_used: impl FnMut(u64) -> bool) -> Option<u64> {
    let mut candidate = 1_u64;
    while candidate < u64::MAX {
        if !is_used(candidate) {
            return Some(candidate);
        }
        candidate = candidate.saturating_add(1);
    }
    None
}

fn utc_from_epoch_millis(value: u64) -> Option<DateTime<Utc>> {
    i64::try_from(value)
        .ok()
        .and_then(DateTime::<Utc>::from_timestamp_millis)
}

fn epoch_millis(value: DateTime<Utc>) -> u64 {
    u64::try_from(value.timestamp_millis()).unwrap_or_default()
}

fn format_time(time: NaiveTime) -> String {
    time.format("%H:%M:%S").to_string()
}

fn format_duration_ceil(duration: Duration) -> String {
    let seconds = duration
        .as_secs()
        .saturating_add(u64::from(duration.subsec_nanos() != 0));
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

#[cfg(test)]
#[path = "../tests/unit/clock/tests.rs"]
mod tests;
