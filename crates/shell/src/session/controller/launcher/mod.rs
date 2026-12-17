mod edit;
mod grid;
mod input;
mod settings;
pub(in crate::session) mod tasks;
use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use tundra_sdk::{
    App as _,
    grid::{Effect, Event},
};
impl ShellSession {
    pub(in crate::session) fn current_launcher_entry(
        &self,
        id: &str,
    ) -> Option<&storage::LauncherEntryRecord> {
        self.app
            .storage_config()
            .launcher
            .entries
            .iter()
            .find(|entry| entry.id == id)
    }

    pub(in crate::session) fn sync_launcher_entries(
        &mut self,
        old_config: &storage::LauncherConfig,
    ) {
        let pages = self.pages.launcher.ids();
        if pages.is_empty() {
            return;
        }
        let config = self.app.storage_config().launcher.clone();
        let builtins = self.available_built_in_applications();
        let builtin_count = builtins.len();
        for page in pages {
            self.with_page_context(page, |state| {
                let Some(previous) = state.app.launcher_state() else {
                    return;
                };
                let selected = state
                    .pages
                    .launcher
                    .launcher_selected_index
                    .checked_sub(builtin_count)
                    .and_then(|index| previous.items.get(index));
                let mut next = LauncherState::from_config(&config);
                for item in &mut next.items {
                    if let Some(previous) = previous.items.iter().find(|old| {
                        old.record.id == item.record.id
                            && old.record.path == item.record.path
                            && old.record.executable_kind == item.record.executable_kind
                            && old.record.custom.is_some() == item.record.custom.is_some()
                    }) {
                        item.status = previous.status;
                    }
                }
                next.error = previous.error.clone();
                next.message = previous.message.clone();
                if let Some(selected) = selected {
                    let index = next
                        .items
                        .iter()
                        .position(|item| item.record.id == selected.record.id);
                    state.pages.launcher.launcher_selected_index = index.map_or_else(
                        || {
                            state
                                .pages
                                .launcher
                                .launcher_selected_index
                                .min((builtin_count + next.items.len()).saturating_sub(1))
                        },
                        |index| builtin_count + index,
                    );
                }
                if let Some(menu) = &state.pages.launcher.context_menu
                    && let Some(id) = &menu.id
                    && !next.items.iter().any(|item| &item.record.id == id)
                    && !builtins.iter().any(|application| application.id == id)
                {
                    state.pages.launcher.context_menu = None;
                }
                if old_config.order != config.order {
                    state.pages.launcher.order.clone_from(&config.order);
                }
                state.app.dispatch_at(
                    crate::host_state::SessionCommand::SetLauncherState(Some(next)),
                    Instant::now(),
                );
            });
        }
    }

    pub(in crate::session) fn launcher_controller(&self) -> LauncherController {
        LauncherController::new(
            PermissionService::new(self.debug_policy),
            crate::process_host::registry::plan_launch,
        )
    }

    pub(in crate::session) fn can_manage_launcher(&self) -> bool {
        PermissionService::new(self.debug_policy)
            .authorize(
                self.app.auth_session(),
                PermissionAction::ManageLauncher,
                None,
            )
            .allowed
    }

    pub(in crate::session) fn can_execute_command_line(&self) -> bool {
        PermissionService::new(self.debug_policy)
            .authorize(
                self.app.auth_session(),
                PermissionAction::ExecuteCommandLine,
                Some(launch_service::COMMAND_LINE_ID),
            )
            .allowed
    }

    pub(in crate::session) fn built_in_launcher_count(&self) -> usize {
        self.available_built_in_applications().len()
    }

    pub(in crate::session) fn available_built_in_applications(
        &self,
    ) -> Vec<launch_service::BuiltInApplicationDescriptor> {
        crate::process_host::registry::available(
            self.platform_kind,
            self.can_execute_command_line(),
        )
        .map(|app| app.descriptor)
        .collect()
    }

    pub(in crate::session) fn launcher_item_count(&self) -> usize {
        self.built_in_launcher_count()
            + self
                .app
                .launcher_state()
                .map(|state| state.items.len())
                .unwrap_or(0)
    }

    pub(in crate::session) fn selected_external_launcher_index(&self) -> Option<usize> {
        let model = self.to_launcher_view_model();
        let item = model.items.get(model.selected_index?)?;
        self.canonical_launcher_index(&item.id)?
            .checked_sub(self.built_in_launcher_count())
    }

    #[cfg(test)]
    pub(in crate::session) fn selected_built_in_launcher_application(
        &self,
    ) -> Option<launch_service::BuiltInApplicationDescriptor> {
        let model = self.to_launcher_view_model();
        let item = model.items.get(model.selected_index?)?;
        self.available_built_in_applications()
            .into_iter()
            .find(|application| application.id == item.id)
    }

    fn launcher_is_remote(&self) -> bool {
        !matches!(
            self.window_owner,
            WindowOwner::Local | WindowOwner::App(WindowApplication::Launcher)
        )
    }

    pub(in crate::session) fn open_launcher(&mut self, platform: &dyn Platform) {
        if self.is_strict_guest() || self.app.auth_session().is_none() {
            self.pages.common.error_message = Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-login-required-to-use-launcher"
            )));
            return;
        }
        if self.launcher_is_remote() {
            self.window_launches
                .push_back(WindowRequest::ShowLauncher { select: None });
            return;
        }
        if self.active_screen() == ShellScreen::Launcher {
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            self.pages.common.error_message = Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-storage-unavailable"
            )));
            return;
        };
        match self.launcher_controller().load(&storage) {
            Ok(state) => {
                self.enter_new_page(ShellScreen::Launcher);
                self.app.dispatch_at(
                    crate::host_state::SessionCommand::SetLauncherState(Some(state)),
                    Instant::now(),
                );
            }
            Err(error) => {
                self.pages.common.error_message = Some(error.localized().message.into());
                return;
            }
        }
        self.pages.launcher.app = None;
        self.pages.launcher.order = storage
            .load_config()
            .map(|c| c.launcher.order)
            .unwrap_or_default();
        self.load_launcher_shortcuts();
        self.notify_status(i18n::msg!("app-launcher-name"));
        self.load_launcher_view_preference();
        self.refresh_launcher(platform);
        self.pages.launcher.launcher_selected_index = self
            .pages
            .launcher
            .launcher_selected_index
            .min(self.launcher_item_count().saturating_sub(1));
        self.pages.launcher.launcher_pending_confirmation = None;
        self.pages.launcher.launcher_drag = None;
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_launcher(&mut self) {
        if self.active_screen() == ShellScreen::Launcher {
            let page = self.active_page_id();
            self.tasks.transfer_operations(page);
            self.request_page_close(page);
        }
    }

    pub(in crate::session) fn launcher_preference_key(&self) -> Option<String> {
        self.app
            .auth_session()
            .map(|session| format!("launcher.view.{}", session.user_id))
    }

    pub(in crate::session) fn load_launcher_view_preference(&mut self) {
        let Some(key) = self.launcher_preference_key() else {
            return;
        };
        let Some(storage) = self.storage_manager.as_ref() else {
            return;
        };
        if let Ok(state) = storage.load_state() {
            self.pages.launcher.launcher_view_mode =
                match state.values.get(&key).map(String::as_str) {
                    Some("details") => launch_service::LauncherViewMode::Details,
                    _ => launch_service::LauncherViewMode::LargeIcons,
                };
        }
    }

    pub(in crate::session) fn move_launcher_item(&mut self, delta: isize, platform: &dyn Platform) {
        if !self.launcher_icons_reorderable() {
            return;
        }
        let model = self.to_launcher_view_model();
        let Some(source) = model.selected_index else {
            return;
        };
        let destination = source
            .saturating_add_signed(delta)
            .min(model.items.len().saturating_sub(1));
        self.reorder_launcher_item(model.items[source].id.clone(), destination, platform);
    }

    fn reorder_launcher_item(&mut self, id: String, destination: usize, platform: &dyn Platform) {
        if let Some(Effect::SaveOrder(order)) =
            self.launcher_action(Event::Move { id, destination })
        {
            self.save_launcher_order(order, platform);
        }
    }

    fn save_launcher_order(&mut self, order: Vec<String>, platform: &dyn Platform) {
        self.apply_launcher_command(LauncherCommand::SetOrder(order.clone()), platform);
        if crate::session_services::SessionServicesClient::current().is_none()
            && self
                .app
                .launcher_state()
                .is_some_and(|state| state.error.is_none())
        {
            self.pages.launcher.order = order;
            self.sync_launcher_viewport();
        }
    }

    pub(in crate::session) fn toggle_launcher_organize(&mut self) {
        if !self.can_manage_launcher() {
            return;
        }
        self.launcher_action(Event::Organize(!self.pages.launcher.organizing()));
        self.pages.launcher.launcher_drag = None;
        self.interaction.button_capture = None;
        self.pages.common.table_sorts.remove("launcher");
        if self.pages.launcher.organizing() {
            self.pages.launcher.launcher_view_mode = launch_service::LauncherViewMode::LargeIcons;
            self.pages.launcher.search.set_focused(false);
        }
    }

    fn launcher_icons_reorderable(&self) -> bool {
        self.pages.launcher.launcher_view_mode == launch_service::LauncherViewMode::LargeIcons
            && self.launcher_grid().page().reorderable
    }

    pub(in crate::session) fn toggle_launcher_view(&mut self) {
        if self.pages.launcher.organizing() {
            return;
        }
        self.pages.launcher.launcher_drag = None;
        if matches!(
            self.scrollbar_drag,
            Some(ScrollbarDragState::Launcher { .. })
        ) {
            self.scrollbar_drag = None;
        }
        self.pages.launcher.launcher_view_mode = match self.pages.launcher.launcher_view_mode {
            launch_service::LauncherViewMode::LargeIcons => {
                launch_service::LauncherViewMode::Details
            }
            launch_service::LauncherViewMode::Details => {
                launch_service::LauncherViewMode::LargeIcons
            }
        };
        self.sync_launcher_viewport();
        let Some(key) = self.launcher_preference_key() else {
            return;
        };
        let Some(storage) = self.storage_manager.as_ref() else {
            return;
        };
        match storage.load_state() {
            Ok(mut state) => {
                state.values.insert(
                    key,
                    match self.pages.launcher.launcher_view_mode {
                        launch_service::LauncherViewMode::LargeIcons => "large_icons",
                        launch_service::LauncherViewMode::Details => "details",
                    }
                    .to_string(),
                );
                if let Err(error) = storage.save_state(&state) {
                    self.notify_page_error(i18n::LocalizedText::from(i18n::msg!(
                        "shell-could-not-save-launcher-view-error",
                        error = error.to_string()
                    )));
                }
            }
            Err(error) => self.notify_page_error(i18n::LocalizedText::from(i18n::msg!(
                "shell-could-not-load-launcher-view-error",
                error = error.to_string()
            ))),
        }
    }

    fn canonical_launcher_index(&self, id: &str) -> Option<usize> {
        self.available_built_in_applications()
            .iter()
            .position(|app| app.id == id)
            .or_else(|| {
                self.app
                    .launcher_state()?
                    .items
                    .iter()
                    .position(|item| item.record.id == id)
                    .map(|index| index + self.built_in_launcher_count())
            })
    }

    pub(in crate::session) fn selected_launcher_id(&self) -> Option<String> {
        let external_index = self.selected_external_launcher_index()?;
        self.app
            .launcher_state()?
            .items
            .get(external_index)
            .map(|item| item.record.id.clone())
    }

    pub(in crate::session) fn update_launcher_state(
        &mut self,
        update: impl FnOnce(&mut LauncherState),
    ) {
        let Some(mut state) = self.app.launcher_state().cloned() else {
            return;
        };
        update(&mut state);
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetLauncherState(Some(state)),
            Instant::now(),
        );
    }

    pub(in crate::session) fn select_launcher_index(&mut self, index: usize) {
        let grid = self.launcher_grid();
        if let Some(item) = grid.page().items.get(index) {
            self.launcher_action(Event::Select(item.id.clone()));
        }
        self.sync_launcher_viewport();
    }

    pub(in crate::session) fn select_launcher_delta(&mut self, delta: isize) {
        let len = self.to_launcher_view_model().items.len();
        if len == 0 {
            return;
        }
        let index = self
            .to_launcher_view_model()
            .selected_index
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(len - 1);
        self.select_launcher_index(index);
        self.sync_launcher_viewport();
    }

    pub(in crate::session) fn select_launcher_row(&mut self, delta: isize) {
        let Some(layout) = self.launcher_content_layout() else {
            return;
        };
        let model = self.to_launcher_view_model();
        let Some(index) = model.selected_index else {
            return;
        };
        let row = index / layout.columns;
        let last_row = model.items.len().saturating_sub(1) / layout.columns;
        if (delta < 0 && row == 0) || (delta > 0 && row == last_row) {
            return;
        }
        self.select_launcher_delta(delta * layout.columns as isize);
    }

    pub(in crate::session) fn select_launcher_last(&mut self) {
        let last = self.to_launcher_view_model().items.len().saturating_sub(1);
        self.select_launcher_index(last);
    }

    pub(in crate::session) fn apply_launcher_command(
        &mut self,
        command: LauncherCommand,
        platform: &dyn Platform,
    ) {
        self.apply_launcher_command_with_session(command, platform, false);
    }

    fn apply_launcher_command_with_session(
        &mut self,
        command: LauncherCommand,
        platform: &dyn Platform,
        new_session: bool,
    ) {
        let Some(storage) = self.storage_manager.clone() else {
            self.pages.common.error_message = Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-storage-unavailable"
            )));
            return;
        };
        if self.window_owner == WindowOwner::Shell
            && let LauncherCommand::RequestLaunch(id) | LauncherCommand::ConfirmLaunch(id) =
                &command
        {
            let confirmed = matches!(command, LauncherCommand::ConfirmLaunch(_));
            let id = id.clone();
            if crate::session_services::SessionServicesClient::current().is_some() {
                // Another host can save a command and open it before the next snapshot.
                if let Err(error) = self.read_launch_config(move |state, config| {
                    state.resolve_saved_launch(
                        id,
                        confirmed,
                        new_session,
                        &config,
                        platform::native_platform().as_ref(),
                    );
                }) {
                    self.notify_page_error(error.to_string());
                }
            } else {
                match storage.load_config() {
                    Ok(config) => {
                        self.resolve_saved_launch(id, confirmed, new_session, &config, platform)
                    }
                    Err(error) => self.notify_page_error(
                        launch_service::LauncherError::from(error)
                            .localized()
                            .message,
                    ),
                }
            }
            return;
        }
        if self.app.launcher_state().is_none() {
            match self.launcher_controller().load(&storage) {
                Ok(state) => {
                    self.app.dispatch_at(
                        crate::host_state::SessionCommand::SetLauncherState(Some(state)),
                        Instant::now(),
                    );
                }
                Err(error) => {
                    self.pages.common.error_message = Some(error.localized().message.into());
                    return;
                }
            }
        }
        let launcher_id = match &command {
            LauncherCommand::RequestLaunch(id) | LauncherCommand::ConfirmLaunch(id) => {
                Some(id.clone())
            }
            _ => None,
        };
        if crate::session_services::SessionServicesClient::current().is_some()
            && !matches!(
                command,
                LauncherCommand::RequestLaunch(_)
                    | LauncherCommand::ConfirmLaunch(_)
                    | LauncherCommand::Refresh
            )
        {
            let mut launcher = self.app.launcher_state().cloned().expect("launcher loaded");
            let controller = self.launcher_controller();
            let auth = self.app.auth_session().cloned();
            let draft = self.pages.common.workspace_draft;
            let entry_editor = self.pages.launcher.entry_editor.clone();
            let run_settings = self.pages.launcher.launcher_run_settings.clone();
            let command_kind = command.clone();
            if let Err(error) = self.submit_workspace_job(
                move || {
                    let platform = platform::native_platform();
                    let effect = controller.apply(
                        &mut launcher,
                        command,
                        auth.as_ref(),
                        platform.as_ref(),
                        &storage,
                    );
                    (launcher, effect, storage.load_config())
                },
                |(launcher, _, _)| launcher.error.is_none(),
                move |state, (launcher, effect, config)| {
                    let error = launcher.error.clone();
                    state.app.dispatch_at(
                        crate::host_state::SessionCommand::SetLauncherState(Some(launcher)),
                        Instant::now(),
                    );
                    if let Ok(config) = config {
                        state.replace_storage_config(config);
                    }
                    if state.pages.common.workspace_draft == draft
                        && state.pages.launcher.entry_editor == entry_editor
                    {
                        if let Some(editor) = state.pages.launcher.entry_editor.as_mut() {
                            editor.error = error.as_ref().map(i18n::LocalizedText::render_current);
                        }
                        if error.is_none() {
                            state.pages.launcher.entry_editor = None;
                        }
                    }
                    if state.pages.common.workspace_draft == draft
                        && state.pages.launcher.launcher_run_settings == run_settings
                    {
                        if let Some(form) = state.pages.launcher.launcher_run_settings.as_mut() {
                            form.error = error.clone();
                        }
                        if error.is_none() {
                            state.pages.launcher.launcher_run_settings = None;
                        }
                    }
                    if error.is_none() {
                        if let LauncherCommand::SetOrder(order) = &command_kind {
                            state.pages.launcher.order.clone_from(order);
                        }
                        if let LauncherCommand::EditEntry {
                            edit: launch_service::LauncherEntryEdit::WaitForEnter(wait),
                            ..
                        } = command_kind
                            && let Some(menu) = state.pages.launcher.context_menu.as_mut()
                        {
                            menu.menu.wait_for_enter = Some(wait);
                        }
                    }
                    let platform = platform::native_platform();
                    state.finish_launcher_effect(
                        effect,
                        launcher_id,
                        new_session,
                        platform.as_ref(),
                    );
                    state.sync_launcher_viewport();
                },
            ) {
                self.notify_page_error(error.to_string());
            }
            return;
        }
        let editing = matches!(command, LauncherCommand::EditEntry { .. });
        let controller = self.launcher_controller();
        let (_, effect) =
            self.app
                .dispatch_launcher_at(&controller, command, platform, &storage, Instant::now());
        if editing
            && self
                .app
                .launcher_state()
                .is_some_and(|state| state.error.is_none())
            && let Ok(config) = storage.load_config()
        {
            self.replace_storage_config(config);
        }
        self.finish_launcher_effect(effect, launcher_id, new_session, platform);
    }

    pub(in crate::session) fn resolve_saved_launch(
        &mut self,
        id: String,
        confirmed: bool,
        new_session: bool,
        config: &storage::StorageConfig,
        platform: &dyn Platform,
    ) {
        match self.launcher_controller().resolve_launch(
            None,
            &id,
            self.auth_session(),
            platform,
            config,
            confirmed,
        ) {
            Ok(LauncherEffect::None) => {
                self.notify_page_error(i18n::msg!("app-launcher-not-approved"))
            }
            Ok(effect) => self.finish_launcher_effect(effect, Some(id), new_session, platform),
            Err(error) => self.notify_page_error(error.localized().message),
        }
    }

    fn notify_launcher_result(&mut self) {
        let Some(launcher) = self.app.launcher_state() else {
            return;
        };
        if let Some(error) = launcher.error.clone() {
            if self.pages.launcher.entry_editor.is_none()
                && self.pages.launcher.launcher_run_settings.is_none()
            {
                self.notify_page_error(error);
            }
        } else if let Some(message) = launcher.message.clone() {
            if self.active_screen() == ShellScreen::Launcher {
                self.notify_status(message);
            } else {
                self.notify_toast(message);
            }
        }
    }

    fn finish_launcher_effect(
        &mut self,
        effect: LauncherEffect,
        launcher_id: Option<String>,
        new_session: bool,
        platform: &dyn Platform,
    ) {
        match effect {
            LauncherEffect::None => self.notify_launcher_result(),
            LauncherEffect::OpenTerminalRequested {
                path,
                args,
                directory,
                wait_for_enter,
            } => {
                self.open_terminal_page(
                    directory,
                    Some(ExternalTerminalLaunch {
                        program: path,
                        args,
                        wait_for_enter,
                    }),
                    launcher_id,
                    new_session,
                );
            }
            LauncherEffect::OpenRequested { path, kind } => {
                if new_session {
                    return;
                }
                let mut started = runtime_log::RuntimeLogEvent::new(
                    self.operation_log_context("ux.launcher", "launch_application"),
                    runtime_log::LogLevel::Info,
                    runtime_log::LogPhase::Started,
                    "Launching application",
                );
                started.source_path = Some(path.clone());
                let context = started.context.clone();
                record_shell_runtime_event(started);
                let result = platform.launch_approved(&path, kind);
                let mut completed = runtime_log::RuntimeLogEvent::new(
                    context,
                    if result.is_ok() {
                        runtime_log::LogLevel::Info
                    } else {
                        runtime_log::LogLevel::Error
                    },
                    if result.is_ok() {
                        runtime_log::LogPhase::Succeeded
                    } else {
                        runtime_log::LogPhase::Failed
                    },
                    "Application launch result",
                );
                completed.source_path = Some(path.clone());
                if let Err(error) = &result {
                    completed.error_code = Some("UX_LAUNCH_FAILED".into());
                    completed.os_error_code = error.raw_os_error().map(i64::from);
                    watchdog::capture_error(&mut completed, error);
                }
                record_shell_runtime_event(completed);
                match result {
                    Ok(()) => self.notify_status(i18n::msg!(
                        "shell-opened-arg1",
                        arg1 = path.display().to_string()
                    )),
                    Err(error) => self.notify_page_error(error.to_string()),
                }
            }
            LauncherEffect::ConfirmationRequired { id, path, .. }
                if self.active_screen() != ShellScreen::Launcher =>
            {
                self.confirm_saved_app_launch(id, path, new_session);
            }
            LauncherEffect::ConfirmationRequired { id, path, kind } => {
                self.pages.launcher.launcher_confirm_selected = true;
                self.pages.launcher.launcher_pending_confirmation =
                    Some(LauncherPendingConfirmation::Launch {
                        id,
                        path,
                        kind,
                        new_session,
                    });
            }
            LauncherEffect::Added(results) => {
                let added_ids = results
                    .iter()
                    .filter_map(|result| match &result.outcome {
                        LauncherAddOutcome::Added { id } => Some(id.clone()),
                        LauncherAddOutcome::Duplicate | LauncherAddOutcome::Rejected { .. } => None,
                    })
                    .collect::<Vec<_>>();
                if let Some(id) = added_ids.last()
                    && let Some(index) = self
                        .app
                        .launcher_state()
                        .and_then(|state| state.items.iter().position(|item| &item.record.id == id))
                {
                    self.pages.launcher.launcher_selected_index =
                        index.saturating_add(self.built_in_launcher_count());
                }
                let rejected = results.len().saturating_sub(added_ids.len());
                self.notify_status(i18n::msg!(
                    "shell-added-arg1-item-s-arg2",
                    arg1 = added_ids.len(),
                    arg2 = if rejected > 0 {
                        i18n::LocalizedText::from(i18n::msg!(
                            "shell-rejected-skipped",
                            rejected = rejected
                        ))
                    } else {
                        i18n::LocalizedText::from("")
                    }
                ));
            }
        }
    }

    pub(in crate::session) fn refresh_launcher(&mut self, platform: &dyn Platform) {
        if self.pages.launcher.launcher_refresh_request.is_some() {
            self.notify_status(i18n::msg!("shell-launcher-refresh-already-in-progress"));
            return;
        }
        if let Some(runtime) = self.launcher_task_runtime.as_ref() {
            let entries = self
                .app
                .launcher_state()
                .map(|state| {
                    state
                        .items
                        .iter()
                        .map(|item| item.record.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            match runtime.submit(entries) {
                Ok(request_id) => {
                    let control = runtime.task_control(request_id);
                    self.register_page_task(
                        TaskDomain::Launcher,
                        request_id,
                        TaskClass::Query,
                        control,
                    );
                    self.pages.launcher.launcher_refresh_request = Some(request_id);
                    self.notify_status(i18n::msg!("shell-checking-launcher-items"));
                    self.update_launcher_state(|state| {
                        state.error = None;
                        state.message = None;
                        for item in &mut state.items {
                            item.status = launch_service::pending_status(&item.record);
                        }
                    });
                }
                Err(error) => self.notify_page_error(error),
            }
            return;
        }
        self.apply_launcher_command(LauncherCommand::Refresh, platform);
    }

    pub(in crate::session) fn request_launcher_launch(&mut self, platform: &dyn Platform) {
        self.open_selected_launcher_item(platform, false);
    }

    fn open_selected_launcher_item(&mut self, platform: &dyn Platform, new_session: bool) {
        let grid = self.launcher_grid();
        let Some(id) = grid.page().selected.map(str::to_owned) else {
            return;
        };
        let Some(Effect::Open { id, new_session }) =
            self.launcher_action(Event::Open { id, new_session })
        else {
            return;
        };
        if grid.page().item(&id).is_some_and(|item| item.builtin) {
            self.open_built_in_application(&id, platform, new_session);
        } else {
            self.launch_saved_application(id, platform, new_session);
        }
    }

    pub(in crate::session) fn open_built_in_application(
        &mut self,
        id: &str,
        platform: &dyn Platform,
        new_session: bool,
    ) {
        let launch = if id == "builtin.tasks" {
            Some(WindowLaunch::Management(self.tasks_query()))
        } else {
            WindowLaunch::for_builtin(id)
        };
        if let Some(launch) = launch
            && !self.route_window_request(launch.clone(), new_session)
        {
            launch.activate(self, platform);
        }
    }

    pub(in crate::session) fn launch_saved_application(
        &mut self,
        id: String,
        platform: &dyn Platform,
        new_session: bool,
    ) {
        if !new_session
            && (matches!(
                self.window_owner,
                WindowOwner::App(WindowApplication::Home | WindowApplication::Launcher)
            ) || self.window_owner == WindowOwner::Shell
                && self.can_execute_command_line()
                && self
                    .current_launcher_entry(&id)
                    .is_some_and(|entry| entry.custom.is_some() || entry.terminal.is_some()))
        {
            self.window_launches
                .push_back(WindowRequest::LauncherEntry { id });
        } else {
            self.apply_launcher_command_with_session(
                LauncherCommand::RequestLaunch(id),
                platform,
                new_session,
            );
        }
    }

    pub(in crate::session) fn request_launcher_remove(&mut self) {
        if !self.pages.launcher.organizing() {
            return;
        }
        if let Some(id) = self.selected_launcher_id() {
            self.confirm_launcher_remove_entry(&id);
        }
    }

    fn confirm_launcher_remove_entry(&mut self, id: &str) {
        if !self.can_manage_launcher() {
            self.notify_page_error(i18n::msg!(
                "shell-only-administrators-can-manage-launcher-items"
            ));
            return;
        }
        let Some(Effect::ConfirmRemove { id, name }) =
            self.launcher_action(Event::Remove(id.to_owned()))
        else {
            return;
        };
        self.pages.launcher.launcher_pending_confirmation =
            Some(LauncherPendingConfirmation::Remove {
                ids: vec![id],
                label: name,
            });
        self.pages.launcher.launcher_confirm_selected = true;
    }

    pub(in crate::session) fn confirm_launcher_action(&mut self, platform: &dyn Platform) {
        let Some(pending) = self.pages.launcher.launcher_pending_confirmation.take() else {
            return;
        };
        match pending {
            LauncherPendingConfirmation::Launch {
                id, new_session, ..
            } => self.apply_launcher_command_with_session(
                LauncherCommand::ConfirmLaunch(id),
                platform,
                new_session,
            ),
            LauncherPendingConfirmation::Remove { ids, .. } => {
                self.apply_launcher_command(LauncherCommand::Remove(ids), platform)
            }
        }
    }

    pub(in crate::session) fn add_selected_explorer_to_launcher(
        &mut self,
        platform: &dyn Platform,
    ) {
        let paths = self
            .app
            .explorer_state()
            .map(ExplorerState::effective_selected_paths)
            .unwrap_or_default();
        if paths.is_empty() {
            return;
        }
        self.close_explorer_popup();
        self.apply_launcher_command(LauncherCommand::AddPaths(paths), platform);
    }

    pub(in crate::session) fn open_launcher_for_path(
        &mut self,
        path: std::path::PathBuf,
        platform: &dyn Platform,
    ) {
        if self.launcher_is_remote() {
            self.window_launches.push_back(WindowRequest::ShowLauncher {
                select: Some(path.into_os_string()),
            });
            return;
        }
        self.open_launcher(platform);
        if self.active_screen() != ShellScreen::Launcher {
            return;
        }
        if let Some(Effect::Invalid(error)) = self.launcher_action(Event::Locate {
            path,
            case_insensitive: cfg!(windows),
        }) {
            self.notify_page_error(error);
        } else {
            self.sync_launcher_viewport();
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn activate_launcher_at(
        &mut self,
        coordinates: CellPosition,
        platform: &dyn Platform,
    ) {
        self.pages.launcher.launcher_drag = None;
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return;
        };
        let model = self.to_launcher_view_model();
        match ui::launcher_layout(main, &model).hit_test(coordinates.0, coordinates.1) {
            Some(ui::LauncherHitTarget::Search) => {
                self.handle_launcher_search_input(
                    InputEvent::mouse_down(PointerButton::Left, coordinates),
                    platform,
                );
            }
            Some(ui::LauncherHitTarget::Item(index)) => {
                self.pages.launcher.search.set_focused(false);
                self.select_launcher_index(index);
                let organizing = self.pages.launcher.organizing();
                if let Some(capture) = &mut self.interaction.button_capture {
                    capture.activate_on_release = !organizing;
                }
                if let Some(item) = model
                    .items
                    .get(index)
                    .filter(|item| item.capabilities.reorderable)
                {
                    self.pages.launcher.launcher_drag = Some(LauncherDragState {
                        item_id: item.id.clone(),
                        target: None,
                    });
                }
            }
            Some(ui::LauncherHitTarget::Toolbar(action)) => {
                self.activate_launcher_toolbar(action, platform)
            }
            Some(ui::LauncherHitTarget::EmptyContent) => {
                self.pages.launcher.search.set_focused(false)
            }
            Some(ui::LauncherHitTarget::EmptyOpenExplorer) => self.open_explorer(platform),
            Some(ui::LauncherHitTarget::Confirm) => self.confirm_launcher_action(platform),
            Some(ui::LauncherHitTarget::Cancel) => {
                self.pages.launcher.launcher_pending_confirmation = None
            }
            Some(ui::LauncherHitTarget::SettingsField(index)) => {
                self.activate_launcher_run_setting(index, platform)
            }
            Some(ui::LauncherHitTarget::SettingsSave) => self.save_launcher_run_settings(platform),
            Some(ui::LauncherHitTarget::SettingsCancel) => {
                self.pages.launcher.launcher_run_settings = None
            }
            _ => {}
        }
    }

    fn activate_launcher_toolbar(
        &mut self,
        action: ui::LauncherToolbarAction,
        platform: &dyn Platform,
    ) {
        self.pages.launcher.search.set_focused(false);
        match action {
            ui::LauncherToolbarAction::Organize => self.toggle_launcher_organize(),
            ui::LauncherToolbarAction::Add => self.open_launcher_add(),
            ui::LauncherToolbarAction::Open => self.request_launcher_launch(platform),
            ui::LauncherToolbarAction::Remove => self.request_launcher_remove(),
            ui::LauncherToolbarAction::Refresh => self.refresh_launcher(platform),
            ui::LauncherToolbarAction::ToggleView => self.toggle_launcher_view(),
            ui::LauncherToolbarAction::RunSettings => self.open_launcher_run_settings(),
        }
    }

    pub(in crate::session) fn launcher_content_layout(&self) -> Option<ui::LauncherLayout> {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return None;
        };
        Some(ui::launcher_layout(main, &self.to_launcher_view_model()))
    }

    pub(in crate::session) fn page_launcher(&mut self, delta: isize) {
        let Some(layout) = self.launcher_content_layout() else {
            return;
        };
        if delta == 0 || layout.visible_capacity == 0 {
            return;
        }
        let max_start = layout
            .scroll_content_len
            .saturating_sub(layout.visible_capacity);
        let start = layout
            .visible_start
            .saturating_add_signed(delta * layout.visible_capacity as isize)
            .min(max_start);
        self.pages.launcher.launcher_viewport_offset = start;
        self.select_launcher_index(
            start.min(self.to_launcher_view_model().items.len().saturating_sub(1)),
        );
    }

    fn sync_launcher_viewport(&mut self) {
        if let Some(layout) = self.launcher_content_layout() {
            self.pages.launcher.launcher_viewport_offset = layout.visible_start;
        }
    }

    pub(in crate::session) fn handle_launcher_pointer_scrollbar(
        &mut self,
        mouse: &MouseInput,
    ) -> bool {
        if self.active_screen() != ShellScreen::Launcher
            || self.pages.launcher.launcher_pending_confirmation.is_some()
        {
            if matches!(
                self.scrollbar_drag,
                Some(ScrollbarDragState::Launcher { .. })
            ) {
                self.scrollbar_drag = None;
            }
            return false;
        }
        match mouse.kind {
            ui::MouseEventKind::Down(PointerButton::Left) => {
                let Some(layout) = self.launcher_content_layout() else {
                    return false;
                };
                let Some(track) = layout.scrollbar else {
                    return false;
                };
                if !ScrollbarOrientation::VerticalRight.hit_test(track, mouse.coordinates()) {
                    return false;
                }
                let (start, height) = ui::components::Scrollbar::new(
                    layout.scroll_content_len,
                    layout.visible_capacity,
                    layout.visible_start,
                )
                .thumb_range(track);
                let thumb = Rect::new(track.x, track.y.saturating_add(start), track.width, height);
                let grab_offset =
                    if ScrollbarOrientation::VerticalRight.hit_test(thumb, mouse.coordinates()) {
                        mouse.coordinates().1.saturating_sub(thumb.y)
                    } else {
                        height / 2
                    };
                self.scrollbar_drag = Some(ScrollbarDragState::Launcher { grab_offset });
                self.pages.launcher.launcher_drag = None;
                self.interaction.button_capture = None;
                self.drag_tracker = None;
                self.drag_launcher_scrollbar(mouse.coordinates(), grab_offset);
                true
            }
            ui::MouseEventKind::Drag(PointerButton::Left)
            | ui::MouseEventKind::Up(PointerButton::Left) => {
                let Some(ScrollbarDragState::Launcher { grab_offset }) = self.scrollbar_drag else {
                    return false;
                };
                self.drag_launcher_scrollbar(mouse.coordinates(), grab_offset);
                if matches!(mouse.kind, ui::MouseEventKind::Up(_)) {
                    self.scrollbar_drag = None;
                }
                true
            }
            _ => false,
        }
    }

    fn drag_launcher_scrollbar(&mut self, coordinates: CellPosition, grab_offset: u16) {
        let Some(layout) = self.launcher_content_layout() else {
            return;
        };
        let Some(track) = layout.scrollbar else {
            self.scrollbar_drag = None;
            return;
        };
        let (_, height) = ui::components::Scrollbar::new(
            layout.scroll_content_len,
            layout.visible_capacity,
            layout.visible_start,
        )
        .thumb_range(track);
        let requested = scrollbar_window_start(
            coordinates.1,
            grab_offset,
            track.y,
            track.height,
            height,
            layout.scroll_content_len,
            layout.visible_capacity,
        );
        self.pages.launcher.launcher_viewport_offset = requested / layout.columns * layout.columns;
        let count = self.to_launcher_view_model().items.len();
        if count > 0 {
            let last = self
                .pages
                .launcher
                .launcher_viewport_offset
                .saturating_add(layout.visible_capacity)
                .saturating_sub(1)
                .min(count - 1);
            let index = self
                .to_launcher_view_model()
                .selected_index
                .unwrap_or(0)
                .clamp(self.pages.launcher.launcher_viewport_offset.min(last), last);
            self.select_launcher_index(index);
        }
    }

    pub(in crate::session) fn update_launcher_drag(&mut self, coordinates: CellPosition) {
        if !self.launcher_icons_reorderable() {
            self.pages.launcher.launcher_drag = None;
            return;
        }
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            self.pages.launcher.launcher_drag = None;
            return;
        };
        let model = self.to_launcher_view_model();
        let target =
            ui::launcher_layout(main, &model).large_icon_drop_target(coordinates.0, coordinates.1);
        if let Some(drag) = self.pages.launcher.launcher_drag.as_mut() {
            drag.target = target;
        }
    }

    pub(in crate::session) fn drop_launcher_drag(
        &mut self,
        coordinates: CellPosition,
        platform: &dyn Platform,
    ) {
        let Some(drag) = self.pages.launcher.launcher_drag.take() else {
            return;
        };
        if drag.target.is_none() {
            return;
        }
        if !self.launcher_icons_reorderable() {
            return;
        }
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return;
        };
        let model = self.to_launcher_view_model();
        let Some(target) =
            ui::launcher_layout(main, &model).large_icon_drop_target(coordinates.0, coordinates.1)
        else {
            return;
        };
        let Some(source) = model.items.iter().position(|item| item.id == drag.item_id) else {
            return;
        };
        self.reorder_launcher_item(drag.item_id, target.destination(source), platform);
    }

    pub fn to_launcher_view_model(&self) -> ui::LauncherViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let grid = self.launcher_grid();
        let mut model = ui::LauncherViewModel::from_grid(
            grid.page(),
            self.pages.launcher.launcher_view_mode,
            self.ascii_assets.clone(),
        );
        model.search = self.pages.launcher.search.clone();
        model.sort = self.pages.common.table_sorts.get("launcher").copied();
        model.run_settings = self.launcher_run_settings_form();
        model.context_menu = self
            .pages
            .launcher
            .context_menu
            .as_ref()
            .map(|state| state.menu.clone());
        model.entry_editor = self.pages.launcher.entry_editor.clone();
        model.viewport_offset = self.pages.launcher.launcher_viewport_offset;
        model.drop_target = self
            .pages
            .launcher
            .launcher_drag
            .as_ref()
            .and_then(|drag| drag.target);
        model.confirmation = self
            .pages
            .launcher
            .launcher_pending_confirmation
            .as_ref()
            .map(|pending| match pending {
                LauncherPendingConfirmation::Launch { path, kind, .. } => {
                    ui::LauncherConfirmationViewModel {
                        kind: ui::LauncherConfirmationKind::Launch,
                        title: i18n::tr!("shell-confirm-launch"),
                        message: i18n::tr!(
                            "shell-open-arg1-kind-with-the-system-default-handler",
                            arg1 = path.display().to_string(),
                            kind = format!("{:?}", kind)
                        ),
                        confirm_label: i18n::tr!("shell-launch"),
                        cancel_label: i18n::tr!("shell-cancel"),
                        confirm_selected: self.pages.launcher.launcher_confirm_selected,
                    }
                }
                LauncherPendingConfirmation::Remove { label, .. } => {
                    ui::LauncherConfirmationViewModel {
                        kind: ui::LauncherConfirmationKind::Remove,
                        title: i18n::tr!("app-launcher-remove-title"),
                        message: i18n::tr!("app-launcher-remove-message", name = label),
                        confirm_label: grid.page().remove.render_current(),
                        cancel_label: i18n::tr!("shell-cancel"),
                        confirm_selected: self.pages.launcher.launcher_confirm_selected,
                    }
                }
            });
        model
    }
}
