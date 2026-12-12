use super::*;
use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn open_settings_picker(&mut self, kind: ui::SettingsPickerKind) {
        self.begin_workspace_draft();
        if !matches!(
            kind,
            ui::SettingsPickerKind::ColorScheme
                | ui::SettingsPickerKind::DisplayMode
                | ui::SettingsPickerKind::Theme
                | ui::SettingsPickerKind::DefaultThemeIcons
                | ui::SettingsPickerKind::BorderColor
                | ui::SettingsPickerKind::AccentColor
        ) && !self.can_change_global_settings()
        {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let options = if kind == ui::SettingsPickerKind::DisplayMode {
            let Some(options) = self.display_mode_options() else {
                return;
            };
            options
        } else {
            Vec::new()
        };
        let selected_index = self.settings_picker_initial_index(kind);
        let image_icons_supported = self.terminal_capabilities.image_protocol;
        self.pages.settings.profile_draft_revision = self.workspace_profile_revision();
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.picker = Some(SettingsPickerState {
                editing: Default::default(),
                options,
                kind,
                query: String::new(),
                selected_index,
                window_start: selected_index.saturating_sub(4),
                image_icons_supported,
            });
            state.color_editor = None;
            state.weather_location_editor = None;
            state.file_extensions_editor = None;
            state.time_sync_server_editor = None;
            state.time_sync_validation_request_id = None;
            state.status = i18n::msg!("settings-choose-value").into();
        }
    }

    pub(in crate::session) fn settings_picker_initial_index(
        &self,
        kind: ui::SettingsPickerKind,
    ) -> usize {
        if self.pages.settings.settings_state.is_none() {
            return 0;
        }
        let config = self.app.storage_config();
        match kind {
            ui::SettingsPickerKind::AutoAdmin => {
                let current = storage::AutoAdminPolicy::system().unwrap_or(config.auto_admin);
                AUTO_ADMIN_POLICIES
                    .iter()
                    .position(|policy| *policy == current)
                    .unwrap()
            }
            ui::SettingsPickerKind::ScreenTimeout => SCREEN_TIMEOUT_OPTIONS
                .iter()
                .position(|seconds| *seconds == config.screen_timeout_seconds)
                .unwrap_or(4),
            ui::SettingsPickerKind::TopBarStatusAlignment => TOP_BAR_ALIGNMENTS
                .iter()
                .position(|alignment| *alignment == config.top_bar.status_alignment)
                .unwrap(),
            ui::SettingsPickerKind::CommandLineShell => SystemCommandShell::choices()
                .iter()
                .position(|shell| *shell == config.command_line.shell.for_current_platform())
                .unwrap(),
            ui::SettingsPickerKind::SystemTimeServers => 0,
            ui::SettingsPickerKind::DisplayMode => self.current_display_mode_index(),
            ui::SettingsPickerKind::ColorScheme => self
                .app
                .active_appearance()
                .and_then(|a| a.color_scheme.as_deref())
                .and_then(|id| {
                    ascii_assets::color_schemes()
                        .iter()
                        .position(|s| s.id == id)
                })
                .unwrap_or(0),
            ui::SettingsPickerKind::Theme => 0,
            ui::SettingsPickerKind::DefaultThemeIcons => {
                if !self.terminal_capabilities.image_protocol {
                    0
                } else {
                    self.app
                        .active_appearance()
                        .map(|appearance| match appearance.icon_display_mode {
                            storage::IconDisplayMode::Ascii => 0,
                            storage::IconDisplayMode::Image => 1,
                        })
                        .unwrap_or(0)
                }
            }
            ui::SettingsPickerKind::Language => self
                .language_options()
                .iter()
                .position(|option| option.code == config.language)
                .unwrap_or(0),
            ui::SettingsPickerKind::Timezone => app::setup_timezone_options()
                .iter()
                .position(|option| {
                    option.id
                        == self
                            .pages
                            .settings
                            .settings_state
                            .as_ref()
                            .and_then(|state| state.system_time.timezone())
                            .unwrap_or(&config.timezone)
                })
                .unwrap_or(0),
            ui::SettingsPickerKind::BorderColor => self
                .app
                .active_appearance()
                .map(|appearance| color_picker_initial_index(appearance.border_color))
                .unwrap_or(0),
            ui::SettingsPickerKind::AccentColor => self
                .app
                .active_appearance()
                .map(|appearance| color_picker_initial_index(appearance.accent_color))
                .unwrap_or(0),
        }
    }

    pub(in crate::session) fn handle_settings_picker_key(&mut self, key: &KeyInput) {
        if !key.phase.is_press_like() {
            return;
        }
        if !key.has_non_shift_modifier() {
            match key.key {
                InputKey::Escape => {
                    let return_to_theme = self
                        .pages
                        .settings
                        .settings_state
                        .as_ref()
                        .and_then(|state| state.picker.as_ref())
                        .is_some_and(|picker| {
                            picker.kind == ui::SettingsPickerKind::DefaultThemeIcons
                        });
                    if return_to_theme {
                        self.open_settings_picker(ui::SettingsPickerKind::Theme);
                    } else if let Some(state) = self.pages.settings.settings_state.as_mut() {
                        state.picker = None;
                        state.status = i18n::msg!("settings-ready").into();
                    }
                    return;
                }
                InputKey::Up | InputKey::BackTab => {
                    self.select_settings_picker_delta(-1);
                    return;
                }
                InputKey::Down | InputKey::Tab => {
                    self.select_settings_picker_delta(1);
                    return;
                }
                InputKey::Home => {
                    self.select_settings_picker_at(0);
                    return;
                }
                InputKey::End => {
                    let last = self
                        .pages
                        .settings
                        .settings_state
                        .as_ref()
                        .and_then(|state| state.picker.as_ref())
                        .map(|picker| {
                            settings_picker_options(picker, &self.language_options())
                                .len()
                                .saturating_sub(1)
                        })
                        .unwrap_or(0);
                    self.select_settings_picker_at(last);
                    return;
                }
                InputKey::PageUp => {
                    self.select_settings_picker_delta(-8);
                    return;
                }
                InputKey::PageDown => {
                    self.select_settings_picker_delta(8);
                    return;
                }
                InputKey::Enter if key.phase == InputPhase::Press => {
                    self.apply_settings_picker_selection();
                    return;
                }
                _ => {}
            }
        }
        if let Some(picker) = self
            .pages
            .settings
            .settings_state
            .as_mut()
            .and_then(|state| state.picker.as_mut())
        {
            let before = picker.query.clone();
            picker.editing.handle_event(
                &mut picker.query,
                InputEvent::Key(key.clone()),
                Rect::default(),
            );
            if before != picker.query {
                picker.selected_index = 0;
                picker.window_start = 0;
            }
        }
    }

    pub(in crate::session) fn select_settings_picker_delta(&mut self, delta: isize) {
        let count = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.picker.as_ref())
            .map(|picker| settings_picker_options(picker, &self.language_options()))
            .map(|options| options.len())
            .unwrap_or(0);
        if count == 0 {
            return;
        }
        let current = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.picker.as_ref())
            .map(|picker| picker.selected_index)
            .unwrap_or(0) as isize;
        self.select_settings_picker_at(
            (current + delta).clamp(0, count.saturating_sub(1) as isize) as usize,
        );
    }

    pub(in crate::session) fn select_settings_picker_at(&mut self, index: usize) {
        let count = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.picker.as_ref())
            .map(|picker| settings_picker_options(picker, &self.language_options()))
            .map(|options| options.len())
            .unwrap_or(0);
        let visible = self
            .current_settings_layout()
            .and_then(|layout| layout.picker_list)
            .map_or(1, |list| usize::from(list.height).max(1));
        if let Some(state) = self.pages.settings.settings_state.as_mut()
            && let Some(picker) = state.picker.as_mut()
            && count > 0
        {
            picker.selected_index = index.min(count - 1);
            if picker.selected_index < picker.window_start {
                picker.window_start = picker.selected_index;
            } else if picker.selected_index >= picker.window_start.saturating_add(visible) {
                picker.window_start = picker
                    .selected_index
                    .saturating_add(1)
                    .saturating_sub(visible);
            }
        }
    }

    pub(in crate::session) fn apply_settings_picker_selection(&mut self) {
        let Some(picker) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.picker.as_ref())
            .cloned()
        else {
            return;
        };
        let options = settings_picker_options(&picker, &self.language_options());
        let Some(option) = options.get(picker.selected_index).cloned() else {
            self.set_settings_error(i18n::msg!("settings-no-options"));
            return;
        };
        if !option.enabled {
            if let Some(state) = self.pages.settings.settings_state.as_mut() {
                state.status = i18n::msg!("settings-images-unavailable").into();
            }
            return;
        }
        match picker.kind {
            ui::SettingsPickerKind::DisplayMode => {
                if let Some(index) = option.source_index {
                    self.apply_display_mode(index);
                }
            }
            ui::SettingsPickerKind::ColorScheme => {
                let Some(mut appearance) = self.app.active_appearance().cloned() else {
                    return;
                };
                let Some(scheme) = option
                    .source_index
                    .and_then(|index| ascii_assets::color_schemes().get(index))
                else {
                    return;
                };
                appearance.color_scheme = Some(scheme.id.clone());
                if self.save_settings_appearance(
                    appearance,
                    settings_saved_field(ui::SettingsField::ColorScheme),
                ) && let Some(state) = self.pages.settings.settings_state.as_mut()
                {
                    state.picker = None;
                }
            }
            ui::SettingsPickerKind::AutoAdmin
            | ui::SettingsPickerKind::ScreenTimeout
            | ui::SettingsPickerKind::TopBarStatusAlignment
            | ui::SettingsPickerKind::CommandLineShell => {
                let storage = self.storage_manager.clone().unwrap();
                let mut config = match storage.load_config() {
                    Ok(config) => config,
                    Err(error) => {
                        self.set_settings_error(i18n::msg!(
                            "settings-load-failed",
                            reason = error.to_string()
                        ));
                        return;
                    }
                };
                let index = option.source_index.unwrap_or(picker.selected_index);
                let field = match picker.kind {
                    ui::SettingsPickerKind::AutoAdmin => {
                        #[cfg(target_os = "linux")]
                        if let Some(current) = storage::AutoAdminPolicy::system() {
                            let state = self.pages.settings.settings_state.as_mut().unwrap();
                            state.picker = None;
                            state.status = i18n::msg!("settings-ready").into();
                            if current != AUTO_ADMIN_POLICIES[index] {
                                self.change_system_auto_admin(AUTO_ADMIN_POLICIES[index]);
                            }
                            return;
                        }
                        config.auto_admin = AUTO_ADMIN_POLICIES[index];
                        ui::SettingsField::AutoAdmin
                    }
                    ui::SettingsPickerKind::ScreenTimeout => {
                        config.screen_timeout_seconds = SCREEN_TIMEOUT_OPTIONS[index];
                        ui::SettingsField::ScreenTimeout
                    }
                    ui::SettingsPickerKind::TopBarStatusAlignment => {
                        config.top_bar.status_alignment = TOP_BAR_ALIGNMENTS[index];
                        ui::SettingsField::TopBarStatusAlignment
                    }
                    ui::SettingsPickerKind::CommandLineShell => {
                        config.command_line.shell = SystemCommandShell::choices()[index];
                        ui::SettingsField::CommandLineShell
                    }
                    _ => unreachable!(),
                };
                if self.save_settings_global_config(config, field) {
                    self.pages.settings.settings_state.as_mut().unwrap().picker = None;
                }
            }
            ui::SettingsPickerKind::SystemTimeServers => {
                self.edit_system_time_server(option.source_index.unwrap_or(picker.selected_index));
            }
            ui::SettingsPickerKind::Theme => {
                if self.ascii_assets.theme_id() != ui::DEFAULT_THEME_ID {
                    self.set_settings_error(i18n::msg!("settings-icon-theme-only"));
                    return;
                }
                self.open_settings_picker(ui::SettingsPickerKind::DefaultThemeIcons);
            }
            ui::SettingsPickerKind::DefaultThemeIcons => {
                let Some(mut appearance) = self.app.active_appearance().cloned() else {
                    return;
                };
                let icon_display_mode = if option.source_index == Some(0) {
                    storage::IconDisplayMode::Ascii
                } else {
                    storage::IconDisplayMode::Image
                };
                if appearance.icon_display_mode != icon_display_mode {
                    let theme_id = self.ascii_assets.theme_id().to_string();
                    if let Err(error) = self.refresh_asset_cache_for_theme(&theme_id) {
                        self.set_settings_error(i18n::msg!(
                            "settings-cache-refresh-failed",
                            theme = theme_id,
                            reason = error.to_string()
                        ));
                        return;
                    }
                }
                appearance.icon_display_mode = icon_display_mode;
                if self.save_settings_appearance(appearance, i18n::msg!("settings-saved-icon-mode"))
                    && let Some(state) = self.pages.settings.settings_state.as_mut()
                {
                    state.picker = None;
                }
            }
            ui::SettingsPickerKind::Language => {
                self.save_region_picker_value(Some(option.detail), None)
            }
            ui::SettingsPickerKind::Timezone => {
                if self.platform_kind == PlatformKind::Linux
                    && !storage::selected_at_launch("timezone")
                {
                    if let Some(timezone) = option.timezone_id {
                        self.set_system_timezone(timezone);
                    }
                } else {
                    self.save_region_picker_value(None, option.timezone_id)
                }
            }
            ui::SettingsPickerKind::BorderColor | ui::SettingsPickerKind::AccentColor => {
                if option.detail == "#RRGGBB" {
                    if let Some(state) = self.pages.settings.settings_state.as_mut() {
                        state.picker = None;
                        state.form_selected = 0;
                        state.form_interaction = Default::default();
                        state.color_editor = Some(SettingsColorEditorState {
                            editing: Default::default(),
                            kind: picker.kind,
                            value: "#".to_string(),
                            error: None,
                        });
                    }
                    return;
                }
                let Ok(color) = option.detail.parse::<storage::BorderColor>() else {
                    self.set_settings_error(i18n::msg!("settings-invalid-color-option"));
                    return;
                };
                let Some(mut appearance) = self.app.active_appearance().cloned() else {
                    return;
                };
                match picker.kind {
                    ui::SettingsPickerKind::BorderColor => appearance.border_color = color,
                    ui::SettingsPickerKind::AccentColor => appearance.accent_color = color,
                    _ => {}
                }
                if self.save_settings_appearance(appearance, settings_saved_picker(picker.kind))
                    && let Some(state) = self.pages.settings.settings_state.as_mut()
                {
                    state.picker = None;
                }
            }
        }
    }

    pub(in crate::session) fn save_region_picker_value(
        &mut self,
        language: Option<String>,
        timezone: Option<String>,
    ) {
        self.save_region_picker_value_with(language, timezone, |session, storage, config| {
            session.save_settings_config_logged(storage, config)
        });
    }

    pub(in crate::session) fn save_region_picker_value_with(
        &mut self,
        language: Option<String>,
        timezone: Option<String>,
        persist: impl FnOnce(
            &Self,
            &StorageManager,
            &storage::StorageConfig,
        ) -> Result<(), storage::StorageError>,
    ) {
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
            return;
        };
        let mut config = match storage.load_config() {
            Ok(config) => config,
            Err(error) => {
                self.set_settings_error(i18n::msg!(
                    "settings-load-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        let previous_config = config.clone();
        let candidate = if let Some(code) = language {
            match self.prepare_language(&code) {
                Ok((catalog, loaded)) => {
                    config.language = loaded.snapshot.code().to_string();
                    Some((catalog, loaded))
                }
                Err(error) => {
                    self.report_language_failure(&error);
                    return;
                }
            }
        } else {
            None
        };
        if let Some(timezone) = timezone.clone() {
            config.timezone = timezone;
        }
        if crate::session_services::SessionServicesClient::current().is_some() {
            let draft = (
                self.pages.common.workspace_draft,
                self.pages.settings.settings_state.clone(),
            );
            self.defer_workspace_config(config, move |state, result| match result {
                Ok(config) => {
                    state.replace_storage_config(config);
                    if let Some((catalog, loaded)) = candidate {
                        if state.window_owner.is_app()
                            && state.language_code() == loaded.snapshot.code()
                        {
                            state.window_language_reloaded =
                                Some(loaded.snapshot.code().to_owned());
                        }
                        state.publish_language(catalog, loaded);
                    }
                    let same = (
                        state.pages.common.workspace_draft,
                        state.pages.settings.settings_state.clone(),
                    ) == draft;
                    if let Some(settings) = state.pages.settings.settings_state.as_mut() {
                        if same {
                            settings.picker = None;
                        }
                        settings.status = i18n::msg!("settings-saved-region").into();
                    }
                    state.notify_status(i18n::msg!("settings-saved-region"));
                }
                Err(error) => {
                    if let Some((_, loaded)) = candidate {
                        state.report_language_diagnostics(&loaded.diagnostics);
                    }
                    state.set_settings_error(i18n::msg!(
                        "settings-save-failed",
                        reason = error.to_string()
                    ));
                }
            });
            return;
        }
        if let Err(error) = persist(self, &storage, &config) {
            if candidate.is_some() {
                self.rollback_failed_language_config(&storage, &previous_config, &config);
            }
            if let Some((_, loaded)) = &candidate {
                self.repaired_resource_paths.clear();
                self.fallback_resource_paths.clear();
                self.report_language_diagnostics(&loaded.diagnostics);
            }
            self.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            ));
            return;
        }
        self.replace_storage_config(config);
        if let Some((catalog, loaded)) = candidate {
            if self.window_owner.is_app() && self.language_code() == loaded.snapshot.code() {
                self.window_language_reloaded = Some(loaded.snapshot.code().to_owned());
            }
            self.publish_language(catalog, loaded);
        }
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.picker = None;
            state.status = i18n::msg!("settings-saved-region").into();
        }
        self.notify_status(i18n::msg!("settings-saved-region"));
        self.refresh_hit_map();
    }

    pub(in crate::session) fn open_settings_weather_location(&mut self) {
        self.begin_workspace_draft();
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let value = self
            .app
            .storage_config()
            .weather_location
            .clone()
            .unwrap_or_default();
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.form_selected = 0;
            state.form_interaction = Default::default();
            state.weather_location_editor = Some(SettingsWeatherLocationEditorState {
                editing: Default::default(),
                value,
                error: None,
            });
            state.picker = None;
            state.color_editor = None;
            state.file_extensions_editor = None;
            state.time_sync_server_editor = None;
            state.time_sync_validation_request_id = None;
            state.status = i18n::msg!("settings-enter-weather").into();
        }
    }

    pub(in crate::session) fn open_settings_file_extensions(&mut self) {
        self.begin_workspace_draft();
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let value = format_editor_explorer_open_extensions(
            &self.app.storage_config().editor.explorer_open_extensions,
        );
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.form_selected = 0;
            state.form_interaction = Default::default();
            state.file_extensions_editor = Some(SettingsFileExtensionsEditorState {
                editing: Default::default(),
                value,
                error: None,
            });
            state.picker = None;
            state.color_editor = None;
            state.weather_location_editor = None;
            state.time_sync_server_editor = None;
            state.time_sync_validation_request_id = None;
            state.status = i18n::msg!("settings-enter-suffixes").into();
        }
    }

    pub(in crate::session) fn open_settings_time_sync_server(&mut self) {
        self.begin_workspace_draft();
        if self.platform_kind == PlatformKind::Linux && !storage::selected_at_launch("time_sync") {
            self.open_system_time_servers();
            return;
        }
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        if self.app.storage_config().time_sync.source != storage::TimeSyncSource::NetworkServer {
            self.set_settings_error(i18n::msg!("settings-network-source-required"));
            return;
        }
        let value = self
            .app
            .storage_config()
            .time_sync
            .server_url
            .clone()
            .unwrap_or_default();
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.form_selected = 0;
            state.form_interaction = Default::default();
            state.time_sync_server_editor = Some(SettingsTimeSyncServerEditorState {
                editing: Default::default(),
                value,
                error: None,
                validating: false,
            });
            state.time_sync_validation_request_id = None;
            state.picker = None;
            state.color_editor = None;
            state.weather_location_editor = None;
            state.file_extensions_editor = None;
            state.status = i18n::msg!("settings-enter-time-server").into();
        }
    }

    pub(in crate::session) fn validate_settings_time_sync_server(&mut self) {
        let Some(value) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.time_sync_server_editor.as_ref())
            .map(|editor| editor.value.clone())
        else {
            return;
        };
        if self.platform_kind == PlatformKind::Linux && !storage::selected_at_launch("time_sync") {
            self.save_system_time_server(value);
            return;
        }
        let server_url = match time::normalize_time_server_url(&value) {
            Ok(server_url) => server_url,
            Err(error) => {
                if let Some(editor) = self
                    .pages
                    .settings
                    .settings_state
                    .as_mut()
                    .and_then(|state| state.time_sync_server_editor.as_mut())
                {
                    editor.error = Some(error.clone().into());
                }
                self.show_time_sync_failure_dialog(i18n::msg!(
                    "settings-server-validation-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        self.begin_settings_time_sync_validation(storage::TimeSyncConfig {
            source: storage::TimeSyncSource::NetworkServer,
            server_url: Some(server_url),
        });
    }

    pub(in crate::session) fn save_settings_file_extensions(&mut self) {
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let Some(value) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.file_extensions_editor.as_ref())
            .map(|editor| editor.value.clone())
        else {
            return;
        };
        let extensions = match parse_editor_explorer_open_extensions(&value) {
            Ok(extensions) => extensions,
            Err(error) => {
                if let Some(editor) = self
                    .pages
                    .settings
                    .settings_state
                    .as_mut()
                    .and_then(|state| state.file_extensions_editor.as_mut())
                {
                    editor.error = Some(error);
                }
                return;
            }
        };
        let Some(storage) = self.storage_manager.clone() else {
            self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
            return;
        };
        let mut config = match storage.load_config() {
            Ok(config) => config,
            Err(error) => {
                self.set_settings_error(i18n::msg!(
                    "settings-load-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        config.editor.explorer_open_extensions = extensions;
        let draft = (
            self.pages.common.workspace_draft,
            self.pages.settings.settings_state.clone(),
        );
        if self.defer_workspace_config(config.clone(), move |state, result| match result {
            Ok(config) => {
                state.replace_storage_config(config);
                let same = (
                    state.pages.common.workspace_draft,
                    state.pages.settings.settings_state.clone(),
                ) == draft;
                if let Some(settings) = state.pages.settings.settings_state.as_mut() {
                    if same {
                        settings.file_extensions_editor = None;
                    }
                    settings.status = i18n::msg!("settings-saved-suffixes").into();
                }
                state.notify_status(i18n::msg!("settings-saved-suffixes"));
            }
            Err(error) => state.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            )),
        }) {
            return;
        }
        if let Err(error) = self.save_settings_config_logged(&storage, &config) {
            self.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            ));
            return;
        }
        self.replace_storage_config(config);
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.file_extensions_editor = None;
            state.status = i18n::msg!("settings-saved-suffixes").into();
        }
        self.notify_status(i18n::msg!("settings-saved-suffixes"));
    }

    pub(in crate::session) fn request_settings_weather_location_confirmation(&mut self) {
        let Some(value) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.weather_location_editor.as_ref())
            .map(|editor| editor.value.trim().to_string())
        else {
            return;
        };
        if value.is_empty() {
            self.save_settings_weather_location();
            return;
        }
        let notification = ShellNotification::modal(
            i18n::msg!("settings-confirm-weather"),
            i18n::msg!(
                "settings-weather-confirmation",
                location = format!("{value:?}")
            ),
            ui::NotificationTone::Info,
            vec![
                ShellNotificationAction::new("save", i18n::msg!("settings-save"))
                    .with_shortcut(InputKey::Char('s'))
                    .with_follow_up(ShellCommand::SettingsWeatherLocationConfirmed),
                ShellNotificationAction::new("cancel", i18n::msg!("settings-cancel"))
                    .with_shortcut(InputKey::Escape)
                    .cancel(),
            ],
        )
        .with_key(SETTINGS_WEATHER_LOCATION_NOTIFICATION_KEY);
        self.notify_modal_with_options(notification);
    }

    pub(in crate::session) fn save_settings_weather_location(&mut self) {
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let Some(value) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.weather_location_editor.as_ref())
            .map(|editor| editor.value.trim().to_string())
        else {
            return;
        };
        let Some(storage) = self.storage_manager.clone() else {
            self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
            return;
        };
        let mut config = match storage.load_config() {
            Ok(config) => config,
            Err(error) => {
                self.set_settings_error(i18n::msg!(
                    "settings-load-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        config.weather_location = (!value.is_empty()).then_some(value);
        let draft = (
            self.pages.common.workspace_draft,
            self.pages.settings.settings_state.clone(),
        );
        if self.defer_workspace_config(config.clone(), move |state, result| match result {
            Ok(config) => {
                state.replace_storage_config(config);
                let same = (
                    state.pages.common.workspace_draft,
                    state.pages.settings.settings_state.clone(),
                ) == draft;
                if let Some(settings) = state.pages.settings.settings_state.as_mut() {
                    if same {
                        settings.weather_location_editor = None;
                    }
                    settings.status = i18n::msg!("settings-saved-weather").into();
                }
                state.notify_status(i18n::msg!("settings-saved-weather"));
            }
            Err(error) => state.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            )),
        }) {
            return;
        }
        if let Err(error) = self.save_settings_config_logged(&storage, &config) {
            self.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            ));
            return;
        }
        self.replace_storage_config(config);
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.weather_location_editor = None;
            state.status = i18n::msg!("settings-saved-weather").into();
        }
        self.notify_status(i18n::msg!("settings-saved-weather"));
    }

    pub(in crate::session) fn apply_settings_custom_color(&mut self) {
        let Some(editor) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .and_then(|state| state.color_editor.as_ref())
            .cloned()
        else {
            return;
        };
        let color = match editor.value.parse::<storage::BorderColor>() {
            Ok(color) => color,
            Err(_) => {
                if let Some(state) = self.pages.settings.settings_state.as_mut()
                    && let Some(color_editor) = state.color_editor.as_mut()
                {
                    color_editor.error = Some(i18n::msg!("settings-invalid-custom-color").into());
                }
                return;
            }
        };
        let Some(mut appearance) = self.app.active_appearance().cloned() else {
            return;
        };
        match editor.kind {
            ui::SettingsPickerKind::BorderColor => appearance.border_color = color,
            ui::SettingsPickerKind::AccentColor => appearance.accent_color = color,
            _ => return,
        }
        if self.save_settings_appearance(appearance, settings_saved_picker(editor.kind))
            && let Some(state) = self.pages.settings.settings_state.as_mut()
        {
            state.color_editor = None;
        }
    }
}
