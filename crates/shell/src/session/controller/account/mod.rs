mod input;
mod save;

use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use tundra_sdk::RequestId;
use tundra_sdk::wizard::{Choices, Effect, Environment, Event, Field, Preferences};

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

    fn select_setup_language(&mut self, index: usize) {
        let Some(option) = self.language_catalog.options().get(index) else {
            return;
        };
        if option.code == self.language.code() {
            self.pages.setup.update(Event::LanguageChanged(index));
            return;
        }
        match self.prepare_language(&option.code) {
            Ok((catalog, loaded)) => {
                self.pages.common.error_message = None;
                self.publish_language(catalog, loaded);
            }
            Err(error) => self.report_language_failure(&error),
        }
    }

    pub(in crate::session) fn configure_setup(&mut self) {
        let choices = Choices {
            languages: self
                .language_catalog
                .options()
                .iter()
                .map(|option| option.code.clone())
                .collect(),
            themes: ascii_assets::color_schemes()
                .iter()
                .map(|scheme| scheme.id.clone())
                .collect(),
            local_time: self.platform_kind == PlatformKind::Linux,
            timezone_override: storage::selected_at_launch("timezone"),
            full_color: self.setup_full_color_available(),
            images: self.setup_icon_support() == ui::SetupIconSupport::Available,
            locked: Self::setup_field_locks().map(|(_, field)| field).collect(),
        };
        self.pages.setup.update(Event::Configure(choices));
    }

    pub(in crate::session) fn setup_field_locks() -> impl Iterator<Item = (&'static str, Field)> {
        [
            ("language", Field::Language),
            ("timezone", Field::Timezone),
            ("appearance.color_mode", Field::ColorMode),
            ("appearance.color_scheme", Field::Theme),
            ("appearance.border_shape", Field::Border),
            ("appearance.icon_display_mode", Field::Icons),
            ("appearance.motion_preference", Field::Motion),
        ]
        .into_iter()
        .filter(|(key, _)| storage::fields::locked(key))
    }

    pub(in crate::session) fn setup_select_language_delta(&mut self, delta: isize) {
        self.setup_input(Field::Language, Event::Adjust(Field::Language, delta));
    }

    pub(in crate::session) fn setup_select_timezone_delta(&mut self, delta: isize) {
        self.setup_input(Field::Timezone, Event::Adjust(Field::Timezone, delta));
    }

    pub(in crate::session) fn sync_setup_list_window(&mut self) {
        self.sync_setup_list_window_in(self.touch_main());
    }

    pub(in crate::session) fn sync_setup_list_window_in(&mut self, main: Rect) {
        if self.window_owner == WindowOwner::Shell
            || self.content_screen() != ShellScreen::FirstRunSetup
            || self.pages.common.page_touch.setup_scrolled_by_pointer
        {
            return;
        }
        use ui::SetupStep;
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(main, &model);
        let setup = &mut *self.pages.setup;
        let (selected, start, visible, count) = match model.step {
            SetupStep::LanguageTime if !model.system_timezone => (
                model.selected_timezone_index,
                &mut setup.setup_timezone_window_start,
                layout.timezone_visible_rows,
                model.timezones.len(),
            ),
            SetupStep::ThemeFrame => (
                model.color_scheme,
                &mut setup.setup_theme_window_start,
                layout.theme_visible_rows,
                ascii_assets::color_schemes().len(),
            ),
            _ => return,
        };
        let visible = visible.max(1);
        *start = (*start)
            .clamp(selected.saturating_add(1).saturating_sub(visible), selected)
            .min(count.saturating_sub(visible));
    }

    pub(in crate::session) fn setup_move_list_page(&mut self, direction: isize) {
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        let rows = match model.focused_field {
            ui::SetupField::Timezone => layout.timezone_visible_rows,
            ui::SetupField::Theme => layout.theme_visible_rows,
            _ => return,
        };
        self.setup_change_choice(direction * rows.max(1) as isize);
    }

    pub(in crate::session) fn setup_select_theme_delta(&mut self, delta: isize) {
        self.setup_input(Field::Theme, Event::Adjust(Field::Theme, delta));
    }

    pub(in crate::session) fn setup_previous_step(&mut self) {
        self.activate_setup_option(Field::Back, 0);
    }

    pub(in crate::session) fn setup_use_defaults(&mut self) {
        self.activate_setup_option(Field::Defaults, 0);
    }

    pub(in crate::session) fn setup_primary_action(&mut self) {
        self.activate_setup_option(Field::Next, 0);
    }

    fn open_setup_step(&mut self) {
        self.pages.common.page_touch.setup_scroll = 0;
        self.pages.common.error_message = None;
        let setup = self.pages.setup.model();
        self.pages.setup.setup_focused_field = setup
            .fields
            .iter()
            .copied()
            .find(|field| !setup.actions[*field as usize].is_empty())
            .unwrap_or(Field::Next);
        self.pages.common.focused_component = self.setup_active_key_component();
        self.reveal_setup_focus();
        self.refresh_hit_map();
    }

    pub(in crate::session) fn setup_focus_order(&self) -> Vec<ShellComponent> {
        let model = self.to_setup_view_model();
        SETUP_FIELDS
            .into_iter()
            .filter(|field| model.field_enabled(*field))
            .map(setup_component_for_field)
            .collect()
    }

    pub(in crate::session) fn move_setup_focus(&mut self, direction: isize) {
        let order = self.setup_focus_order();
        if order.is_empty() {
            return;
        }
        let next = order
            .iter()
            .position(|component| *component == self.setup_active_key_component())
            .map_or(if direction < 0 { order.len() - 1 } else { 0 }, |current| {
                (current as isize + direction).rem_euclid(order.len() as isize) as usize
            });
        let component = order[next];
        if let Some(field) = setup_field_for_component(component) {
            self.pages.setup.setup_focused_field = field;
            self.pages.common.focused_component = component;
            self.reveal_setup_focus();
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn setup_active_key_component(&self) -> ShellComponent {
        setup_component_for_field(self.pages.setup.setup_focused_field)
    }

    pub(in crate::session) fn setup_change_choice(&mut self, direction: isize) {
        let field = self.pages.setup.setup_focused_field;
        self.setup_input(field, Event::Adjust(field, direction));
    }

    pub(in crate::session) fn setup_activate_focused(&mut self) {
        let field = self.pages.setup.setup_focused_field;
        match field {
            ui::SetupField::ReviewLanguageTime | ui::SetupField::ReviewThemeFrame => {
                self.activate_setup_option(field, 0);
            }
            ui::SetupField::Back => self.setup_previous_step(),
            ui::SetupField::Next => self.setup_primary_action(),
            ui::SetupField::Defaults => self.setup_use_defaults(),
            ui::SetupField::Language | ui::SetupField::Timezone | ui::SetupField::Theme => {}
            _ => self.setup_change_choice(1),
        }
    }

    pub(in crate::session) fn activate_setup(
        &mut self,
        target: ShellComponent,
        coordinates: CellPosition,
    ) {
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        let Some(field) = setup_field_for_component(target) else {
            return;
        };
        let Some((index, _)) = setup_option_at(&layout, field, coordinates) else {
            return;
        };
        self.activate_setup_option(field, index);
    }

    fn activate_setup_option(&mut self, field: ui::SetupField, index: usize) {
        self.setup_input(field, Event::Choose { field, index });
    }

    fn setup_input(&mut self, field: Field, event: Event) {
        if self.active_screen() != ShellScreen::FirstRunSetup {
            return;
        }
        self.configure_setup();
        let before = self.pages.setup.model();
        let actions = &before.actions[field as usize];
        if actions.is_empty()
            || matches!(&event, Event::Choose { index, .. } if !actions.contains(index))
        {
            return;
        }
        let step = before.step;
        self.pages.setup.setup_focused_field = field;
        self.pages.common.focused_component = self.setup_active_key_component();
        self.pages.common.error_message = None;
        for effect in self.pages.setup.update(event) {
            match effect {
                Effect::PreviewLanguage(index) => self.select_setup_language(index),
                Effect::Save {
                    request,
                    preferences,
                } => {
                    self.finish_first_run_setup(request, preferences);
                    return;
                }
                Effect::Complete => unreachable!("save response only"),
            }
        }
        if self.pages.setup.model().step != step {
            self.open_setup_step();
        } else {
            self.reveal_setup_focus();
            self.refresh_hit_map();
        }
    }

    #[cfg(test)]
    pub(in crate::session) fn setup_language_index_at(&self, point: CellPosition) -> Option<usize> {
        let layout = ui::setup_layout(self.touch_main(), &self.to_setup_view_model());
        setup_option_at(&layout, ui::SetupField::Language, point).map(|(index, _)| index)
    }

    #[cfg(test)]
    pub(in crate::session) fn selected_setup_language_value(&self) -> String {
        self.pages.setup.model().language.to_owned()
    }

    pub(in crate::session) fn setup_timezone_options(
        &self,
    ) -> Vec<tundra_sdk::wizard::SetupTimezoneOption> {
        self.pages.setup.model().timezones()
    }

    fn finish_first_run_setup(&mut self, request: RequestId, preferences: Preferences) {
        let (Some(storage), Some(session)) = (
            self.storage_manager.clone(),
            self.pending_personalization_session.clone(),
        ) else {
            self.report_personalization_save_error(request, i18n::tr!("app-setup-save-failed"));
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
                    save::initial_profile(client, &session, &previous, &mut config, appearance)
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
                    if !state
                        .pages
                        .setup
                        .update(Event::Saved(request, Ok(())))
                        .contains(&Effect::Complete)
                    {
                        return;
                    }
                    state.replace_storage_config(config);
                    state.notify_status(i18n::msg!("app-setup-complete"));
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
        self.notify_status(i18n::msg!("app-setup-save-failed"));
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
                self.configure_setup();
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
                    default_images: self.default_icon_display_mode
                        == storage::IconDisplayMode::Image,
                    external_config: platform::LaunchOptions::current().config.is_some(),
                };
                self.pages.setup.update(Event::Load(environment));
                self.pending_personalization_session = Some(session);
                self.open_setup_step();
                self.notify_status(i18n::msg!("app-setup-intro"));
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
