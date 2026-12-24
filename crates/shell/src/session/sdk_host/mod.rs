//! A single SDK application per AppHost process. No legacy page runtimes.
use super::app_host::{HostSession, HostWindow, SERVICE_TICK, WINDOW_CLOSE_TASK_KEY, WindowClose};
use super::screen_keyboard::InputKeyboard;
use super::*;
use crate::process_host::registry::{Application, Factory, HostService};
use crate::session_services::{SessionProfile, SessionServicesClient};
use list::ListHost;
use player::PlayerHost;
use ratatui::{Terminal, backend::TestBackend};
use services::Services;
use tundra_sdk::{App, Close, Effect, Event, Launch, Notification};
use ui::components::{FormAction, FormDialog, FormEvent};
use ui::list_detail::ListDetailController;
use workspace_protocol::{
    AppStartupTimings, BackAction, Cursor, CursorShape, LayoutGeneration, Size, WindowFrame,
    WindowStatus,
};

mod input;
mod list;
mod packages;
mod player;
mod render;
mod services;

enum Content {
    List(Box<ListHost>),
    Player(Box<PlayerHost>),
}

impl Content {
    fn stop(&mut self) {
        match self {
            Self::List(list) => list.services.stop(),
            Self::Player(player) => player.stop(),
        }
    }

    fn running(&self) -> bool {
        matches!(self, Self::List(list) if list.services.running())
    }

    fn dialog_visible(&self) -> bool {
        matches!(self, Self::List(list) if list.services.visible())
    }
}

pub(super) struct SdkHost {
    window: HostWindow,
    content: Content,
    notifications: session_core::NotificationCenter,
    close_dialog: Option<FormDialog>,
    auth: AuthSession,
    services_unavailable: bool,
    config_revision: u64,
    profile_revision: u64,
    language: Arc<i18n::LanguageSnapshot>,
    appearance: storage::AppearanceConfig,
    theme: ui::TundraTheme,
    ansi: bool,
    keyboard: InputKeyboard,
    terminal: Terminal<TestBackend>,
    size: Size,
    layout: LayoutGeneration,
    focused: bool,
    last_status: Option<WindowStatus>,
    started: Instant,
    last_draw: Instant,
    redraw: bool,
    next_animation: Option<Instant>,
    frame_sequence: u64,
}

fn load_language(code: &str) -> io::Result<Arc<i18n::LanguageSnapshot>> {
    let root =
        ascii_assets::asset_root_for_recovery_from_env_or_current_exe().map_err(asset_io_error)?;
    Ok(PreparedLanguage::load(&root, code).snapshot)
}

fn notify(notifications: &mut session_core::NotificationCenter, notification: Notification) {
    match notification {
        Notification::Status(message) => notifications.notify_status(message),
        Notification::Success(message) => {
            notifications.resolve_alert(DEFAULT_ALERT_KEY);
            notifications.notify_alert_with_key(
                DEFAULT_ALERT_KEY,
                message,
                session_core::NotificationTone::Success,
            );
        }
        Notification::Error(message) => notifications.notify_alert_with_key(
            DEFAULT_ALERT_KEY,
            message,
            session_core::NotificationTone::Error,
        ),
    }
}

impl SdkHost {
    pub(super) fn new(
        init: WindowInit,
        registration: &Application,
        watchdog: AppWatchdog,
        client: Arc<SessionServicesClient>,
        timings: &mut AppStartupTimings,
    ) -> io::Result<Self> {
        let platform = platform::native_platform();
        let (_, failed, snapshot) = client.snapshot()?;
        let (_, auth) =
            SessionServicesClient::decode::<Option<AuthSession>>(&snapshot.authorization)?;
        let auth = auth.ok_or(io::ErrorKind::PermissionDenied)?;
        if failed
            || init
                .profile
                .map(serde_json::from_value::<AuthSession>)
                .transpose()?
                .as_ref()
                != Some(&auth)
            || auth.role == UserRole::Guest
            || !registration.descriptor.platforms.contains(&platform.kind())
            || (registration.descriptor.admin_only && auth.role != UserRole::Admin)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let policy = PermissionService::new(DebugPolicy::current_build());
        let can_add_to_launcher = registration
            .services
            .contains(&HostService::LauncherCommands)
            && policy
                .authorize(Some(&auth), PermissionAction::ManageLauncher, None)
                .allowed
            && policy
                .authorize(
                    Some(&auth),
                    PermissionAction::ExecuteCommandLine,
                    Some(launch_service::COMMAND_LINE_ID),
                )
                .allowed;
        let (config_revision, config) =
            SessionServicesClient::decode::<storage::StorageConfig>(&snapshot.config)?;
        let (profile_revision, profile) =
            SessionServicesClient::decode::<SessionProfile>(&snapshot.profile)?;
        let appearance = profile.appearance.unwrap_or_default();
        let theme = crate::startup::appearance_theme(&appearance);
        let started = Instant::now();
        let language = match init
            .language
            .and_then(|data| PreparedLanguage::restore_from_shell(data, &config.language))
        {
            Some(language) => language.snapshot,
            None => load_language(&config.language)?,
        };
        timings.language_load_us = started.elapsed().as_micros() as u64;
        timings.resources_us = timings.language_load_us;
        let _language = i18n::enter_snapshot(language.clone());
        let mut window = HostWindow::new(client, started);
        let mut notifications = session_core::NotificationCenter::new(String::new());
        let activate = Instant::now();
        let launch = Launch {
            can_add_to_launcher,
        };
        let content = match registration.factory {
            Factory::List(_) => {
                let storage = StorageManager::from_layout(storage::StorageLayout::from_app_paths(
                    &platform.app_paths().map_err(io::Error::other)?,
                ));
                let (app, effects) = registration.launch(launch);
                let mut list = Box::new(ListHost {
                    app,
                    view: ListDetailController::new(),
                    services: Services::new(
                        &watchdog,
                        window.services.clone(),
                        Some(auth.clone()),
                        &storage,
                        language.clone(),
                        registration,
                    ),
                    can_add_to_launcher,
                });
                list.apply(effects, &mut window, &mut notifications)?;
                Content::List(list)
            }
            Factory::Player(_) if registration.services.contains(&HostService::Playback) => {
                let (app, effects) = registration.launch(launch);
                let mut player = Box::new(PlayerHost::new(app, watchdog));
                player.apply(effects, &mut window, &mut notifications)?;
                Content::Player(player)
            }
            _ => return Err(io::ErrorKind::PermissionDenied.into()),
        };
        let size = init.size;
        let mut host = Self {
            window,
            content,
            notifications,
            close_dialog: None,
            auth,
            services_unavailable: false,
            config_revision,
            profile_revision,
            language,
            appearance,
            theme,
            ansi: init.ansi_colors,
            keyboard: InputKeyboard::default(),
            terminal: Terminal::new(TestBackend::new(size.width, size.height))
                .unwrap_or_else(|e| match e {}),
            size,
            layout: init.layout,
            focused: init.focused,
            last_status: None,
            started,
            last_draw: started,
            redraw: true,
            next_animation: None,
            frame_sequence: 0,
        };
        host.set_focus(init.focused);
        timings.launch_activate_us = activate.elapsed().as_micros() as u64;
        Ok(host)
    }

    fn sync_session(&mut self, now: Instant) -> io::Result<()> {
        self.window.next_service_sync = now + SERVICE_TICK;
        self.window.services.acknowledge_updates();
        let (_, failed, snapshot) = self.window.services.snapshot()?;
        if SessionServicesClient::decode::<Option<AuthSession>>(&snapshot.authorization)
            .ok()
            .and_then(|(_, auth)| auth)
            .as_ref()
            != Some(&self.auth)
        {
            self.stop();
            return Ok(());
        }
        if self.services_unavailable != failed {
            self.services_unavailable = failed;
            self.redraw = true;
        }
        if snapshot
            .profile
            .as_ref()
            .is_ok_and(|v| v.revision != self.profile_revision)
        {
            let (revision, profile) =
                SessionServicesClient::decode::<SessionProfile>(&snapshot.profile)?;
            self.profile_revision = revision;
            self.appearance = profile.appearance.unwrap_or_default();
            self.theme = crate::startup::appearance_theme(&self.appearance);
            self.redraw = true;
        }
        if snapshot
            .config
            .as_ref()
            .is_ok_and(|v| v.revision != self.config_revision)
        {
            let (revision, config) =
                SessionServicesClient::decode::<storage::StorageConfig>(&snapshot.config)?;
            self.config_revision = revision;
            if self.language.code() != config.language {
                self.language = load_language(&config.language)?;
                let _language = i18n::enter_snapshot(self.language.clone());
                self.cancel_pointer();
                if self.close_dialog.is_some() {
                    self.close_dialog = Some(Self::close_form());
                }
                match &mut self.content {
                    Content::List(list) => {
                        list.services.set_language(self.language.clone());
                        list.update(
                            Event::LanguageChanged,
                            &mut self.window,
                            &mut self.notifications,
                        )?;
                    }
                    Content::Player(player) => {
                        player.update(
                            tundra_sdk::media::Event::LanguageChanged,
                            &mut self.window,
                            &mut self.notifications,
                        )?;
                        player.view.refresh_help(&player.app.page());
                    }
                }
            }
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.close_dialog = None;
        self.content.stop();
        self.window.close_status = if self.content.running() {
            WindowClose::Checking
        } else {
            WindowClose::Confirmed
        };
        self.redraw = true;
    }
}

impl HostSession for SdkHost {
    fn window(&mut self) -> &mut HostWindow {
        &mut self.window
    }

    fn receive(&mut self, message: ShellToApp) -> io::Result<()> {
        let _language = i18n::enter_snapshot(self.language.clone());
        self.receive_message(message)
    }

    fn poll(&mut self, now: Instant) -> io::Result<()> {
        if now >= self.window.next_service_sync || self.window.services.has_updates() {
            self.sync_session(now)?;
        }
        let _language = i18n::enter_snapshot(self.language.clone());
        let mut status = WindowStatus::default();
        match &mut self.content {
            Content::List(list) => {
                for event in list.services.poll(now) {
                    if self.window.close_status == WindowClose::Idle || self.close_dialog.is_some()
                    {
                        list.update(event, &mut self.window, &mut self.notifications)?;
                        self.redraw = true;
                    }
                }
                self.redraw |= list.services.take_redraw();
                status.busy = list.services.busy();
                status.running_operations = list.services.running();
                status.awaiting_approval = list.services.awaiting_approval();
                status.task_ids = list.services.task_ids();
            }
            Content::Player(player) => {
                self.redraw |= player.poll(&mut self.window, &mut self.notifications)?;
            }
        }
        if self.window.close_status == WindowClose::Checking
            && !self.content.running()
            && self.close_dialog.is_none()
        {
            self.window.close_status = WindowClose::Confirmed;
        }
        self.sync_keyboard();
        self.redraw |= self
            .window
            .input_fences
            .confirm_ready(|token| self.window.services.input_effect_fence_complete(token));
        if self.last_status.as_ref() != Some(&status) {
            self.last_status = Some(status.clone());
            self.window.output.push_back(AppToShell::Status(status));
        }
        for report in self.notifications.take_reports() {
            self.window
                .output
                .push_back(AppToShell::NotificationReport(report));
        }
        Ok(())
    }

    fn frame(&mut self, now: Instant) -> io::Result<Option<WindowFrame>> {
        if !self.window.visible
            || self.window.frozen
            || (!self.redraw && !self.next_animation.is_some_and(|at| now >= at))
        {
            return Ok(None);
        }
        let _language = i18n::enter_snapshot(self.language.clone());
        self.draw(now).map(Some)
    }

    fn poll_timeout(&self, now: Instant) -> Duration {
        if self.window.services.has_updates() {
            return Duration::ZERO;
        }
        let mut deadline = self.window.next_service_sync;
        if self.window.visible
            && !self.window.frozen
            && let Some(next) = self.next_animation
        {
            deadline = deadline.min(next);
        }
        if let Content::List(list) = &self.content
            && let Some(next) = list.services.next_deadline()
        {
            deadline = deadline.min(next);
        }
        deadline.saturating_duration_since(now)
    }

    fn shutdown(&mut self) -> io::Result<()> {
        self.content.stop();
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/session/sdk_host.rs"]
mod tests;
