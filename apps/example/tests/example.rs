use app_example::{RESOURCES, Report, Run, create};
use std::collections::BTreeSet;
use tundra_sdk::{App, Close, Instance, Launch, Notification, Selection, list};

type Example = Instance<list::Template<Run, Report>>;
type Event = list::Event<Report>;
type Effect = list::Effect<Run>;

fn launch() -> Example {
    let (app, effects) = Instance::launch(create, Launch::default());
    assert!(matches!(
        &effects[..],
        [Effect::Notify(Notification::Status(_))]
    ));
    app
}

fn submit(app: &mut Example, event: Event) -> (u64, Run) {
    let mut effects = app.update(event);
    assert_eq!(effects.len(), 1);
    let Effect::Request(id, request) = effects.pop().unwrap() else {
        panic!("missing request")
    };
    assert!(app.page().loading);
    (id, request)
}

fn select(app: &mut Example, id: &str) {
    app.update(Event::Selection(Selection {
        current: Some(id.into()),
        ..Default::default()
    }));
}

fn translated(text: &str) {
    assert!(
        !text.is_empty() && !text.contains("app-example-") && !text.contains("{ $"),
        "{text}"
    );
}

#[test]
fn every_demo_runs_both_inputs_in_both_languages() {
    RESOURCES.validate().unwrap();
    for language in ["en-US", "zh-CN"] {
        RESOURCES
            .with_language(language, || {
                let mut app = launch();
                let rows = app.page().rows.to_vec();
                let all = rows.iter().map(|r| &r.id).collect::<BTreeSet<_>>();
                assert_eq!(all.len(), rows.len());
                let mut grouped = BTreeSet::new();
                for category in app.page().categories.into_iter().skip(1) {
                    translated(&category.label.render_current());
                    app.update(Event::Command(category.id));
                    assert!(!app.page().rows.is_empty());
                    for row in app.page().rows {
                        assert!(grouped.insert(row.id.clone()));
                    }
                }
                assert_eq!(grouped.iter().collect::<BTreeSet<_>>(), all);
                app.update(Event::Command("all".into()));
                for row in &rows {
                    select(&mut app, &row.id);
                    translated(&row.cells[0]);
                    translated(&row.summary);
                    let mut outputs = BTreeSet::new();
                    for input in ["default", "alternate"] {
                        app.update(Event::Command("try".into()));
                        let choice = app.page().choice.unwrap();
                        translated(&choice.title.render_current());
                        for (_, label) in &choice.items {
                            translated(label);
                        }
                        let expected = choice
                            .items
                            .iter()
                            .find(|(id, _)| id == input)
                            .unwrap()
                            .1
                            .clone();
                        let (id, request) = submit(&mut app, Event::Choice(Some(input.into())));
                        let effects = app.update(Event::Result(id, request.finish()));
                        assert!(!app.page().loading);
                        match &effects[..] {
                            [Effect::Notify(Notification::Success(_))] => {}
                            [Effect::Notify(Notification::Error(_))] if input == "alternate" => {}
                            _ => panic!("unexpected effect for {} / {input}", row.id),
                        }
                        let page = app.page();
                        let updated = page.rows.iter().find(|r| r.id == row.id).unwrap();
                        translated(&updated.summary);
                        assert!(outputs.insert(updated.summary.clone()), "{}", row.id);
                        assert_ne!(updated.summary, row.summary);
                        assert_ne!(updated.cells[1], row.cells[1]);
                        assert_eq!(updated.cells[2], expected);
                        assert_eq!(page.selection.current.as_ref(), Some(&row.id));
                    }
                }
                assert_eq!(app.request_close(), Close::Allow);
            })
            .unwrap();
    }
}

#[test]
fn file_setting_demos_preview_associations_and_config_permissions() {
    RESOURCES
        .with_language("en-US", || {
            let mut app = launch();
            for (api, default, alternate) in [
                (
                    "associations::match_extension",
                    "mpv --no-video {file}",
                    "Music and Demo.mp4 in Video Player",
                ),
                ("settings::Field::OpenConfigFile", "config.toml", "disabled"),
            ] {
                app.update(Event::Filter(api.into()));
                assert_eq!(app.page().rows.len(), 1);
                for (input, expected) in [("default", default), ("alternate", alternate)] {
                    app.update(Event::Command("try".into()));
                    let (id, request) = submit(&mut app, Event::Choice(Some(input.into())));
                    app.update(Event::Result(id, request.finish()));
                    assert!(app.page().rows[0].summary.contains(expected));
                }
            }
        })
        .unwrap();
}

#[test]
fn cancel_then_retry_ignores_old_responses_and_keeps_windows_independent() {
    RESOURCES
        .with_language("en-US", || {
            let mut app = launch();
            app.update(Event::Filter("SYSTEMREQUEST".into()));
            assert_eq!(app.page().rows.len(), 1);
            let (first, job) = submit(&mut app, Event::Command("run".into()));
            assert!(!job.delay().is_zero());
            assert!(app.update(Event::Command("run".into())).is_empty());
            let cancel = app.update(Event::Command("cancel".into()));
            assert!(matches!(&cancel[..], [Effect::Cancel(id), Effect::Notify(_)] if *id == first));
            let (next, retry) = submit(&mut app, Event::Command("run".into()));
            assert!(next > first);
            assert!(app.update(Event::Result(first, job.finish())).is_empty());
            assert!(app.page().loading);
            app.update(Event::Result(next, retry.finish()));
            assert!(app.page().rows[0].summary.contains("demo-kit"));
            assert!(launch().page().rows.iter().all(|r| r.cells[1] == "Ready"));
            app.update(Event::Command("clear".into()));
            assert_eq!(app.page().rows[0].cells[1], "Ready");
        })
        .unwrap();
}

#[test]
fn batch_uses_only_visible_ids_and_invalid_choices_never_run() {
    RESOURCES
        .with_language("en-US", || {
            let mut app = launch();
            app.update(Event::Command("interface".into()));
            app.update(Event::Selection(Selection {
                current: Some("list".into()),
                batch: Some(["list", "grid", "system"].map(String::from).into()),
                mode: true,
            }));
            app.update(Event::Command("try".into()));
            assert!(app.page().choice.is_none());
            let (id, batch) = submit(&mut app, Event::Command("run".into()));
            assert!(batch.delay().is_zero());
            app.update(Event::Result(id, batch.finish()));
            assert_eq!(
                app.page()
                    .rows
                    .iter()
                    .filter(|r| r.cells[1] == "Done")
                    .count(),
                2
            );
            select(&mut app, "grid");
            for choice in [None, Some("unknown".into())] {
                app.update(Event::Command("try".into()));
                assert!(app.update(Event::Choice(choice)).is_empty());
                assert!(app.page().choice.is_none());
            }
            app.update(Event::Filter("no matching sample".into()));
            assert!(app.page().selection.current.is_none());
            assert!(app.update(Event::Command("run".into())).is_empty());
        })
        .unwrap();
}

#[test]
fn changing_language_rebuilds_results_and_the_open_picker() {
    let mut app = RESOURCES
        .with_language("en-US", || {
            let mut app = launch();
            select(&mut app, "search");
            let (id, job) = submit(&mut app, Event::Command("run".into()));
            app.update(Event::Result(id, job.finish()));
            app.update(Event::Command("try".into()));
            app
        })
        .unwrap();
    RESOURCES
        .with_language("zh-CN", || {
            app.update(Event::LanguageChanged);
            let page = app.page();
            assert_eq!(page.selection.current.as_deref(), Some("search"));
            assert!(page.choice.unwrap().items[1].1.contains("新版本"));
            let summary = &page.rows.iter().find(|r| r.id == "search").unwrap().summary;
            assert!(summary.contains("替换") && summary.contains("冰 / Cafe\u{301}"));
            let (id, stale) = submit(&mut app, Event::Choice(Some("alternate".into())));
            let effects = app.update(Event::Result(id, stale.finish()));
            assert!(matches!(
                &effects[..],
                [Effect::Notify(Notification::Error(_))]
            ));
            let row = app.page().rows.iter().find(|r| r.id == "search").unwrap();
            assert_eq!(row.cells[1], "已拦截");
            assert!(!row.summary.contains("冰 / Cafe\u{301}"));
        })
        .unwrap();
}
