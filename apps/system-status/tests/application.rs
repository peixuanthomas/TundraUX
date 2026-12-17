use app_system_status::{RESOURCES, create};
use std::time::{Duration, UNIX_EPOCH};
use tundra_sdk::dashboard::{Effect, Event, Metric, Pressure, Reading, Volume};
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
        metrics: vec![Metric::Cpu],
    };
    app.update(Event::Open(Metric::Diagnostics));
    assert_eq!(app.page().detail, Some(Metric::Diagnostics));
    assert!(app.update(edit()).is_empty());
    app.update(Event::Back);
    assert_eq!(app.page().detail, None);
    app.update(edit());
    assert!(app.update(Event::Include(Metric::Cpu)).is_empty());
    app.update(Event::Include(Metric::Memory));
    app.update(Event::Exclude(Metric::Cpu));
    assert_eq!(app.page().draft_metrics, Some([Metric::Memory].as_slice()));
    app.update(Event::Cancel { changed: true });
    assert!(app.page().confirm_discard);
    assert!(app.update(Event::Save { changed: true }).is_empty());
    app.update(Event::Continue);
    assert_eq!(
        app.update(Event::Save { changed: true }),
        vec![Effect::Save {
            request: 1,
            revision: Some(8)
        }]
    );
    assert_eq!(app.request_close(), Close::Wait);
    assert!(app.update(Event::Save { changed: true }).is_empty());
    app.update(Event::Superseded(1, Some(9)));
    assert!(app.update(Event::Saved(1, Ok(()))).is_empty());
    assert_eq!(
        app.update(Event::Save { changed: true }),
        vec![Effect::Save {
            request: 2,
            revision: Some(9)
        }]
    );
    assert!(matches!(
        app.update(Event::Saved(2, Err("conflict".into())))
            .as_slice(),
        [Effect::Error(_)]
    ));
    assert!(app.page().editing);
    app.update(Event::Save { changed: true });
    assert!(matches!(
        app.update(Event::Saved(3, Ok(()))).as_slice(),
        [Effect::Status(_)]
    ));
    assert!(!app.page().editing);
    assert_eq!(app.request_close(), Close::Allow);
    app.update(edit());
    app.update(Event::Discard);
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
    let plan = |selected| app_system_status::repair_plan(&targets, selected);
    assert_eq!(plan(None).unwrap(), [5, 1, 2, 0]);
    assert_eq!(plan(Some(4)).unwrap(), [4]);
    assert!(plan(Some(3)).is_err());
    assert!(plan(Some(6)).is_err());
    assert!(app_system_status::repair_plan(&[None], None).is_err());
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
