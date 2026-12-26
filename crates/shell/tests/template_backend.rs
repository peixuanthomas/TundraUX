//! The independent applications can be exercised with only the SDK.
#[path = "support/choose.rs"]
mod choices;
use choices::choose;
use tundra_sdk::{App, Record};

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
fn terminal_restarts_on_the_selected_action() {
    use tundra_sdk::terminal as t;
    let mut terminal = app_command_line::create();
    terminal.start(Default::default());
    for compact in [false, true] {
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
fn music_requests_the_selected_folder_once() {
    use tundra_sdk::media as m;
    for compact in [false, true] {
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
fn dashboard_keeps_the_selected_detail() {
    use tundra_sdk::dashboard as d;
    let mut dashboard = app_system_status::create();
    dashboard.start(Default::default());
    for compact in [false, true] {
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
