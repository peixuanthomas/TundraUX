use tundra_sdk::management::{CachedHistory, HistoryRefresh, HistoryRules};
use tundra_sdk::{Text, msg};

pub const RULES: HistoryRules = HistoryRules {
    total_size,
    refresh,
};

fn total_size(buckets: &[u64]) -> String {
    tundra_sdk::files::format_bytes(buckets.iter().sum())
}

/// Only source names cross the app boundary. The host retains row identities and authorization.
fn refresh(
    personal: bool,
    sources: &[&str],
    previous_sources: &[&str],
    previous_buckets: &[Option<&str>],
) -> HistoryRefresh {
    let mut local = false;
    let mut system = false;
    for &source in sources {
        if source == "local" {
            local = true;
        } else {
            system = true;
        }
    }
    let cached = (personal && !system).then(|| {
        let usage: Vec<_> = previous_sources
            .iter()
            .enumerate()
            .filter_map(|(i, &source)| (source != "local").then_some(i))
            .collect();
        let rows = previous_buckets
            .iter()
            .enumerate()
            .filter_map(|(i, bucket)| bucket.is_some_and(|name| name != "local").then_some(i))
            .collect();
        let notice = (!usage.is_empty()).then(|| Text::from(msg!("app-tasks-system-cached")));
        CachedHistory {
            usage,
            rows,
            notice,
        }
    });
    HistoryRefresh {
        read_local: !local,
        cached,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_size_adds_all_buckets_before_rounding() {
        assert_eq!(total_size(&[768, 768]), "1.5 KiB");
        assert_eq!(total_size(&[]), "0 B");
    }

    #[test]
    fn personal_refresh_keeps_only_previous_system_records() {
        let plan = refresh(
            true,
            &["local"],
            &["local", "system"],
            &[Some("system"), None, Some("local"), Some("root")],
        );
        assert!(!plan.read_local);
        let cached = plan.cached.unwrap();
        assert_eq!(cached.usage, [1]);
        assert_eq!(cached.rows, [0, 3]);
        assert!(cached.notice.is_some());
        let empty = refresh(true, &[], &["local"], &[]);
        assert!(empty.read_local && empty.cached.unwrap().notice.is_none());
    }

    #[test]
    fn a_full_refresh_or_new_system_snapshot_never_reuses_cached_rows() {
        for personal in [true, false] {
            let plan = refresh(personal, &["system"], &["old"], &[Some("old")]);
            assert!(plan.read_local);
            assert!(plan.cached.is_none());
        }
        let plan = refresh(false, &["local"], &["old"], &[Some("old")]);
        assert!(!plan.read_local && plan.cached.is_none());
    }
}
