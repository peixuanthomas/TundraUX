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
    Application::new(Users::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Users {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("user_create", "app-users-action-user-create"),
    Action::new("group_create", "app-users-action-group-create"),
    Action::new("set_view", "app-users-action-set-view")
        .key('v')
        .change_view(&["scope"]),
    Action::new("user_lookup", "app-users-action-user-lookup"),
    Action::new("user_info", "app-users-action-user-info"),
    Action::new("user_password", "app-users-action-user-password"),
    Action::new("user_lock", "app-users-action-user-lock"),
    Action::new("user_unlock", "app-users-action-user-unlock"),
    Action::new("user_groups", "app-users-action-user-groups"),
    Action::new("user_primary_group", "app-users-action-user-primary-group"),
    Action::new("user_shell", "app-users-action-user-shell"),
    Action::new("user_expiry", "app-users-action-user-expiry"),
    Action::new("user_ssh_keys", "app-users-action-user-ssh-keys"),
    Action::new("user_ssh_add", "app-users-action-user-ssh-add"),
    Action::new("user_ssh_remove", "app-users-action-user-ssh-remove"),
    Action::new("user_delete", "app-users-action-user-delete"),
    Action::new("group_members", "app-users-action-group-members"),
    Action::new("group_rename", "app-users-action-group-rename"),
    Action::new("group_delete", "app-users-action-group-delete"),
];

impl App<ManagementTemplate> for Users {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Some(effect) = self.page().view_request(&event) {
            return vec![effect];
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("username", "app-users-field-username"),
                ("primary_group", "app-users-field-primary-group"),
                ("display_name", "app-users-field-display-name"),
                ("shell", "app-users-field-shell"),
                ("expires", "app-users-field-expires"),
                ("groups", "app-users-field-groups"),
                ("members", "app-users-field-members"),
                ("name", "app-users-field-name"),
                ("public_key", "app-users-field-public-key"),
                ("fingerprint", "app-users-field-fingerprint"),
                ("password", "app-users-field-password"),
                ("scope", "app-users-field-account-view"),
            ],
            columns: &[
                ("Source", "app-users-column-source"),
                ("Account", "app-users-column-account"),
                ("Group", "app-users-column-group"),
                ("GID", "app-users-column-gid"),
                ("UID", "app-users-column-uid"),
                ("Members", "app-users-column-members"),
                ("Login Shell", "app-users-column-login-shell"),
                ("Display name", "app-users-column-display-name"),
            ],
            detail_values: &[
                ("Source", "account-source"),
                ("Password locked", "value"),
                ("Account expiry", "value"),
            ],
            options: &[(
                "detail",
                "Groups",
                "unknown (select the account to query full membership)",
                "app-users-unknown-groups",
            )],
            primary: &["user_create", "group_create", "set_view"],
            query_on_selection: true,
            details: if self.state.scope == "groups" {
                &["group_members", "group_rename"]
            } else {
                &["user_info", "user_password", "user_groups"]
            },
            ..Page::new("users", msg!("app-users-title"), &self.state)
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
                    assert_eq!(page.id, "users");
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
    fn groups_have_distinct_edit_actions_and_a_disabled_account_cannot_be_modified() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record};
        let mut app = create();
        assert!(app.page().details.contains(&"user_password"));
        let mut disabled = Command::new("user_password", "password");
        disabled.disabled = Some("readonly".into());
        app.update(Event::Loaded {
            records: Records {
                rows: vec![Record {
                    id: "system".into(),
                    ..Default::default()
                }],
                actions: [("system".into(), vec![disabled])].into(),
                ..Default::default()
            }
            .into(),
            fallback: 0,
        });
        assert_eq!(
            app.update(Event::Submit("user_password".into())),
            [Effect::Unavailable]
        );
        app.update(Event::Scope("groups".into()));
        assert_eq!(app.page().details, ["group_members", "group_rename"]);
        assert_eq!(app.page().state.selection.current, None);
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
