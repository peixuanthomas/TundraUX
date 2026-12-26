use super::*;
use tundra_sdk::settings::{Effect, Event};
use tundra_sdk::web::{self, Request};
pub(super) use web::Status as BrowserSettings;

fn load(state: &ShellSession) -> BrowserSettings {
    let (Some(storage), Some(actor)) = (&state.storage_manager, state.auth_session()) else {
        return BrowserSettings::default();
    };
    load_from(storage, &actor.user_id)
}

pub(super) fn load_from(storage: &StorageManager, user: &str) -> BrowserSettings {
    let mut result = BrowserSettings::default();
    match storage.load_browser_data(user) {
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

pub(super) fn save_preferences(
    storage: &StorageManager,
    user: &str,
    request: Request,
) -> io::Result<()> {
    let mut data = storage.load_browser_data(user).map_err(io::Error::other)?;
    crate::components::browser::update_preferences(&mut data, request);
    storage
        .save_browser_data(user, &data)
        .map_err(io::Error::other)
}

fn change_offline(state: &ShellSession, request: Request) -> Option<BrowserSettings> {
    let storage = state.storage_manager.as_ref()?;
    let user = &state.auth_session()?.user_id;
    let success = match request {
        Request::DeleteData => storage.delete_browser_data(user).is_ok(),
        Request::ClearSites => {
            browser_runtime::clear_site_data(&storage.browser_profile(user)).is_ok()
        }
        Request::SetSearchEngine(_) | Request::SetRestoreTabs(_) | Request::ResetPreferences => {
            save_preferences(storage, user, request).is_ok()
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
            .filter(|s| s.application == ui::SettingsApplication::Browser)
            .map(|s| (s.category, s.selected_field));
        let reload = status.is_none() && selected.is_some();
        self.pages.settings.update(Event::BrowserStatus(status));
        if reload {
            self.load_browser_settings();
        }
        let Some((ui::SettingsCategory::Applications, field)) = selected else {
            return;
        };
        let Some(page) = self.pages.settings.browser_page() else {
            return;
        };
        let Some(settings) = page.browser else { return };
        let error = settings.error.clone().filter(|_| !settings.error_reported);
        let selection = crate::components::settings::forms::browser_selection(field, &page.groups);
        if let Some(state) = &mut self.pages.settings.settings_state {
            state.selected_field = selection;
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
        let effects = self.pages.settings.update(event);
        self.apply_settings_effects(effects);
    }

    pub(in crate::session) fn apply_settings_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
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
                    if self.window_owner.is_view() {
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
