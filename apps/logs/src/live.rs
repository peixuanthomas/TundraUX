use std::cmp::Reverse;
use std::collections::HashSet;
use tundra_sdk::logs::{Level, LiveBatch, LiveUpdate, Phase};
use tundra_sdk::msg;
use tundra_sdk::{Text, dashboard::Severity};

pub fn level_label(level: Level) -> Text {
    match level {
        Level::Trace => msg!("app-logs-level-trace"),
        Level::Debug => msg!("app-logs-level-debug"),
        Level::Info => msg!("app-logs-level-info"),
        Level::Warning => msg!("app-logs-level-warning"),
        Level::Error => msg!("app-logs-level-error"),
        Level::Critical => msg!("app-logs-level-critical"),
    }
    .into()
}

pub fn phase_label(phase: Phase) -> Text {
    match phase {
        Phase::Started => msg!("app-logs-phase-started"),
        Phase::Succeeded => msg!("app-logs-phase-succeeded"),
        Phase::Failed => msg!("app-logs-phase-failed"),
        Phase::Retry => msg!("app-logs-phase-retry"),
        Phase::Degraded => msg!("app-logs-phase-degraded"),
        Phase::Recovered => msg!("app-logs-phase-recovered"),
        Phase::Cancelled => msg!("app-logs-phase-cancelled"),
        Phase::Repeated => msg!("app-logs-phase-repeated"),
        Phase::Incident => msg!("app-logs-phase-incident"),
        Phase::Observed => msg!("app-logs-phase-observed"),
    }
    .into()
}

pub fn severity(level: Level) -> Severity {
    match level {
        Level::Critical | Level::Error => Severity::Critical,
        Level::Warning => Severity::Warning,
        _ => Severity::Healthy,
    }
}

pub fn level_order(level: Level) -> u8 {
    match level {
        Level::Trace => 0,
        Level::Debug => 1,
        Level::Info => 2,
        Level::Warning => 3,
        Level::Error => 4,
        Level::Critical => 5,
    }
}

pub fn newest_first<T, K: Ord>(rows: &mut [T], timestamp: impl Fn(&T) -> K) {
    rows.sort_by_key(|row| Reverse(timestamp(row)));
}

pub const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
const LIVE_LIMIT: usize = 1_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Position {
    Latest,
    Keep { selected: usize, top: Option<usize> },
}

pub fn after_refresh(
    page: &tundra_sdk::logs::Page<'_>,
    background: bool,
    selected: usize,
    selected_id: Option<&str>,
    top_id: Option<&str>,
) -> Position {
    if background && page.following {
        return Position::Latest;
    }
    let find = |id: &str| page.records.iter().position(|record| record.id == id);
    Position::Keep {
        selected: selected_id
            .and_then(find)
            .unwrap_or_else(|| selected.min(page.records.len().saturating_sub(1))),
        top: if background {
            top_id.and_then(find)
        } else {
            None
        },
    }
}

fn file_offset(id: &str) -> Option<&str> {
    id.strip_prefix("file:")?
        .rsplit_once(':')
        .map(|(offset, _)| offset)
}

pub fn merge_live_events<'a>(new: LiveBatch<'a>, mut old: LiveBatch<'a>) -> LiveUpdate {
    let mut update = LiveUpdate::default();
    if old
        .file
        .zip(new.file)
        .is_some_and(|((previous, length), (current, size))| previous != current || length > size)
    {
        old.rows.clear();
        update.notices.push(msg!("app-logs-file-replaced").into());
    }
    let existing: HashSet<_> = old.rows.iter().map(|&(id, _)| id).collect();
    let offsets: HashSet<_> = new
        .rows
        .iter()
        .filter_map(|&(id, _)| file_offset(id))
        .collect();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let first_old = new.rows.len();
    for (index, (id, time)) in new.rows.into_iter().chain(old.rows).enumerate() {
        // A growing final line receives a new event ID at its original file offset.
        if index >= first_old && file_offset(id).is_some_and(|key| offsets.contains(key)) {
            continue;
        }
        if seen.insert(id) {
            if index < first_old && !existing.contains(id) {
                update.added += 1;
            }
            rows.push((index, time));
        }
    }
    newest_first(&mut rows, |&(_, time)| time);
    if rows.len() > LIVE_LIMIT {
        update.truncated = true;
        update.notices.push(msg!("app-logs-buffer-limited").into());
        rows.truncate(LIVE_LIMIT);
    }
    update.order = rows.into_iter().map(|(index, _)| index).collect();
    update
}

#[cfg(test)]
mod ordering_tests {
    use super::*;

    #[test]
    fn every_event_phase_has_a_label_in_both_languages() {
        for locale in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(locale, || {
                    for phase in [
                        Phase::Started,
                        Phase::Succeeded,
                        Phase::Failed,
                        Phase::Retry,
                        Phase::Degraded,
                        Phase::Recovered,
                        Phase::Cancelled,
                        Phase::Repeated,
                        Phase::Incident,
                        Phase::Observed,
                    ] {
                        let label = phase_label(phase).render_current();
                        assert!(
                            !label.is_empty() && !label.starts_with('['),
                            "{phase:?} in {locale}"
                        );
                    }
                })
                .unwrap();
        }
    }

    #[test]
    fn severity_order_does_not_depend_on_translated_labels() {
        let levels = [
            Level::Error,
            Level::Info,
            Level::Warning,
            Level::Critical,
            Level::Trace,
            Level::Debug,
        ];
        for language in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(language, || {
                    for level in levels {
                        assert!(!level_label(level).render_current().starts_with('['));
                    }
                    assert_eq!(levels.map(level_order), [4, 2, 3, 5, 0, 1]);
                    assert_eq!(severity(Level::Warning), Severity::Warning);
                    assert_eq!(severity(Level::Error), Severity::Critical);
                })
                .unwrap();
        }
    }

    #[test]
    fn restoring_live_order_keeps_equal_timestamps_stable() {
        let mut rows = [(1, "a"), (2, "b"), (2, "c")];
        newest_first(&mut rows, |row| row.0);
        assert_eq!(rows, [(2, "b"), (2, "c"), (1, "a")]);
    }
}
