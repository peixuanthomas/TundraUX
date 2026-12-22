#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::management::{
    Action, Application, ColumnKind, Effect, Event, ManagementTemplate, Page, State,
};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(Processes::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Processes {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("term", "app-processes-action-term")
        .key('t')
        .batch(),
    Action::new("cont", "app-processes-action-cont")
        .key('c')
        .batch(),
    Action::new("stop", "app-processes-action-stop")
        .key('p')
        .batch(),
    Action::new("kill", "app-processes-action-kill")
        .key('k')
        .batch(),
    Action::new("nice", "app-processes-action-nice")
        .key('n')
        .batch(),
    Action::new("set_view", "app-processes-action-set-view")
        .key('v')
        .change_view(&["sort", "descending", "tree"]),
    Action::new("open_service", "app-processes-action-open-service"),
    Action::new("open_path", "app-processes-action-open-path"),
    Action::new("view_logs", "app-processes-action-view-logs").key('l'),
];

impl App<ManagementTemplate> for Processes {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Some(effect) = self.page().view_request(&event) {
            return vec![effect];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "open_path" => return vec![Effect::LocateFile],
                "open_service" => return vec![Effect::OpenService],
                "view_logs" => return vec![Effect::OpenLogs],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("path", "app-processes-field-path"),
                ("sort", "app-processes-field-sort"),
                ("descending", "app-processes-field-descending"),
                ("tree", "app-processes-field-tree"),
                ("nice", "app-processes-field-nice"),
            ],
            columns: &[
                ("PID", "app-processes-column-pid"),
                ("State", "app-processes-column-state"),
                ("CPU", "app-processes-column-cpu"),
                ("CPU %", "app-processes-column-cpu"),
                ("Memory", "app-processes-column-memory"),
                ("Name", "app-processes-column-name"),
            ],
            column_kinds: &[
                ("Name", ColumnKind::Name),
                ("PID", ColumnKind::Identifier),
                ("CPU", ColumnKind::Percentage),
                ("CPU %", ColumnKind::Percentage),
                ("Memory", ColumnKind::ByteSize),
            ],
            primary: &["term", "cont"],
            record_key: tundra_sdk::management::RecordKey::Identity,
            target_label: Some(|id, cells| match cells.first() {
                Some(name) => msg!("app-processes-target", name = name.trim(), pid = id).into(),
                None => id.to_owned().into(),
            }),
            refresh_interval: Some(std::time::Duration::from_secs(5)),
            query_on_selection: true,
            ..Page::new("processes", msg!("app-processes-title"), &self.state)
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_actions_and_selection_are_local_to_the_instance() {
        RESOURCES.validate().unwrap();
        let mut app = create();
        assert_eq!(app.start(Launch::default()), [Effect::Refresh]);
        for code in ["en-US", "zh-CN"] {
            RESOURCES
                .with_language(code, || {
                    let page = app.page();
                    assert_eq!(page.id, "processes");
                    for field in ["CPU", "CPU %"] {
                        assert!(page.column_kinds.contains(&(field, ColumnKind::Percentage)));
                        assert!(page.columns.contains(&(field, "app-processes-column-cpu")));
                    }
                    assert!(!page.title.unwrap().render_current().starts_with('['));
                    for &(_, key) in page.fields.iter().chain(page.columns) {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for &(_, _, _, key) in page.options {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for action in page.actions {
                        assert!(!msg!(action.label).render_current().starts_with('['));
                    }
                })
                .unwrap();
        }
        app.update(Event::Focus(Some("first".into())));
        assert_eq!(app.page().state.selection.current.as_deref(), Some("first"));
        assert_eq!(create().page().state.selection.current, None);
        assert_eq!(app.request_close(), Close::Allow);
    }

    #[test]
    fn refreshing_drops_a_reused_pid_from_the_kill_selection() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record};
        let mut app = create();
        let load = |keys: &[&str]| Event::Loaded {
            records: Records {
                rows: keys
                    .iter()
                    .map(|key| Record {
                        id: (*key).into(),
                        ..Default::default()
                    })
                    .collect(),
                actions: keys
                    .iter()
                    .map(|key| ((*key).into(), vec![Command::new("kill", "kill")]))
                    .collect(),
                ..Default::default()
            }
            .into(),
            fallback: 0,
        };
        app.update(load(&["12:first", "23:same"]));
        app.update(Event::Range {
            id: "23:same".into(),
            anchor: "12:first".into(),
            records: vec!["12:first".into(), "23:same".into()],
            additive: false,
        });
        app.update(load(&["23:same", "12:reused"]));
        let selected = &app.page().state.selection;
        assert_eq!(selected.current.as_deref(), Some("23:same"));
        assert_eq!(
            selected.batch.as_ref().unwrap().iter().collect::<Vec<_>>(),
            ["23:same"]
        );
        assert_eq!(app.update(Event::Submit("kill".into())), [Effect::Execute]);
        app.update(load(&["12:reused"]));
        assert_eq!(
            app.update(Event::Submit("kill".into())),
            [Effect::Unavailable]
        );
    }

    #[test]
    fn only_declared_fields_change_the_current_view() {
        let mut app = create();
        assert_eq!(
            app.page().view_options("set_view"),
            &["sort", "descending", "tree"]
        );
        assert_eq!(
            app.update(Event::Submit("set_view".into())),
            [Effect::ChangeView(None)]
        );
    }
}
