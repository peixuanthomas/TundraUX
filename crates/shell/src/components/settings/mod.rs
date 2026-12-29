#![doc = include_str!("README.md")]

pub(crate) mod associations;
pub(crate) mod forms;
mod help;
pub(crate) mod system_time;
pub use help::help;

use tundra_sdk::settings::*;
use tundra_sdk::{App, ApplicationResources, Close, Instance, Launch, msg, web};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("locales/en-US/settings.ftl"),
    chinese: include_str!("locales/zh-CN/settings.ftl"),
};

pub fn create() -> Instance<SettingsTemplate> {
    Instance::new(Settings::default())
}

pub(crate) mod browser;
mod devices;
mod numbers;
mod sections;
pub(crate) mod update;

#[derive(Default, Debug, Clone, PartialEq, Eq)]
struct Settings {
    applications: Vec<Preferences>,
    browser: Option<web::Status>,
    pending: Option<(u64, web::Request)>,
    next_request: u64,
}

impl Settings {
    fn declared_groups(&self, owner: Application, mut groups: Vec<Group>) -> Vec<Group> {
        let Some(app) = self.applications.iter().find(|app| app.owner == owner) else {
            return Vec::new();
        };
        for group in &mut groups {
            group.items.retain(|item| {
                item.field == Field::RestoreDefaults || app.fields.contains(&item.field)
            });
        }
        groups.retain(|group| !group.items.is_empty());
        groups
    }
}

impl App<SettingsTemplate> for Settings {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Event::Register(mut applications) = event {
            applications.sort_by_key(|app| app.owner);
            self.pending = None;
            self.applications = applications;
            return Vec::new();
        }
        if let Event::BrowserStatus(status) = event {
            if status.is_none() {
                self.pending = None;
            }
            self.browser = status;
            return Vec::new();
        }
        let Some(status) = &self.browser else {
            return Vec::new();
        };
        if !matches!(event, Event::Confirm(_)) {
            self.pending = None;
        }
        let Some(browser) = self
            .applications
            .iter()
            .find(|app| app.owner == Application::Browser)
        else {
            return Vec::new();
        };
        let field = match event {
            Event::Activate(field) => Some(field),
            Event::SelectProvider(_) => Some(BrowserField::SearchEngine),
            _ => None,
        };
        if field.is_some_and(|field| !browser.fields.contains(&Field::Browser(field))) {
            return Vec::new();
        }
        let request = match event {
            Event::Activate(BrowserField::SearchEngine) => return vec![Effect::PickProvider],
            Event::Activate(field) => browser::request(field, status),
            Event::SelectProvider(provider) => web::Request::SetSearchEngine(provider),
            Event::ResetBrowser => web::Request::ResetPreferences,
            Event::Confirm(id) => {
                let Some((_, request)) = self.pending.take_if(|(key, _)| *key == id) else {
                    return Vec::new();
                };
                return if status.engine.permits(request) {
                    vec![Effect::Apply(request)]
                } else {
                    Vec::new()
                };
            }
            Event::BrowserStatus(_) | Event::Register(_) => unreachable!(),
        };
        if !status.engine.permits(request) {
            return Vec::new();
        }
        if let Some(prompt) = browser::confirmation(status, request) {
            self.next_request += 1;
            self.pending = Some((self.next_request, request));
            return vec![Effect::Confirm {
                id: self.next_request,
                title: msg!("app-settings-browser-settings").into(),
                prompt,
                accept: msg!("app-settings-browser-confirm").into(),
                cancel: msg!("app-settings-browser-cancel").into(),
            }];
        }
        vec![Effect::Apply(request)]
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "settings",
            sections: self,
            applications: &self.applications,
            browser: self.browser.as_ref(),
            groups: self
                .browser
                .as_ref()
                .map(|status| self.declared_groups(Application::Browser, browser::groups(status)))
                .unwrap_or_default(),
            status: self
                .browser
                .as_ref()
                .map(browser::status)
                .unwrap_or_else(|| msg!("app-settings-name").into()),
        }
    }

    fn request_close(&mut self) -> Close {
        self.pending = None;
        Close::Allow
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod update_progress;
