use tundra_sdk::{Text, msg};

pub fn total_size(buckets: impl Iterator<Item = u64>) -> String {
    tundra_sdk::files::format_bytes(buckets.sum())
}

pub struct Refresh {
    pub read_local: bool,
    pub cached: Option<CachedSystem>,
}

pub struct CachedSystem {
    pub usage: Vec<usize>,
    pub rows: Vec<usize>,
    pub notice: Option<Text>,
}

/// Only source names cross the app boundary. The host retains row identities and authorization.
pub fn refresh<'a>(
    personal: bool,
    sources: impl Iterator<Item = &'a str>,
    previous_sources: impl Iterator<Item = &'a str>,
    previous_buckets: impl Iterator<Item = Option<&'a str>>,
) -> Refresh {
    let mut local = false;
    let mut system = false;
    for source in sources {
        if source == "local" {
            local = true;
        } else {
            system = true;
        }
    }
    let cached = (personal && !system).then(|| {
        let usage: Vec<_> = previous_sources
            .enumerate()
            .filter_map(|(i, source)| (source != "local").then_some(i))
            .collect();
        let rows = previous_buckets
            .enumerate()
            .filter_map(|(i, bucket)| bucket.is_some_and(|name| name != "local").then_some(i))
            .collect();
        let notice = (!usage.is_empty()).then(|| msg!("app-tasks-system-cached").into());
        CachedSystem {
            usage,
            rows,
            notice,
        }
    });
    Refresh {
        read_local: !local,
        cached,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_size_adds_all_buckets_before_rounding() {
        assert_eq!(total_size([768, 768].into_iter()), "1.5 KiB");
        assert_eq!(total_size(std::iter::empty()), "0 B");
    }

    #[test]
    fn personal_refresh_keeps_only_previous_system_records() {
        let plan = refresh(
            true,
            ["local"].into_iter(),
            ["local", "system"].into_iter(),
            [Some("system"), None, Some("local"), Some("root")].into_iter(),
        );
        assert!(!plan.read_local);
        let cached = plan.cached.unwrap();
        assert_eq!(cached.usage, [1]);
        assert_eq!(cached.rows, [0, 3]);
        assert!(cached.notice.is_some());
        let empty = refresh(
            true,
            std::iter::empty(),
            ["local"].into_iter(),
            std::iter::empty(),
        );
        assert!(empty.read_local && empty.cached.unwrap().notice.is_none());
    }

    #[test]
    fn a_full_refresh_or_new_system_snapshot_never_reuses_cached_rows() {
        for personal in [true, false] {
            let plan = refresh(
                personal,
                ["system"].into_iter(),
                ["old"].into_iter(),
                [Some("old")].into_iter(),
            );
            assert!(plan.read_local);
            assert!(plan.cached.is_none());
        }
        let plan = refresh(
            false,
            ["local"].into_iter(),
            ["old"].into_iter(),
            [Some("old")].into_iter(),
        );
        assert!(!plan.read_local && plan.cached.is_none());
    }
}
