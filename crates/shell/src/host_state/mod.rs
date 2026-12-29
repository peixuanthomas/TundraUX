//! Session settings, notifications and access to the active window's service handles.
mod pages;
pub use pages::ServiceKind;

use std::time::Instant;

use diagnostic_service::DiagnosticsSnapshot;
use document_engine::{
    EditorCommand, EditorEffect, EditorState, EditorViewport, MarkdownReadingSnapshot,
    PreparedMarkdownReading,
};
use file_service::{
    ExplorerCommand, ExplorerController, ExplorerEffect, ExplorerFileService, ExplorerState,
};
use identity::AuthSession;
use launch_service::{LauncherCommand, LauncherController, LauncherEffect, LauncherState};
use pages::PageServices;
use session_core::PageInstanceId;
use session_core::{Notification, NotificationCenter, NotificationCommand, NotificationResponse};
use time::{ClockDisplay, ClockSnapshot, NetworkClock, TimeSyncResult};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StatusSnapshot {
    pub revision: u64,
    pub observed_at: chrono::DateTime<chrono::Utc>,
    pub storage: system_services::StorageState,
    pub network: system_services::NetworkState,
    pub metrics: system_services::SystemMetricsSnapshot,
}

impl From<&system_services::SystemSnapshot> for StatusSnapshot {
    fn from(snapshot: &system_services::SystemSnapshot) -> Self {
        Self {
            revision: snapshot.revision,
            observed_at: snapshot.observed_at,
            storage: snapshot.storage.clone(),
            network: snapshot.network.clone(),
            metrics: snapshot.metrics.clone(),
        }
    }
}

/// Commands understood by the application state core.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionCommand {
    Tick,
    Notification(NotificationCommand),
    ApplyTimeSync(TimeSyncResult),
    SetAuthSession(Option<AuthSession>),
    SetStorageConfig {
        config: storage::StorageConfig,
        synchronized_utc: Option<chrono::DateTime<chrono::Utc>>,
    },
    SetActiveAppearance(Option<storage::AppearanceConfig>),
    SetActiveSystemStatusDashboard(Option<storage::SystemStatusDashboardConfig>),
    SetExplorerState(Option<ExplorerState>),
    SetLauncherState(Option<LauncherState>),
    SetDiagnosticsSnapshot(Option<DiagnosticsSnapshot>),
    SetSystemStatusSnapshot(Option<StatusSnapshot>),
    SetEditorState(Option<EditorState>),
    Editor(EditorCommand),
    SetEditorViewport(EditorViewport),
    SetClockTimezone {
        /// `None` follows the operating system's clock and local timezone.
        timezone_id: Option<String>,
        synchronized_utc: Option<chrono::DateTime<chrono::Utc>>,
    },
    RequestExit,
    ConfirmExit,
    CancelExit,
    RequestPowerOff,
    RequestReboot,
}

/// The runtime effect requested after a state transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    Redraw,
    Exit,
    PowerOff,
    Reboot,
}

/// A read-only view of the global application state.
#[derive(Debug, Clone)]
pub struct SessionSnapshot<'a> {
    pub clock_timezone_id: Option<&'a str>,
    pub clock: ClockSnapshot,
    pub exit_confirmation_requested: bool,
    pub notifications: &'a NotificationCenter,
    pub auth_session: Option<&'a AuthSession>,
    pub storage_config: &'a storage::StorageConfig,
    pub active_appearance: Option<&'a storage::AppearanceConfig>,
    pub active_system_status_dashboard: Option<&'a storage::SystemStatusDashboardConfig>,
    pub explorer: Option<&'a ExplorerState>,
    pub launcher: Option<&'a LauncherState>,
    pub diagnostics: Option<&'a DiagnosticsSnapshot>,
    pub system_status: Option<&'a StatusSnapshot>,
    pub editor: Option<&'a EditorState>,
}

/// UI-independent state shared by application domains.
#[derive(Debug, Clone)]
pub struct SessionState {
    network_clock: NetworkClock,
    clock_timezone_id: Option<String>,
    exit_confirmation_requested: bool,
    notifications: NotificationCenter,
    auth_session: Option<AuthSession>,
    storage_config: storage::StorageConfig,
    storage_config_revision: u64,
    active_appearance: Option<storage::AppearanceConfig>,
    active_system_status_dashboard: Option<storage::SystemStatusDashboardConfig>,
    system_status_snapshot: Option<StatusSnapshot>,
    page_models: PageServices,
    explorer_files: ExplorerFileService,
}

impl SessionState {
    pub fn new(clock_timezone_id: Option<String>) -> Self {
        let mut storage_config = storage::StorageConfig::default();
        if let Some(timezone_id) = clock_timezone_id {
            storage_config.timezone = timezone_id;
        }
        Self::with_storage_config(storage_config)
    }

    pub fn with_storage_config(storage_config: storage::StorageConfig) -> Self {
        let clock_timezone_id = Some(storage_config.timezone.clone());
        Self {
            network_clock: NetworkClock::new(clock_timezone_id.clone()),
            clock_timezone_id,
            exit_confirmation_requested: false,
            notifications: NotificationCenter::new(i18n::msg!("notifications-status-ready")),
            auth_session: None,
            storage_config,
            storage_config_revision: 0,
            active_appearance: None,
            active_system_status_dashboard: None,
            system_status_snapshot: None,
            page_models: PageServices::default(),
            explorer_files: ExplorerFileService::default(),
        }
    }

    /// Applies a command at the supplied monotonic time.
    ///
    /// The time is part of the stable dispatch interface for future domains.
    /// The network clock maintains its own synchronization anchor.
    pub fn dispatch_at(&mut self, command: SessionCommand, at: Instant) -> SessionAction {
        match command {
            SessionCommand::Tick => {
                self.notifications.expire(at);
                SessionAction::Redraw
            }
            SessionCommand::Notification(command) => {
                self.notifications.apply(command, at);
                SessionAction::Redraw
            }
            SessionCommand::ApplyTimeSync(result) => {
                self.network_clock.apply_sync(result);
                SessionAction::Redraw
            }
            SessionCommand::SetAuthSession(auth_session) => {
                if self.auth_session.as_ref().map(|session| &session.user_id)
                    != auth_session.as_ref().map(|session| &session.user_id)
                {
                    self.explorer_files = ExplorerFileService::default();
                    self.sync_explorer_clipboard();
                }
                self.auth_session = auth_session;
                SessionAction::Redraw
            }
            SessionCommand::SetStorageConfig {
                config,
                synchronized_utc,
            } => {
                if self.clock_timezone_id.is_some()
                    && self.storage_config.timezone != config.timezone
                {
                    self.replace_clock_timezone(Some(config.timezone.clone()), synchronized_utc);
                }
                if self.storage_config != config {
                    self.storage_config_revision = self.storage_config_revision.wrapping_add(1);
                    self.storage_config = config;
                }
                SessionAction::Redraw
            }
            SessionCommand::SetActiveAppearance(active_appearance) => {
                self.active_appearance = active_appearance;
                SessionAction::Redraw
            }
            SessionCommand::SetActiveSystemStatusDashboard(dashboard) => {
                self.active_system_status_dashboard = dashboard;
                SessionAction::Redraw
            }
            SessionCommand::SetExplorerState(mut explorer_state) => {
                if let Some(state) = &mut explorer_state {
                    state.clipboard = self.explorer_files.clipboard();
                    state.can_undo = self.explorer_files.can_undo();
                }
                *self.page_models.explorer = explorer_state;
                SessionAction::Redraw
            }
            SessionCommand::SetLauncherState(launcher_state) => {
                *self.page_models.launcher = launcher_state;
                SessionAction::Redraw
            }
            SessionCommand::SetDiagnosticsSnapshot(diagnostics_snapshot) => {
                *self.page_models.diagnostics = diagnostics_snapshot;
                SessionAction::Redraw
            }
            SessionCommand::SetSystemStatusSnapshot(system_status_snapshot) => {
                self.system_status_snapshot = system_status_snapshot;
                SessionAction::Redraw
            }
            SessionCommand::SetEditorState(editor_state) => {
                self.page_models.editor.state = editor_state;
                self.page_models.editor.effects.clear();
                SessionAction::Redraw
            }
            SessionCommand::Editor(command) => {
                let editor = &mut *self.page_models.editor;
                if let Some(editor_state) = editor.state.as_mut() {
                    editor.effects.extend(editor_state.apply(command));
                }
                SessionAction::Redraw
            }
            SessionCommand::SetEditorViewport(viewport) => {
                if let Some(editor_state) = self.page_models.editor.state.as_mut() {
                    editor_state.viewport = viewport;
                }
                SessionAction::Redraw
            }
            SessionCommand::SetClockTimezone {
                timezone_id,
                synchronized_utc,
            } => {
                if let Some(timezone_id) = timezone_id.as_ref() {
                    if self.storage_config.timezone != *timezone_id {
                        self.storage_config_revision = self.storage_config_revision.wrapping_add(1);
                        self.storage_config.timezone = timezone_id.clone();
                    }
                }
                self.replace_clock_timezone(timezone_id, synchronized_utc);
                SessionAction::Redraw
            }
            SessionCommand::RequestExit => {
                self.exit_confirmation_requested = true;
                SessionAction::Redraw
            }
            SessionCommand::ConfirmExit => {
                self.exit_confirmation_requested = false;
                SessionAction::Exit
            }
            SessionCommand::CancelExit => {
                self.exit_confirmation_requested = false;
                SessionAction::Redraw
            }
            SessionCommand::RequestPowerOff => {
                self.exit_confirmation_requested = false;
                SessionAction::PowerOff
            }
            SessionCommand::RequestReboot => {
                self.exit_confirmation_requested = false;
                SessionAction::Reboot
            }
        }
    }

    /// Samples only the clock without assembling page and global snapshot fields.
    pub fn clock_snapshot(&self) -> ClockSnapshot {
        self.network_clock.snapshot()
    }

    /// Changes whenever the effective stored configuration changes.
    pub fn storage_config_revision(&self) -> u64 {
        self.storage_config_revision
    }

    pub fn snapshot(&self) -> SessionSnapshot<'_> {
        SessionSnapshot {
            clock_timezone_id: self.clock_timezone_id.as_deref(),
            clock: self.clock_snapshot(),
            exit_confirmation_requested: self.exit_confirmation_requested,
            notifications: &self.notifications,
            auth_session: self.auth_session.as_ref(),
            storage_config: &self.storage_config,
            active_appearance: self.active_appearance.as_ref(),
            active_system_status_dashboard: self.active_system_status_dashboard.as_ref(),
            explorer: self.page_models.explorer.as_ref(),
            launcher: self.page_models.launcher.as_ref(),
            diagnostics: self.page_models.diagnostics.as_ref(),
            system_status: self.system_status_snapshot.as_ref(),
            editor: self.page_models.editor.state.as_ref(),
        }
    }

    pub fn notification_center(&self) -> &NotificationCenter {
        &self.notifications
    }

    pub fn take_notification_reports(&mut self) -> Vec<session_core::NotificationReport> {
        self.notifications.take_reports()
    }

    pub fn dismiss_notification_report(&mut self, id: u64) {
        self.notifications.dismiss_report(id);
    }

    pub fn push_notification_modal(&mut self, notification: Notification) -> u64 {
        self.notifications.push_modal(notification)
    }

    pub fn push_critical_notification_modal(&mut self, notification: Notification) -> u64 {
        self.notifications.push_critical_modal(notification)
    }

    pub fn activate_notification_action(&mut self, index: usize) -> Option<NotificationResponse> {
        self.notifications.activate_action(index)
    }

    pub fn activate_selected_notification_action(&mut self) -> Option<NotificationResponse> {
        self.notifications.activate_selected_action()
    }

    pub fn take_notification_response(&mut self) -> Option<NotificationResponse> {
        self.notifications.take_response()
    }

    pub fn auth_session(&self) -> Option<&AuthSession> {
        self.auth_session.as_ref()
    }
    pub fn storage_config(&self) -> &storage::StorageConfig {
        &self.storage_config
    }
    pub fn active_appearance(&self) -> Option<&storage::AppearanceConfig> {
        self.active_appearance.as_ref()
    }
    pub fn active_system_status_dashboard(&self) -> Option<&storage::SystemStatusDashboardConfig> {
        self.active_system_status_dashboard.as_ref()
    }
    pub fn register_page(&mut self, id: PageInstanceId, kind: ServiceKind) {
        self.page_models.register(id, kind);
    }

    pub fn select_page(&mut self, id: Option<PageInstanceId>, kind: ServiceKind) {
        self.page_models.select(id, kind);
    }

    pub fn select_notification_page(&mut self, id: PageInstanceId) {
        self.notifications.set_visible_page(id);
    }

    pub fn remove_page(&mut self, id: PageInstanceId) {
        self.page_models.remove(id);
        self.notifications.remove_page(id);
    }

    pub fn explorer_state(&self) -> Option<&ExplorerState> {
        self.page_models.explorer.as_ref()
    }

    pub(crate) fn update_explorer_selection(&mut self, command: ExplorerCommand) {
        if let Some(state) = self.page_models.explorer.as_mut() {
            state.update_browser(command);
        }
    }

    pub fn dispatch_explorer_at(
        &mut self,
        command: ExplorerCommand,
        platform: &dyn platform::Platform,
        storage: &storage::StorageManager,
        _at: Instant,
    ) -> (SessionAction, ExplorerEffect) {
        let controller = self.explorer_controller();
        let effect = self
            .page_models
            .explorer
            .as_mut()
            .map(|state| {
                controller.apply(
                    state,
                    command,
                    self.auth_session.as_ref(),
                    platform,
                    storage,
                )
            })
            .unwrap_or(ExplorerEffect::None);
        self.sync_explorer_clipboard();
        (SessionAction::Redraw, effect)
    }

    pub fn sync_explorer_clipboard(&mut self) {
        let clipboard = self.explorer_files.clipboard();
        let can_undo = self.explorer_files.can_undo();
        if let Some(state) = self.page_models.explorer.as_mut() {
            state.clipboard = clipboard.clone();
            state.can_undo = can_undo;
        }
        for id in self.page_models.explorer.ids() {
            if let Some(Some(state)) = self.page_models.explorer.get_mut(id) {
                state.clipboard = clipboard.clone();
                state.can_undo = can_undo;
            }
        }
    }

    pub fn refresh_shared_explorer(&mut self) -> Result<(), file_service::ExplorerError> {
        self.explorer_files.refresh_shared()?;
        self.sync_explorer_clipboard();
        Ok(())
    }

    pub fn explorer_controller(&self) -> ExplorerController {
        ExplorerController::new(self.explorer_files.clone())
            .with_editor_extensions(self.storage_config.editor.explorer_open_extensions.clone())
            .with_file_associations(self.storage_config.file_associations.clone())
    }

    pub fn apply_shared_explorer_snapshot(
        &mut self,
        snapshot: file_service::ExplorerSharedSnapshot,
    ) {
        self.explorer_files.apply_shared_snapshot(snapshot);
        self.sync_explorer_clipboard();
    }

    pub fn explorer_operation_started(&mut self) -> Result<(), file_service::ExplorerError> {
        self.explorer_files.set_operation_busy(true)?;
        self.sync_explorer_clipboard();
        Ok(())
    }

    pub fn explorer_operation_finished(&mut self, moved_sources: &[std::path::PathBuf]) {
        let result = self
            .explorer_files
            .consume_cut_paths(moved_sources)
            .and_then(|()| self.explorer_files.set_operation_busy(false));
        if let Err(error) = result
            && let Some(state) = self.page_models.explorer.as_mut()
        {
            state.error = Some(error.localized().message.into());
        }
        self.sync_explorer_clipboard();
    }

    pub fn record_explorer_moves(&mut self, moves: Option<Vec<file_service::ExplorerUndoMove>>) {
        if let Err(error) = self.explorer_files.record_moves(moves)
            && let Some(state) = self.page_models.explorer.as_mut()
        {
            state.error = Some(error.localized().message.into());
        }
        self.sync_explorer_clipboard();
    }
    pub fn launcher_state(&self) -> Option<&LauncherState> {
        self.page_models.launcher.as_ref()
    }

    pub fn dispatch_launcher_at(
        &mut self,
        controller: &LauncherController,
        command: LauncherCommand,
        platform: &dyn platform::Platform,
        storage: &storage::StorageManager,
        _at: Instant,
    ) -> (SessionAction, LauncherEffect) {
        let effect = self
            .page_models
            .launcher
            .as_mut()
            .map(|state| {
                controller.apply(
                    state,
                    command,
                    self.auth_session.as_ref(),
                    platform,
                    storage,
                )
            })
            .unwrap_or(LauncherEffect::None);
        (SessionAction::Redraw, effect)
    }
    pub fn diagnostics_snapshot(&self) -> Option<&DiagnosticsSnapshot> {
        self.page_models.diagnostics.as_ref()
    }
    pub fn system_status_snapshot(&self) -> Option<&StatusSnapshot> {
        self.system_status_snapshot.as_ref()
    }
    pub fn editor_state(&self) -> Option<&EditorState> {
        self.page_models.editor.state.as_ref()
    }

    pub fn prepare_editor_save(&mut self) -> Option<document_engine::SaveSnapshot> {
        self.page_models
            .editor
            .state
            .as_mut()?
            .prepare_save_snapshot()
    }

    pub fn begin_editor_markdown_reading(&mut self) -> Option<MarkdownReadingSnapshot> {
        self.page_models
            .editor
            .state
            .as_mut()?
            .begin_markdown_reading()
    }

    pub fn install_editor_markdown_reading(&mut self, preview: PreparedMarkdownReading) -> bool {
        self.page_models
            .editor
            .state
            .as_mut()
            .is_some_and(|editor| editor.install_markdown_reading(preview))
    }

    pub fn end_editor_markdown_reading(&mut self) -> Option<PreparedMarkdownReading> {
        self.page_models
            .editor
            .state
            .as_mut()?
            .end_markdown_reading()
    }

    pub fn set_editor_source_change_tracking(&mut self, enabled: bool) {
        if let Some(editor) = self.page_models.editor.state.as_mut() {
            editor.set_source_change_tracking(enabled);
        }
    }

    pub fn take_editor_source_line_changes(&mut self) -> Vec<document_engine::SourceLineChange> {
        self.page_models
            .editor
            .state
            .as_mut()
            .map_or_else(Vec::new, EditorState::take_source_line_changes)
    }

    pub fn editor_state_for_page(&self, id: PageInstanceId) -> Option<&EditorState> {
        self.page_models.editor.get(id)?.state.as_ref()
    }

    pub fn poll_editor_computations(&mut self) -> document_engine::BackgroundUpdate {
        self.page_models
            .editor
            .state
            .as_mut()
            .map_or_else(Default::default, EditorState::poll_background)
    }

    pub fn take_editor_effects(&mut self) -> Vec<EditorEffect> {
        self.page_models.editor.effects.drain(..).collect()
    }
    pub fn current_clock_display(&self) -> ClockDisplay {
        self.network_clock.current()
    }

    fn replace_clock_timezone(
        &mut self,
        timezone_id: Option<String>,
        synchronized_utc: Option<chrono::DateTime<chrono::Utc>>,
    ) {
        let mut network_clock = match timezone_id.as_ref() {
            Some(_) => NetworkClock::new(timezone_id.clone()),
            None => NetworkClock::operating_system(),
        };
        if let Some(utc) = synchronized_utc {
            network_clock.apply_sync(Ok(utc));
        }
        self.network_clock = network_clock;
        self.clock_timezone_id = timezone_id;
    }
}

impl PartialEq for SessionState {
    fn eq(&self, other: &Self) -> bool {
        self.clock_timezone_id == other.clock_timezone_id
            && self.exit_confirmation_requested == other.exit_confirmation_requested
            && self.notifications == other.notifications
            && self.auth_session == other.auth_session
            && self.storage_config == other.storage_config
            && self.active_appearance == other.active_appearance
            && self.active_system_status_dashboard == other.active_system_status_dashboard
            && self.system_status_snapshot == other.system_status_snapshot
            && self.page_models == other.page_models
    }
}

impl Eq for SessionState {}
impl Default for SessionState {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/host_state.rs"]
mod tests;
