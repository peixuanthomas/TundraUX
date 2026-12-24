use app_logs::{RESOURCES, create};
use tundra_sdk::logs::{Effect, Event, Filters, Level, Record, Source};
use tundra_sdk::{App, Close, Launch};

#[test]
fn launch_and_close_without_a_terminal() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(app.request_close(), Close::Allow);
}

fn record(id: &str, module: &str, incident: Option<&str>) -> Record {
    Record {
        id: id.into(),
        level: Level::Warning,
        module: module.into(),
        operation: "run".into(),
        summary: "changed".into(),
        incident: incident.map(String::from),
        timestamp_usec: 1,
    }
}

#[test]
fn invalid_service_filters_do_not_replace_a_working_query() {
    let mut app = create();
    let base = Filters {
        source: Source::Linux,
        unit: Some("printer.service".into()),
        scope: Some("user".into()),
        boot: Some("-1".into()),
        invocation: Some("1234abcd".repeat(4)),
        ..Default::default()
    };
    assert_eq!(
        app.update(Event::Apply(base.clone())),
        vec![Effect::Query { reset: true }]
    );
    for filters in [
        Filters {
            unit: Some("-bad.service".into()),
            ..base.clone()
        },
        Filters {
            unit: Some("*.service".into()),
            ..base.clone()
        },
        Filters {
            scope: Some("other".into()),
            ..base.clone()
        },
        Filters {
            boot: Some("+2".into()),
            ..base.clone()
        },
        Filters {
            boot: Some("-10001".into()),
            ..base.clone()
        },
        Filters {
            invocation: Some("12ab".into()),
            ..base.clone()
        },
        Filters {
            file: Some("relative.txt".into()),
            ..base.clone()
        },
    ] {
        assert!(matches!(
            app.update(Event::Apply(filters)).as_slice(),
            [Effect::Invalid(_)]
        ));
        assert_eq!(app.page().filters, &base);
    }
    for (language, label) in [("en-US", "Service scope"), ("zh-CN", "服务范围")] {
        RESOURCES
            .with_language(language, || {
                let effects = app.update(Event::EditFilters);
                let [Effect::EditFilters { fields, .. }] = effects.as_slice() else {
                    panic!();
                };
                let scope = fields.iter().find(|field| field.id == "scope").unwrap();
                assert_eq!(scope.label.render_current(), label);
                assert_eq!(scope.value, "user");
                let summary = app.page().summary.render_current();
                for text in ["printer.service", "1234abcd", "-1"] {
                    assert!(summary.contains(text), "{summary}");
                }
            })
            .unwrap();
    }
    let file = std::env::temp_dir().join("server.log");
    app.update(Event::Apply(Filters {
        file: Some(file.clone()),
        ..base
    }));
    assert_eq!(
        *app.page().filters,
        Filters {
            source: Source::Linux,
            file: Some(file),
            ..Default::default()
        }
    );
}

#[test]
fn paused_following_counts_arrivals_and_commands_use_stable_record_ids() {
    let mut app = create();
    assert_eq!(
        app.start(Launch::default()),
        vec![Effect::Query { reset: true }]
    );
    assert!(app.update(Event::OpenEvents).is_empty());
    app.update(Event::Follow(false));
    app.update(Event::Records {
        records: vec![
            record("b", "beta", None),
            record("a", "alpha", Some("report-123")),
        ],
        added: 2,
    });
    assert_eq!(app.page().unread, 2);
    assert_eq!(app.page().modules, ["alpha", "beta"]);
    assert!(app.update(Event::OpenIncident("b".into())).is_empty());
    assert_eq!(
        app.update(Event::OpenIncident("a".into())),
        vec![Effect::OpenDocument {
            incident: Some("report-123".into())
        }]
    );
    assert_eq!(
        app.update(Event::OpenEvents),
        vec![Effect::OpenDocument { incident: None }]
    );
    assert_eq!(app.update(Event::Follow(true)), vec![Effect::FollowLatest]);
    assert_eq!(app.page().unread, 0);
    assert!(app.page().following);
    app.update(Event::NextModule);
    app.update(Event::NextTime);
    app.update(Event::NextLevel);
    assert_eq!(app.page().filters.module.as_deref(), Some("alpha"));
    assert_eq!(app.page().filters.minimum, Some(Level::Trace));
    assert_eq!(app.page().filters.hours, Some(1));
    app.update(Event::Related("a".into()));
    assert_eq!(app.page().filters.incident.as_deref(), Some("report-123"));
    app.update(Event::Source(Source::Linux));
    assert!(app.page().records.is_empty());
    assert!(app.update(Event::OpenIncident("a".into())).is_empty());
    app.update(Event::Incidents(true));
    assert_eq!(app.page().filters.minimum, Some(Level::Critical));
    app.update(Event::Clear);
    assert_eq!(
        *app.page().filters,
        Filters {
            source: Source::Linux,
            ..Default::default()
        }
    );
}

#[test]
fn live_refresh_keeps_unique_newest_rows_and_replaces_the_growing_last_line() {
    use std::time::{Duration, UNIX_EPOCH};
    use tundra_sdk::logs::LiveBatch;
    let early = UNIX_EPOCH;
    let late = early + Duration::from_secs(2);
    let before = LiveBatch {
        rows: vec![
            ("file:40:partial", early),
            ("unchanged", early),
            ("older", early),
        ],
        file: Some(("A", 42)),
    };
    let after = LiveBatch {
        rows: vec![
            ("unchanged", early),
            ("file:40:completed", late),
            ("unchanged", early),
        ],
        file: Some(("A", 60)),
    };
    let update = app_logs::merge_live_events(after, before);
    assert_eq!(update.order, [1, 0, 5]);
    assert_eq!(update.added, 1);
    assert!(!update.truncated);
    assert!(update.notices.is_empty());
}

#[test]
fn live_file_replacement_and_truncation_discard_old_rows() {
    use std::time::UNIX_EPOCH;
    use tundra_sdk::logs::LiveBatch;
    for file in [("B", 20), ("A", 4)] {
        let before = LiveBatch {
            rows: vec![("old", UNIX_EPOCH)],
            file: Some(("A", 12)),
        };
        let after = LiveBatch {
            rows: vec![("new", UNIX_EPOCH)],
            file: Some(file),
        };
        let update = app_logs::merge_live_events(after, before);
        assert_eq!(update.order, [0]);
        assert_eq!(update.added, 1);
        assert_eq!(update.notices.len(), 1);
    }
}

#[test]
fn live_refresh_bounds_the_history_and_reports_omitted_entries() {
    use std::time::{Duration, UNIX_EPOCH};
    use tundra_sdk::logs::LiveBatch;
    let ids: Vec<_> = (0..1200).map(|index| index.to_string()).collect();
    let rows = ids
        .iter()
        .enumerate()
        .map(|(index, id)| (id.as_str(), UNIX_EPOCH + Duration::from_secs(index as u64)))
        .collect();
    let update = app_logs::merge_live_events(LiveBatch { rows, file: None }, LiveBatch::default());
    assert!(update.truncated);
    assert_eq!(update.order.len(), 1000);
    assert_eq!(update.order[0], 1199);
    assert_eq!(update.order[999], 200);
    assert_eq!(update.notices.len(), 1);
}

#[test]
fn follow_and_pause_keep_application_records_in_service_order() {
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Records {
        records: vec![
            record("new", "one", None),
            record("top", "one", None),
            record("focus", "two", None),
        ],
        added: 1,
    });
    assert!(app.page().following);
    app.update(Event::Follow(false));
    assert!(!app.page().following);
    let page = app.page();
    assert_eq!(
        page.records
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        ["new", "top", "focus"]
    );
    assert_eq!(app.update(Event::Follow(true)), vec![Effect::FollowLatest]);
}

#[test]
fn source_forms_and_links_use_the_same_validated_queries() {
    use tundra_sdk::logs::ServiceLink;
    let mut app = create();
    assert_eq!(
        app.update(Event::ApplyService(ServiceLink {
            unit: "printer.service".into(),
            scope: "user".into(),
            ..Default::default()
        })),
        vec![Effect::Query { reset: true }]
    );
    assert_eq!(app.page().filters.boot.as_deref(), Some("0"));
    let fields = [
        ("unit".into(), " printer.service ".into()),
        ("scope".into(), "user".into()),
        ("boot".into(), "0".into()),
    ];
    let previous = app.page().filters.clone();
    assert_eq!(
        app.update(Event::ApplyForm(fields.into_iter().collect())),
        vec![Effect::Query { reset: true }]
    );
    assert_eq!(app.page().filters, &previous);
}

#[test]
fn query_feedback_avoids_repeated_background_messages_and_reports_writer_failures() {
    use tundra_sdk::Notification;
    use tundra_sdk::logs::{SourceState, WriterHealth};
    RESOURCES
        .with_language("en-US", || {
            let mut app = create();
            app.start(Launch::default());
            let update = |state, background, writer| Event::Completed {
                state,
                background,
                writer,
                notices: Vec::new(),
            };
            assert!(matches!(
                app.update(update(SourceState::PermissionDenied, true, None))
                    .as_slice(),
                [Effect::Notify(Notification::Error(_))]
            ));
            assert!(
                app.update(update(SourceState::PermissionDenied, true, None))
                    .is_empty()
            );
            assert!(matches!(
                app.update(update(SourceState::Ready, true, None))
                    .as_slice(),
                [Effect::Notify(Notification::Status(_))]
            ));
            let effects = app.update(update(
                SourceState::Partial,
                false,
                Some(WriterHealth {
                    dropped_events: 3,
                    write_failures: 1,
                    last_error: Some("disk full".into()),
                }),
            ));
            let [Effect::Notify(Notification::Status(message))] = effects.as_slice() else {
                panic!()
            };
            let text = message.render_current();
            assert!(text.contains("3 dropped") && text.contains("disk full"));
        })
        .unwrap();
}
