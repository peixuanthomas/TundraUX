#[path = "../support/choose.rs"]
mod choices;
use super::{browser, clock, editor, explorer, home, launcher, script_editor, settings, setup};
use choices::choose;
use tundra_sdk::{App, Close};

#[test]
fn both_grids_launch_the_same_id() {
    use tundra_sdk::grid::{Catalog, Effect, Entry, Event};
    for mut app in [home::create(), launcher::create()] {
        app.start(Default::default());
        let ids = ["explorer", "settings"];
        app.update(Event::Preferences {
            order: vec![],
            shortcuts: Some(ids.map(String::from).to_vec()),
        });
        app.update(Event::Catalog(Catalog {
            entries: ids
                .map(|id| Entry {
                    id: id.into(),
                    name: id.into(),
                    builtin: true,
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        }));
        for compact in [false, true] {
            let id = choose(
                compact,
                app.page()
                    .items
                    .iter()
                    .map(|e| (e.id.clone(), e.name.clone(), e.actions.open)),
                "settings".into(),
            );
            assert_eq!(
                app.update(Event::Open {
                    id,
                    new_session: false
                }),
                [Effect::Open {
                    id: "settings".into(),
                    new_session: false
                }]
            );
        }
    }
}

#[test]
fn both_documents_use_the_current_revision_for_close() {
    use tundra_sdk::document::{Choice, Effect, Event, Next, Snapshot};
    for mut app in [editor::create(), script_editor::create()] {
        app.start(Default::default());
        app.update(Event::Changed(Snapshot {
            dirty: true,
            revision: 4,
            ..Default::default()
        }));
        for compact in [false, true] {
            assert_eq!(app.request_close(), Close::Wait);
            let doc = app.page().session.document;
            assert_eq!(doc.revision, 4);
            let decision = choose(
                compact,
                [
                    (Choice::Save, "Save".into(), !doc.save_blocked),
                    (Choice::Cancel, "Cancel".into(), true),
                ],
                Choice::Save,
            );
            assert_eq!(
                app.update(Event::Decide(Next::Close, decision)),
                [Effect::Save]
            );
        }
    }
}

#[test]
fn setup_and_preferences_use_the_selected_fields() {
    use tundra_sdk::{settings as s, wizard as w};
    for compact in [false, true] {
        let mut wizard = setup::create();
        wizard.start(Default::default());
        let page = wizard.page();
        let action = choose(
            compact,
            page.actions
                .iter()
                .map(|action| (action.id, action.label.render_current(), action.enabled)),
            "SetupNext",
        );
        wizard.update(w::Event::Invoke(action));
        let page = wizard.page();
        assert_eq!(page.step, "theme-frame");
        let field = page.field("SetupBorder").unwrap();
        let value = choose(
            compact,
            field.choices.iter().map(|choice| {
                (
                    choice.value.as_str(),
                    choice.label.render_current(),
                    choice.enabled,
                )
            }),
            "square",
        );
        wizard.update(w::Event::Choose {
            field: field.id,
            value: value.into(),
        });
        assert_eq!(wizard.page().selection(field.id), Some(value));

        let mut settings = settings::create();
        settings.start(Default::default());
        settings.update(s::Event::Register(vec![browser::PREFERENCES]));
        settings.update(s::Event::BrowserStatus(Some(Default::default())));
        let controls = settings
            .page()
            .groups
            .into_iter()
            .flat_map(|group| group.items)
            .filter_map(|item| {
                if let s::Field::Browser(id) = item.field {
                    Some((id, item.label, item.enabled))
                } else {
                    None
                }
            });
        let field = choose(compact, controls, s::BrowserField::SearchEngine);
        assert_eq!(
            settings.update(s::Event::Activate(field)),
            [s::Effect::PickProvider]
        );
    }
}

#[test]
fn browser_routes_to_the_chosen_tab() {
    use tundra_sdk::web as w;
    let mut web = browser::create();
    web.start(Default::default());
    web.update(w::Event::Tabs {
        active: 11,
        tabs: [11, 27]
            .map(|id| w::Tab {
                id,
                title: "同名".into(),
                url: String::new(),
            })
            .to_vec(),
    });
    for compact in [false, true] {
        let id = choose(
            compact,
            web.page()
                .tabs
                .iter()
                .map(|tab| (tab.id, tab.title.clone(), true)),
            27,
        );
        assert_eq!(
            web.update(w::Event::Navigate(w::Navigation::Switch(id))),
            [w::Effect::Navigate(w::Navigation::Switch(27))]
        );
        let request = w::Event::SwitchReading {
            new_tab: false,
            reading: false,
        };
        let labels = web.page().labels;
        let event = choose(
            compact,
            [
                (
                    request.clone(),
                    labels[&w::Label::Reading].render_current(),
                    true,
                ),
                (
                    w::Event::SwitchMode {
                        supported: true,
                        graphics: false,
                    },
                    labels[&w::Label::ModeImage].render_current(),
                    true,
                ),
            ],
            request,
        );
        assert_eq!(web.update(event), [w::Effect::ShowReading(true)]);
    }
}

#[test]
fn file_commands_respond_once() {
    use tundra_sdk::files as f;
    for compact in [false, true] {
        let mut explorer = explorer::create();
        explorer.start(Default::default());
        let action = choose(
            compact,
            explorer
                .page()
                .commands
                .into_iter()
                .map(|c| (c.action, c.label.render_current(), c.enabled)),
            f::Action::Refresh,
        );
        assert_eq!(
            explorer.update(f::Event::Activate(action)),
            [f::Effect::Perform(f::Action::Refresh)]
        );
    }
}

#[test]
fn clock_keeps_the_selected_detail() {
    use tundra_sdk::clock as c;
    let mut clock = clock::create();
    clock.start(Default::default());
    clock.update(c::Event::Snapshot {
        writable: true,
        entries: [3, 8]
            .map(|id| c::Entry {
                id,
                kind: c::Kind::Alarm,
                time: "10:00".into(),
                strong: false,
                snoozed: false,
            })
            .to_vec(),
    });
    for compact in [false, true] {
        let alarms = clock.page();
        let id = choose(
            compact,
            alarms
                .entries
                .iter()
                .map(|e| (e.id, e.time.clone(), alarms.writable)),
            8,
        );
        assert!(matches!(
            &clock.update(c::Event::Manage(id))[..],
            [c::Effect::Manage { id: 8, .. }]
        ));
    }
}
