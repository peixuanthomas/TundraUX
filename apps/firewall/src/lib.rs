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
    Application::new(Firewall::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Firewall {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new(
        "show_listening_ports",
        "app-firewall-action-show-listening-ports",
    )
    .view(),
    Action::new(
        "show_firewall_rules",
        "app-firewall-action-show-firewall-rules",
    )
    .view(),
    Action::new("add_rule", "app-firewall-action-add-rule"),
    Action::new("remove_rule", "app-firewall-action-remove-rule"),
    Action::new("inspect_firewall", "app-firewall-action-inspect-firewall"),
];

impl App<ManagementTemplate> for Firewall {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "show_listening_ports" => {
                    return vec![Effect::ChangeView(Some("listeners".into()))];
                }
                "show_firewall_rules" => return vec![Effect::ChangeView(Some(String::new()))],
                "inspect_firewall" => return vec![Effect::InspectScope(self.state.scope.clone())],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("protocol", "app-firewall-field-protocol"),
                ("source", "app-firewall-field-source"),
                ("zone", "app-firewall-field-zone"),
                ("duration", "app-firewall-field-duration"),
                ("port", "app-firewall-field-port"),
            ],
            columns: &[
                ("Protocol", "app-firewall-column-protocol"),
                ("Family", "app-firewall-column-family"),
                ("Address", "app-firewall-column-address"),
                ("Port", "app-firewall-column-port"),
                ("Process", "app-firewall-column-process"),
                ("PID", "app-firewall-column-pid"),
                ("Rule", "app-firewall-column-rule"),
                ("Zone", "app-firewall-column-zone"),
                ("Runtime", "app-firewall-column-runtime"),
                ("Permanent", "app-firewall-column-permanent"),
                ("After restart", "app-firewall-column-after-restart"),
            ],
            options: &[
                (
                    "add_rule",
                    "duration",
                    "runtime",
                    "app-firewall-value-runtime",
                ),
                (
                    "add_rule",
                    "duration",
                    "permanent",
                    "app-firewall-value-permanent",
                ),
                ("add_rule", "duration", "both", "app-firewall-value-both"),
            ],
            primary: &[
                "show_listening_ports",
                "show_firewall_rules",
                "add_rule",
                "remove_rule",
                "inspect_firewall",
            ],

            ..Page::new("firewall", msg!("app-firewall-title"), &self.state)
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
                    assert_eq!(page.id, "firewall");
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
    fn inspection_uses_the_active_scope_and_revoked_rules_cannot_be_deleted() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record, Role};
        let mut app = create();
        assert_eq!(
            app.update(Event::Submit("show_listening_ports".into())),
            [Effect::ChangeView(Some("listeners".into()))]
        );
        app.update(Event::Scope("listeners".into()));
        assert_eq!(
            app.update(Event::Submit("inspect_firewall".into())),
            [Effect::InspectScope("listeners".into())]
        );
        app.update(Event::Scope(String::new()));
        let mut remove = Command::new("remove_rule", "remove");
        remove.role = Role::Danger;
        app.update(Event::Loaded {
            records: Records {
                rows: vec![Record {
                    id: "rule".into(),
                    ..Default::default()
                }],
                actions: [("rule".into(), vec![remove])].into(),
                ..Default::default()
            }
            .into(),
            fallback: 0,
        });
        assert_eq!(app.page().list().actions[0].role, Role::Danger);
        app.update(Event::Loaded {
            records: Records::default().into(),
            fallback: 0,
        });
        assert_eq!(
            app.update(Event::Submit("remove_rule".into())),
            [Effect::Unavailable]
        );
    }
}
