use app_clock::{RESOURCES, create};
use tundra_sdk::clock::{Effect, Entry, Event, Kind, Mutation};
use tundra_sdk::{App, Close, Launch};

#[test]
fn launch_and_close_without_a_terminal() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(app.request_close(), Close::Allow);
}

#[test]
fn scheduler_messages_use_the_active_language_without_an_open_window() {
    use tundra_sdk::clock::ServiceError;
    let load = app_clock::service_error(ServiceError::Load("I/O".into()));
    let missing = app_clock::service_error(ServiceError::EntryMissing);
    for (code, label) in [
        ("en-US", "Clock entry no longer exists"),
        ("zh-CN", "时钟条目已不存在"),
    ] {
        RESOURCES
            .with_language(code, || {
                assert!(load.render_current().contains("I/O"));
                assert_eq!(missing.render_current(), label);
            })
            .unwrap();
    }
}

fn entry(id: u64, kind: Kind, strong: bool) -> Entry {
    Entry {
        id,
        kind,
        time: "08:00:00".into(),
        strong,
        snoozed: false,
    }
}

#[test]
fn countdown_validation_and_authority_precede_writes() {
    let mut app = create();
    let countdown = |values| Event::Submit(Mutation::Create(Kind::Countdown, values));
    assert!(matches!(
        app.update(countdown([0, 1, 0])).as_slice(),
        [Effect::Invalid(_)]
    ));
    app.update(Event::Snapshot {
        entries: vec![],
        writable: true,
    });
    for values in [[0, 0, 0], [24, 1, 1], [1, 60, 1], [1, 1, 60]] {
        assert!(matches!(
            app.update(countdown(values)).as_slice(),
            [Effect::Invalid(_)]
        ));
        assert!(!app.page().saving);
    }
    let midnight = Mutation::Create(Kind::Alarm, [0; 3]);
    assert_eq!(
        app.update(Event::Submit(midnight)),
        vec![Effect::Write(1, midnight)]
    );
    assert_eq!(app.request_close(), Close::Wait);
    assert!(app.update(countdown([0, 1, 0])).is_empty());
    assert!(app.update(Event::Saved(0, Ok(Some(42)))).is_empty());
    assert!(app.page().saving);
    app.update(Event::Cancel);
    assert!(app.update(Event::Saved(1, Ok(Some(42)))).is_empty());
    assert_eq!(app.request_close(), Close::Allow);
    assert!(matches!(
        app.update(countdown([0, 0, 1])).as_slice(),
        [Effect::Write(2, _)]
    ));
    assert!(matches!(
        app.update(Event::Saved(2, Err("busy".into()))).as_slice(),
        [Effect::Invalid(_)]
    ));
    assert!(!app.page().saving);
}

#[test]
fn snapshots_from_another_window_preserve_selection_and_reject_disappeared_entries() {
    let mut first = create();
    let alarm = entry(7, Kind::Alarm, false);
    let countdown = entry(9, Kind::Countdown, true);
    first.update(Event::Snapshot {
        entries: vec![alarm.clone(), countdown.clone()],
        writable: true,
    });
    let mut second = first.clone();
    second.update(Event::Select(9));
    let mutation = Mutation::Delete(9);
    assert_eq!(
        first.update(Event::Submit(mutation)),
        vec![Effect::Write(1, mutation)]
    );
    assert!(matches!(
        first.update(Event::Saved(1, Ok(None))).as_slice(),
        [Effect::Saved(_)]
    ));
    assert_eq!(second.page().selected, Some(9));
    second.update(Event::Snapshot {
        entries: vec![countdown, alarm.clone()],
        writable: true,
    });
    assert_eq!(second.page().selected, Some(9));
    second.update(Event::Snapshot {
        entries: vec![alarm],
        writable: true,
    });
    assert_eq!(second.page().selected, Some(7));
    assert!(matches!(
        second.update(Event::Submit(mutation)).as_slice(),
        [Effect::Invalid(_)]
    ));
    assert!(matches!(
        second.update(Event::Manage(7)).as_slice(),
        [Effect::Manage { id: 7, .. }]
    ));
    assert_eq!(
        second.update(Event::Submit(Mutation::ToggleStrong(7))),
        vec![Effect::Write(1, Mutation::ToggleStrong(7))]
    );
    second.update(Event::Snapshot {
        entries: vec![],
        writable: false,
    });
    assert!(second.update(Event::Saved(1, Ok(None))).is_empty());
}

#[test]
fn reminders_work_after_close_without_a_window_or_renderer() {
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(app.request_close(), Close::Allow);
    for (language, expected) in [("en-US", "Alarm reminder"), ("zh-CN", "闹钟提醒")] {
        RESOURCES
            .with_language(language, || {
                let mut service = create();
                let alarm = entry(1, Kind::Alarm, true);
                assert!(
                    (service.page().label)(&alarm)
                        .render_current()
                        .contains("08:00:00")
                );
                let effects = service.update(Event::Due(vec![
                    alarm,
                    entry(2, Kind::Countdown, true),
                    entry(3, Kind::Countdown, false),
                    entry(4, Kind::Alarm, false),
                ]));
                let [
                    Effect::Remind {
                        id: 1,
                        title,
                        snooze: Some(_),
                        ..
                    },
                    Effect::Remind {
                        id: 2,
                        snooze: None,
                        ..
                    },
                    Effect::Toast(summary),
                ] = effects.as_slice()
                else {
                    panic!("{effects:?}");
                };
                assert_eq!(title.render_current(), expected);
                assert!(summary.render_current().contains('2'));
            })
            .unwrap();
    }
}

#[test]
fn snooze_rechecks_the_latest_alarm_and_restores_the_reminder_after_a_failed_write() {
    let mut clock = create();
    let alarm = entry(3, Kind::Alarm, true);
    clock.update(Event::Snapshot {
        entries: vec![
            alarm,
            entry(4, Kind::Alarm, false),
            entry(5, Kind::Countdown, true),
        ],
        writable: true,
    });
    for id in [4, 5, 99] {
        assert!(matches!(
            clock.update(Event::Snooze(id)).as_slice(),
            [Effect::Invalid(_)]
        ));
    }
    assert!(matches!(
        clock.update(Event::Snooze(3)).as_slice(),
        [Effect::Snooze {duration, ..}] if *duration == std::time::Duration::from_secs(300)
    ));
    assert!(matches!(
        clock.update(Event::SnoozeFailed(3)).as_slice(),
        [Effect::Remind {
            id: 3,
            snooze: Some(_),
            ..
        }]
    ));
    clock.update(Event::Snapshot {
        entries: vec![entry(3, Kind::Alarm, true)],
        writable: false,
    });
    assert!(matches!(
        clock.update(Event::Snooze(3)).as_slice(),
        [Effect::Invalid(_)]
    ));
}
