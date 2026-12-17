#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::management::{Action, Application, Effect, Event, ManagementTemplate, Page, State};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(Services::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Services {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("start", "app-services-action-start")
        .key('a')
        .batch(),
    Action::new("stop", "app-services-action-stop")
        .key('x')
        .batch(),
    Action::new("restart", "app-services-action-restart")
        .key('t')
        .batch(),
    Action::new("view_logs", "app-services-action-view-logs").key('l'),
    Action::new("reload", "app-services-action-reload").batch(),
    Action::new("enable", "app-services-action-enable")
        .key('e')
        .batch(),
    Action::new("disable", "app-services-action-disable")
        .key('d')
        .batch(),
    Action::new("set_view", "app-services-action-set-view")
        .key('v')
        .change_view(&["scope"]),
    Action::new("daemon_reload", "app-services-action-daemon-reload"),
    Action::new("create_service", "app-services-action-create-service"),
    Action::new(
        "edit_system_config",
        "app-services-action-edit-system-config",
    ),
    Action::new("create_instance", "app-services-action-create-instance"),
    Action::new("show_dependencies", "app-services-action-show-dependencies"),
];

impl App<ManagementTemplate> for Services {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Some(effect) = self.page().view_request(&event) {
            return vec![effect];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "view_logs" => return vec![Effect::OpenLogs],
                "edit_system_config" => return vec![Effect::EditConfiguration],
                "show_dependencies" => return vec![Effect::Dependencies],
                "create_service" => return vec![Effect::PrepareDraft],
                "create_instance" => return vec![Effect::PrepareDraft],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("service_name", "app-services-field-service-name"),
                ("program", "app-services-field-program"),
                ("arguments", "app-services-field-arguments"),
                ("user", "app-services-field-user"),
                ("working_directory", "app-services-field-working-directory"),
                ("instance", "app-services-field-instance"),
                ("scope", "app-services-field-scope"),
            ],
            columns: &[
                ("Service", "app-services-column-service"),
                ("Load", "app-services-column-load"),
                ("Active", "app-services-column-active"),
                ("Substate", "app-services-column-substate"),
                ("Startup", "app-services-column-startup"),
                ("Description", "app-services-column-description"),
            ],
            primary: &["start", "stop", "restart", "view_logs"],
            query_on_selection: true,
            preferred_pair: Some(("start", "stop")),
            ..Page::new("services", msg!("app-services-title"), &self.state)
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
                    assert_eq!(page.id, "services");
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
    fn the_running_service_prefers_stop_and_log_navigation_never_becomes_an_operation() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record, Role, Shortcut};
        let mut app = create();
        let mut stop = Command::new("stop", "stop");
        stop.role = Role::Primary;
        let records = Records {
            rows: vec![Record {
                id: "service.unit".into(),
                cells: vec!["service.unit".into()],
                ..Default::default()
            }],
            actions: [(
                "service.unit".into(),
                vec![
                    Command::new("start", "start"),
                    stop,
                    Command::new("view_logs", "logs"),
                    Command::new("edit_system_config", "edit"),
                    Command::new("not_in_this_app", "unknown"),
                ],
            )]
            .into(),
            ..Default::default()
        };
        app.update(Event::Loaded {
            records: records.into(),
            fallback: 0,
        });
        let page = app.page();
        let list = page.list();
        assert_eq!(list.rows[0].cells, ["service.unit"]);
        assert_eq!(list.actions.len(), 4);
        assert_eq!(list.actions[0].role, Role::Normal);
        assert_eq!(list.actions[1].role, Role::Primary);
        assert_eq!(list.actions[2].shortcut, Some(Shortcut::Letter('l')));
        assert_eq!(
            app.update(Event::Submit("not_in_this_app".into())),
            [Effect::Unavailable]
        );
        assert_eq!(
            app.update(Event::Submit("edit_system_config".into())),
            [Effect::EditConfiguration]
        );
        assert_eq!(
            app.update(Event::Submit("view_logs".into())),
            [Effect::OpenLogs]
        );
        assert_eq!(app.update(Event::Submit("stop".into())), [Effect::Execute]);
        assert_eq!(
            app.update(Event::Submit("restart".into())),
            [Effect::Unavailable]
        );
    }

    #[test]
    fn only_declared_fields_change_the_current_view() {
        let mut app = create();
        assert_eq!(app.page().view_options("set_view"), &["scope"]);
        assert_eq!(
            app.update(Event::Submit("set_view".into())),
            [Effect::ChangeView(None)]
        );
    }
}
