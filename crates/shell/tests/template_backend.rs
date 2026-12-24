//! This file also builds as a standalone test with just the Apps and the SDK.
use std::fmt::Debug;
use tundra_sdk::{App, Close, Record};

// The compact display reverses the controls and uses one line. Both return a
// typed action from the displayed choices, never the index in the App's data.
fn choose<K: PartialEq + Debug>(
    compact: bool,
    choices: impl IntoIterator<Item = (K, String, bool)>,
    wanted: K,
) -> K {
    let mut choices: Vec<_> = choices.into_iter().collect();
    if compact {
        choices.reverse();
    }
    let text = choices
        .iter()
        .map(|(_, label, enabled)| {
            assert!(!label.is_empty());
            if *enabled {
                label.clone()
            } else {
                format!("[{label}]")
            }
        })
        .collect::<Vec<_>>()
        .join(if compact { " | " } else { "\n" });
    let index = choices
        .iter()
        .position(|(key, _, enabled)| *enabled && *key == wanted)
        .unwrap_or_else(|| panic!("Missing {wanted:?} in {text}"));
    choices.remove(index).0
}

#[test]
fn management_selection_survives_a_display_change_and_a_refresh() {
    use tundra_sdk::management::{Event, Records};
    for mut app in [
        app_backups::create(),
        app_disks::create(),
        app_firewall::create(),
        app_network::create(),
        app_processes::create(),
        app_scheduled_tasks::create(),
        app_services::create(),
        app_ssh::create(),
        app_tasks::create(),
        app_users::create(),
    ] {
        app.start(Default::default());
        for compact in [false, true] {
            let mut rows: Vec<_> = ["A", "B", "C"]
                .into_iter()
                .map(|id| Record {
                    id: id.into(),
                    summary: format!("记录 {id}"),
                    ..Default::default()
                })
                .collect();
            if compact {
                rows.rotate_left(1);
            }
            app.update(Event::Loaded {
                records: Records {
                    rows,
                    ..Default::default()
                }
                .into(),
                fallback: 0,
            });
            let page = app.page();
            let list = page.list();
            if compact {
                assert_eq!(list.selection.current.as_deref(), Some("C"), "{}", list.id);
            }
            let target = choose(
                compact,
                list.rows
                    .iter()
                    .map(|r| (r.id.clone(), r.summary.clone(), true)),
                "C".to_owned(),
            );
            app.update(Event::Focus(Some(target)));
            assert_eq!(app.page().list().selection.current.as_deref(), Some("C"));
        }
    }
}

#[test]
fn both_grids_launch_the_same_id() {
    use tundra_sdk::grid::{Catalog, Effect, Entry, Event};
    for mut app in [app_home::create(), app_launcher::create()] {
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
    for mut app in [app_editor::create(), app_script_editor::create()] {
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
        let mut wizard = app_setup::create();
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

        let mut settings = app_settings::create();
        settings.start(Default::default());
        settings.update(s::Event::Register(vec![app_browser::PREFERENCES]));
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
fn native_sessions_route_to_the_chosen_tab_and_terminal_action() {
    use tundra_sdk::{terminal as t, web as w};
    let mut web = app_browser::create();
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
    let mut terminal = app_command_line::create();
    terminal.start(Default::default());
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
        terminal.update(t::Event::Failed);
        let primary = terminal.page().primary.unwrap();
        let action = choose(
            compact,
            [(primary, format!("{primary:?}"), true)],
            t::Effect::Restart,
        );
        assert_eq!(terminal.update(t::Event::Confirm), [action]);
        assert_eq!(terminal.page().status, t::Status::Running);
    }
}

#[test]
fn file_commands_and_music_respond_once() {
    use tundra_sdk::{files as f, media as m};
    for compact in [false, true] {
        let mut explorer = app_explorer::create();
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
        let mut music = app_music::create();
        music.start(Default::default());
        let controls = [m::Control::Open, m::Control::Folder, m::Control::Stop];
        let target = choose(
            compact,
            controls.map(|c| (c, format!("{c:?}"), music.page().player.enabled(c))),
            m::Control::Folder,
        );
        assert!(matches!(
            &music.update(m::Event::Activate(target))[..],
            [m::Effect::Pick(_, m::Picker::Folder)]
        ));
        assert!(!music.page().player.enabled(target));
    }
}

#[test]
fn clock_and_dashboard_keep_the_selected_detail() {
    use tundra_sdk::{clock as c, dashboard as d};
    let mut clock = app_clock::create();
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
    let mut dashboard = app_system_status::create();
    dashboard.start(Default::default());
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
        let metric = choose(
            compact,
            dashboard
                .page()
                .metrics
                .iter()
                .map(|&m| (m, format!("{m:?}"), true)),
            d::Metric::Storage,
        );
        dashboard.update(d::Event::Open(metric));
        assert_eq!(dashboard.page().detail, Some(d::Metric::Storage));
        dashboard.update(d::Event::Back);
    }
}

#[test]
fn package_and_log_filters_drive_their_own_queries() {
    use tundra_sdk::{Event, logs};
    for compact in [false, true] {
        let mut packages = app_packages::create();
        packages.start(Default::default());
        let id = choose(
            compact,
            packages
                .page()
                .categories
                .into_iter()
                .map(|c| (c.id, c.label.render_current(), c.disabled.is_none())),
            "updates".into(),
        );
        packages.update(Event::Command(id));
        assert_eq!(packages.page().active, "updates");

        let mut logs = app_logs::create();
        logs.start(Default::default());
        let previous = logs.page().level_filter;
        assert!(matches!(
            &logs.update(logs::Event::NextLevel)[..],
            [logs::Effect::Query { .. }]
        ));
        assert_ne!(logs.page().level_filter, previous);
        let records = ["first", "second"]
            .map(|id| logs::Record {
                id: id.into(),
                level: logs::Level::Error,
                module: "test".into(),
                operation: "read".into(),
                summary: "File missing".into(),
                incident: Some(format!("report-{id}")),
                timestamp_usec: 1,
            })
            .to_vec();
        logs.update(logs::Event::Records { records, added: 2 });
        let target = choose(
            compact,
            logs.page()
                .records
                .iter()
                .map(|r| (r.id.clone(), r.summary.clone(), r.incident.is_some())),
            "second".into(),
        );
        assert_eq!(
            logs.update(logs::Event::OpenIncident(target)),
            [logs::Effect::OpenDocument {
                incident: Some("report-second".into())
            }]
        );
    }
}
