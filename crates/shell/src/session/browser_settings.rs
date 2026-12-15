use super::*;
use app::browser::{BrowserData, SearchEngine};
use serde::{Deserialize, Serialize};
use ui::browser::{BrowserView, Control, EngineView};
use ui::{
    SettingsCardViewModel as Card, SettingsControlKind as Kind, SettingsField as Field,
    SettingsItemViewModel as Item,
};

// Keep page contents, history and downloads in the browser process.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BrowserSettings {
    pub(super) provider: SearchEngine,
    #[serde(default)]
    pub(super) restore_tabs: bool,
    pub(super) engine: EngineView,
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) error_reported: bool,
}

impl BrowserSettings {
    pub(super) fn load(state: &ShellSession) -> Self {
        let mut result = Self::default();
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
        let path = app::update::browser::directory_in(&storage.layout().data_path);
        match app::update::browser::installed(&path) {
            Ok(engine) => result.engine.installed = engine.map(|e| e.version),
            Err(_) => result.engine.damaged = true,
        }
        result.engine.recovery = app::update::browser::recovery(&path);
        result
    }

    pub(super) fn status(&self) -> String {
        if let Some(error) = &self.error {
            error.clone()
        } else if self.engine.busy {
            self.engine.progress_label()
        } else if self.engine.damaged {
            if self.engine.recovery.can_reinstall {
                i18n::tr!("browser-engine-repair")
            } else {
                i18n::tr!("browser-engine-replace")
            }
        } else if let Some(release) = &self.engine.available {
            if self.engine.installed.as_ref() == Some(&release.version) {
                i18n::tr!("web-latest")
            } else {
                format!("{}  {}", i18n::tr!("web-available"), release.version)
            }
        } else {
            i18n::tr!("web-source")
        }
    }

    pub(super) fn cards(&self) -> Vec<Card> {
        let search = Item::new(
            Field::Browser(Control::SearchEngine),
            i18n::tr!("web-search-engine"),
            BrowserView::provider_name(self.provider),
            i18n::tr!("web-search-help"),
            Kind::Picker,
        );
        let restore = Item::new(
            Field::Browser(Control::RestoreTabs),
            i18n::tr!("web-restore-tabs"),
            if self.restore_tabs {
                i18n::tr!("settings-on")
            } else {
                i18n::tr!("settings-off")
            },
            i18n::tr!("web-restore-tabs-help"),
            Kind::Toggle,
        )
        .checked(self.restore_tabs);
        let mut engine = Vec::new();
        for (action, label) in self.engine.actions() {
            let description = match action {
                Control::CancelJob => self.engine.progress_label(),
                Control::Install => self
                    .engine
                    .install_candidate()
                    .map(|r| format!("{}  {}", i18n::tr!("web-available"), r.version))
                    .unwrap_or_default(),
                Control::Uninstall => i18n::tr!("web-keep-data"),
                Control::Rollback => i18n::tr!("web-rollback-help"),
                Control::Restart => i18n::tr!("web-restart-help"),
                _ => i18n::tr!("web-source"),
            };
            let subject = match action {
                Control::Uninstall => i18n::tr!("web-engine-files"),
                Control::Rollback => i18n::tr!("web-engine-backup"),
                Control::Restart => i18n::tr!("web-engine-session"),
                Control::Check => i18n::tr!("web-engine-channel"),
                Control::CancelJob => i18n::tr!("web-busy"),
                _ => description.clone(),
            };
            engine.push(Item::new(
                Field::Browser(action),
                subject,
                label,
                description,
                Kind::Action,
            ));
        }
        let title = match &self.engine.installed {
            Some(version) => format!("{}  ·  {version}", i18n::tr!("web-engine")),
            None => i18n::tr!("web-engine"),
        };
        vec![
            Card::new(i18n::tr!("web-general"), vec![search, restore]),
            Card::new(title, engine),
            Card::new(
                i18n::tr!("web-privacy"),
                vec![
                    Item::new(
                        Field::Browser(Control::ClearSites),
                        i18n::tr!("web-clear-site"),
                        i18n::tr!("web-clear"),
                        i18n::tr!("web-sites-help"),
                        Kind::Action,
                    )
                    .enabled(self.engine.running || !self.engine.busy),
                    Item::new(
                        Field::Browser(Control::DeleteData),
                        i18n::tr!("web-delete-data"),
                        i18n::tr!("web-delete"),
                        i18n::tr!("web-delete-help"),
                        Kind::Action,
                    ),
                ],
            ),
        ]
    }

    pub(super) const PROVIDERS: [SearchEngine; 3] = [
        SearchEngine::Google,
        SearchEngine::Bing,
        SearchEngine::DuckDuckGo,
    ];

    pub(super) fn change_preference(data: &mut BrowserData, action: Control) {
        match action {
            Control::SetSearchEngine(provider) => data.search_engine = provider,
            Control::RestoreTabs => data.restore_tabs = !data.restore_tabs,
            Control::ResetPreferences => {
                data.search_engine = SearchEngine::default();
                data.restore_tabs = false;
            }
            _ => unreachable!(),
        }
        if !data.restore_tabs {
            data.last_tabs.clear();
        }
    }

    pub(super) fn change_offline(state: &ShellSession, action: Control) -> Option<Self> {
        let (Some(storage), Some(actor)) = (&state.storage_manager, state.auth_session()) else {
            return Some(Self {
                error: Some(i18n::tr!("web-failed-data")),
                ..Self::default()
            });
        };
        let user = &actor.user_id;
        let success = match action {
            Control::DeleteData => storage.delete_browser_data(user).is_ok(),
            Control::ClearSites => {
                browser_runtime::clear_site_data(&storage.browser_profile(user)).is_ok()
            }
            Control::SetSearchEngine(_) | Control::RestoreTabs | Control::ResetPreferences => {
                storage
                    .load_browser_data(user)
                    .and_then(|mut data| {
                        Self::change_preference(&mut data, action);
                        storage.save_browser_data(user, &data)
                    })
                    .is_ok()
            }
            _ => return None,
        };
        let mut settings = Self::load(state);
        if !success {
            settings.error = Some(i18n::tr!("web-save-failed-data"));
        }
        Some(settings)
    }
}

impl ShellSession {
    pub(super) fn receive_browser_status(&mut self, status: Option<BrowserSettings>) {
        let selected = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .filter(|s| s.application == ui::SettingsApplication::Browser);
        let active = selected.is_some_and(|s| s.category == ui::SettingsCategory::Applications);
        self.pages.settings.browser =
            status.or_else(|| selected.map(|_| BrowserSettings::load(self)));
        if !active {
            return;
        }
        let Some(settings) = self.pages.settings.browser.as_ref() else {
            return;
        };
        // Live Browser failures already have a report. Settings owns offline changes.
        let error = settings.error.clone().filter(|_| !settings.error_reported);
        let fallback = settings.engine.primary_control();
        let actions = settings.engine.actions();
        if let Some(s) = self.pages.settings.settings_state.as_mut()
            && let Field::Browser(action) = s.selected_field
            && !matches!(
                action,
                Control::SearchEngine
                    | Control::RestoreTabs
                    | Control::ClearSites
                    | Control::DeleteData
            )
            && !actions.iter().any(|(id, _)| *id == action)
        {
            s.selected_field = Field::Browser(if actions.is_empty() {
                Control::SearchEngine
            } else {
                fallback
            });
        }
        if let Some(error) = error {
            self.notify_page_error(error);
        } else {
            self.notify_settings_selection();
        }
        self.clamp_settings_scroll();
    }

    pub(super) fn request_browser_setting(&mut self, action: Control) {
        let Some(settings) = self.pages.settings.browser.as_ref() else {
            return;
        };
        let prompt = match action {
            Control::ClearSites if settings.engine.busy && !settings.engine.running => return,
            Control::ClearSites => i18n::msg!("web-clear-site-prompt"),
            Control::DeleteData => i18n::msg!("web-delete-data-prompt"),
            Control::Uninstall => i18n::msg!("web-uninstall-prompt"),
            Control::Install | Control::Rollback | Control::Restart if settings.engine.running => {
                i18n::msg!("web-restart-prompt")
            }
            _ => return self.apply_browser_setting(action),
        };
        self.notify_modal_with_options(
            ShellNotification::modal(
                i18n::msg!("web-settings"),
                prompt,
                ui::NotificationTone::Warning,
                vec![
                    ShellNotificationAction::new("confirm", i18n::msg!("web-confirm"))
                        .with_follow_up(ShellCommand::BrowserSettingConfirmed(action)),
                    ShellNotificationAction::new("cancel", i18n::msg!("web-cancel"))
                        .with_shortcut(InputKey::Escape)
                        .cancel(),
                ],
            )
            .for_session()
            .with_cancel_default(),
        );
    }

    pub(super) fn apply_browser_setting(&mut self, action: Control) {
        if self.is_strict_guest() || self.active_screen() != ShellScreen::Settings {
            return;
        }
        if self.window_owner.is_app() {
            self.window_launches
                .push_back(WindowRequest::BrowserAction(action));
        } else if let Some(status) = BrowserSettings::change_offline(self, action) {
            self.receive_browser_status(Some(status));
        }
    }
}
