mod input;
mod save;

use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use tundra_sdk::RequestId;
use tundra_sdk::wizard::{Capabilities, Effect, Environment, Event, Preferences};

impl ShellSession {
    pub(in crate::session) fn set_setup_graphics_support(
        &mut self,
        status: &ui::TerminalGraphicsProbeStatus,
    ) {
        self.setup_icon_support = Some(match status {
            ui::TerminalGraphicsProbeStatus::Verified(_) => ui::SetupIconSupport::Available,
            ui::TerminalGraphicsProbeStatus::Unsupported => ui::SetupIconSupport::Unsupported,
            ui::TerminalGraphicsProbeStatus::NoResponse { .. } => {
                ui::SetupIconSupport::Unresponsive
            }
        });
        self.terminal_capabilities.image_protocol =
            self.setup_icon_support() == ui::SetupIconSupport::Available;
        if self.window_owner != WindowOwner::Shell
            && self.content_screen() == ShellScreen::FirstRunSetup
        {
            self.configure_setup();
        }
        self.refresh_hit_map();
    }

    pub(in crate::session) fn setup_icon_support(&self) -> ui::SetupIconSupport {
        self.setup_icon_support
            .unwrap_or(if self.terminal_capabilities.image_protocol {
                ui::SetupIconSupport::Available
            } else {
                ui::SetupIconSupport::Unresponsive
            })
    }

    pub(in crate::session) fn setup_full_color_available(&self) -> bool {
        self.terminal_capabilities.color == ui::ColorCapability::TrueColor
    }

    fn select_setup_language(&mut self, code: String) {
        if code == self.language.code() {
            self.pages.setup.update(Event::LanguageChanged(code));
            return;
        }
        match self.prepare_language(&code) {
            Ok((catalog, loaded)) => {
                self.pages.common.error_message = None;
                self.publish_language(catalog, loaded);
            }
            Err(error) => self.report_language_failure(&error),
        }
    }

    pub(in crate::session) fn bind_wizard(&mut self) {
        let entry = self.window_owner.template_entry(WindowApplication::Setup);
        let effects = entry.start_in(&mut self.pages.setup.app);
        self.configure_setup();
        self.begin_setup_step();
        self.apply_wizard_effects(effects);
    }

    pub(in crate::session) fn load_wizard(&mut self) {
        let config = self.app.storage_config();
        let appearance = &config.appearance;
        let environment = Environment {
            current: Preferences {
                language: config.language.clone(),
                timezone: Some(config.timezone.clone()),
                theme: appearance.color_scheme.clone(),
                classic: appearance.color_mode == storage::ColorMode::Classic,
                square: appearance.border_shape == storage::BorderShape::Square,
                images: appearance.icon_display_mode == storage::IconDisplayMode::Image,
                reduced_motion: appearance.motion_preference.reduced(),
            },
            active_language: self.language.code().to_string(),
            default_images: self.default_icon_display_mode == storage::IconDisplayMode::Image,
            external_config: platform::LaunchOptions::current().config.is_some(),
        };
        let effects = self.pages.setup.update(Event::Load(environment));
        if self.apply_wizard_effects(effects) {
            self.open_setup_step();
            if let Some(message) = self.pages.setup.model().initial_notice {
                self.notify_status(message);
            }
        }
    }

    fn apply_wizard_effects(&mut self, effects: Vec<Effect>) -> bool {
        for effect in effects {
            match effect {
                Effect::PreviewLanguage(code) => self.select_setup_language(code),
                Effect::Save {
                    request,
                    preferences,
                } => {
                    if self.page_application() == Some(WindowApplication::Setup) {
                        self.finish_first_run_setup(request, preferences);
                    } else {
                        self.report_personalization_save_error(
                            request,
                            i18n::tr!("workspace-services-unavailable"),
                        );
                    }
                    return false;
                }
                Effect::Complete(message) => {
                    if self.page_application() != Some(WindowApplication::Setup) {
                        self.return_from_screen(ShellScreen::FirstRunSetup);
                        self.notify_status(message);
                    }
                    return false;
                }
            }
        }
        true
    }

    pub(in crate::session) fn configure_setup(&mut self) {
        let page = self.pages.setup.model();
        let choices = Capabilities {
            languages: self.language_options(),
            themes: ascii_assets::color_schemes()
                .iter()
                .map(|scheme| scheme.id.clone())
                .collect(),
            local_time: self.platform_kind == PlatformKind::Linux,
            timezone_override: storage::selected_at_launch("timezone"),
            full_color: self.setup_full_color_available(),
            graphics: self.setup_icon_support(),
            locked: page
                .preference_keys
                .iter()
                .copied()
                .filter(|key| storage::fields::locked(key))
                .collect(),
        };
        self.pages.setup.update(Event::Configure(choices));
    }

    pub(in crate::session) fn begin_setup_step(&mut self) {
        let page = self.pages.setup.model();
        self.pages.setup.interaction.begin_step(&page);
        self.pages.common.focused_component =
            ShellComponent::Wizard(self.pages.setup.interaction.focused.unwrap_or("Wizard"));
    }

    fn open_setup_step(&mut self) {
        self.pages.common.error_message = None;
        self.begin_setup_step();
        self.reveal_setup_focus();
        self.refresh_hit_map();
    }

    pub(in crate::session) fn setup_focus_order(&self) -> Vec<ShellComponent> {
        self.to_setup_view_model()
            .focus_order()
            .map(ShellComponent::Wizard)
            .collect()
    }

    pub(in crate::session) fn activate_setup(
        &mut self,
        target: ShellComponent,
        point: CellPosition,
    ) {
        let ShellComponent::Wizard(id) = target else {
            return;
        };
        let view = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &view);
        if let Some(control) = layout
            .button_at(point)
            .filter(|control| control.field == id && control.enabled)
        {
            self.setup_input(ui::WizardInput::Event(control.event.clone()));
        }
    }

    pub(in crate::session) fn setup_input(&mut self, input: ui::WizardInput) {
        if self.active_screen() != ShellScreen::FirstRunSetup {
            return;
        }
        self.configure_setup();
        let before = self.pages.setup.model();
        let event = match input {
            ui::WizardInput::Focus(id) => {
                if self
                    .setup_focus_order()
                    .contains(&ShellComponent::Wizard(id))
                {
                    self.pages.setup.interaction.focused = Some(id);
                    self.pages.common.focused_component = ShellComponent::Wizard(id);
                    self.reveal_setup_focus();
                    self.refresh_hit_map();
                }
                return;
            }
            ui::WizardInput::Event(event) if before.permits(&event) => event,
            ui::WizardInput::Event(_) => return,
        };
        let field = match &event {
            Event::Choose { field, .. } | Event::Invoke(field) => *field,
            _ => return,
        };
        self.pages.setup.interaction.focused = Some(field);
        self.pages.common.focused_component = ShellComponent::Wizard(field);
        self.pages.common.error_message = None;
        let effects = self.pages.setup.update(event);
        if !self.apply_wizard_effects(effects) {
            return;
        }
        if self.pages.setup.model().step != before.step {
            self.open_setup_step();
        } else {
            self.reveal_setup_focus();
            self.refresh_hit_map();
        }
    }

    #[cfg(test)]
    pub(in crate::session) fn setup_language_index_at(&self, point: CellPosition) -> Option<usize> {
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        let control = layout
            .button_at(point)
            .filter(|control| control.field == "SetupLanguage")?;
        let Event::Choose { ref value, .. } = control.event else {
            return None;
        };
        model
            .page
            .field("SetupLanguage")?
            .choices
            .iter()
            .position(|choice| &choice.value == value)
    }

    #[cfg(test)]
    pub(in crate::session) fn selected_setup_language_value(&self) -> String {
        self.pages.setup.model().language
    }

    fn finish_first_run_setup(&mut self, request: RequestId, preferences: Preferences) {
        let (Some(storage), Some(session)) = (
            self.storage_manager.clone(),
            self.pending_personalization_session.clone(),
        ) else {
            if let Some(error) = self.pages.setup.model().save_failed {
                self.report_personalization_save_error(request, error.render_current());
            }
            return;
        };
        let mut appearance = self.app.storage_config().appearance.clone();
        appearance.border_shape = if preferences.square {
            storage::BorderShape::Square
        } else {
            storage::BorderShape::Rounded
        };
        appearance.color_mode = if preferences.classic {
            storage::ColorMode::Classic
        } else {
            storage::ColorMode::Full
        };
        appearance.icon_display_mode = if preferences.images {
            storage::IconDisplayMode::Image
        } else {
            storage::IconDisplayMode::Ascii
        };
        appearance.motion_preference = if preferences.reduced_motion {
            storage::MotionPreference::Reduced
        } else {
            storage::MotionPreference::Full
        };
        appearance.color_scheme = preferences.theme;
        let language = preferences.language;
        let timezone = preferences.timezone;
        let session_id = session.session_id.clone();
        let save = move || {
            let previous = storage.load_config()?;
            let mut config = previous.clone();
            config.language = language;
            if let Some(timezone) = timezone {
                config.timezone = timezone;
            }
            if let Some(client) = crate::session_services::SessionServicesClient::current() {
                let profile =
                    save::initial_profile(&client, &session, &previous, &mut config, appearance)
                        .map_err(|error| storage::StorageError::Platform {
                            message: error.to_string(),
                        })?;
                return Ok((session, config, profile));
            }
            storage.save_config(&config)?;
            let profile = storage.update_profile(&session.username, |profile| {
                profile.appearance = appearance;
                profile.system_status_dashboard =
                    storage::SystemStatusDashboardConfig::for_role(session.role.as_str());
            });
            // Another writer may have changed the configuration while the profile was saving.
            if profile.is_err()
                && config != previous
                && let Ok(mut current) = storage.load_config()
                && current == config
            {
                current.language = previous.language;
                current.timezone = previous.timezone;
                let _ = storage.save_config(&current);
            }
            let profile = profile?;
            let config = storage.load_config().unwrap_or(config);
            Ok::<_, storage::StorageError>((session, config, profile))
        };
        let complete = move |state: &mut Self, result| {
            if state
                .pending_personalization_session
                .as_ref()
                .map(|session| &session.session_id)
                != Some(&session_id)
            {
                return;
            }
            match result {
                Ok((session, config, profile)) => {
                    let effects = state.pages.setup.update(Event::Saved(request, Ok(())));
                    let Some(Effect::Complete(message)) = effects.into_iter().next() else {
                        return;
                    };
                    state.replace_storage_config(config);
                    state.notify_status(message);
                    if state.window_owner == WindowOwner::App(WindowApplication::Setup) {
                        state
                            .window_launches
                            .push_back(WindowRequest::SetupComplete);
                        return;
                    }
                    state.open_home_for_session(session, profile);
                    state.pages.common.first_run_guide = true;
                }
                Err(error) => state.report_personalization_save_error(request, error),
            }
            state.refresh_hit_map();
        };
        self.pages.common.error_message = None;
        self.refresh_hit_map();
        if crate::session_services::SessionServicesClient::current().is_some() {
            if let Err(error) = self.submit_workspace_job(save, Result::is_ok, complete) {
                self.report_personalization_save_error(request, error);
                self.refresh_hit_map();
            }
        } else {
            complete(self, save());
        }
    }

    fn report_personalization_save_error(&mut self, request: RequestId, error: impl ToString) {
        self.pages
            .setup
            .update(Event::Saved(request, Err(error.to_string().into())));
        if let Some(message) = self.pages.setup.model().save_failed {
            self.notify_status(message);
        }
    }

    pub(in crate::session) fn attach_system_session(&mut self, session: AuthSession) {
        let profile = self
            .storage_manager
            .as_ref()
            .map(|storage| storage.load_profile(&session.username))
            .transpose();
        match profile {
            Ok(Some(Some(profile))) => self.open_home_for_session(session, profile),
            Ok(_) => {
                if self.window_owner == WindowOwner::Shell {
                    self.pending_personalization_session = Some(session.clone());
                    self.app.dispatch_at(
                        crate::host_state::SessionCommand::SetAuthSession(Some(session)),
                        Instant::now(),
                    );
                    self.reset_navigation(ShellScreen::FirstRunSetup);
                    return;
                }
                self.reset_navigation(ShellScreen::FirstRunSetup);
                self.pending_personalization_session = Some(session);
                self.load_wizard();
            }
            Err(error) => {
                self.pages.common.error_message = Some(
                    i18n::msg!("account-profile-load-failed", error = error.to_string()).into(),
                );
                self.shutdown_requested = true;
            }
        }
    }

    pub(in crate::session) fn open_home_for_session(
        &mut self,
        session: AuthSession,
        profile: storage::UserProfile,
    ) {
        self.reset_system_status_trackers();
        let storage::UserProfile {
            mut appearance,
            system_status_dashboard,
        } = profile;
        if self.platform_kind == PlatformKind::Linux
            && !self.terminal_capabilities.image_protocol
            && self.ascii_assets.theme_id() == ui::DEFAULT_THEME_ID
            && appearance.icon_display_mode == storage::IconDisplayMode::Image
        {
            self.apply_ascii_icon_fallback(&session.username, &mut appearance);
        }
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(Some(session.clone())),
            Instant::now(),
        );
        if let Some(snapshot) = self.app.system_status_snapshot().cloned() {
            self.evaluate_system_status_alerts(&snapshot);
        }
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetActiveAppearance(Some(appearance)),
            Instant::now(),
        );
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetActiveSystemStatusDashboard(Some(
                system_status_dashboard,
            )),
            Instant::now(),
        );
        self.home_mode = ShellHomeMode::User;
        if self.debug_home {
            if PermissionService::new(self.debug_policy)
                .authorize(Some(&session), PermissionAction::EnterDebugMode, None)
                .allowed
            {
                self.home_mode = ShellHomeMode::Debug;
            } else {
                self.notify_toast(i18n::msg!("account-debug-mode-denied"));
            }
        }
        self.pending_personalization_session = None;
        self.reset_navigation(ShellScreen::Home);
        self.load_clock_for_session(&session);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn apply_ascii_icon_fallback(
        &mut self,
        username: &str,
        appearance: &mut storage::AppearanceConfig,
    ) {
        if platform::LaunchOptions::current().config.is_some()
            || storage::fields::locked("appearance.icon_display_mode")
        {
            return;
        }
        appearance.icon_display_mode = storage::IconDisplayMode::Ascii;
        if let Some(storage) = &self.storage_manager
            && let Err(error) = storage.update_profile(username, |profile| {
                profile.appearance.icon_display_mode = storage::IconDisplayMode::Ascii;
            })
        {
            self.notify_alert_with_tone(
                i18n::msg!(
                    "account-ascii-fallback-save-failed",
                    error = error.to_string()
                ),
                ui::NotificationTone::Warning,
            );
        }
    }

    pub(in crate::session) fn open_user_management(&mut self) {
        if self.platform_kind == PlatformKind::Linux {
            self.open_management(platform::management::ManagementKind::Users);
        }
    }
}
