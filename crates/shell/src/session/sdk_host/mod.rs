//! A single SDK application per AppHost process. No legacy page runtimes.
use super::app_host::{HostSession, HostWindow, SERVICE_TICK, WINDOW_CLOSE_TASK_KEY, WindowClose};
use super::screen_keyboard::InputKeyboard;
use super::*;
use crate::process_host::registry::Registration;
use crate::session_services::{SessionProfile, SessionServicesClient};
use ratatui::{Terminal, backend::TestBackend};
use services::Services;
use tundra_sdk::{App, Close, Effect, Event, Launch, Notification};
use ui::components::{FormAction, FormDialog, FormEvent};
use ui::list_detail::ListDetailController;
use workspace_protocol::{
    AppStartupTimings, AppToShell, BackAction, Cursor, CursorShape, LayoutGeneration, ShellToApp,
    Size, WindowFrame, WindowInit, WindowStatus,
};

mod input;
mod packages;
mod render;
mod services;

pub(super) struct SdkHost {
    window: HostWindow,
    app: Box<dyn App>,
    view: ListDetailController,
    services: Services,
    notifications: app::NotificationCenter,
    close_dialog: Option<FormDialog>,
    can_add_to_launcher: bool,
    auth: AuthSession,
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

impl SdkHost {
    pub(super) fn new(
        init: WindowInit,
        registration: Registration,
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
        let can_add_to_launcher = registration.launcher_commands
            && policy
                .authorize(Some(&auth), PermissionAction::ManageLauncher, None)
                .allowed
            && policy
                .authorize(
                    Some(&auth),
                    PermissionAction::ExecuteCommandLine,
                    Some(app::COMMAND_LINE_APPLICATION.id),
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
        let storage = StorageManager::from_layout(storage::StorageLayout::from_app_paths(
            &platform.app_paths().map_err(io::Error::other)?,
        ));
        let services = Services::new(
            &watchdog,
            client.clone(),
            Some(auth.clone()),
            &storage,
            language.clone(),
            registration.key(),
        );
        let size = init.size;
        let mut host = Self {
            window: HostWindow::new(client, started),
            app: (registration.create)(),
            services,
            view: ListDetailController::new(),
            notifications: app::NotificationCenter::new(String::new()),
            can_add_to_launcher,
            close_dialog: None,
            auth,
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
        let activate = Instant::now();
        let effects = host.app.start(Launch {
            can_add_to_launcher,
        });
        host.apply(effects)?;
        host.set_focus(init.focused);
        timings.launch_activate_us = activate.elapsed().as_micros() as u64;
        Ok(host)
    }

    fn update(&mut self, event: Event) -> io::Result<()> {
        if let Event::Command(id) = &event {
            let page = self.app.page();
            if !page
                .actions
                .iter()
                .chain(&page.categories)
                .chain(&page.refresh)
                .any(|command| command.id == *id && command.disabled.is_none())
            {
                return Ok(());
            }
        }
        let effects = self.app.update(event);
        self.apply(effects)
    }

    fn apply(&mut self, effects: Vec<Effect>) -> io::Result<()> {
        for effect in effects {
            match effect {
                Effect::Request(id, request) => self.services.submit(id, request),
                Effect::Cancel(id) => self.services.cancel(id),
                Effect::AddLauncherCommand { name, command } => {
                    if self.can_add_to_launcher {
                        let request = WindowRequest::AddLauncherCommand { name, command };
                        self.window
                            .output
                            .push_back(AppToShell::OpenApp(serde_json::to_value(request)?));
                    }
                }
                Effect::Notify(notification) => match notification {
                    Notification::Status(message) => self.notifications.notify_status(message),
                    Notification::Success(message) => {
                        self.notifications.resolve_alert(DEFAULT_ALERT_KEY);
                        self.notifications.notify_alert_with_key(
                            DEFAULT_ALERT_KEY,
                            message,
                            app::NotificationTone::Success,
                        );
                    }
                    Notification::Error(message) => self.notifications.notify_alert_with_key(
                        DEFAULT_ALERT_KEY,
                        message,
                        app::NotificationTone::Error,
                    ),
                },
            }
        }
        let page = self.app.page();
        self.view.sync(&page);
        self.services.set_launcher_available(
            page.actions
                .iter()
                .any(|action| action.completion_action && action.disabled.is_none()),
        );
        self.redraw = true;
        Ok(())
    }

    fn sync_session(&mut self, now: Instant) -> io::Result<()> {
        self.window.next_service_sync = now + SERVICE_TICK;
        self.window.services.acknowledge_updates();
        let (_, failed, snapshot) = self.window.services.snapshot()?;
        if failed
            || SessionServicesClient::decode::<Option<AuthSession>>(&snapshot.authorization)
                .ok()
                .and_then(|(_, auth)| auth)
                .as_ref()
                != Some(&self.auth)
        {
            self.stop();
            return Ok(());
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
                self.services.set_language(self.language.clone());
                let _language = i18n::enter_snapshot(self.language.clone());
                self.cancel_pointer();
                if self.close_dialog.is_some() {
                    self.close_dialog = Some(Self::close_form());
                }
                self.update(Event::LanguageChanged)?;
            }
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.close_dialog = None;
        self.services.stop();
        self.window.close_status = if self.services.running() {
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
        for event in self.services.poll(now) {
            if self.window.close_status == WindowClose::Idle || self.close_dialog.is_some() {
                self.update(event)?;
            }
        }
        if self.window.close_status == WindowClose::Checking
            && !self.services.running()
            && self.close_dialog.is_none()
        {
            self.window.close_status = WindowClose::Confirmed;
        }
        self.sync_keyboard();
        self.redraw |= self.services.take_redraw();
        self.redraw |= self
            .window
            .input_fences
            .confirm_ready(|token| self.window.services.input_effect_fence_complete(token));
        let status = WindowStatus {
            busy: self.services.busy(),
            running_operations: self.services.running(),
            awaiting_approval: self.services.awaiting_approval(),
            task_ids: self.services.task_ids(),
            ..WindowStatus::default()
        };
        if self.last_status.as_ref() != Some(&status) {
            self.last_status = Some(status.clone());
            self.window.output.push_back(AppToShell::Status(status));
        }
        for report in self.notifications.take_reports() {
            self.window
                .output
                .push_back(AppToShell::NotificationReport(serde_json::to_value(
                    report,
                )?));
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
        self.services
            .next_deadline()
            .map_or(deadline, |next| next.min(deadline))
            .saturating_duration_since(now)
    }

    fn shutdown(&mut self) -> io::Result<()> {
        self.services.stop();
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/session/sdk_host.rs"]
mod tests;
