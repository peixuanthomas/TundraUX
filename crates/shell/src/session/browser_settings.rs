use super::*;
use tundra_sdk::settings::{BrowserField, Effect, Event, Field};
use tundra_sdk::web::{self, Request};
use tundra_sdk::{App, Launch};
pub(super) use web::Status as BrowserSettings;

fn load(state: &ShellSession) -> BrowserSettings {
    let mut result = BrowserSettings::default();
    let (Some(storage), Some(actor)) = (&state.storage_manager, state.auth_session()) else {
        return result;
    };
    match storage.load_browser_data(&actor.user_id) {
        Ok(data) => {
            result.provider = data.search_engine;
            result.restore_tabs = data.restore_tabs;
        }
        Err(_) => result.error = Some(i18n::tr!("web-failed-data")),
    }
    let path = update_service::browser::directory_in(&storage.layout().data_path);
    match update_service::browser::installed(&path) {
        Ok(engine) => result.engine.installed = engine.map(|e| e.version),
        Err(_) => result.engine.damaged = true,
    }
    let recovery = update_service::browser::recovery(&path);
    result.engine.can_reinstall = recovery.can_reinstall;
    result.engine.can_rollback = recovery.can_rollback;
    result
}

pub(super) fn change_offline(state: &ShellSession, request: Request) -> Option<BrowserSettings> {
    let (Some(storage), Some(actor)) = (&state.storage_manager, state.auth_session()) else {
        return Some(BrowserSettings {
            error: Some(i18n::tr!("web-failed-data")),
            ..Default::default()
        });
    };
    let user = &actor.user_id;
    let success = match request {
        Request::DeleteData => storage.delete_browser_data(user).is_ok(),
        Request::ClearSites => {
            browser_runtime::clear_site_data(&storage.browser_profile(user)).is_ok()
        }
        Request::SetSearchEngine(_) | Request::SetRestoreTabs(_) | Request::ResetPreferences => {
            let mut app = crate::process_host::registry::browser();
            app.start(Launch::default());
            storage
                .load_browser_data(user)
                .and_then(|data| {
                    app.update(web::Event::Library(Arc::new(data)));
                    let event = web::Event::Change {
                        request,
                        engine: web::Engine::default(),
                    };
                    if app.update(event) == [web::Effect::Save] {
                        storage.save_browser_data(user, app.page().library)
                    } else {
                        Ok(())
                    }
                })
                .is_ok()
        }
        _ => return None,
    };
    let mut settings = load(state);
    if !success {
        settings.error = Some(i18n::tr!("web-save-failed-data"));
    }
    Some(settings)
}

impl page_state::SettingsPageState {
    pub(in crate::session) fn browser_page(&self) -> Option<tundra_sdk::settings::Page<'_>> {
        let page = self.model();
        page.browser.is_some().then_some(page)
    }
}

impl ShellSession {
    pub(in crate::session) fn load_browser_settings(&mut self) {
        if self.pages.settings.browser_page().is_none() {
            let status = load(self);
            self.pages
                .settings
                .update(Event::BrowserStatus(Some(status)));
        }
    }

    pub(super) fn receive_browser_status(&mut self, status: Option<BrowserSettings>) {
        let selected = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .filter(|s| s.application == ui::SettingsApplication::Browser);
        let active = selected.is_some_and(|s| s.category == ui::SettingsCategory::Applications);
        let reload = status.is_none() && selected.is_some();
        self.pages.settings.update(Event::BrowserStatus(status));
        if reload {
            self.load_browser_settings();
        }
        if !active {
            return;
        }
        let Some(page) = self.pages.settings.browser_page() else {
            return;
        };
        let Some(settings) = page.browser else { return };
        let error = settings.error.clone().filter(|_| !settings.error_reported);
        let fields = page
            .groups
            .into_iter()
            .flat_map(|group| group.items)
            .map(|item| item.field)
            .collect::<Vec<_>>();
        if let Some(s) = self.pages.settings.settings_state.as_mut()
            && let Field::Browser(_) = s.selected_field
            && !fields.contains(&s.selected_field)
        {
            s.selected_field = fields
                .into_iter()
                .find(|field| {
                    !matches!(
                        field,
                        Field::Browser(
                            BrowserField::SearchEngine
                                | BrowserField::RestoreTabs
                                | BrowserField::ClearSites
                                | BrowserField::DeleteData
                        )
                    )
                })
                .unwrap_or(Field::Browser(BrowserField::SearchEngine));
        }
        if let Some(error) = error {
            self.notify_page_error(error);
        } else {
            self.notify_settings_selection();
        }
        self.clamp_settings_scroll();
    }

    pub(in crate::session) fn handle_settings_event(&mut self, event: Event) {
        if self.is_strict_guest() || self.active_screen() != ShellScreen::Settings {
            return;
        }
        for effect in self.pages.settings.update(event) {
            match effect {
                Effect::PickProvider => {
                    self.open_settings_picker(ui::SettingsPickerKind::BrowserSearchEngine)
                }
                Effect::Confirm {
                    id,
                    title,
                    prompt,
                    accept,
                    cancel,
                } => {
                    self.notify_modal_with_options(
                        ShellNotification::modal(
                            title,
                            prompt,
                            ui::NotificationTone::Warning,
                            vec![
                                ShellNotificationAction::new("confirm", accept)
                                    .with_follow_up(ShellCommand::BrowserSettingConfirmed(id)),
                                ShellNotificationAction::new("cancel", cancel)
                                    .with_shortcut(InputKey::Escape)
                                    .cancel(),
                            ],
                        )
                        .for_session()
                        .with_cancel_default(),
                    );
                }
                Effect::Apply(request) => {
                    if self.window_owner.is_app() {
                        self.window_launches
                            .push_back(WindowRequest::BrowserAction(request));
                    } else if let Some(status) = change_offline(self, request) {
                        self.receive_browser_status(Some(status));
                    }
                }
            }
        }
    }
}
