use crate::process_host::registry::SETTINGS_UPDATE;
use crate::session::*;

impl ShellSession {
    pub(super) fn select_update_commit(&mut self, sha: String, offset: usize) {
        let Some(state) = self.ui.pages.settings.settings_state.as_mut() else {
            return;
        };
        if (SETTINGS_UPDATE.select_build)(&mut self.ui.settings_update_state, sha) {
            state.focus = ui::SettingsFocus::Content;
            state.selected_field = ui::SettingsField::UpdateGitTree;
            self.pages.settings.update_history.follow_selection(offset);
        }
    }

    pub(in crate::session) fn cancel_update(&mut self) {
        self.update_restart_requested = false;
        match self.settings_task_runtime.cancel_update() {
            Ok(true) => {
                // The worker remains registered until its processes and private files are gone.
                self.update_apply_manifest = None;
                (SETTINGS_UPDATE.cancelling)(&mut self.settings_update_state);
                self.notify_update_status();
            }
            Ok(false) => {}
            Err(error) => {
                self.update_apply_manifest = None;
                // A durable cancellation can fail to start cleanup. In that case
                // the runtime has already released its record and sends no event.
                if self.settings_task_runtime.active_update_id().is_none()
                    && let Some(request) = self.settings_update_request.take()
                {
                    self.tasks.complete(TaskDomain::Update, request);
                }
                self.set_update_error(error);
            }
        }
    }

    pub(in crate::session) fn switch_update_mode(&mut self) {
        if !cfg!(target_os = "linux")
            || !self.can_change_global_settings()
            || self.settings_update_state.busy
            || self.settings_task_runtime.update_busy()
        {
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            self.set_update_error(i18n::msg!("settings-storage-unavailable"));
            return;
        };
        let result = (|| {
            let mut config = storage.load_config()?;
            config.linux_update_mode = (SETTINGS_UPDATE.next_mode)(config.linux_update_mode);
            if self.defer_workspace_config(config.clone(), |state, result| match result {
                Ok(config) => {
                    state.settings_update_state =
                        (SETTINGS_UPDATE.new_state)(config.linux_update_mode);
                    state.replace_storage_config(config);
                    state.begin_update_check();
                }
                Err(error) => state.set_update_error(error.to_string()),
            }) {
                return Ok(None);
            }
            self.save_settings_config_logged(&storage, &config)?;
            Ok::<_, storage::StorageError>(Some(config))
        })();
        match result {
            Ok(None) => return,
            Ok(Some(config)) => {
                self.settings_update_state = (SETTINGS_UPDATE.new_state)(config.linux_update_mode);
                self.replace_storage_config(config);
                self.begin_update_check();
            }
            Err(error) => self.set_update_error(error.to_string()),
        }
    }

    fn notify_update_status(&mut self) {
        self.notify_status(self.settings_update_state.status.clone());
    }

    pub(in crate::session) fn begin_update_check(&mut self) {
        let supported = self.settings_task_runtime.update_supported();
        let busy = self.settings_task_runtime.update_busy();
        if !(SETTINGS_UPDATE.begin_check)(&mut self.settings_update_state, supported, busy) {
            self.notify_update_status();
            return;
        }
        self.pages.settings.update_history = Default::default();
        match self.settings_task_runtime.submit_update_check(
            update_service::current_build_identity(),
            self.settings_update_state.mode,
        ) {
            Ok(()) => {
                self.register_settings_update(TaskClass::Query);
                self.notify_update_status();
            }
            Err(error) => self.set_update_error(error),
        }
    }

    pub(in crate::session) fn open_update_confirmation(&mut self) {
        let identity = update_service::current_build_identity();
        let build = self.settings_build(&identity);
        let available = self
            .pages
            .settings
            .model()
            .sections
            .update_available(&build);
        let (supported, admin) = (build.supported, build.admin);
        let busy = self.settings_task_runtime.update_busy();
        match (SETTINGS_UPDATE.request_install)(
            &mut self.settings_update_state,
            busy,
            supported,
            admin,
            available,
        ) {
            Ok(true) => self.pages.settings.update_confirm_selected = true,
            Ok(false) => self.notify_update_status(),
            Err(error) => self.set_update_error(error),
        }
    }

    pub(in crate::session) fn cancel_update_confirmation(&mut self) {
        (SETTINGS_UPDATE.cancel_confirmation)(&mut self.settings_update_state);
        self.notify_update_status();
    }

    pub(in crate::session) fn begin_confirmed_update(&mut self) {
        let admin = self.can_change_global_settings();
        let check = match (SETTINGS_UPDATE.take_confirmed)(&mut self.settings_update_state, admin) {
            Ok(Some(check)) => check,
            Ok(None) => return,
            Err(error) => return self.set_update_error(error),
        };
        let install_dir = match std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
        {
            Some(path) => path,
            None => {
                self.set_update_error(i18n::msg!("settings-installation-unavailable"));
                return;
            }
        };
        match self
            .settings_task_runtime
            .submit_update_prepare(check, install_dir)
        {
            Ok(()) => {
                self.register_settings_update(TaskClass::Operation);
                (SETTINGS_UPDATE.downloading)(&mut self.settings_update_state);
                self.notify_update_status();
            }
            Err(error) => self.set_update_error(error),
        }
    }

    pub(in crate::session) fn set_update_error(&mut self, message: impl Into<i18n::LocalizedText>) {
        self.update_restart_requested = false;
        (SETTINGS_UPDATE.failed)(&mut self.settings_update_state, message.into());
        self.notify_page_error(self.settings_update_state.status.clone());
    }

    fn register_settings_update(&mut self, class: TaskClass) {
        if let Some(id) = self.settings_task_runtime.active_update_id() {
            let control = self.settings_task_runtime.update_task_control();
            self.register_page_task(TaskDomain::Update, id, class, control);
            self.settings_update_request = Some(id);
        }
    }

    pub(in crate::session) fn poll_settings_background_tasks(&mut self) -> bool {
        let mut changed = self.poll_system_time_settings();
        let events = self
            .settings_task_runtime
            .drain_time_sync_validation_events();
        changed |= !events.is_empty();
        for event in events {
            let request = event.request_id;
            let owner = self.tasks.owner(TaskDomain::SettingsTimeSync, request);
            self.tasks.complete(TaskDomain::SettingsTimeSync, request);
            if let Some(TaskOwner::Page(owner)) = owner {
                self.with_page_context(owner, |session| session.apply_time_validation_event(event));
            }
        }

        for event in self.settings_task_runtime.drain_update_events() {
            changed = true;
            let request = self.settings_update_request;
            let owner = request.and_then(|id| self.tasks.owner(TaskDomain::Update, id));
            let prepared = matches!(&event, SettingsUpdateTaskEvent::PrepareCompleted(Ok(_)));
            if let Some(error) = self.settings_task_runtime.update_cancel_error() {
                if let Some(TaskOwner::Page(page)) = owner {
                    self.pending_page_closes.remove(&page);
                }
                self.pending_session_exit = None;
                self.set_update_error(error);
                continue;
            }
            let done = !matches!(&event, SettingsUpdateTaskEvent::Progress(_)) && !prepared;
            if done && let Some(id) = request {
                self.tasks.complete(TaskDomain::Update, id);
                self.settings_update_request = None;
            }
            if request.is_some() && owner.is_none() {
                if done {
                    self.settings_update_state.busy = false;
                }
                continue;
            }
            match event {
                SettingsUpdateTaskEvent::Progress(progress) => {
                    if (SETTINGS_UPDATE.apply_progress)(&mut self.settings_update_state, progress)
                        && self
                            .pages
                            .settings
                            .settings_state
                            .as_ref()
                            .is_some_and(|state| state.category == ui::SettingsCategory::Update)
                    {
                        self.notify_update_status();
                    }
                }
                SettingsUpdateTaskEvent::CheckCompleted(Ok(result)) => {
                    (SETTINGS_UPDATE.checked)(&mut self.settings_update_state, result);
                    self.notify_update_status();
                }
                SettingsUpdateTaskEvent::CheckCompleted(Err(error))
                | SettingsUpdateTaskEvent::PrepareCompleted(Err(error)) => {
                    self.set_update_error(error);
                }
                SettingsUpdateTaskEvent::PreparationFailed(error) => {
                    self.set_update_error(error.to_string());
                }
                SettingsUpdateTaskEvent::PrepareCompleted(Ok(manifest_path)) => {
                    (SETTINGS_UPDATE.prepared)(&mut self.settings_update_state);
                    self.notify_update_status();
                    self.update_apply_manifest = Some(manifest_path);
                }
                SettingsUpdateTaskEvent::Cancelled => {
                    self.update_apply_manifest = None;
                    (SETTINGS_UPDATE.cancelled)(&mut self.settings_update_state);
                    self.notify_update_status();
                }
            }
        }
        // Keep a prepared update until AA finishes or its confirmation is rejected.
        if self.update_apply_manifest.is_some()
            && !self.auto_admin_running()
            && !self.update_restart_requested
        {
            changed = true;
            (SETTINGS_UPDATE.restarting)(&mut self.settings_update_state);
            self.notify_update_status();
            self.update_restart_requested = true;
        }
        changed
    }

    fn apply_time_validation_event(&mut self, event: SettingsTimeSyncValidationEvent) {
        let active = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| state.time_sync_validation_request_id == Some(event.request_id));
        if !active {
            return;
        }
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.time_sync_validation_request_id = None;
            if let Some(editor) = state.time_sync_server_editor.as_mut() {
                editor.validating = false;
            }
        }
        match event.result {
            Ok(utc) => self.persist_validated_time_sync_config(event.config, utc),
            Err(error) => {
                let message = match event.config.server_url.as_deref() {
                    Some(server) => i18n::msg!(
                        "settings-server-sync-failed",
                        server = server,
                        reason = error.to_string()
                    ),
                    None => {
                        i18n::msg!("settings-default-sync-failed", reason = error.to_string())
                    }
                };
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    if let Some(editor) = state.time_sync_server_editor.as_mut() {
                        editor.error = Some(i18n::msg!("settings-sync-review-error").into());
                    }
                }
                self.notify_status(i18n::msg!("settings-sync-test-failed"));
                self.show_time_sync_failure_dialog(message);
            }
        }
    }

    pub(in crate::session) fn persist_validated_time_sync_config(
        &mut self,
        time_sync: storage::TimeSyncConfig,
        utc: DateTime<Utc>,
    ) {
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
        config.time_sync = time_sync;
        let draft = (
            self.pages.common.workspace_draft,
            self.pages.settings.settings_state.clone(),
        );
        if self.defer_workspace_config(config.clone(), move |state, result| match result {
            Ok(config) => {
                state.replace_storage_config(config);
                state.apply_time_sync_utc(utc);
                let same = (
                    state.pages.common.workspace_draft,
                    state.pages.settings.settings_state.clone(),
                ) == draft;
                if let Some(settings) = state.pages.settings.settings_state.as_mut() {
                    if same {
                        settings.time_sync_server_editor = None;
                        settings.time_sync_validation_request_id = None;
                    }
                }
                state.notify_status(i18n::msg!("settings-saved-time-sync"));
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
        self.apply_time_sync_utc(utc);
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.time_sync_server_editor = None;
            state.time_sync_validation_request_id = None;
        }
        self.notify_status(i18n::msg!("settings-saved-time-sync"));
    }

    pub(in crate::session) fn change_time_sync_source(&mut self, platform: &dyn Platform) {
        if self.platform_kind == PlatformKind::Linux && !storage::selected_at_launch("time_sync") {
            self.toggle_system_time_sync();
            return;
        }
        if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return;
        }
        let current = self.app.storage_config().time_sync.clone();
        match current.source {
            storage::TimeSyncSource::NetworkServer => match platform.system_time() {
                Ok(system_time) => {
                    let mut config = current;
                    config.source = storage::TimeSyncSource::OperatingSystem;
                    self.persist_validated_time_sync_config(
                        config,
                        DateTime::<Utc>::from(system_time),
                    );
                }
                Err(error) => self.show_time_sync_failure_dialog(i18n::msg!(
                    "settings-system-time-failed",
                    reason = error.to_string()
                )),
            },
            storage::TimeSyncSource::OperatingSystem => {
                let mut config = current;
                config.source = storage::TimeSyncSource::NetworkServer;
                self.begin_settings_time_sync_validation(config);
            }
        }
    }

    pub(in crate::session) fn begin_settings_time_sync_validation(
        &mut self,
        config: storage::TimeSyncConfig,
    ) {
        if self
            .pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| state.time_sync_validation_request_id.is_some())
        {
            self.set_settings_error(i18n::msg!("settings-validation-running"));
            return;
        }
        match self
            .settings_task_runtime
            .submit_time_sync_validation(config)
        {
            Ok(request_id) => {
                let control = self
                    .settings_task_runtime
                    .validation_task_control(request_id);
                self.register_page_task(
                    TaskDomain::SettingsTimeSync,
                    request_id,
                    TaskClass::Query,
                    control,
                );
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    state.time_sync_validation_request_id = Some(request_id);
                    if let Some(editor) = state.time_sync_server_editor.as_mut() {
                        editor.validating = true;
                        editor.error = None;
                    }
                }
                self.notify_status(i18n::msg!("settings-testing-time"));
            }
            Err(error) => self.show_time_sync_failure_dialog(error),
        }
    }
}
