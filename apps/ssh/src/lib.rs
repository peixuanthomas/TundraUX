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
    Application::new(Ssh::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Ssh {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("inspect_ssh", "app-ssh-action-inspect-ssh"),
    Action::new("set_view", "app-ssh-action-set-view")
        .key('v')
        .change_view(&["username"]),
    Action::new("ssh_configure", "app-ssh-action-ssh-configure"),
    Action::new("user_ssh_add", "app-ssh-action-user-ssh-add"),
    Action::new("user_ssh_remove", "app-ssh-action-user-ssh-remove"),
    Action::new("ssh_confirm", "app-ssh-action-ssh-confirm"),
    Action::new("ssh_cancel", "app-ssh-action-ssh-cancel"),
    Action::new("ssh_status", "app-ssh-action-ssh-status"),
    Action::new("edit_system_config", "app-ssh-action-edit-system-config"),
];

impl App<ManagementTemplate> for Ssh {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Some(effect) = self.page().view_request(&event) {
            return vec![effect];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "edit_system_config" => return vec![Effect::EditConfiguration],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("username", "app-ssh-field-username"),
                (
                    "password_authentication",
                    "app-ssh-field-password-authentication",
                ),
                (
                    "pubkey_authentication",
                    "app-ssh-field-pubkey-authentication",
                ),
                ("permit_root_login", "app-ssh-field-permit-root-login"),
                ("open_firewall", "app-ssh-field-open-firewall"),
                ("port", "app-ssh-field-port"),
                ("public_key", "app-ssh-field-public-key"),
                ("fingerprint", "app-ssh-field-fingerprint"),
                ("transaction_id", "app-ssh-field-transaction-id"),
            ],
            columns: &[
                ("Port", "app-ssh-column-port"),
                ("Password", "app-ssh-column-password"),
                ("Public key", "app-ssh-column-public-key"),
                ("Root login", "app-ssh-column-root-login"),
            ],
            options: &[
                (
                    "ssh_configure",
                    "password_authentication",
                    "yes",
                    "app-ssh-value-yes",
                ),
                (
                    "ssh_configure",
                    "password_authentication",
                    "no",
                    "app-ssh-value-no",
                ),
                (
                    "ssh_configure",
                    "pubkey_authentication",
                    "yes",
                    "app-ssh-value-yes",
                ),
                (
                    "ssh_configure",
                    "pubkey_authentication",
                    "no",
                    "app-ssh-value-no",
                ),
                (
                    "ssh_configure",
                    "permit_root_login",
                    "yes",
                    "app-ssh-value-root-login-yes",
                ),
                (
                    "ssh_configure",
                    "permit_root_login",
                    "no",
                    "app-ssh-value-root-login-no",
                ),
                (
                    "ssh_configure",
                    "permit_root_login",
                    "prohibit-password",
                    "app-ssh-value-root-login-prohibit-password",
                ),
                (
                    "ssh_configure",
                    "permit_root_login",
                    "forced-commands-only",
                    "app-ssh-value-root-login-forced-commands-only",
                ),
            ],
            primary: &[
                "inspect_ssh",
                "set_view",
                "ssh_configure",
                "user_ssh_add",
                "user_ssh_remove",
                "ssh_confirm",
            ],

            ..Page::new("ssh", msg!("app-ssh-title"), &self.state)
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
                    assert_eq!(page.id, "ssh");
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
    fn edits_require_a_draft_and_only_an_advertised_transaction_can_be_confirmed() {
        use tundra_sdk::Command;
        use tundra_sdk::management::Records;
        let mut app = create();
        assert_eq!(
            app.update(Event::Submit("edit_system_config".into())),
            [Effect::EditConfiguration]
        );
        let load = |action: &str| Event::Loaded {
            records: Records {
                global: vec![Command::new(action, action.to_owned())],
                ..Default::default()
            }
            .into(),
            fallback: 0,
        };
        app.update(load("ssh_status"));
        assert_eq!(
            app.update(Event::Submit("ssh_confirm".into())),
            [Effect::Unavailable]
        );
        app.update(load("ssh_confirm"));
        assert_eq!(
            app.update(Event::Submit("ssh_confirm".into())),
            [Effect::Execute]
        );
        app.update(load("ssh_configure"));
        assert_eq!(
            app.update(Event::Submit("ssh_confirm".into())),
            [Effect::Unavailable]
        );
    }

    #[test]
    fn only_declared_fields_change_the_current_view() {
        let mut app = create();
        assert_eq!(app.page().view_options("set_view"), &["username"]);
        assert_eq!(
            app.update(Event::Submit("set_view".into())),
            [Effect::ChangeView(None)]
        );
    }
}
