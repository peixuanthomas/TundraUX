use super::*;
use crate::session::*;

impl ShellSession {
    pub(super) fn select_update_commit(&mut self, index: usize) {
        let update = &self.settings_update_state;
        if update.busy || update.phase == Some(app::update::UpdatePhase::WaitingForRestart) {
            return;
        }
        let Some(state) = self.pages.settings.settings_state.as_mut() else {
            return;
        };
        state.focus = ui::SettingsFocus::Content;
        state.selected_field = ui::SettingsField::UpdateGitTree;
        self.settings_update_state.git_selected = Some(index);
        self.reveal_selected_update_commit();
    }

    pub(super) fn reveal_selected_update_commit(&mut self) {
        let Some(selected) = self.settings_update_state.git_selected else {
            return;
        };
        let Some(graph) = self
            .current_settings_layout()
            .and_then(|layout| layout.update_content)
            .and_then(|content| content.graph)
        else {
            return;
        };
        self.settings_update_state.git_offset = graph.offset.clamp(
            selected.saturating_add(1).saturating_sub(graph.capacity),
            selected,
        );
    }

    pub(super) fn handle_update_graph_key(&mut self, key: &InputKey) -> bool {
        let capacity = if matches!(key, InputKey::PageUp | InputKey::PageDown) {
            self.current_settings_layout()
                .and_then(|layout| layout.update_content)
                .and_then(|content| content.graph)
                .map_or(1, |graph| graph.capacity)
        } else {
            1
        };
        let update = &self.settings_update_state;
        let Some(check) = &update.check_result else {
            return false;
        };
        let rows = check.git_rows();
        let Some(index) = update.git_selected.filter(|index| *index < rows.len()) else {
            return false;
        };
        let first = || rows.iter().position(|row| row.commit.is_some());
        let last = || rows.iter().rposition(|row| row.commit.is_some());
        let selected = match key {
            InputKey::Up => rows[..index].iter().rposition(|row| row.commit.is_some()),
            InputKey::Down => rows[index + 1..]
                .iter()
                .position(|row| row.commit.is_some())
                .map(|next| index + 1 + next),
            InputKey::Home => first(),
            InputKey::End => last(),
            InputKey::PageUp => rows[..=index.saturating_sub(capacity)]
                .iter()
                .rposition(|row| row.commit.is_some())
                .or_else(first),
            InputKey::PageDown => {
                let start = (index + capacity).min(rows.len() - 1);
                rows[start..]
                    .iter()
                    .position(|row| row.commit.is_some())
                    .map(|next| start + next)
                    .or_else(last)
            }
            InputKey::Enter | InputKey::Char(' ') => {
                self.open_update_confirmation();
                return true;
            }
            _ => return false,
        };
        if let Some(index) = selected {
            self.select_update_commit(index);
        }
        true
    }

    pub(in crate::session) fn cancel_update(&mut self) {
        self.update_restart_requested = false;
        match self.settings_task_runtime.cancel_update() {
            Ok(true) => {
                self.settings_update_state.error = None;
                // Clear the restart request immediately. The worker remains
                // registered until its processes and private files are gone.
                self.update_apply_manifest = None;
                self.settings_update_state.confirmed_sha = None;
                self.settings_update_state.busy = true;
                self.settings_update_state.phase = Some(app::update::UpdatePhase::Cancelling);
                self.settings_update_state.status = i18n::msg!("settings-update-cancelling").into();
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
            || self.settings_update_state.ubuntu_system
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
            config.linux_update_mode = match config.linux_update_mode {
                storage::LinuxUpdateMode::Release => storage::LinuxUpdateMode::Beta,
                storage::LinuxUpdateMode::Beta => storage::LinuxUpdateMode::Release,
            };
            if self.defer_workspace_config(config.clone(), |state, result| match result {
                Ok(config) => {
                    state.settings_update_state = SettingsUpdateState {
                        mode: config.linux_update_mode,
                        ..Default::default()
                    };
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
                self.settings_update_state = SettingsUpdateState {
                    mode: config.linux_update_mode,
                    ..Default::default()
                };
                self.replace_storage_config(config);
                self.begin_update_check();
            }
            Err(error) => self.set_update_error(error.to_string()),
        }
    }

    pub(in crate::session) fn begin_update_check(&mut self) {
        self.settings_update_state.confirmed_sha = None;
        if !self.settings_task_runtime.update_supported() {
            self.settings_update_state.status = i18n::msg!("settings-update-unsupported").into();
            self.settings_update_state.phase = None;
            return;
        }
        if self.settings_update_state.busy || self.settings_task_runtime.update_busy() {
            self.settings_update_state.status = i18n::msg!("settings-update-running").into();
            return;
        }
        self.settings_update_state.error = None;
        self.settings_update_state.activity = None;
        self.settings_update_state.check_result = None;
        self.settings_update_state.git_selected = None;
        self.settings_update_state.git_offset = 0;
        #[cfg(target_os = "linux")]
        {
            self.settings_update_state.ubuntu_system = app::update::ubuntu::installed();
            if self.settings_update_state.ubuntu_system && app::update::ubuntu::pending() {
                self.show_ubuntu_update_pending();
                return;
            }
        }
        match self.settings_task_runtime.submit_update_check(
            app::update::current_build_identity(),
            self.settings_update_state.mode,
            self.settings_update_state.ubuntu_system,
        ) {
            Ok(()) => {
                self.register_settings_update(TaskClass::Query);
                self.settings_update_state.busy = true;
                self.settings_update_state.phase = Some(app::update::UpdatePhase::Checking);
                self.settings_update_state.status =
                    i18n::msg!(if self.settings_update_state.ubuntu_system {
                        "settings-checking-updates"
                    } else {
                        "settings-checking-github"
                    })
                    .into();
                self.notify_status(i18n::msg!("settings-checking-updates"));
            }
            Err(error) => self.set_update_error(error),
        }
    }

    pub(in crate::session) fn open_update_confirmation(&mut self) {
        if self.settings_update_state.busy || self.settings_task_runtime.update_busy() {
            self.notify_status(i18n::msg!("settings-update-wait"));
            return;
        }
        if !self.settings_task_runtime.update_supported() {
            self.set_update_error(i18n::msg!("settings-update-unsupported"));
            return;
        }
        if !self.can_change_global_settings() {
            self.set_update_error(i18n::msg!("settings-update-admin-required"));
            return;
        }
        let Some(sha) = self.settings_update_state.selected_build() else {
            self.set_update_error(i18n::msg!("settings-update-check-first"));
            return;
        };
        let identity = app::update::current_build_identity();
        if !self.settings_update_state.build_available(&identity) {
            self.settings_update_state.status = i18n::msg!("settings-update-current-build").into();
            return;
        }
        self.settings_update_state.confirmed_sha = Some(sha.to_owned());
        self.settings_update_state.confirm_selected = true;
    }

    pub(in crate::session) fn cancel_update_confirmation(&mut self) {
        self.settings_update_state.confirmed_sha = None;
        self.settings_update_state.confirm_selected = true;
        self.settings_update_state.status = i18n::msg!("settings-update-cancelled").into();
    }

    pub(in crate::session) fn begin_confirmed_update(&mut self) {
        let Some(sha) = self.settings_update_state.confirmed_sha.take() else {
            return;
        };
        if !self.can_change_global_settings() {
            self.set_update_error(i18n::msg!("settings-update-admin-required"));
            return;
        }
        let Some(check) = self
            .settings_update_state
            .check_result
            .as_ref()
            .and_then(|check| check.for_selected_build(&sha))
        else {
            self.set_update_error(i18n::msg!("settings-update-check-expired"));
            return;
        };
        #[cfg(target_os = "linux")]
        if self.settings_update_state.ubuntu_system {
            self.start_ubuntu_update(sha);
            return;
        }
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
                self.settings_update_state.busy = true;
                self.settings_update_state.error = None;
                self.settings_update_state.activity =
                    Some(ui::components::UpdateActivityViewModel::default());
                self.settings_update_state.phase = Some(app::update::UpdatePhase::Downloading);
                self.settings_update_state.status =
                    i18n::msg!("settings-update-downloading").into();
                self.notify_status(i18n::msg!("settings-update-started"));
            }
            Err(error) => self.set_update_error(error),
        }
    }

    #[cfg(target_os = "linux")]
    fn start_ubuntu_update(&mut self, sha: String) {
        use platform::management::{
            ManagementCommand, ManagementError, ManagementKind, OperationEvent,
        };
        use std::sync::atomic::AtomicBool;
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            self.set_update_error(i18n::msg!("management-worker-unavailable"));
            return;
        };
        let (tx, rx) = mpsc::channel();
        let Some(job) = self.begin_confirmed_setting_change(
            i18n::tr!("settings-ubuntu-approve", sha = short_sha(&sha)),
            tx,
            storage::AutoAdminPolicy::system(),
        ) else {
            return;
        };
        let authority = self.privilege_session.clone();
        job.enable_helper_control();
        let command = ManagementCommand {
            kind: ManagementKind::SystemSettings,
            action: "update_tundraux".into(),
            target: Some(sha),
            values: BTreeMap::new(),
            identity: BTreeMap::new(),
        };
        let events = self.settings_task_runtime.shared.update_event_tx.clone();
        let worker_job = job.clone();
        let worker = crate::session::controller::auto_admin::spawn_task(
            &group,
            TaskId::from_static("update-ubuntu-system"),
            self.language.clone(),
            Some(&job),
            move || {
                let result = worker_job.run_approved(std::convert::identity, || {
                    platform::management::client::run(
                        &authority,
                        Some(command),
                        true,
                        None,
                        rx,
                        &AtomicBool::new(false),
                        &|event| {
                            worker_job.emit(&event);
                            let _ = events.send(match event {
                                OperationEvent::Progress { percent, .. } => {
                                    SettingsUpdateTaskEvent::UbuntuDownload(percent)
                                }
                                OperationEvent::Completed { .. } => {
                                    SettingsUpdateTaskEvent::UbuntuStaged
                                }
                                OperationEvent::Failed { message }
                                | OperationEvent::Disconnected { message } => {
                                    SettingsUpdateTaskEvent::PrepareCompleted(Err(message.into()))
                                }
                                _ => return,
                            });
                        },
                    )
                });
                if let Err(error) = result {
                    worker_job.finish(Err(error.to_string()));
                    let _ = events.send(if matches!(error, ManagementError::Cancelled) {
                        SettingsUpdateTaskEvent::Cancelled
                    } else {
                        SettingsUpdateTaskEvent::PrepareCompleted(Err(error.to_string().into()))
                    });
                }
            },
        );
        match worker {
            Ok(worker) => {
                job.retain_worker(worker);
                self.settings_update_state.busy = true;
                self.settings_update_state.error = None;
                self.settings_update_state.phase = None;
                self.settings_update_state.activity = None;
                self.settings_update_state.status = i18n::msg!("settings-ubuntu-preparing").into();
                self.notify_status(self.settings_update_state.status.clone());
            }
            Err(error) => self.set_update_error(error.to_string()),
        }
    }

    #[cfg(target_os = "linux")]
    fn show_ubuntu_update_pending(&mut self) {
        self.settings_update_state.busy = false;
        self.settings_update_state.phase = Some(app::update::UpdatePhase::WaitingForRestart);
        self.settings_update_state.activity = None;
        self.settings_update_state.check_result = None;
        self.settings_update_state.status = i18n::msg!("settings-ubuntu-pending").into();
        if let Some(state) = self.pages.settings.settings_state.as_mut()
            && state.category == ui::SettingsCategory::Update
        {
            state.selected_field = ui::SettingsField::RestartComputer;
        }
        self.notify_status(self.settings_update_state.status.clone());
    }

    pub(super) fn request_ubuntu_restart(&mut self) {
        if !self.settings_update_state.ubuntu_system
            || self.settings_update_state.phase != Some(app::update::UpdatePhase::WaitingForRestart)
        {
            return;
        }
        self.notify_modal_with_options(
            ShellNotification::modal(
                i18n::msg!("shell-restart-computer"),
                i18n::msg!("aa-reboot"),
                ui::NotificationTone::Warning,
                vec![
                    ShellNotificationAction::new("reboot", i18n::msg!("shell-restart-computer"))
                        .with_follow_up(ShellCommand::Reboot),
                    ShellNotificationAction::new("later", i18n::msg!("settings-ubuntu-later"))
                        .with_shortcut(InputKey::Escape)
                        .cancel(),
                ],
            )
            .for_session()
            .with_cancel_default(),
        );
    }

    pub(in crate::session) fn set_update_error(&mut self, message: impl Into<i18n::LocalizedText>) {
        self.update_restart_requested = false;
        let message = message.into();
        self.settings_update_state.busy = false;
        self.settings_update_state.phase = Some(app::update::UpdatePhase::Failed);
        if self.settings_update_state.ubuntu_system {
            self.settings_update_state.activity = None;
            self.settings_update_state.status = message.clone();
            self.settings_update_state.error = Some(message.clone());
            self.notify_status(message);
            return;
        }
        // Keep backend diagnostics intact while adding context to the UI.
        let diagnostic = match &message {
            i18n::LocalizedText::Raw(raw) => raw.clone(),
            i18n::LocalizedText::Message(message) => format!("{} {:?}", message.id, message.args),
        };
        let message = i18n::LocalizedText::from(i18n::msg!(
            "startup-update-error-explanation",
            details = message
        ));
        self.settings_update_state.status =
            i18n::msg!("settings-update-failed", reason = message.clone()).into();
        self.settings_update_state.error = Some(message.clone());
        self.settings_update_state
            .append_output(&format!("ERROR: {diagnostic}"));
        self.notify_status(i18n::msg!("settings-update-failed", reason = message));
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
            let done = !event.is_progress() && !prepared;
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
                    self.settings_update_state.apply_progress(progress);
                }
                SettingsUpdateTaskEvent::UbuntuDownload(percent) => {
                    let update = &mut self.settings_update_state;
                    update.phase = Some(app::update::UpdatePhase::Downloading);
                    update.status = i18n::msg!("settings-ubuntu-downloading").into();
                    let meter = &mut update
                        .activity
                        .get_or_insert_with(Default::default)
                        .download;
                    meter.percent = percent.map(u16::from);
                    meter.label = match percent {
                        Some(percent) => {
                            i18n::msg!("settings-ubuntu-percent", percent = percent).into()
                        }
                        None => update.status.clone(),
                    };
                    self.notify_status(self.settings_update_state.status.clone());
                }
                SettingsUpdateTaskEvent::CheckCompleted(Ok(result)) => {
                    self.settings_update_state.busy = false;
                    self.settings_update_state.phase = None;
                    self.settings_update_state.error = None;
                    self.settings_update_state.status = if self.settings_update_state.ubuntu_system
                        && (result.release.is_none()
                            || matches!(result.relation, app::update::UpdateRelation::Ahead { .. }))
                    {
                        i18n::msg!("settings-ubuntu-no-update").into()
                    } else {
                        checked_update_label(&result).into()
                    };
                    if self.settings_update_state.ubuntu_system {
                        self.notify_status(self.settings_update_state.status.clone());
                    }
                    self.settings_update_state.git_selected =
                        result.git_rows().iter().position(|row| {
                            row.commit
                                .as_ref()
                                .is_some_and(|commit| commit.sha == result.head_sha)
                        });
                    self.settings_update_state.check_result = Some(result);
                    self.reveal_selected_update_commit();
                }
                SettingsUpdateTaskEvent::UbuntuCheckFailed { rate_limited } => {
                    self.settings_update_state.check_result = None;
                    self.set_update_error(i18n::msg!(if rate_limited {
                        "settings-ubuntu-rate-limited"
                    } else {
                        "settings-ubuntu-check-failed"
                    }));
                }
                SettingsUpdateTaskEvent::CheckCompleted(Err(error))
                | SettingsUpdateTaskEvent::PrepareCompleted(Err(error)) => {
                    self.set_update_error(error);
                }
                SettingsUpdateTaskEvent::PreparationFailed(error) => {
                    self.set_update_error(error.to_string());
                }
                #[cfg(target_os = "linux")]
                SettingsUpdateTaskEvent::UbuntuStaged => self.show_ubuntu_update_pending(),
                SettingsUpdateTaskEvent::PrepareCompleted(Ok(manifest_path)) => {
                    self.settings_update_state.busy = false;
                    self.settings_update_state.phase =
                        Some(app::update::UpdatePhase::WaitingForRestart);
                    self.settings_update_state.status = i18n::msg!("progress-phase-restart").into();
                    self.update_apply_manifest = Some(manifest_path);
                }
                SettingsUpdateTaskEvent::Cancelled => {
                    self.update_apply_manifest = None;
                    if self.settings_update_state.ubuntu_system {
                        self.settings_update_state.activity = None;
                    }
                    self.settings_update_state.busy = false;
                    self.settings_update_state.phase = Some(app::update::UpdatePhase::Cancelled);
                    self.settings_update_state.error = None;
                    self.settings_update_state.status =
                        i18n::msg!("settings-update-cancelled").into();
                    self.notify_status(i18n::msg!("settings-update-cancelled"));
                }
            }
        }
        // Keep a prepared update until AA finishes or its confirmation is rejected.
        if self.update_apply_manifest.is_some()
            && !self.auto_admin_running()
            && !self.update_restart_requested
        {
            changed = true;
            self.settings_update_state.status = i18n::msg!("settings-update-restarting").into();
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
                    state.status = i18n::msg!("settings-sync-test-failed").into();
                    if let Some(editor) = state.time_sync_server_editor.as_mut() {
                        editor.error = Some(i18n::msg!("settings-sync-review-error").into());
                    }
                }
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
                    settings.status = i18n::msg!("settings-saved-time-sync").into();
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
            state.status = i18n::msg!("settings-saved-time-sync").into();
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
                    state.status = i18n::msg!("settings-testing-time").into();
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
