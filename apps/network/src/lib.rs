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
    Application::new(Network::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Network {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("wifi-connect", "app-network-action-wifi-connect").key('w'),
    Action::new("configure", "app-network-action-configure").key('c'),
    Action::new("check", "app-network-action-check").key('n'),
    Action::new("wifi-scan", "app-network-action-wifi-scan"),
    Action::new("check-again", "app-network-action-check-again"),
    Action::new("network-list", "app-network-action-network-list"),
    Action::new("wifi-disconnect", "app-network-action-wifi-disconnect").key('d'),
    Action::new("wifi-forget", "app-network-action-wifi-forget").key('f'),
    Action::new("forget_saved_wifi", "app-network-action-forget-saved-wifi").key('f'),
    Action::new("disconnect", "app-network-action-disconnect").key('d'),
    Action::new("forget", "app-network-action-forget").key('f'),
    Action::new("wifi-hidden", "app-network-action-wifi-hidden"),
    Action::new(
        "wifi-connect-password",
        "app-network-action-wifi-connect-password",
    ),
    Action::new("inspect_network", "app-network-action-inspect-network").key('i'),
    Action::new(
        "transaction-status",
        "app-network-action-transaction-status",
    ),
    Action::new("confirm", "app-network-action-confirm"),
];

impl App<ManagementTemplate> for Network {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("mode", "app-network-field-mode"),
                ("ipv4", "app-network-field-ipv4"),
                ("address4", "app-network-field-address4"),
                ("gateway4", "app-network-field-gateway4"),
                ("ipv6", "app-network-field-ipv6"),
                ("address6", "app-network-field-address6"),
                ("gateway6", "app-network-field-gateway6"),
                ("dns", "app-network-field-dns"),
                ("ssid", "app-network-field-ssid"),
                ("security", "app-network-field-security"),
                ("password", "app-network-field-password"),
                ("host", "app-network-field-host"),
                ("port", "app-network-field-port"),
            ],
            columns: &[
                ("Interface", "app-network-column-interface"),
                ("Addresses", "app-network-column-addresses"),
                ("Network interface", "app-network-column-network-interface"),
                ("Address / Signal", "app-network-column-address-signal"),
                (
                    "Configuration / Security",
                    "app-network-column-configuration-security",
                ),
                (
                    "Configuration owner",
                    "app-network-column-configuration-owner",
                ),
                ("Transaction", "app-network-column-transaction"),
                ("Seconds remaining", "app-network-column-seconds-remaining"),
            ],
            primary: &[
                "wifi-connect",
                "configure",
                "check",
                "wifi-scan",
                "check-again",
                "network-list",
            ],

            ..Page::new("network", msg!("app-network-title"), &self.state)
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
                    assert_eq!(page.id, "network");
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
    fn replacing_the_connection_updates_status_and_revokes_the_old_configuration() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record};
        let mut app = create();
        let load = |status: &str, action: &str| Event::Loaded {
            records: Records {
                columns: vec!["Interface".into(), "State".into()],
                rows: vec![Record {
                    id: "wlan0".into(),
                    cells: vec!["wlan0".into(), status.into()],
                    ..Default::default()
                }],
                actions: [(
                    "wlan0".into(),
                    vec![Command::new(action, action.to_owned())],
                )]
                .into(),
                ..Default::default()
            }
            .into(),
            fallback: 0,
        };
        app.update(load("connected", "configure"));
        assert_eq!(
            app.update(Event::Submit("configure".into())),
            [Effect::Execute]
        );
        app.update(load("disconnected", "wifi-connect"));
        assert_eq!(app.page().list().rows[0].cells[1], "disconnected");
        assert_eq!(
            app.update(Event::Submit("configure".into())),
            [Effect::Unavailable]
        );
        assert_eq!(
            app.update(Event::Submit("wifi-connect".into())),
            [Effect::Execute]
        );
    }
}
