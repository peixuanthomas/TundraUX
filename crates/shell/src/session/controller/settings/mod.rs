use crate::components::settings;
use crate::session::window_launch::WindowApplication;
use tundra_sdk::settings::Value as PreferenceValue;
use tundra_sdk::settings::forms::Reset as SettingsReset;
mod animation;
mod applications;
mod background;
mod default_apps;
mod form_dialog;
mod forms;
mod number;
mod reset;
mod system_time;
pub(in crate::session) use system_time::SystemTimeSettings;
pub(in crate::session) mod tasks;
mod view;
use crate::session::*;
use platform::SystemCommandShell;
pub(in crate::session) const SETTINGS_RESTORE_NOTIFICATION_KEY: &str = "settings.restore-defaults";
pub(in crate::session) const SETTINGS_WEATHER_LOCATION_NOTIFICATION_KEY: &str =
    "settings.weather-location";

impl page_state::SettingsPageState {
    pub(in crate::session) fn preferences(&self) -> &[tundra_sdk::settings::Preferences] {
        self.model().applications
    }
}

impl ShellSession {
    pub(in crate::session) fn open_browser_settings(&mut self) {
        if self.active_screen() != ShellScreen::Settings {
            self.open_settings();
        }
        if self.active_screen() == ShellScreen::Settings {
            self.select_settings_category(ui::SettingsCategory::Applications);
            self.select_settings_application(ui::SettingsApplication::Browser);
            self.select_settings_field_at(1);
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn open_settings(&mut self) {
        if self.is_strict_guest() {
            self.notify_status(i18n::msg!("settings-guest-read-only"));
            return;
        }
        let Some(actor) = self.app.auth_session().cloned() else {
            self.pages.common.error_message = Some(i18n::msg!("settings-login-required").into());
            return;
        };
        let Some(storage) = self.storage_manager.clone() else {
            self.pages.common.error_message =
                Some(i18n::msg!("settings-storage-unavailable").into());
            return;
        };
        let entry = WindowApplication::Settings;
        if self.route_window_launch(WindowLaunch::Builtin(entry)) {
            return;
        }
        let config = match storage.load_config() {
            Ok(config) => config,
            Err(error) => {
                self.pages.common.error_message =
                    Some(i18n::msg!("settings-load-failed", reason = error.to_string()).into());
                self.notify_status(i18n::msg!("settings-unavailable"));
                return;
            }
        };
        let appearance = match storage.load_profile(&actor.username) {
            Ok(profile) => profile.unwrap_or_default().appearance,
            Err(error) => {
                self.pages.common.error_message = Some(
                    i18n::msg!(
                        "settings-appearance-load-failed",
                        reason = error.to_string()
                    )
                    .into(),
                );
                self.notify_status(i18n::msg!("settings-unavailable"));
                return;
            }
        };

        if self.settings_update_state.mode != config.linux_update_mode {
            self.settings_update_state = settings::update::new_state(config.linux_update_mode);
        }
        self.replace_storage_config(config);
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetActiveAppearance(Some(appearance)),
            Instant::now(),
        );
        self.enter_new_page(ShellScreen::Settings);
        self.pages.settings.settings_state = Some(SettingsState {
            focus: Default::default(),
            form_selected: 0,
            form_interaction: Default::default(),
            application: Default::default(),
            system_time: SystemTimeSettings::default(),
            animation_editor: None,
            number_editor: None,
            category: ui::SettingsCategory::Appearance,
            selected_field: ui::SettingsField::Theme,
            scroll_offset: 0,
            picker: None,
            color_editor: None,
            weather_location_editor: None,
            default_apps: None,
            time_sync_server_editor: None,
            time_sync_validation_request_id: None,
        });
        self.pages.settings.app = crate::components::settings::create().into();
        let effects = self
            .pages
            .settings
            .update(tundra_sdk::settings::Event::Register(
                crate::process_host::registry::preferences().collect(),
            ));
        self.pages.common.error_message = None;
        self.notify_settings_selection();
        self.apply_settings_effects(effects);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_settings(&mut self) {
        self.return_from_screen(ShellScreen::Settings);
    }

    pub(in crate::session) fn can_change_global_settings(&self) -> bool {
        PermissionService::new(self.debug_policy)
            .authorize(
                self.app.auth_session(),
                PermissionAction::ChangeSettings,
                Some("change_settings"),
            )
            .allowed
    }

    pub fn set_terminal_image_support(&mut self, supported: bool) {
        self.terminal_capabilities.image_protocol = supported;
    }

    pub fn set_terminal_text_sizing_support(&mut self, supported: bool) {
        self.terminal_text_sizing_support = supported;
    }

    pub fn graphical_icons_enabled(&self) -> bool {
        let mode = self
            .app
            .active_appearance()
            .map_or(self.default_icon_display_mode, |appearance| {
                appearance.icon_display_mode
            });
        self.render_capabilities().color == ui::ColorCapability::TrueColor
            && self.terminal_capabilities.image_protocol
            && self.ascii_assets.theme_id() == ui::DEFAULT_THEME_ID
            && mode == storage::IconDisplayMode::Image
    }

    pub(in crate::session) fn handle_settings_key(
        &mut self,
        key: &KeyInput,
        platform: &dyn Platform,
    ) {
        if self.pages.settings.settings_state.is_none() || key.phase == InputPhase::Release {
            return;
        }
        let editing_text = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| {
                state.time_sync_server_editor.is_some()
                    || state.default_apps.as_ref().is_some_and(|page| {
                        page.editor.is_some() || page.interaction.search_focused()
                    })
                    || state.weather_location_editor.is_some()
                    || state.color_editor.is_some()
                    || state.picker.is_some()
            });
        if key.phase == InputPhase::Repeat
            && (matches!(key.key, InputKey::Enter | InputKey::Escape)
                || (key.key == InputKey::Char(' ') && !editing_text))
        {
            return;
        }
        if self.settings_update_state.confirmed_sha.is_some() {
            if key.has_non_shift_modifier() {
                return;
            }
            match key.key {
                InputKey::Escape => self.cancel_update_confirmation(),
                InputKey::Left | InputKey::Right | InputKey::Tab | InputKey::BackTab => {
                    self.pages.settings.update_confirm_selected =
                        !self.pages.settings.update_confirm_selected;
                }
                InputKey::Enter | InputKey::Char(' ') => {
                    if self.pages.settings.update_confirm_selected {
                        self.begin_confirmed_update();
                    } else {
                        self.cancel_update_confirmation();
                    }
                }
                _ => {}
            }
            self.refresh_hit_map();
            return;
        }
        if self.handle_settings_form_event(InputEvent::Key(key.clone()), false) {
            return;
        }
        if self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| state.picker.is_some())
        {
            self.handle_settings_picker_key(key);
            return;
        }
        if self.default_apps_focused() {
            self.handle_default_apps_input(InputEvent::Key(key.clone()));
            return;
        }
        if key.has_non_shift_modifier() {
            return;
        }

        if matches!(key.key, InputKey::Tab | InputKey::BackTab) {
            self.step_settings_focus(key.key == InputKey::BackTab || key.modifiers.shift);
            self.refresh_hit_map();
            return;
        }
        use tundra_sdk::help::Key;
        let action = match key.key {
            InputKey::F(n) => self.page_command(Key::function(n)),
            InputKey::Enter => self.page_command(Key::Enter),
            InputKey::Up => self.page_command(Key::Up),
            InputKey::Down => self.page_command(Key::Down),
            _ => key.shortcut().and_then(|key| self.page_command(key)),
        };
        let focus = self.pages.settings.settings_state.as_ref().unwrap().focus;
        if focus == ui::SettingsFocus::Categories
            && !matches!(key.key, InputKey::Escape | InputKey::F(_))
        {
            match key.key {
                InputKey::Up | InputKey::Left => self.select_settings_category_delta(-1),
                InputKey::Down => self.select_settings_category_delta(1),
                InputKey::Home => self.select_settings_category(ui::SettingsCategory::ALL[0]),
                InputKey::End => {
                    self.select_settings_category(*ui::SettingsCategory::ALL.last().unwrap())
                }
                InputKey::Enter | InputKey::Char(' ') | InputKey::Right => {
                    self.select_settings_field_at(0)
                }
                _ => {}
            }
            self.refresh_hit_map();
            return;
        }

        let state = self.pages.settings.settings_state.as_ref().unwrap();
        if state.category == ui::SettingsCategory::Update {
            if action == Some("update-refresh") && key.phase == InputPhase::Press {
                self.begin_update_check();
                self.refresh_hit_map();
                return;
            }
            if focus == ui::SettingsFocus::Content
                && state.selected_field == ui::SettingsField::UpdateGitTree
                && let Some(graph) = self.current_update_graph()
                && let Some(input) = graph.key(key)
            {
                match input {
                    ui::SettingsUpdateHistoryInput::Select(sha) => {
                        self.select_update_commit(sha, graph.offset);
                    }
                    ui::SettingsUpdateHistoryInput::Reveal => {
                        self.pages
                            .settings
                            .update_history
                            .follow_selection(graph.offset);
                    }
                    ui::SettingsUpdateHistoryInput::Install => self.open_update_confirmation(),
                    ui::SettingsUpdateHistoryInput::Unchanged => {}
                }
                self.refresh_hit_map();
                return;
            }
        }

        let choosing_application =
            self.pages
                .settings
                .settings_state
                .as_ref()
                .is_some_and(|state| {
                    state.category == ui::SettingsCategory::Applications
                        && state.selected_field == ui::SettingsField::ApplicationList
                });
        match &key.key {
            InputKey::Up if choosing_application => self.select_settings_application_delta(-1),
            InputKey::Down if choosing_application => self.select_settings_application_delta(1),
            InputKey::Right | InputKey::Enter | InputKey::Char(' ') if choosing_application => {
                self.select_settings_field_at(1)
            }
            InputKey::F(5)
                if self.platform_kind == PlatformKind::Linux
                    && self
                        .pages
                        .settings
                        .settings_state
                        .as_ref()
                        .is_some_and(|state| {
                            state.category == ui::SettingsCategory::RegionTime
                        }) =>
            {
                self.refresh_system_time_settings();
            }
            InputKey::Escape => self.close_settings(),
            _ if action == Some("adjust") => {
                self.select_settings_field_delta(if key.key == InputKey::Up { -1 } else { 1 })
            }
            InputKey::Home => self.select_settings_field_at(0),
            InputKey::End => {
                let last = self.settings_visible_fields().len().saturating_sub(1);
                self.select_settings_field_at(last);
            }
            InputKey::PageUp | InputKey::PageDown => {
                if let Some(direction) = ui::components::ListNavigation::from_key(key)
                    && let Some(layout) = self.current_settings_layout()
                    && let Some(state) = self.pages.settings.settings_state.as_mut()
                {
                    state.scroll_offset = layout.page_offset(direction);
                }
            }
            InputKey::Left => {
                if self
                    .pages
                    .settings
                    .settings_state
                    .as_ref()
                    .is_some_and(|state| state.category == ui::SettingsCategory::Applications)
                {
                    self.select_settings_field_at(0);
                }
            }
            InputKey::Right => {}
            InputKey::Char(' ')
                if self.to_settings_view_model().is_some_and(|model| {
                    model.cards.iter().flat_map(|card| &card.items).any(|item| {
                        item.field == model.selected_field
                            && item.kind == ui::SettingsControlKind::Stepper
                    })
                }) => {}
            _ if action == Some("open") || key.key == InputKey::Char(' ') => {
                self.activate_selected_setting(platform)
            }
            _ => {}
        }
        self.refresh_hit_map();
    }

    pub(in crate::session) fn handle_settings_pointer(
        &mut self,
        input: MouseInput,
        platform: &dyn Platform,
    ) {
        if self.handle_settings_form_event(InputEvent::Mouse(input), true) {
            self.refresh_hit_map();
            return;
        }
        if self.pages.settings.settings_state.is_none() {
            return;
        }
        if self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| state.number_editor.is_some())
            && input.scroll_direction().is_some()
        {
            return;
        }
        if let Some(direction) = input.scroll_direction() {
            if self.settings_update_state.confirmed_sha.is_some() {
                return;
            }
            let delta = match direction {
                ScrollDirection::Up => -3,
                ScrollDirection::Down => 3,
                ScrollDirection::Left | ScrollDirection::Right => return,
            };
            let Some(layout) = self.current_settings_layout() else {
                return;
            };
            let point = input.coordinates();
            if let Some(apps) = &layout.default_apps
                && rect_contains(apps.area, point)
            {
                self.handle_default_apps_event(InputEvent::Mouse(input), apps);
                return;
            }
            if let Some(picker) = &layout.picker {
                if rect_contains(picker.list, point) {
                    self.handle_touch_pages_pointer(input);
                }
                return;
            }
            if self.active_overlay_descriptor().is_none() {
                if let Some(graph) = layout.update_content.and_then(|content| content.graph)
                    && rect_contains(graph.rows, point)
                {
                    self.pages
                        .settings
                        .update_history
                        .scroll_to(graph.scrolled_offset(delta));
                    self.refresh_hit_map();
                    return;
                }
                if layout
                    .applications
                    .is_some_and(|apps| rect_contains(apps.list, point))
                {
                    self.select_settings_application_delta(delta.signum());
                    self.refresh_hit_map();
                    return;
                }
                if rect_contains(layout.category, point) {
                    self.select_settings_category_delta(delta.signum());
                    self.refresh_hit_map();
                    return;
                }
            }
            if let Some(state) = self.pages.settings.settings_state.as_mut() {
                state.scroll_offset = settings_scroll_offset(
                    layout.scroll_offset,
                    delta as i16,
                    layout.max_scroll_offset,
                );
            }
            self.refresh_hit_map();
            return;
        }
        let MouseInput {
            kind: ui::MouseEventKind::Down(PointerButton::Left),
            position: ui::Point { column, row },
            ..
        } = input
        else {
            return;
        };
        let coordinates = (column, row);
        let Some(model) = self.to_settings_view_model() else {
            return;
        };
        let layout = ui::settings_layout(self.touch_main(), &model);
        match ui::settings_hit_test(&layout, coordinates) {
            Some(ui::SettingsHitTarget::DefaultApps) => {
                if let Some(apps) = &layout.default_apps {
                    self.handle_default_apps_event(InputEvent::Mouse(input), apps);
                }
                return;
            }
            Some(ui::SettingsHitTarget::Application(application)) => {
                self.select_settings_application(application)
            }
            Some(ui::SettingsHitTarget::OverlayApply) => {
                self.handle_settings_key(&KeyInput::new(InputKey::Enter), platform)
            }
            Some(ui::SettingsHitTarget::OverlayCancel) => {
                self.handle_settings_key(&KeyInput::new(InputKey::Escape), platform)
            }
            Some(ui::SettingsHitTarget::AdjustField(_, _)) => {}
            Some(ui::SettingsHitTarget::SliderOption(field, _)) => {
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    state.focus = ui::SettingsFocus::Content;
                    state.selected_field = field;
                }
                self.notify_settings_selection();
            }
            Some(ui::SettingsHitTarget::UpdateConfirm) => self.begin_confirmed_update(),
            Some(ui::SettingsHitTarget::UpdateCancel) => self.cancel_update_confirmation(),
            Some(ui::SettingsHitTarget::UpdateCommit(sha)) => {
                if let Some(graph) = layout.update_content.and_then(|content| content.graph) {
                    self.select_update_commit(sha, graph.offset);
                }
            }
            Some(ui::SettingsHitTarget::Category(category)) => {
                self.select_settings_category(category);
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    state.focus = ui::SettingsFocus::Categories;
                }
            }
            Some(ui::SettingsHitTarget::Field(field)) => {
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    state.focus = ui::SettingsFocus::Content;
                    state.selected_field = field;
                }
                self.notify_settings_selection();
                self.activate_selected_setting(platform);
            }
            Some(ui::SettingsHitTarget::PickerSearch(edit)) => {
                if let Some(picker) = self
                    .pages
                    .settings
                    .settings_state
                    .as_mut()
                    .and_then(|state| state.picker.as_mut())
                {
                    picker
                        .editing
                        .handle_event(&mut picker.query, InputEvent::Mouse(input), edit);
                }
            }
            Some(ui::SettingsHitTarget::PickerOption(index)) => {
                if let Some(state) = self.pages.settings.settings_state.as_mut()
                    && let Some(picker) = state.picker.as_mut()
                {
                    picker.selected_index = index;
                }
                if !model.picker.is_some_and(|picker| {
                    matches!(
                        picker.kind,
                        ui::SettingsPickerKind::AutoAdmin | ui::SettingsPickerKind::ScreenTimeout
                    )
                }) {
                    self.apply_settings_picker_selection();
                }
            }
            Some(
                ui::SettingsHitTarget::NumberEditor
                | ui::SettingsHitTarget::ColorEditor
                | ui::SettingsHitTarget::WeatherLocationEditor
                | ui::SettingsHitTarget::TimeSyncServerEditor,
            )
            | None => {}
        }
        self.refresh_hit_map();
    }

    fn step_settings_focus(&mut self, backwards: bool) {
        let fields = self.settings_visible_fields();
        let Some(state) = self.pages.settings.settings_state.as_mut() else {
            return;
        };
        let index = match state.focus {
            ui::SettingsFocus::Categories => 0,
            ui::SettingsFocus::Content => {
                fields
                    .iter()
                    .position(|field| *field == state.selected_field)
                    .unwrap_or(0)
                    + 1
            }
        };
        let count = fields.len() + 1;
        let next = (index + if backwards { count - 1 } else { 1 }) % count;
        match next {
            0 => state.focus = ui::SettingsFocus::Categories,
            _ => self.select_settings_field_at(next - 1),
        }
    }

    pub(in crate::session) fn select_settings_category_delta(&mut self, delta: isize) {
        let Some(current) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .map(|state| state.category)
        else {
            return;
        };
        let index = ui::SettingsCategory::ALL
            .iter()
            .position(|category| *category == current)
            .unwrap_or(0) as isize;
        let count = ui::SettingsCategory::ALL.len() as isize;
        let next = (index + delta).rem_euclid(count) as usize;
        self.select_settings_category(ui::SettingsCategory::ALL[next]);
    }

    pub(in crate::session) fn select_settings_category(&mut self, category: ui::SettingsCategory) {
        let mut entering_update = false;
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            entering_update =
                category == ui::SettingsCategory::Update && state.category != category;
            state.category = category;
            state.scroll_offset = 0;
            state.animation_editor = None;
            state.number_editor = None;
            state.picker = None;
            state.color_editor = None;
            state.weather_location_editor = None;
            state.default_apps =
                (category == ui::SettingsCategory::DefaultApps).then(Default::default);
            state.time_sync_server_editor = None;
            state.time_sync_validation_request_id = None;
        }
        if let Some(&first) = self.settings_visible_fields().first()
            && let Some(state) = self.pages.settings.settings_state.as_mut()
        {
            state.selected_field = first;
        }
        self.notify_settings_selection();
        if category == ui::SettingsCategory::Update {
            if entering_update
                && !self.settings_update_state.busy
                && !self.settings_task_runtime.update_busy()
            {
                self.begin_update_check();
            }
        }
        if category == ui::SettingsCategory::RegionTime
            && self
                .pages
                .settings
                .settings_state
                .as_ref()
                .is_some_and(|state| state.system_time.snapshot.is_none())
        {
            self.refresh_system_time_settings();
        }
    }

    pub(in crate::session) fn select_settings_field_delta(&mut self, delta: isize) {
        let Some(state) = self.pages.settings.settings_state.as_ref() else {
            return;
        };
        let fields = self.settings_visible_fields();
        let index = fields
            .iter()
            .position(|field| *field == state.selected_field)
            .unwrap_or(0) as isize;
        let next = (index + delta).clamp(0, fields.len().saturating_sub(1) as isize) as usize;
        self.select_settings_field_at(next);
    }

    pub(in crate::session) fn select_settings_field_at(&mut self, index: usize) {
        let fields = self.settings_visible_fields();
        if fields.is_empty() {
            return;
        }
        let field = fields[index.min(fields.len() - 1)];
        {
            let Some(state) = self.pages.settings.settings_state.as_mut() else {
                return;
            };
            state.focus = ui::SettingsFocus::Content;
            state.selected_field = field;
            if let Some(page) = &mut state.default_apps {
                page.interaction.focus_search();
            }
        }
        if let Some(layout) = self.current_settings_layout()
            && let Some(state) = self.pages.settings.settings_state.as_mut()
        {
            state.scroll_offset = layout.reveal_selection();
        }
        self.notify_settings_selection();
        if field == ui::SettingsField::UpdateGitTree
            && let Some(graph) = self.current_update_graph()
        {
            self.pages
                .settings
                .update_history
                .follow_selection(graph.offset);
        }
    }

    fn settings_visible_fields(&self) -> Vec<ui::SettingsField> {
        self.to_settings_view_model()
            .map(|model| {
                let mut fields: Vec<_> = model
                    .cards
                    .into_iter()
                    .flat_map(|card| card.items)
                    .filter(|item| {
                        item.field != ui::SettingsField::UpdateMode
                            || item.kind != ui::SettingsControlKind::ReadOnly
                    })
                    .map(|item| item.field)
                    .collect();
                if model.selected_category == ui::SettingsCategory::Applications {
                    fields.insert(0, ui::SettingsField::ApplicationList);
                }
                if model.selected_category == ui::SettingsCategory::DefaultApps {
                    fields.push(ui::SettingsField::FileAssociations);
                }
                if let Some(update) = model.update {
                    if let ui::SettingsUpdatePanel::Source { history, .. } = update.panel
                        && history.rows.iter().any(|row| row.commit.is_some())
                    {
                        fields.push(ui::SettingsField::UpdateGitTree);
                    }
                    if update.action.is_some() {
                        fields.push(ui::SettingsField::StartUpdate);
                    }
                }
                fields
            })
            .unwrap_or_default()
    }

    pub(in crate::session) fn current_settings_layout(&self) -> Option<ui::SettingsLayout> {
        let model = self.to_settings_view_model()?;
        Some(ui::settings_layout(self.touch_main(), &model))
    }

    pub(in crate::session) fn current_update_graph(&self) -> Option<ui::SettingsUpdateGraphLayout> {
        self.current_settings_layout()?.update_content?.graph
    }

    pub(in crate::session) fn clamp_settings_scroll(&mut self) {
        if let Some(layout) = self.current_settings_layout()
            && let Some(state) = self.pages.settings.settings_state.as_mut()
        {
            state.scroll_offset = layout.scroll_offset;
            if let (Some(picker), Some(measured)) = (&mut state.picker, layout.picker) {
                picker.window_start = measured.selection_start();
            }
        }
    }

    pub(in crate::session) fn activate_selected_setting(&mut self, platform: &dyn Platform) {
        let Some(state) = self.pages.settings.settings_state.as_ref() else {
            return;
        };
        let field = state.selected_field;
        if state.category.is_system_device()
            && let Some(reason) = self.to_settings_view_model().and_then(|model| {
                model
                    .cards
                    .into_iter()
                    .flat_map(|card| card.items)
                    .find(|item| item.field == field && !item.enabled)
                    .and_then(|item| item.unavailable_reason)
            })
        {
            self.notify_status(reason);
            return;
        }
        if view::launch_locked(field) {
            self.notify_status(i18n::msg!("launch-locked"));
            return;
        }
        if self.open_settings_number(field) {
            return;
        }
        let app = self.pages.settings.model();
        if let Some(picker) = app.sections.picker(field) {
            self.open_settings_picker(picker);
            return;
        }
        match field {
            ui::SettingsField::Browser(field) => {
                self.handle_settings_event(tundra_sdk::settings::Event::Activate(field))
            }
            ui::SettingsField::OpenConfigFile => {
                if !self.can_change_global_settings() {
                    self.set_settings_error(i18n::msg!("settings-admin-required"));
                } else if let Some(storage) = &self.storage_manager {
                    let path = storage.layout().config_path.clone();
                    self.open_editor_path(path);
                } else {
                    self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
                }
            }
            ui::SettingsField::RefreshSystemTime => self.refresh_system_time_settings(),
            ui::SettingsField::AnimationAdvanced => self.open_settings_animation(),
            ui::SettingsField::TimeSyncServer => self.open_settings_time_sync_server(),
            ui::SettingsField::WeatherLocation => self.open_settings_weather_location(),
            ui::SettingsField::ResetAnimationSpeed => self.reset_settings_animation_speed(),
            ui::SettingsField::RestoreDefaults => self.request_settings_restore_defaults(),
            ui::SettingsField::ResetAllSettings => {
                self.request_settings_reset(SettingsReset::Settings)
            }
            ui::SettingsField::ResetUserData => {
                self.request_settings_reset(SettingsReset::UserData)
            }
            ui::SettingsField::UpdateMode => self.switch_update_mode(),
            ui::SettingsField::CheckUpdates => self.begin_update_check(),
            ui::SettingsField::StartUpdate => self.open_update_confirmation(),
            ui::SettingsField::ApplicationList
            | ui::SettingsField::BorderColor
            | ui::SettingsField::AccentColor
            | ui::SettingsField::BackgroundColor
            | ui::SettingsField::InstalledVersion
            | ui::SettingsField::RemoteVersion
            | ui::SettingsField::UpdateGitTree => {}
            _ => self.change_selected_setting(platform),
        }
    }

    fn change_selected_setting(&mut self, platform: &dyn Platform) {
        let field = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .unwrap()
            .selected_field;
        if field == ui::SettingsField::TimeSyncSource {
            self.change_time_sync_source(platform);
            return;
        }
        let Some(mut appearance) = self.app.active_appearance().cloned() else {
            return;
        };
        let current = match field {
            ui::SettingsField::ColorMode
                if self.terminal_capabilities.color != ui::ColorCapability::TrueColor =>
            {
                return;
            }
            ui::SettingsField::ColorMode => PreferenceValue::ColorMode(appearance.color_mode),
            ui::SettingsField::BorderShape => PreferenceValue::BorderShape(appearance.border_shape),
            ui::SettingsField::MotionPreference => {
                PreferenceValue::Motion(appearance.motion_preference)
            }
            _ => return self.save_global_setting(field),
        };
        let app = self.pages.settings.model();
        match app.sections.change(field, current) {
            Some(PreferenceValue::ColorMode(mode)) => appearance.color_mode = mode,
            Some(PreferenceValue::BorderShape(shape)) => appearance.border_shape = shape,
            Some(PreferenceValue::Motion(motion)) => appearance.motion_preference = motion,
            _ => return,
        }
        self.save_settings_appearance(appearance, settings_saved_field(field));
    }

    pub(in crate::session) fn save_global_setting(&mut self, field: ui::SettingsField) {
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
        let app = self.pages.settings.model();
        let sections = app.sections;
        let flag = match field {
            ui::SettingsField::AutomationEnabled => Some(&mut config.automation.enabled),
            ui::SettingsField::ShowExample => Some(&mut config.launcher.show_example),
            ui::SettingsField::TopBarHelp => Some(&mut config.top_bar.show_help),
            ui::SettingsField::TopBarTime => Some(&mut config.top_bar.show_time),
            ui::SettingsField::TopBarEsc => Some(&mut config.top_bar.show_esc),
            ui::SettingsField::CursorAcceleration => {
                Some(&mut config.editor.cursor_acceleration_enabled)
            }
            _ => None,
        };
        if let Some(flag) = flag {
            let Some(PreferenceValue::Flag(value)) =
                sections.change(field, PreferenceValue::Flag(*flag))
            else {
                return;
            };
            *flag = value;
        } else {
            let Some(PreferenceValue::Explorer(value)) =
                sections.change(field, PreferenceValue::Explorer(config.explorer))
            else {
                return;
            };
            config.explorer = value;
        }
        self.save_settings_global_config(config, field);
    }

    pub(super) fn save_settings_global_config(
        &mut self,
        mut config: storage::StorageConfig,
        field: ui::SettingsField,
    ) -> bool {
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return false;
        }
        let Some(storage) = self.storage_manager.clone() else {
            return false;
        };
        let cursor = cursor_preferences(&config.editor);
        store_cursor_preferences(&mut config.editor, cursor);
        config.system_status.normalize();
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
                        settings.picker = None;
                        settings.number_editor = None;
                    }
                }
                if same && field == ui::SettingsField::FileAssociations {
                    state.finish_association_save();
                }
                state.notify_status(settings_saved_field(field));
            }
            Err(error) => state.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            )),
        }) {
            return false;
        }
        if let Err(error) = self.save_settings_config_logged(&storage, &config) {
            self.set_settings_error(i18n::msg!(
                "settings-save-failed",
                reason = error.to_string()
            ));
            return false;
        }
        self.replace_storage_config(config);
        self.notify_status(settings_saved_field(field));
        true
    }

    pub(in crate::session) fn save_settings_appearance(
        &mut self,
        appearance: storage::AppearanceConfig,
        message: impl Into<i18n::LocalizedText>,
    ) -> bool {
        let editing = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| {
                state.picker.is_some()
                    || state.color_editor.is_some()
                    || state.number_editor.is_some()
                    || state.animation_editor.is_some()
            });
        let revision = if editing {
            self.pages.settings.profile_draft_revision
        } else {
            self.workspace_profile_revision()
        };
        self.save_settings_appearance_at_revision(appearance, message, revision)
    }

    fn save_settings_appearance_at_revision(
        &mut self,
        appearance: storage::AppearanceConfig,
        message: impl Into<i18n::LocalizedText>,
        revision: Option<u64>,
    ) -> bool {
        let message = message.into();
        let Some(storage) = self.storage_manager.clone() else {
            self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
            return false;
        };
        let Some(actor) = self.app.auth_session().cloned() else {
            self.set_settings_error(i18n::msg!("settings-login-required"));
            return false;
        };
        if crate::session_services::SessionServicesClient::current().is_some() {
            let draft = (
                self.pages.common.workspace_draft,
                self.pages.settings.settings_state.clone(),
            );
            let queued = (|| -> io::Result<()> {
                let revision = revision
                    .ok_or_else(|| io::Error::other(i18n::tr!("workspace-services-unavailable")))?;
                let patch = crate::session_services::SessionProfile {
                    appearance: Some(appearance.clone()),
                    dashboard: None,
                };
                let operation = workspace_protocol::ServiceOperation::WriteProfile {
                    revision,
                    profile: crate::session_services::SessionServicesClient::encode(&patch)?,
                };
                self.submit_workspace_write(operation, true, move |state, result| {
                    match result.and_then(|value| match value {
                        workspace_protocol::ServiceValue::Versioned { value, .. } => {
                            serde_json::from_value(value).map_err(io::Error::other)
                        }
                        workspace_protocol::ServiceValue::Empty => {
                            Err(io::ErrorKind::InvalidData.into())
                        }
                    }) {
                        Ok(profile) => {
                            state.apply_workspace_profile(profile);
                            let same = (
                                state.pages.common.workspace_draft,
                                state.pages.settings.settings_state.clone(),
                            ) == draft;
                            if let Some(settings) = state.pages.settings.settings_state.as_mut() {
                                if same {
                                    settings.picker = None;
                                    settings.color_editor = None;
                                    settings.number_editor = None;
                                    settings.animation_editor = None;
                                }
                            }
                            state.notify_status(message);
                        }
                        Err(error) => state.set_settings_error(i18n::msg!(
                            "settings-appearance-save-failed",
                            reason = error.to_string()
                        )),
                    }
                })
            })();
            if let Err(error) = queued {
                self.set_settings_error(i18n::msg!(
                    "settings-appearance-save-failed",
                    reason = error.to_string()
                ));
            }
            return false;
        }
        let saved = storage
            .update_profile(&actor.username, |profile| profile.appearance = appearance)
            .map(|profile| {
                self.app.dispatch_at(
                    crate::host_state::SessionCommand::SetActiveAppearance(Some(
                        profile.appearance,
                    )),
                    Instant::now(),
                );
            })
            .map_err(|error| error.to_string());
        match saved {
            Ok(()) => {
                self.notify_status(message);
                true
            }
            Err(error) => {
                self.set_settings_error(i18n::msg!(
                    "settings-appearance-save-failed",
                    reason = error
                ));
                false
            }
        }
    }

    pub(in crate::session) fn reset_settings_animation_speed(&mut self) {
        let Some(mut appearance) = self.app.active_appearance().cloned() else {
            return;
        };
        appearance.animation_speed_percent = storage::DEFAULT_ANIMATION_SPEED_PERCENT;
        appearance.animation_timings = storage::AnimationTimingsConfig::default();
        self.save_settings_appearance(
            appearance,
            settings_saved_field(ui::SettingsField::ResetAnimationSpeed),
        );
    }

    pub(in crate::session) fn refresh_asset_cache_for_theme(
        &mut self,
        theme_id: &str,
    ) -> Result<(), ui::AssetError> {
        let root = self.ascii_assets.store().root().to_path_buf();
        self.ascii_assets = ui::RuntimeAsciiAssets::load_with_root(&root, theme_id)?;
        Ok(())
    }

    pub(in crate::session) fn request_settings_restore_defaults(&mut self) {
        let Some((category, application)) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .map(|state| (state.category, state.application))
        else {
            return;
        };
        if category.is_system_device() {
            return;
        }
        let browser = category == ui::SettingsCategory::Applications
            && application == ui::SettingsApplication::Browser;
        let category_name = if category == ui::SettingsCategory::Applications {
            self.pages
                .settings
                .preferences()
                .iter()
                .find(|app| app.owner == application)
                .map(|app| app.label())
                .unwrap_or_default()
        } else {
            category.label()
        };
        if !browser
            && category != ui::SettingsCategory::Appearance
            && !self.can_change_global_settings()
        {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        if category == ui::SettingsCategory::Appearance {
            self.pages.settings.profile_draft_revision = self.workspace_profile_revision();
        }
        let notification = ShellNotification::modal(
            i18n::msg!("settings-restore-defaults"),
            i18n::msg!("settings-restore-confirmation", category = category_name),
            ui::NotificationTone::Warning,
            vec![
                ShellNotificationAction::new("restore", i18n::msg!("settings-restore"))
                    .with_shortcut(InputKey::Char('r'))
                    .with_follow_up(ShellCommand::SettingsRestoreDefaultsConfirmed),
                ShellNotificationAction::new("cancel", i18n::msg!("settings-cancel"))
                    .with_shortcut(InputKey::Escape)
                    .cancel(),
            ],
        )
        .with_key(SETTINGS_RESTORE_NOTIFICATION_KEY);
        self.notify_modal_with_options(notification);
    }

    pub(in crate::session) fn restore_settings_defaults(&mut self) {
        let Some((category, application)) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .map(|state| (state.category, state.application))
        else {
            return;
        };
        if category.is_system_device() {
            return;
        }
        if category == ui::SettingsCategory::Applications
            && application == ui::SettingsApplication::Browser
        {
            self.handle_settings_event(tundra_sdk::settings::Event::ResetBrowser);
            return;
        }
        if category == ui::SettingsCategory::Appearance {
            self.save_settings_appearance_at_revision(
                storage::AppearanceConfig {
                    icon_display_mode: self.default_icon_display_mode,
                    ..Default::default()
                },
                i18n::msg!("settings-saved-appearance-defaults"),
                self.pages.settings.profile_draft_revision,
            );
            return;
        }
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
        let defaults = storage::StorageConfig::default();
        match category {
            ui::SettingsCategory::RegionTime => {
                config.language = defaults.language;
                config.timezone = defaults.timezone;
                config.time_sync = defaults.time_sync;
                config.weather_location = defaults.weather_location;
            }
            ui::SettingsCategory::System => {
                config.screen_timeout_seconds = defaults.screen_timeout_seconds;
                config.top_bar = defaults.top_bar;
                config.system_status = defaults.system_status;
                config.auto_admin = defaults.auto_admin;
                config.automation = defaults.automation;
            }
            ui::SettingsCategory::Applications => match application {
                ui::SettingsApplication::FileExplorer => config.explorer = defaults.explorer,
                ui::SettingsApplication::Editor => {
                    config.editor = storage::EditorConfig {
                        explorer_open_extensions: config.editor.explorer_open_extensions,
                        explorer_open_extensions_version: config
                            .editor
                            .explorer_open_extensions_version,
                        ..defaults.editor
                    };
                }
                ui::SettingsApplication::CommandLine => config.command_line = defaults.command_line,
                ui::SettingsApplication::Browser => return,
            },
            ui::SettingsCategory::Appearance => unreachable!(),
            ui::SettingsCategory::Update
            | ui::SettingsCategory::DefaultApps
            | ui::SettingsCategory::Reset
            | ui::SettingsCategory::Sound
            | ui::SettingsCategory::Display
            | ui::SettingsCategory::Wifi
            | ui::SettingsCategory::Bluetooth => return,
        }
        let candidate = if category == ui::SettingsCategory::RegionTime {
            match self.prepare_language(&config.language) {
                Ok(candidate) => Some(candidate),
                Err(error) => {
                    self.report_language_failure(&error);
                    return;
                }
            }
        } else {
            None
        };
        if crate::session_services::SessionServicesClient::current().is_some() {
            self.defer_workspace_config(config, move |state, result| match result {
                Ok(config) => {
                    state.replace_storage_config(config);
                    if let Some((catalog, loaded)) = candidate {
                        state.publish_language(catalog, loaded);
                    }
                    let category_name = if category == ui::SettingsCategory::Applications {
                        format!("{application:?}")
                    } else {
                        format!("{category:?}")
                    };
                    state.notify_status(i18n::msg!(
                        "settings-restored-category",
                        category = category_name
                    ));
                }
                Err(error) => {
                    if let Some((_, loaded)) = candidate {
                        state.report_language_diagnostics(&loaded.diagnostics);
                    }
                    state.set_settings_error(i18n::msg!(
                        "settings-restore-failed",
                        reason = error.to_string()
                    ));
                }
            });
            return;
        }
        if let Err(error) = self.save_settings_config_logged(&storage, &config) {
            if candidate.is_some() {
                self.rollback_failed_language_config(&storage, &previous_config, &config);
            }
            if let Some((_, loaded)) = &candidate {
                self.repaired_resource_paths.clear();
                self.fallback_resource_paths.clear();
                self.report_language_diagnostics(&loaded.diagnostics);
            }
            self.set_settings_error(i18n::msg!(
                "settings-restore-failed",
                reason = error.to_string()
            ));
            return;
        }
        self.replace_storage_config(config);
        if let Some((catalog, loaded)) = candidate {
            self.publish_language(catalog, loaded);
        }
        let category_name = if category == ui::SettingsCategory::Applications {
            format!("{application:?}")
        } else {
            format!("{category:?}")
        };
        self.notify_status(i18n::msg!(
            "settings-restored-category",
            category = category_name
        ));
    }

    pub(in crate::session) fn set_settings_error(
        &mut self,
        message: impl Into<i18n::LocalizedText>,
    ) {
        self.notify_page_error(i18n::msg!("settings-status-error", reason = message.into()));
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/settings/update_tests.rs"]
mod update_tests;

use view::*;
