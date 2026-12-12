mod input;
mod system;
pub(in crate::session) use system::SystemSetup;

use crate::session::*;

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
        if self.system_setup.is_some() {
            self.pages.setup.setup_icon_display_mode = self.setup_default_icon_mode();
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

    fn setup_default_icon_mode(&self) -> storage::IconDisplayMode {
        if platform::LaunchOptions::current().config.is_some()
            || storage::fields::locked("appearance.icon_display_mode")
        {
            self.app.storage_config().appearance.icon_display_mode
        } else if self.system_setup.is_some()
            && self.setup_icon_support() == ui::SetupIconSupport::Available
        {
            storage::IconDisplayMode::Image
        } else {
            self.default_icon_display_mode
        }
    }

    fn setup_icon_mode(&self, choice: storage::IconDisplayMode) -> storage::IconDisplayMode {
        let configured = self.app.storage_config().appearance.icon_display_mode;
        // A terminal fallback alone must not materialize an omitted field in an external file.
        if storage::fields::locked("appearance.icon_display_mode") {
            configured
        } else if self.setup_icon_support() == ui::SetupIconSupport::Available
            || (platform::LaunchOptions::current().config.is_some() && choice == configured)
        {
            choice
        } else {
            storage::IconDisplayMode::Ascii
        }
    }

    fn select_setup_language(&mut self, index: usize) {
        let Some(option) = self.language_catalog.options().get(index) else {
            return;
        };
        if option.code == self.language.code() {
            self.pages.setup.setup_selected_language_index = index;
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

    pub(in crate::session) fn setup_select_language_delta(&mut self, delta: isize) {
        if !self.setup_field_enabled(ui::SetupField::Language) {
            return;
        }
        let count = self.language_catalog.options().len();
        if count > 0 {
            let current = self.pages.setup.setup_selected_language_index as isize;
            self.select_setup_language((current + delta).rem_euclid(count as isize) as usize);
            self.reveal_setup_focus();
            self.refresh_hit_map();
        }
    }

    fn select_setup_timezone(&mut self, index: usize) {
        self.pages.setup.setup_selected_timezone_index = index;
        self.pages.common.error_message = None;
        self.reveal_setup_focus();
    }

    pub(in crate::session) fn setup_select_timezone_delta(&mut self, delta: isize) {
        if !self.setup_field_enabled(ui::SetupField::Timezone) {
            return;
        }
        let count = self.setup_timezone_options().len();
        if count > 0 {
            self.select_setup_timezone(
                self.pages
                    .setup
                    .setup_selected_timezone_index
                    .saturating_add_signed(delta)
                    .min(count - 1),
            );
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn sync_setup_list_window(&mut self) {
        self.sync_setup_list_window_in(self.touch_main());
    }

    pub(in crate::session) fn sync_setup_list_window_in(&mut self, main: Rect) {
        if self.content_screen() != ShellScreen::FirstRunSetup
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
                setup.setup_selected_timezone_index,
                &mut setup.setup_timezone_window_start,
                layout.timezone_visible_rows,
                model.timezones.len(),
            ),
            SetupStep::ThemeFrame => (
                setup.setup_color_scheme,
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
        let count = ascii_assets::color_schemes().len();
        let index = self
            .pages
            .setup
            .setup_color_scheme
            .saturating_add_signed(delta)
            .min(count - 1);
        if self.setup_field_enabled(ui::SetupField::Theme) {
            self.pages.setup.setup_color_scheme = index;
            self.pages.common.error_message = None;
            self.reveal_setup_focus();
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn setup_previous_step(&mut self) {
        if !self.setup_field_enabled(ui::SetupField::Back) {
            return;
        }
        let step = match self.pages.setup.setup_step {
            ui::SetupStep::LanguageTime => return,
            ui::SetupStep::ThemeFrame => ui::SetupStep::LanguageTime,
            ui::SetupStep::IconsMotion => ui::SetupStep::ThemeFrame,
        };
        self.open_setup_step(step);
    }

    pub(in crate::session) fn setup_use_defaults(&mut self) {
        if self.setup_field_enabled(ui::SetupField::Defaults) {
            self.finish_first_run_setup(true);
        }
    }

    pub(in crate::session) fn setup_primary_action(&mut self) {
        if !self.setup_field_enabled(ui::SetupField::Next) {
            return;
        }
        let current = self.pages.setup.setup_step;
        let next = match current {
            ui::SetupStep::LanguageTime => ui::SetupStep::ThemeFrame,
            ui::SetupStep::ThemeFrame => ui::SetupStep::IconsMotion,
            ui::SetupStep::IconsMotion => return self.finish_first_run_setup(false),
        };
        let completed = &mut self.pages.setup.setup_last_completed_step;
        *completed = Some(completed.map_or(current, |step| step.max(current)));
        self.open_setup_step(next);
    }

    fn open_setup_step(&mut self, step: ui::SetupStep) {
        self.pages.setup.setup_step = step;
        self.pages.common.page_touch.setup_scroll = 0;
        self.pages.common.error_message = None;
        use ui::SetupField;
        let fields: &[SetupField] = match step {
            ui::SetupStep::LanguageTime => &[SetupField::Language, SetupField::Timezone],
            ui::SetupStep::ThemeFrame => {
                &[SetupField::ColorMode, SetupField::Theme, SetupField::Border]
            }
            ui::SetupStep::IconsMotion => &[SetupField::Icons, SetupField::Motion],
        };
        let model = self.to_setup_view_model();
        self.pages.setup.setup_focused_field = fields
            .iter()
            .copied()
            .find(|field| model.field_enabled(*field))
            .unwrap_or(SetupField::Next);
        self.pages.common.focused_component = self.setup_active_key_component();
        self.reveal_setup_focus();
        self.refresh_hit_map();
    }

    fn setup_field_enabled(&self, field: ui::SetupField) -> bool {
        self.active_screen() == ShellScreen::FirstRunSetup
            && self.to_setup_view_model().field_enabled(field)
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
        use ui::SetupField;
        let field = self.pages.setup.setup_focused_field;
        match field {
            SetupField::Language => self.setup_select_language_delta(direction),
            SetupField::Timezone => self.setup_select_timezone_delta(direction),
            SetupField::Theme => self.setup_select_theme_delta(direction),
            SetupField::ColorMode if !self.setup_full_color_available() => {
                self.activate_setup_option(field, usize::from(direction > 0));
            }
            SetupField::ColorMode | SetupField::Border | SetupField::Icons | SetupField::Motion => {
                let setup = &self.pages.setup;
                let current = match field {
                    SetupField::ColorMode => {
                        usize::from(setup.setup_color_mode == storage::ColorMode::Classic)
                    }
                    SetupField::Border => {
                        usize::from(setup.setup_border_shape == storage::BorderShape::Square)
                    }
                    SetupField::Icons => usize::from(
                        self.setup_icon_mode(setup.setup_icon_display_mode)
                            == storage::IconDisplayMode::Ascii,
                    ),
                    SetupField::Motion => usize::from(setup.setup_motion_preference.reduced()),
                    _ => unreachable!(),
                };
                self.activate_setup_option(field, 1 - current);
            }
            _ => {}
        }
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
        use ui::SetupField;
        if !self.to_setup_view_model().option_enabled(field, index)
            || self.active_screen() != ShellScreen::FirstRunSetup
        {
            return;
        }
        self.pages.setup.setup_focused_field = field;
        self.pages.common.focused_component = self.setup_active_key_component();
        self.pages.common.error_message = None;
        match field {
            SetupField::ReviewLanguageTime => self.open_setup_step(ui::SetupStep::LanguageTime),
            SetupField::ReviewThemeFrame => self.open_setup_step(ui::SetupStep::ThemeFrame),
            SetupField::Language => {
                self.select_setup_language(index);
                self.reveal_setup_focus();
            }
            SetupField::Timezone => self.select_setup_timezone(index),
            SetupField::ColorMode => {
                self.pages.setup.setup_color_mode =
                    [storage::ColorMode::Full, storage::ColorMode::Classic][index]
            }
            SetupField::Border => {
                self.pages.setup.setup_border_shape =
                    [storage::BorderShape::Rounded, storage::BorderShape::Square][index]
            }
            SetupField::Theme => {
                self.pages.setup.setup_color_scheme = index;
                self.reveal_setup_focus();
            }
            SetupField::Icons => {
                self.pages.setup.setup_icon_display_mode = [
                    storage::IconDisplayMode::Image,
                    storage::IconDisplayMode::Ascii,
                ][index]
            }
            SetupField::Motion => {
                self.pages.setup.setup_motion_preference = [
                    storage::MotionPreference::Full,
                    storage::MotionPreference::Reduced,
                ][index]
            }
            SetupField::Defaults => self.setup_use_defaults(),
            SetupField::Back => self.setup_previous_step(),
            SetupField::Next => self.setup_primary_action(),
        }
        self.refresh_hit_map();
    }

    #[cfg(test)]
    pub(in crate::session) fn setup_language_index_at(&self, point: CellPosition) -> Option<usize> {
        let layout = ui::setup_layout(self.touch_main(), &self.to_setup_view_model());
        setup_option_at(&layout, ui::SetupField::Language, point).map(|(index, _)| index)
    }

    pub(in crate::session) fn selected_setup_language_value(&self) -> String {
        if storage::fields::locked("language") {
            return self.app.storage_config().language.clone();
        }
        setup_language_code_at(
            &self.language_options(),
            self.pages.setup.setup_selected_language_index,
        )
        .unwrap_or_else(|| "en-US".to_string())
    }

    pub(in crate::session) fn setup_timezone_options(&self) -> Vec<app::SetupTimezoneOption> {
        let mut options = app::setup_timezone_options();
        if let Some(system) = &self.system_setup {
            options.extend(system.zones.iter().map(|id| app::SetupTimezoneOption {
                id: id.clone(),
                label: id.clone(),
                description: String::new(),
                longitude: 0.0,
                latitude: 0.0,
            }));
        }
        let timezone = &self.app.storage_config().timezone;
        if storage::selected_at_launch("timezone")
            && !options.iter().any(|option| option.id == *timezone)
        {
            options.push(app::SetupTimezoneOption {
                id: timezone.clone(),
                label: timezone.clone(),
                description: String::new(),
                longitude: 0.0,
                latitude: 0.0,
            });
        }
        options
    }

    pub(in crate::session) fn selected_setup_timezone_value(&self) -> String {
        if storage::fields::locked("timezone") {
            return self.app.storage_config().timezone.clone();
        }
        setup_timezone_id_at(
            &self.setup_timezone_options(),
            self.pages.setup.setup_selected_timezone_index,
        )
        .unwrap_or_else(|| "UTC".to_string())
    }

    fn finish_first_run_setup(&mut self, use_defaults: bool) {
        let (Some(storage), Some(session)) = (
            self.storage_manager.clone(),
            self.pending_personalization_session.clone(),
        ) else {
            return;
        };
        let mut appearance = self.app.storage_config().appearance.clone();
        let draft = &self.pages.setup;
        let external_config = platform::LaunchOptions::current().config.is_some();
        let schemes = ascii_assets::color_schemes();
        if use_defaults {
            appearance.icon_display_mode = self.setup_icon_mode(self.setup_default_icon_mode());
            if !external_config && appearance.color_scheme.is_none() {
                appearance.color_scheme = Some(schemes[0].id.clone());
            }
        } else {
            appearance.border_shape = draft.setup_border_shape;
            appearance.color_mode = draft.setup_color_mode;
            appearance.icon_display_mode = self.setup_icon_mode(draft.setup_icon_display_mode);
            appearance.motion_preference = draft.setup_motion_preference;
            if !external_config
                || appearance.color_scheme.is_some()
                || draft.setup_color_scheme != 0
            {
                appearance.color_scheme = Some(schemes[draft.setup_color_scheme].id.clone());
            }
        }
        if let Some(system) = &mut self.system_setup {
            system.open_account(appearance);
            return;
        }
        let language = self.selected_setup_language_value();
        let timezone = (self.platform_kind != PlatformKind::Linux
            || storage::selected_at_launch("timezone"))
        .then(|| self.selected_setup_timezone_value());
        let session_id = session.session_id.clone();
        let save = move || {
            let previous = storage.load_config()?;
            let mut config = previous.clone();
            config.language = language;
            if let Some(timezone) = timezone {
                config.timezone = timezone;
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
            {
                let revision = current.session_revision;
                current.session_revision = config.session_revision;
                if current == config
                    && revision
                        == config
                            .session_revision
                            .map(|revision| revision.saturating_add(1))
                {
                    current.session_revision = revision;
                    current.language = previous.language;
                    current.timezone = previous.timezone;
                    let _ = storage.save_config(&current);
                }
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
            state.pages.setup.setup_saving = false;
            match result {
                Ok((session, config, profile)) => {
                    state.replace_storage_config(config);
                    state.open_home_for_session(session, profile);
                }
                Err(error) => state.report_personalization_save_error(error),
            }
            state.refresh_hit_map();
        };
        self.pages.setup.setup_saving = true;
        self.pages.common.error_message = None;
        self.refresh_hit_map();
        if crate::session_services::SessionServicesClient::current().is_some() {
            if let Err(error) = self.submit_workspace_job(save, Result::is_ok, complete) {
                self.pages.setup.setup_saving = false;
                self.report_personalization_save_error(error);
                self.refresh_hit_map();
            }
        } else {
            complete(self, save());
        }
    }

    fn report_personalization_save_error(&mut self, error: impl ToString) {
        self.pages.common.error_message = Some(error.to_string().into());
        self.notify_status(i18n::msg!("account-personalization-save-failed"));
    }

    pub(in crate::session) fn attach_system_session(&mut self, session: AuthSession) {
        let profile = self
            .storage_manager
            .as_ref()
            .filter(|_| self.system_setup.is_none())
            .map(|storage| storage.load_profile(&session.username))
            .transpose();
        match profile {
            Ok(Some(Some(profile))) => self.open_home_for_session(session, profile),
            Ok(_) => {
                self.reset_navigation(ShellScreen::FirstRunSetup);
                self.pages.setup.setup_selected_language_index = self
                    .language_catalog
                    .options()
                    .iter()
                    .position(|option| option.code == self.language.code())
                    .unwrap_or(0);
                let timezone = self
                    .system_setup
                    .as_ref()
                    .map_or(&self.app.storage_config().timezone, |system| {
                        &system.timezone
                    });
                self.pages.setup.setup_selected_timezone_index = self
                    .setup_timezone_options()
                    .iter()
                    .position(|option| option.id == *timezone)
                    .unwrap_or(0);
                let appearance = self.app.storage_config().appearance.clone();
                self.pages.setup.setup_border_shape = appearance.border_shape;
                self.pages.setup.setup_color_mode = appearance.color_mode;
                self.pages.setup.setup_color_scheme = appearance
                    .color_scheme
                    .as_ref()
                    .and_then(|id| {
                        ascii_assets::color_schemes()
                            .iter()
                            .position(|scheme| &scheme.id == id)
                    })
                    .unwrap_or(0);
                self.pages.setup.setup_icon_display_mode = self.setup_default_icon_mode();
                self.pages.setup.setup_motion_preference = appearance.motion_preference;
                self.pending_personalization_session = Some(session);
                self.open_setup_step(ui::SetupStep::LanguageTime);
                self.notify_status(i18n::msg!("account-first-sign-in-setup"));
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
            app::AppCommand::SetAuthSession(Some(session.clone())),
            Instant::now(),
        );
        if let Some(snapshot) = self.app.system_status_snapshot().cloned() {
            self.evaluate_system_status_alerts(&snapshot);
        }
        self.app.dispatch_at(
            app::AppCommand::SetActiveAppearance(Some(appearance)),
            Instant::now(),
        );
        self.app.dispatch_at(
            app::AppCommand::SetActiveSystemStatusDashboard(Some(system_status_dashboard)),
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
