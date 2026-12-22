use std::cmp::Reverse;
use std::collections::HashSet;
use tundra_sdk::logs::{LiveBatch, LiveUpdate};
use tundra_sdk::msg;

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
    rows.sort_by_key(|&(_, time)| Reverse(time));
    if rows.len() > LIVE_LIMIT {
        update.truncated = true;
        update.notices.push(msg!("app-logs-buffer-limited").into());
        rows.truncate(LIVE_LIMIT);
    }
    update.order = rows.into_iter().map(|(index, _)| index).collect();
    update
}
