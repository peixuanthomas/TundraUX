use app_system_status::{LAYOUT_RULES, RESOURCES, create};
use std::time::{Duration, UNIX_EPOCH};
use tundra_sdk::dashboard::{
    DashboardProfile, Effect, Event, Metric, PlacementChange, Pressure, Reading,
    SystemStatusDashboardConfig as Config, SystemStatusWidgetSize as Size, Volume,
};
use tundra_sdk::{App, Close, Launch};

#[test]
fn launch_and_close_without_a_terminal() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(app.request_close(), Close::Allow);
}

#[test]
fn refresh_waits_for_a_new_revision_and_history_expires_without_fake_samples() {
    let mut app = create();
    assert_eq!(app.update(Event::Refresh(10)), vec![Effect::Refresh]);
    assert!(app.update(Event::Refresh(10)).is_empty());
    app.update(Event::Refreshed(10));
    assert_eq!(app.page().refresh_revision, Some(10));
    app.update(Event::Refreshed(11));
    assert!(app.page().refresh_revision.is_none());
    let reading = |time, uptime| {
        Event::Record(Reading {
            observed_at: UNIX_EPOCH + Duration::from_secs(time),
            uptime_seconds: uptime,
            cpu_percent: Some(110.0),
            memory_used_total: Some((25, 50)),
            bytes_per_second: Some((15.0, -1.0)),
            temperatures_celsius: vec![23.0, f32::NAN, 47.5],
        })
    };
    app.update(reading(0, Some(10)));
    app.update(reading(1, Some(10)));
    app.update(reading(60, Some(11)));
    let history = app.page().history;
    assert_eq!(history.cpu.len(), 2);
    assert_eq!(history.cpu[0].value, 100);
    assert_eq!(history.memory[0].value, 50);
    assert_eq!(history.network_transmitted[0].value, 0);
    assert_eq!(history.temperature[0].value, 475);
    app.update(reading(61, None));
    assert_eq!(app.page().history.cpu.len(), 1);
    app.update(reading(121, None));
    assert!(app.page().history.cpu.is_empty());
}

#[test]
fn repeated_alerts_stay_quiet_and_recovery_withdraws_each_notification() {
    let mut app = create();
    let sample = |pressure, connected| Event::Sample {
        volumes: Some(vec![Volume {
            id: "disk".into(),
            pressure,
            available: Some("100 B".into()),
        }]),
        connected: Some(connected),
    };
    assert!(app.update(sample(Pressure::Normal, false)).is_empty());
    assert!(matches!(
        app.update(sample(Pressure::Low, true)).as_slice(),
        [Effect::Alert {
            critical: false,
            ..
        }]
    ));
    assert!(app.update(sample(Pressure::Low, true)).is_empty());
    let effects = app.update(sample(Pressure::Critical, false));
    let [
        Effect::Alert {
            message,
            critical: true,
            ..
        },
        Effect::Alert {
            critical: false, ..
        },
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    for code in ["en-US", "zh-CN"] {
        RESOURCES
            .with_language(code, || {
                let text = message.render_current();
                assert!(text.contains("100 B") && text.contains("disk"), "{text}");
            })
            .unwrap();
    }
    assert!(app.update(sample(Pressure::Unknown, false)).is_empty());
    assert!(
        app.update(Event::Sample {
            volumes: None,
            connected: None
        })
        .is_empty()
    );
    assert_eq!(
        app.update(sample(Pressure::Normal, true)),
        vec![
            Effect::Resolve("system-status.storage:disk".into()),
            Effect::Resolve("system-status.network".into())
        ]
    );
    app.update(sample(Pressure::Low, true));
    assert_eq!(
        app.update(Event::Sample {
            volumes: Some(vec![]),
            connected: None
        }),
        vec![Effect::Resolve("system-status.storage:disk".into())]
    );
    app.update(sample(Pressure::Normal, false));
    assert_eq!(
        app.update(Event::Reset),
        vec![Effect::Resolve("system-status.network".into())]
    );
    assert_eq!(app.page().network, None);
}

#[test]
fn diagnostics_returns_to_dashboard_and_save_replies_respect_the_active_draft() {
    let mut app = create();
    let edit = || Event::Edit {
        revision: Some(8),
        dashboard: Config {
            widgets: vec![Metric::Cpu],
            wide: Default::default(),
            narrow: Default::default(),
        },
    };
    app.update(Event::Open(Metric::Diagnostics));
    assert_eq!(app.page().detail, Some(Metric::Diagnostics));
    assert!(app.update(edit()).is_empty());
    app.update(Event::Back);
    assert_eq!(app.page().detail, None);
    app.update(edit());
    assert!(!app.page().can_save);
    assert!(app.update(Event::Save).is_empty());
    assert!(app.update(Event::Include(Metric::Cpu)).is_empty());
    app.update(Event::Include(Metric::Memory));
    app.update(Event::Exclude(Metric::Cpu));
    assert_eq!(app.page().draft.unwrap().widgets, [Metric::Memory]);
    app.update(Event::Cancel);
    assert!(app.page().confirm_discard);
    let (title, message) = (LAYOUT_RULES.discard_confirmation)();
    for (language, expected_title, expected_message) in [
        (
            "en-US",
            "Discard dashboard changes?",
            "Your unsaved widget layout changes will be lost.",
        ),
        ("zh-CN", "放弃仪表盘更改？", "未保存的组件布局更改将丢失。"),
    ] {
        RESOURCES
            .with_language(language, || {
                assert_eq!(title.render_current(), expected_title);
                assert_eq!(message.render_current(), expected_message);
            })
            .unwrap();
    }
    assert!(app.update(Event::Save).is_empty());
    app.update(Event::Continue);
    assert_eq!(
        app.update(Event::Save),
        vec![Effect::Save {
            request: 1,
            revision: Some(8),
            dashboard: app.page().draft.unwrap().clone(),
        }]
    );
    assert_eq!(app.request_close(), Close::Wait);
    assert!(app.update(Event::Save).is_empty());
    app.update(Event::Include(Metric::Storage));
    assert!(app.update(Event::Saved(1, Ok(Some(9)))).is_empty());
    assert!(app.page().can_save);
    assert_eq!(
        app.page().draft.unwrap().widgets,
        [Metric::Memory, Metric::Storage]
    );
    assert_eq!(
        app.update(Event::Save),
        vec![Effect::Save {
            request: 2,
            revision: Some(9),
            dashboard: app.page().draft.unwrap().clone(),
        }]
    );
    assert!(app.update(Event::Saved(1, Ok(Some(9)))).is_empty());
    assert!(app.page().saving);
    assert!(matches!(
        app.update(Event::Saved(2, Err("conflict".into())))
            .as_slice(),
        [Effect::Error(_)]
    ));
    assert!(app.page().editing);
    app.update(Event::Save);
    assert!(matches!(
        app.update(Event::Saved(3, Ok(Some(10)))).as_slice(),
        [Effect::Status(_)]
    ));
    assert!(!app.page().editing);
    assert_eq!(app.request_close(), Close::Allow);
    app.update(edit());
    app.update(Event::Discard);
    assert!(!app.page().editing);
}

#[test]
fn size_shortcut_follows_the_page_options_and_wraps_to_the_first() {
    let mut app = create();
    let profile = DashboardProfile::Wide;
    let metric = Metric::Cpu;
    app.update(Event::Edit {
        revision: None,
        dashboard: Config::default(),
    });
    let sizes = app.page().sizes.to_vec();
    assert_eq!(sizes, [Size::Small, Size::Wide, Size::Large]);
    for &expected in sizes.iter().skip(1).chain(sizes.first()) {
        app.update(Event::Arrange {
            profile,
            metric,
            change: PlacementChange::CycleSize,
        });
        let card = app
            .page()
            .draft
            .unwrap()
            .placement(profile, metric)
            .unwrap();
        assert_eq!(card.size, expected);
    }
}

#[test]
fn clamped_movements_repeated_sizes_and_stale_placements_preserve_the_saved_order() {
    let mut app = create();
    let original = Config::default();
    let profile = DashboardProfile::Wide;
    let metric = Metric::Cpu;
    app.update(Event::Edit {
        revision: None,
        dashboard: original.clone(),
    });
    let mut old = original.clone();
    old.remove_widget(metric);
    for change in [
        PlacementChange::Resize(original.placement(profile, metric).unwrap().size),
        PlacementChange::MoveBy {
            columns: 0,
            rows: i16::MIN,
        },
        PlacementChange::Place {
            expected: old,
            column: 0,
            row: 1,
        },
    ] {
        app.update(Event::Arrange {
            profile,
            metric,
            change,
        });
        assert_eq!(app.page().draft, Some(&original));
        assert!(!app.page().dirty);
    }
}

#[test]
fn edits_touch_only_the_selected_profile_and_reject_outdated_layouts() {
    let mut app = create();
    let original = Config::default();
    let edit = |change| Event::Arrange {
        profile: DashboardProfile::Wide,
        metric: Metric::Cpu,
        change,
    };
    app.update(edit(PlacementChange::CycleSize));
    assert!(app.page().draft.is_none());
    app.update(Event::Edit {
        revision: None,
        dashboard: original.clone(),
    });
    app.update(edit(PlacementChange::Resize(Size::Small)));
    assert!(!app.page().dirty);
    let place = |column| {
        edit(PlacementChange::Place {
            expected: original.clone(),
            column,
            row: 0,
        })
    };
    app.update(place(0));
    assert!(app.page().dirty);
    let placed = app.page().draft.unwrap().clone();
    assert_eq!(placed.narrow, original.narrow);
    assert_eq!(
        placed
            .placement(DashboardProfile::Wide, Metric::Cpu)
            .unwrap()
            .column,
        0
    );
    app.update(place(4));
    assert_eq!(app.page().draft, Some(&placed));
    app.update(edit(PlacementChange::MoveBy {
        columns: i16::MAX,
        rows: -1,
    }));
    let cpu = |dashboard: &Config| {
        dashboard
            .placement(DashboardProfile::Wide, Metric::Cpu)
            .unwrap()
            .clone()
    };
    let placed = cpu(app.page().draft.unwrap());
    assert_eq!((placed.column, placed.row), (6, 0));
    app.update(edit(PlacementChange::CycleSize));
    assert_eq!(cpu(app.page().draft.unwrap()).size, Size::Wide);
    app.update(edit(PlacementChange::Resize(Size::Large)));
    assert_eq!(cpu(app.page().draft.unwrap()).size, Size::Large);
    assert_eq!(app.page().draft.unwrap().narrow, original.narrow);
    app.update(Event::Discard);
    assert!(app.page().draft.is_none());
}

#[test]
fn saving_a_layout_then_reverting_it_keeps_the_reversion_dirty() {
    let mut app = create();
    let original = Config::default();
    app.update(Event::Edit {
        revision: Some(1),
        dashboard: original.clone(),
    });
    app.update(Event::Include(Metric::Battery));
    let submitted = app.page().draft.unwrap().clone();
    app.update(Event::Save);
    app.update(Event::Exclude(Metric::Battery));
    assert_eq!(app.page().draft, Some(&original));
    app.update(Event::Saved(1, Ok(Some(2))));
    assert!(app.page().can_save);
    app.update(Event::Include(Metric::Battery));
    assert_eq!(app.page().draft, Some(&submitted));
    assert!(!app.page().dirty);
    app.update(Event::Cancel);
    assert!(!app.page().editing);
}

#[test]
fn health_uses_the_worst_active_problem_before_stale_data() {
    use tundra_sdk::dashboard::{Health, Severity};
    let app = create();
    let assess = app.page().assess;
    let mut health = Health::default();
    assert_eq!(assess(health.clone()).severity, Severity::Healthy);
    health.stale = true;
    assert!(assess(health.clone()).stale.is_some());
    health.connected = Some(false);
    assert_eq!(assess(health.clone()).severity, Severity::Warning);
    health.storage = Some(Pressure::Critical);
    assert_eq!(assess(health).severity, Severity::Critical);
}

#[test]
fn repair_plan_keeps_authorized_indices_and_schedules_storage_last() {
    use std::path::Path;
    use tundra_sdk::dashboard::RepairTarget::*;
    let targets = [
        Some(Storage("state")),
        Some(Directory(Path::new("z-data"))),
        Some(Theme(Path::new("themes"), "default")),
        None,
        Some(Directory(Path::new("z-data"))),
        Some(Directory(Path::new("a-data"))),
    ];
    let plan = |selected| (app_system_status::DIAGNOSTIC_RULES.repair_plan)(&targets, selected);
    assert_eq!(plan(None).unwrap(), [5, 1, 2, 0]);
    assert_eq!(plan(Some(4)).unwrap(), [4]);
    assert!(plan(Some(3)).is_err());
    assert!(plan(Some(6)).is_err());
    assert!((app_system_status::DIAGNOSTIC_RULES.repair_plan)(&[None], None).is_err());
}

#[test]
fn unsupported_checks_do_not_hide_warnings_or_failures() {
    use tundra_sdk::dashboard::CheckStatus::*;
    RESOURCES
        .with_language("en-US", || {
            let summary = app_system_status::diagnostics_summary([Unsupported], false, 0, 0);
            assert_eq!(summary[0].render_current(), "Status: Unsupported");
            assert_eq!(
                summary[1].render_current(),
                "Checks: 0 pass, 1 unsupported, 0 warning, 0 fail"
            );
            assert_eq!(
                app_system_status::diagnostics_summary([Unsupported], true, 0, 0)[0]
                    .render_current(),
                "Status: Warning"
            );
            assert_eq!(
                app_system_status::diagnostics_summary([Warning, Fail, Pass], true, 0, 0)[0]
                    .render_current(),
                "Status: Fail"
            );
        })
        .unwrap();
    RESOURCES
        .with_language("zh-CN", || {
            let summary = app_system_status::diagnostics_summary([Pass], false, 2, 3);
            assert_eq!(summary[0].render_current(), "状态：通过");
            assert_eq!(summary[2].render_current(), "日志文件：2");
        })
        .unwrap();
}

#[test]
fn process_ranking_limits_samples_before_merging_and_breaks_ties_by_pid() {
    use app_system_status::metrics::{Process, ranked_processes};
    use tundra_sdk::dashboard::{SystemStatusProcessSort, SystemStatusProcessSortColumn as Column};
    let process = |pid| Process {
        pid,
        name: "name",
        cpu_percent: 2.0,
        memory_bytes: 20,
    };
    let cpu = (1..=21).rev().map(process);
    let memory = [
        Process {
            memory_bytes: 500,
            ..process(2)
        },
        Process {
            memory_bytes: 100,
            ..process(1)
        },
    ];
    let mut sort = SystemStatusProcessSort::default();
    let rows = ranked_processes(cpu.clone(), memory.into_iter(), sort);
    assert_eq!(rows.len(), 21);
    assert_eq!(rows[0].pid, 1);
    assert_eq!(rows[1].memory_bytes, 20);
    sort.toggle(Column::Memory);
    let rows = ranked_processes(cpu, memory.into_iter(), sort);
    assert_eq!(rows[0].memory_bytes, 100);
    assert_eq!(rows[1].pid, 2);
    sort.toggle(Column::Name);
    let rows = ranked_processes(
        [
            Process {
                name: "beta",
                ..process(2)
            },
            Process {
                name: "Zeta",
                ..process(1)
            },
        ]
        .into_iter(),
        [].into_iter(),
        sort,
    );
    assert_eq!(rows[0].pid, 2);
}

#[test]
fn dashboard_readings_ignore_invalid_samples_and_share_the_history_rules() {
    use app_system_status::metrics::*;
    assert_eq!(
        hottest([f32::NAN, -5.0, 12.0, f32::INFINITY].into_iter()),
        Some((2, 12.0))
    );
    assert_eq!(hottest([f32::NAN].into_iter()), None);
    assert_eq!(memory_percent(13, 0), 0);
    assert_eq!(memory_percent(1, 3), 33);
    assert_eq!(storage_percent(Some(10), Some(11)), None);
    assert_eq!(storage_percent(Some(10), Some(2)), Some(80.0));
    RESOURCES
        .with_language("en-US", || {
            assert_eq!(duration(90060).render_current(), "1d 1h 1m");
            assert_eq!(sample_age(1).render_current(), "just now");
            assert_eq!(sample_age(60).render_current(), "1m ago");
            assert_eq!(sample_age(3600).render_current(), "1h ago");
        })
        .unwrap();
}

#[test]
fn diagnostic_tile_counts_all_checks_and_previews_the_first_three_non_passes() {
    use app_system_status::CheckSummary;
    use tundra_sdk::dashboard::{CheckStatus::*, Severity};
    let summary: CheckSummary = [Pass, Unsupported, Warning, Pass, Warning, Fail]
        .into_iter()
        .collect();
    assert_eq!(summary.preview, [1, 2, 4]);
    assert_eq!(summary.severity(), Severity::Critical);
    let unsupported: CheckSummary = [Unsupported].into_iter().collect();
    assert_eq!(unsupported.severity(), Severity::Healthy);
    RESOURCES
        .with_language("en-US", || {
            assert_eq!(
                summary.headline().render_current(),
                "1 failures · 2 warnings"
            );
            assert_eq!(unsupported.headline().render_current(), "No issues");
        })
        .unwrap();
}

#[test]
fn rates_and_usage_share_units_and_reject_inconsistent_samples() {
    use app_system_status::metrics::*;
    use tundra_sdk::files::format_bytes;
    assert_eq!(format_rate(-1.0), "0 B/s");
    assert_eq!(format_rate(1023.9), "1.0 KiB/s");
    assert_eq!(format_bytes(11 * 1024), "11.0 KiB");
    assert_eq!(format_bytes(1 << 40), "1.0 TiB");
    assert_eq!(
        volume_usage(Some(2048), Some(512)).as_deref(),
        Some("1.5 KiB / 2.0 KiB")
    );
    for (total, free) in [(None, Some(42)), (Some(0), Some(0)), (Some(1), Some(2))] {
        assert_eq!(volume_usage(total, free), None);
        assert_eq!(storage_percent(total, free), None);
    }
}
