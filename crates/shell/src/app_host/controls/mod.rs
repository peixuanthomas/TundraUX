//! UI drivers for self-contained list and playback pages.
use super::*;
use crate::process_host::registry::{Application, Factory};
use crate::session::screen_keyboard::InputKeyboard;
use crate::session_services::SessionProfile;
use lifecycle::draw_window;
use list::ListHost;
use player::PlayerHost;
use services::Services;
use tundra_sdk::{App, Close, Effect, Event, Launch, Notification};
use ui::components::{FormAction, FormDialog, FormEvent};
use ui::list_detail::ListDetailController;
use workspace_protocol::BackAction;

mod input;
mod list;
mod packages;
mod picker;
mod player;
mod render;
mod services;
mod video;

enum Content {
    List(Box<ListHost>),
    Player(Box<PlayerHost>),
    Video(Box<video::VideoHost>),
}

impl Content {
    fn stop(&mut self) {
        match self {
            Self::List(list) => {
                if let Some(service) = &mut list.services {
                    service.stop();
                }
            }
            Self::Player(player) => player.stop(),
            Self::Video(video) => video.stop(),
        }
    }

    fn running(&self) -> bool {
        matches!(self, Self::List(list) if list.services.as_ref().is_some_and(Services::running))
    }

    fn dialog_visible(&self) -> bool {
        matches!(self, Self::List(list) if list.services.as_ref().is_some_and(Services::visible))
    }
}

pub(super) struct Controls {
    content: Content,
    picker: Option<picker::Picker>,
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

impl AppHost<Controls> {
    pub(super) fn controls(
        context: HostLaunch,
        mut window: HostWindow,
        registration: &Application,
        watchdog: AppWatchdog,
        timings: &mut AppStartupTimings,
    ) -> io::Result<Self> {
        let HostLaunch {
            mut init,
            platform,
            session,
        } = context;
        let WindowSession {
            auth,
            config: (config_revision, config),
            profile,
        } = session;
        let auth = auth.ok_or(io::ErrorKind::PermissionDenied)?;
        let (profile_revision, profile) = profile.ok_or(io::ErrorKind::PermissionDenied)?;
        let policy = PermissionService::new(DebugPolicy::current_build());
        let can_add_to_launcher = registration
            .metadata
            .services
            .contains(&HostService::LauncherCommands)
            && policy
                .authorize(Some(&auth), PermissionAction::ManageLauncher, None)
                .allowed
            && command_line_authorization(DebugPolicy::current_build(), Some(&auth)).allowed;
        let appearance = profile.appearance.unwrap_or_default();
        let theme = crate::startup::appearance_theme(&appearance);
        let started = Instant::now();
        let language = match init
            .language
            .take()
            .and_then(|data| PreparedLanguage::restore_from_shell(data, &config.language))
        {
            Some(language) => language.snapshot,
            None => load_language(&config.language)?,
        };
        timings.language_load_us = started.elapsed().as_micros() as u64;
        timings.resources_us = timings.language_load_us;
        let _language = i18n::enter_snapshot(language.clone());
        let mut notifications = session_core::NotificationCenter::new(String::new());
        let activate = Instant::now();
        let launch = Launch {
            can_add_to_launcher,
        };
        let content = match registration.factory {
            Factory::List(factory) => {
                let services = if registration
                    .metadata
                    .services
                    .contains(&HostService::Packages)
                {
                    let storage =
                        StorageManager::from_layout(storage::StorageLayout::from_app_paths(
                            &platform.app_paths().map_err(io::Error::other)?,
                        ));
                    Some(Services::new(
                        &watchdog,
                        window.services.clone(),
                        Some(auth.clone()),
                        &storage,
                        language.clone(),
                        registration,
                    ))
                } else {
                    None
                };
                let mut app = factory.create(services.is_some());
                let effects = app.start(launch);
                let mut list = Box::new(ListHost {
                    app,
                    view: ListDetailController::new(),
                    services,
                    can_add_to_launcher,
                });
                list.apply(effects, &mut window, &mut notifications)?;
                Content::List(list)
            }
            Factory::Video(_)
                if registration
                    .metadata
                    .services
                    .contains(&HostService::Playback) =>
            {
                let (app, effects) = registration.launch(launch);
                debug_assert!(effects.is_empty());
                notifications.notify_status(i18n::msg!("app-video-name"));
                Content::Video(Box::new(video::VideoHost::new(
                    app,
                    watchdog,
                    init.clone(),
                    platform,
                )))
            }
            Factory::Player(_)
                if registration
                    .metadata
                    .services
                    .contains(&HostService::Playback) =>
            {
                let (app, effects) = registration.launch(launch);
                let mut player = Box::new(PlayerHost::new(app, watchdog, init.clone(), platform));
                player.apply(effects, &mut notifications);
                Content::Player(player)
            }
            _ => return Err(io::ErrorKind::PermissionDenied.into()),
        };
        let redraw = RedrawScheduler::new(
            started,
            RedrawIdentity::default(),
            appearance.motion_preference == storage::MotionPreference::Reduced,
        );
        let view = Controls {
            content,
            picker: None,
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
        };
        let mut host = Self::new(window, view, &init, 0, redraw);
        host.set_focus(init.focused);
        timings.launch_activate_us = activate.elapsed().as_micros() as u64;
        Ok(host)
    }

    fn stop(&mut self) {
        self.view.close_dialog = None;
        self.view.content.stop();
        self.window.close_status = if self.view.content.running() {
            WindowClose::Checking
        } else {
            WindowClose::Confirmed
        };
        self.redraw.request_input_redraw();
    }
}

impl TemplateDriver for AppHost<Controls> {
    fn language(&self) -> Arc<i18n::LanguageSnapshot> {
        self.view.language.clone()
    }

    fn focus_changed(&mut self, focused: bool) {
        self.set_focus(focused);
    }

    fn cancel_pointer(&mut self, bounds_changed: bool) {
        if let Some(picker) = &mut self.view.picker {
            picker.page.cancel_pointer(bounds_changed);
        }
        self.clear_pointer();
    }

    fn viewport_changed(&mut self) {
        if let Some(picker) = &mut self.view.picker {
            picker.page.viewport(
                self.layout,
                (!self.window.frozen).then_some(self.size),
                self.window.visible,
                self.focused,
            );
        }
    }

    fn resize(&mut self, _: u16, _: u16) {
        if let Content::List(list) = &self.view.content
            && let Some(service) = &list.services
        {
            service.resize(self.area());
        }
    }

    fn input(&mut self, mut input: InputEvent, back: bool) -> io::Result<()> {
        if let Some(picker) = &mut self.view.picker {
            if let InputEvent::Mouse(mouse) = &mut input {
                mouse.position.row = mouse.position.row.saturating_add(picker.page.content_top);
            }
            picker.page.input(input, back)?;
            self.redraw.request_input_redraw();
            self.finish_picker()
        } else {
            self.dispatch(input, Instant::now())?;
            self.open_picker()
        }
    }

    fn back_action(&self) -> Option<BackAction> {
        if let Some(picker) = &self.view.picker {
            return picker.page.back_action();
        }
        self.control_back_action()
    }

    fn help(&mut self) -> io::Result<()> {
        if let Some(picker) = &mut self.view.picker {
            return picker.page.help();
        }
        if !self.view.content.dialog_visible() {
            self.input(InputEvent::key(InputKey::F(1)), false)?;
        }
        Ok(())
    }

    fn keyboard(&mut self) {
        if let Some(picker) = &mut self.view.picker {
            picker.page.keyboard();
        } else {
            self.toggle_keyboard();
        }
    }

    fn dismiss_report(&mut self, id: u64) {
        if let Some(picker) = &mut self.view.picker
            && let Some(original) = picker
                .reports
                .iter()
                .find_map(|(&key, &value)| (value == id).then_some(key))
        {
            picker.reports.remove(&original);
            picker.page.dismiss_report(original);
        } else {
            self.view.notifications.dismiss_report(id);
        }
    }

    fn begin_close(&mut self) {
        let close = match &mut self.view.content {
            Content::List(list) => list.app.request_close(),
            Content::Player(player) => player.app.request_close(),
            Content::Video(video) => video.app.request_close(),
        };
        match close {
            Close::Cancel => self.cancel_close(),
            Close::Allow if !self.view.content.running() => self.stop(),
            _ => {
                self.clear_pointer();
                self.window.close_status = WindowClose::Checking;
                self.view.close_dialog = Some(Self::close_form());
                self.sync_keyboard();
            }
        }
    }

    fn service_message(&mut self, message: ShellToApp) -> io::Result<()> {
        if let Some(picker) = &mut self.view.picker
            && matches!(
                message,
                ShellToApp::TaskAction { .. } | ShellToApp::TaskCatalog { .. }
            )
        {
            return picker.page.service_message(message);
        }
        let changed = match (&mut self.view.content, message) {
            (Content::List(list), ShellToApp::TaskAction { id, cancel }) => list
                .services
                .as_mut()
                .is_some_and(|s| s.task_action(&id, cancel)),
            (Content::Video(video), message) if self.window.close_status == WindowClose::Idle => {
                video.receive(message)
            }
            (Content::Player(player), message) if self.window.close_status == WindowClose::Idle => {
                player.receive(message, &mut self.view.notifications)
            }
            _ => false,
        };
        if changed {
            self.redraw.request_input_redraw();
        }
        Ok(())
    }

    fn sync(&mut self, update: services_client::SessionUpdate) -> io::Result<bool> {
        let failed = update.failed;
        let snapshot = &update.snapshot;
        let mut changed = false;
        if SessionServicesClient::decode::<Option<AuthSession>>(&snapshot.authorization)
            .ok()
            .and_then(|(_, auth)| auth)
            .as_ref()
            != Some(&self.view.auth)
        {
            self.stop();
            return Ok(false);
        }
        if self.view.services_unavailable != failed {
            self.view.services_unavailable = failed;
            changed = true;
        }
        if snapshot
            .profile
            .as_ref()
            .is_ok_and(|v| v.revision != self.view.profile_revision)
        {
            let (revision, profile) =
                SessionServicesClient::decode::<SessionProfile>(&snapshot.profile)?;
            self.view.profile_revision = revision;
            self.view.appearance = profile.appearance.unwrap_or_default();
            self.view.theme = crate::startup::appearance_theme(&self.view.appearance);
            if let Some(picker) = &mut self.view.picker {
                picker.page.view.theme = self.view.theme.clone();
            }
            self.redraw.observe(
                Instant::now(),
                RedrawIdentity::default(),
                self.view.appearance.motion_preference == storage::MotionPreference::Reduced,
            );
            self.clear_pointer();
            changed = true;
        }
        if snapshot
            .config
            .as_ref()
            .is_ok_and(|v| v.revision != self.view.config_revision)
        {
            let (revision, config) = SessionServicesClient::decode_config(snapshot)?;
            self.view.config_revision = revision;
            if self.view.language.code() != config.language {
                changed = true;
                self.view.language = load_language(&config.language)?;
                let _language = i18n::enter_snapshot(self.view.language.clone());
                self.clear_pointer();
                if self.view.close_dialog.is_some() {
                    self.view.close_dialog = Some(Self::close_form());
                }
                match &mut self.view.content {
                    Content::List(list) => {
                        if let Some(service) = &mut list.services {
                            service.set_language(self.view.language.clone());
                        }
                        list.update(
                            Event::LanguageChanged,
                            &mut self.window,
                            &mut self.view.notifications,
                        )?;
                    }
                    Content::Video(video) => video.refresh_help(),
                    Content::Player(player) => {
                        player.update(
                            tundra_sdk::media::Event::LanguageChanged,
                            &mut self.view.notifications,
                        );
                        player.view.refresh_help(&player.app.page());
                    }
                }
            }
        }
        if let Some(picker) = &mut self.view.picker {
            changed |= picker.page.sync(update)?;
        }
        Ok(changed)
    }

    fn advance(&mut self, now: Instant, mut changed: bool) -> io::Result<Option<WindowStatus>> {
        let mut status = WindowStatus::default();
        let area = self.area();
        match &mut self.view.content {
            Content::List(list) => {
                let active = self.window.close_status == WindowClose::Idle
                    || self.view.close_dialog.is_some();
                if let Some(service) = &mut list.services {
                    for event in service.poll(now) {
                        if active {
                            list.update(event, &mut self.window, &mut self.view.notifications)?;
                            self.redraw.request_input_redraw();
                        }
                    }
                }
                if active
                    && list.app.waiting()
                    && let Some(effects) = list.app.poll()
                {
                    list.apply(effects, &mut self.window, &mut self.view.notifications)?;
                    self.redraw.request_input_redraw();
                }
                status.busy = list.app.waiting();
                if let Some(service) = &mut list.services {
                    changed |= service.take_redraw();
                    status.busy |= service.busy();
                    status.running_operations = service.running();
                    status.awaiting_approval = service.awaiting_approval();
                    status.task_ids = service.task_ids();
                }
            }
            Content::Player(player) => {
                changed |= player.poll(&mut self.window, &mut self.view.notifications);
            }
            Content::Video(video) => {
                let updated = video.poll(area, &mut self.window, &mut self.view.notifications);
                changed |= updated && self.view.picker.is_none() && self.window.visible;
            }
        }
        if self.window.close_status == WindowClose::Checking
            && !self.view.content.running()
            && self.view.close_dialog.is_none()
        {
            self.window.close_status = WindowClose::Confirmed;
        }
        self.sync_keyboard();
        if changed {
            self.redraw.request_input_redraw();
        }
        for report in self.view.notifications.take_reports() {
            self.window
                .output
                .push_back(AppToShell::NotificationReport(report));
        }
        if self.view.picker.is_some() {
            return self.poll_picker(now, changed);
        }
        Ok(Some(status))
    }

    fn paint(&mut self, now: Instant) -> io::Result<Paint> {
        if let Some(picker) = &mut self.view.picker {
            let mut paint = picker.page.paint(now)?;
            paint.frame.status_report = paint
                .frame
                .status_report
                .and_then(|id| picker.reports.get(&id).copied());
            picker.page.redraw.did_draw_finished(now, Instant::now());
            return Ok(paint);
        }
        self.draw(now)
    }

    fn service_timeout(&self, now: Instant) -> Duration {
        if let Some(picker) = &self.view.picker {
            return picker.page.service_timeout(now);
        }
        if let Content::List(list) = &self.view.content {
            if list.app.waiting() {
                return HOST_TICK;
            }
            if let Some(next) = list.services.as_ref().and_then(Services::next_deadline) {
                return next.saturating_duration_since(now);
            }
        }
        Duration::MAX
    }

    fn stop_services(&mut self) -> io::Result<()> {
        self.view.content.stop();
        if let Some(mut picker) = self.view.picker.take() {
            picker.page.shutdown()?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/session/template_controls.rs"]
mod tests;
