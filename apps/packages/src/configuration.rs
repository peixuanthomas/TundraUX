use tundra_sdk::management::{
    Action, Application, DetailsMode, Effect, Event, ManagementTemplate, Page, State,
};
use tundra_sdk::{App, Close, Launch, msg};

pub fn configuration() -> Application {
    Application::new(Configuration::default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Configuration {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("source_add", "app-packages-add-source").configuration("sources", false),
    Action::new("edit_package_source", "app-packages-edit-source").configuration("sources", true),
    Action::new("source_enable", "app-packages-enable-source").configuration("sources", true),
    Action::new("source_disable", "app-packages-disable-source").configuration("sources", true),
    Action::new("source_remove", "app-packages-remove-source").configuration("sources", true),
    Action::new("compare_package_config", "app-packages-compare-config")
        .configuration("conflicts", true),
];

impl App<ManagementTemplate> for Configuration {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "source_add" | "source_enable" | "source_disable" | "source_remove" => {
                    return vec![Effect::PrepareDraft];
                }
                "edit_package_source" | "compare_package_config" => {
                    return vec![Effect::EditConfiguration];
                }
                _ => return Vec::new(),
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            details_mode: DetailsMode::Inline,
            primary: &[
                "source_add",
                "edit_package_source",
                "compare_package_config",
            ],
            ..Page::new(
                "package-configuration",
                msg!("app-packages-configuration"),
                &self.state,
            )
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
    fn configuration_actions_request_review_before_writing() {
        let mut app = configuration();
        assert_eq!(app.start(Launch::default()), [Effect::Refresh]);
        for action in app.page().actions {
            let expected = match action.id {
                "edit_package_source" | "compare_package_config" => Effect::EditConfiguration,
                _ => Effect::PrepareDraft,
            };
            assert_eq!(app.update(Event::Submit(action.id.into())), [expected]);
        }
    }

    #[test]
    fn configuration_routes_reject_mismatched_or_unknown_targets() {
        let app = configuration();
        let page = app.page();
        for action in ACTIONS {
            let targeted = action.id != "source_add";
            let scope = if action.id == "compare_package_config" {
                "conflicts"
            } else {
                "sources"
            };
            assert_eq!(page.configuration_scope(action.id, targeted), Some(scope));
            assert_eq!(page.configuration_scope(action.id, !targeted), None);
        }
        assert_eq!(page.configuration_scope("remove", true), None);
        assert_eq!(page.details_mode, DetailsMode::Inline);
    }
}
