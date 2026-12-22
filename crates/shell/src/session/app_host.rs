use super::window_launch::{WindowApplication, WindowOwner};
use super::*;
use crate::process_host::{WorkerConnection, registry::HostService};
use crate::session_services::SessionServicesClient;
use ratatui::{Terminal, backend::TestBackend};
use watchdog::{AppCriticality, AppDescriptor, AppId};
use workspace_protocol::{
    AppStartupTimings, Cursor, CursorShape, LayoutGeneration, MAX_IMAGE_BYTES, MIN_CONTENT_SIZE,
    ShellAction as HostAction, Size, SupervisorToWorker, WindowFrame, WindowStatus,
    WorkerToSupervisor,
};

const HOST_TICK: Duration = Duration::from_millis(16);
pub(super) const SERVICE_TICK: Duration = Duration::from_millis(250);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const WINDOW_CLOSE_TASK_KEY: &str = "workspace.window-close-task";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum WindowClose {
    #[default]
    Idle,
    Checking,
    Confirmed,
    Cancelled,
}

#[derive(Default)]
pub(super) struct InputFences {
    pending: VecDeque<EffectInputFence>,
    pub(super) processed: u64,
    pub(super) confirmed: u64,
}

struct EffectInputFence {
    serial: u64,
    input_effect: u64,
}

impl InputFences {
    pub(super) fn observe_input(&mut self, serial: u64) {
        self.processed = self.processed.max(serial);
    }

    pub(super) fn receive(&mut self, serial: u64, input_effect: u64) {
        self.observe_input(serial);
        self.pending.push_back(EffectInputFence {
            serial,
            input_effect,
        });
    }

    pub(super) fn confirm_ready(&mut self, mut complete: impl FnMut(u64) -> bool) -> bool {
        let mut confirmed = self.confirmed;
        for fence in &self.pending {
            if !complete(fence.input_effect) {
                break;
            }
            confirmed = confirmed.max(fence.serial);
        }
        let changed = self.confirmed != confirmed;
        self.confirmed = confirmed;
        changed
    }

    fn drain_confirmed(&mut self) -> impl Iterator<Item = u64> + '_ {
        let count = self
            .pending
            .iter()
            .take_while(|fence| fence.serial <= self.confirmed)
            .count();
        self.pending.drain(..count).map(|fence| fence.serial)
    }
}

impl ShellSession {
    pub(in crate::session) fn begin_window_close_request(&mut self) -> bool {
        if self.window_close != WindowClose::Idle {
            return false;
        }
        self.window_close_explicit = false;
        self.window_close = WindowClose::Checking;
        true
    }
}

pub(super) struct HostWindow {
    pub services: Arc<SessionServicesClient>,
    pub output: VecDeque<AppToShell>,
    pub input_fences: InputFences,
    pub close_status: WindowClose,
    pub next_service_sync: Instant,
    pub visible: bool,
    pub frozen: bool,
}

impl HostWindow {
    pub fn new(services: Arc<SessionServicesClient>, now: Instant) -> Self {
        Self {
            services,
            output: VecDeque::new(),
            input_fences: InputFences::default(),
            close_status: WindowClose::Idle,
            next_service_sync: now + SERVICE_TICK,
            visible: true,
            frozen: false,
        }
    }
}

pub(super) trait HostSession {
    fn window(&mut self) -> &mut HostWindow;
    fn receive(&mut self, message: ShellToApp) -> io::Result<()>;
    fn poll(&mut self, now: Instant) -> io::Result<()>;
    fn frame(&mut self, now: Instant) -> io::Result<Option<WindowFrame>>;
    fn poll_timeout(&self, now: Instant) -> Duration;
    fn shutdown(&mut self) -> io::Result<()>;
}

struct AppHostSession {
    window: HostWindow,
    state: ShellSession,
    platform: Arc<dyn Platform>,
    watchdog: AppWatchdog,
    compositor: ScreenCompositor,
    icons: Option<LauncherIconRuntime>,
    command_lines: Option<CommandLineHosts>,
    vim: Option<vim_host::EditorVimHost>,
    scripts: Option<script_host::ScriptHosts>,
    browser: Option<browser_host::BrowserHost>,
    terminal: Terminal<TestBackend>,
    theme: ui::TundraTheme,
    theme_reloader: UserThemeReloader,
    redraw: RedrawScheduler,
    last_background_poll: Instant,
    last_storage_config_revision: u64,
    status_dirty: bool,
    size: Size,
    layout: LayoutGeneration,
    focused: bool,
    last_status: Option<WindowStatus>,
    frame_sequence: u64,
}

impl AppHostSession {
    fn background_tasks(
        application: WindowApplication,
        watchdog: AppWatchdog,
        startup: &ShellStartupState,
        platform: &Arc<dyn Platform>,
    ) -> ShellSettingsTaskRuntime {
        // File searches, logs and management queries share the host task group.
        if application.needs(HostService::SystemSettings) {
            ShellSettingsTaskRuntime::new_managed_with_system_services(
                watchdog,
                None,
                system_services_config_for_startup(startup),
                Some(platform.clone()),
            )
        } else {
            ShellSettingsTaskRuntime::new_managed(watchdog)
        }
    }

    fn new(
        init: WindowInit,
        launch: WindowLaunch,
        process: ProcessWatchdog,
        watchdog: AppWatchdog,
        services: Arc<SessionServicesClient>,
        timings: &mut AppStartupTimings,
    ) -> io::Result<Self> {
        let application = launch.application();
        let document = application.needs(HostService::Document);
        let auth: Option<AuthSession> = init.profile.map(serde_json::from_value).transpose()?;
        let (_, _, session_snapshot) = services.snapshot()?;
        let (_, authoritative_auth): (_, Option<AuthSession>) =
            SessionServicesClient::decode(&session_snapshot.authorization)?;
        if authoritative_auth != auth {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (_, config): (_, storage::StorageConfig) =
            SessionServicesClient::decode(&session_snapshot.config)?;
        if auth
            .as_ref()
            .is_some_and(|auth| auth.role != UserRole::Guest)
        {
            SessionServicesClient::decode::<crate::session_services::SessionProfile>(
                &session_snapshot.profile,
            )?;
        }
        let language_ready = init.language.map(|data| {
            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
            let task = watchdog::OwnedTask::spawn_blocking_on(
                crate::process_host::event_loop::runtime().handle(),
                move || {
                    let started = Instant::now();
                    let language = PreparedLanguage::restore_from_shell(data, &config.language);
                    let _ = sender.send((language, started.elapsed().as_micros() as u64));
                },
            );
            (receiver, task)
        });
        let platform: Arc<dyn Platform> = Arc::from(platform::native_platform());
        let mut startup = ShellStartupState::clean(platform.kind(), platform.capabilities());
        startup.storage_manager = Some(StorageManager::from_layout(
            storage::StorageLayout::from_app_paths(
                &platform.app_paths().map_err(io::Error::other)?,
            ),
        ));
        startup.debug_policy = DebugPolicy::current_build();
        let storage = startup.storage_manager.clone();
        let explorer = storage
            .as_ref()
            .filter(|_| application.needs(HostService::Directory))
            .map(|storage| {
                ShellExplorerTaskRuntime::new_managed(storage.clone(), watchdog.clone())
            });
        let diagnostics = storage
            .as_ref()
            .filter(|_| application.needs(HostService::Diagnostics))
            .map(|storage| {
                ShellDiagnosticsTaskRuntime::new_managed(
                    storage.clone(),
                    process.clone(),
                    watchdog.clone(),
                )
            });
        let settings = Self::background_tasks(application, watchdog.clone(), &startup, &platform);
        let resources_started = Instant::now();
        let ascii_assets = if init.image_cell_size.is_some() {
            ui::RuntimeAsciiAssets::load_default()
        } else {
            ui::RuntimeAsciiAssets::load_default_without_images()
        }
        .map_err(asset_io_error)?;
        timings.resources_us = resources_started.elapsed().as_micros() as u64;
        let (language, language_restore_us) = language_ready
            .map(|(receiver, _task)| receiver.recv())
            .transpose()
            .map_err(io::Error::other)?
            .unwrap_or((None, 0));
        let size = Size::new(
            init.size.width.max(MIN_CONTENT_SIZE.width),
            init.size
                .height
                .max(MIN_CONTENT_SIZE.height)
                .min(u16::MAX - 2),
        );
        let terminal_size = (
            size.width,
            size.height
                + if application == WindowApplication::Setup {
                    0
                } else {
                    2
                },
        );
        let build_started = Instant::now();
        let mut construction_language_us = 0;
        let mut state = ShellSession::new_with_runtime_services(
            ShellLaunchConfig::default(),
            terminal_size,
            startup,
            ascii_assets,
            ShellRuntimeServices {
                language,
                terminal_capabilities: ui::RenderCapabilities {
                    color: if init.ansi_colors {
                        ui::ColorCapability::Ansi
                    } else {
                        ui::ColorCapability::TrueColor
                    },
                    image_protocol: init.image_cell_size.is_some(),
                    ..Default::default()
                },
                explorer,
                diagnostics,
                editor: if document {
                    ShellEditorTaskRuntime::new_managed(watchdog.clone())
                } else {
                    ShellEditorTaskRuntime::unavailable()
                },
                settings,
                window_owner: WindowOwner::App(application),
                inherited_auth: auth,
                session_snapshot: Some(session_snapshot),
            },
            Some(&mut construction_language_us),
        );
        timings.language_load_us = language_restore_us + construction_language_us;
        timings.session_build_us = build_started.elapsed().as_micros() as u64;
        if application.needs(HostService::LaunchCatalog) {
            state.launcher_task_runtime = Some(ShellLauncherTaskRuntime::new_managed(
                platform.clone(),
                watchdog.clone(),
            ));
        }
        state.set_terminal_text_sizing_support(init.text_sizing);
        let sync_started = Instant::now();
        services.sync_session(&mut state);
        timings.session_sync_us = sync_started.elapsed().as_micros() as u64;
        let _language = i18n::enter_snapshot(state.language.clone());
        let theme = ui::TundraTheme::default_dark();
        if let Some([width, height]) = init.image_cell_size {
            state.terminal_image_cell_size = [width.max(1), height.max(1)];
            state.jpeg_height = init.inline_jpeg.then_some(workspace::MEDIA_HEIGHTS[0]);
        }
        if document {
            state.set_editor_media_theme(&theme);
        }
        let activation_started = Instant::now();
        launch.activate(&mut state, platform.as_ref());
        timings.launch_activate_us = activation_started.elapsed().as_micros() as u64;
        if state.content_screen() == ShellScreen::Home && application != WindowApplication::Home {
            let message = state.pages.common.error_message.as_ref().map_or_else(
                || state.to_shell_chrome_view_model().status.full_message(),
                i18n::LocalizedText::render_current,
            );
            return Err(io::Error::other(message));
        }
        let now = Instant::now();
        let redraw = RedrawScheduler::new(
            now,
            RedrawIdentity::from_session(&state),
            reduced_motion_enabled(&state),
        );
        let last_storage_config_revision = state.app.storage_config_revision();
        let mut host = Self {
            state,
            platform,
            window: HostWindow::new(services, now),
            compositor: ScreenCompositor::default(),
            icons: None,
            command_lines: application
                .needs(HostService::Terminal)
                .then(|| CommandLineHosts::new(watchdog.clone())),
            vim: document.then(|| vim_host::EditorVimHost::new(watchdog.clone())),
            scripts: None,
            browser: application
                .needs(HostService::Web)
                .then(|| Default::default()),
            terminal: Terminal::new(TestBackend::new(terminal_size.0, terminal_size.1))
                .unwrap_or_else(|error| match error {}),
            theme,
            theme_reloader: UserThemeReloader::new(storage, now),
            redraw,
            watchdog,
            last_background_poll: now - HOST_TICK,
            last_storage_config_revision,
            status_dirty: true,
            size,
            layout: init.layout,
            focused: init.focused,
            last_status: None,
            frame_sequence: 0,
        };
        if let Some([width, height]) = init.image_cell_size {
            if let Some(runtime) = &mut host.command_lines {
                runtime.set_cell_size(width, height);
            }
            if let Some(runtime) = &mut host.vim {
                runtime.set_cell_size(width, height);
            }
            host.enable_workspace_images(application, width, height);
        }
        host.compositor.capture_enabled = true;
        if !init.focused {
            host.set_focused(false);
        }
        Ok(host)
    }

    fn enable_workspace_images(&mut self, application: WindowApplication, width: u16, height: u16) {
        self.compositor.capture_workspace_images = true;
        // AppHosts send pixels to Shell. Only Shell may write terminal graphics commands.
        let picker = ui::EditorImagePicker::for_workspace(width, height);
        match application {
            WindowApplication::Home | WindowApplication::Launcher => {
                self.icons =
                    LauncherIconRuntime::spawn(self.platform.clone(), picker, &self.watchdog).ok();
            }
            WindowApplication::Setup => self.compositor.set_terminal_image_picker(Some(picker)),
            _ => {}
        }
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if let Some(runtime) = &mut self.command_lines {
            runtime.observe_window_focus(focused);
        }
        if let Some(runtime) = &mut self.vim {
            runtime.observe_window_focus(&self.state, focused);
        }
        if let Some(runtime) = &mut self.scripts {
            runtime.observe_window_focus(&self.state, focused);
        }
        self.state.apply_input_with_platform(
            if focused {
                InputEvent::FocusGained
            } else {
                InputEvent::FocusLost
            },
            self.platform.as_ref(),
        );
    }

    fn content_top(&self) -> u16 {
        u16::from(self.state.window_owner != WindowOwner::App(WindowApplication::Setup))
    }

    fn update_viewport(
        &mut self,
        layout: LayoutGeneration,
        size: Option<Size>,
        visible: bool,
        focused: bool,
    ) {
        if layout < self.layout {
            return;
        }
        if self.window.frozen != size.is_none()
            || self.window.visible != visible
            || self.focused != focused
        {
            self.redraw.request_input_redraw();
        }
        if visible
            && !self.window.visible
            && self.state.window_owner == WindowOwner::App(WindowApplication::Home)
        {
            self.state.reload_home_on_focus();
        }
        self.window.frozen = size.is_none();
        self.window.visible = visible;
        if self.layout != layout {
            self.state.cancel_pointer_gestures_for_modal();
            self.compositor.cancel_for_bounds_change();
            self.layout = layout;
            self.redraw.request_redraw();
        }
        if self.focused != focused {
            self.set_focused(focused);
        }
        if let Some(size) = size
            && visible
            && size != self.size
        {
            self.size = Size::new(size.width, size.height.min(u16::MAX - 2));
            let width = self.size.width;
            let height = self.size.height + 2 * self.content_top();
            self.terminal.backend_mut().resize(width, height);
            self.state.apply_input_with_platform(
                InputEvent::Resize { width, height },
                self.platform.as_ref(),
            );
            self.compositor.cancel_for_bounds_change();
            self.redraw.request_redraw();
        }
    }

    fn dispatch(&mut self, input: InputEvent, from_back_button: bool) {
        let received_at = Instant::now();
        let _language = i18n::enter_snapshot(self.state.language.clone());
        let before = RedrawIdentity::from_session(&self.state);
        let Some(input) = self.compositor.prepare_input(
            &mut self.state,
            input,
            self.platform.as_ref(),
            received_at,
        ) else {
            self.redraw.request_input_redraw();
            return;
        };
        let native = !from_back_button && !self.state.escape_cancels_action(&input);
        let action = if native
            && self
                .scripts
                .as_mut()
                .is_some_and(|scripts| scripts.handle_input(&mut self.state, &input))
        {
            ShellAction::Redraw
        } else if native
            && let Some(vim) = &mut self.vim
            && vim.captures_input(&self.state, &input)
        {
            if let Err(error) = vim.handle_input(&self.state, &input) {
                self.state.report_editor_error(i18n::msg!(
                    "shell-vim-runtime-error",
                    reason = error.to_string()
                ));
            }
            ShellAction::Redraw
        } else if native
            && let Some(terminal) = &mut self.command_lines
            && command_line_captures_input(&self.state, &input)
        {
            let terminal_area = self.state.command_line_input_area();
            let event = terminal.handle_input(&mut self.state, &input, terminal_area);
            self.command_line_event(event);
            ShellAction::Redraw
        } else {
            self.compositor
                .dispatch_input(&mut self.state, input, self.platform.as_ref(), received_at)
                .0
        };
        synchronize_motion_hit_map_after_input(
            &mut self.state,
            &mut self.redraw,
            before,
            received_at,
        );
        let context = self.render_context(received_at);
        self.compositor
            .synchronize_after_input(&self.state, &context);
        self.observe_action(action);
        self.redraw.request_input_redraw();
    }

    fn command_line_event(&mut self, event: CommandLineHostEvent) {
        match event {
            CommandLineHostEvent::PanicRequested => {
                self.window
                    .output
                    .push_back(AppToShell::ShellAction(HostAction::DebugPanicRequested));
            }
            CommandLineHostEvent::ExitToCaller => {
                self.state.close_page_instance(self.state.active_page_id());
            }
            CommandLineHostEvent::ResetRequested => {
                self.window
                    .output
                    .push_back(AppToShell::ShellAction(HostAction::Reset(
                        workspace_protocol::ResetTarget::UserData,
                    )));
            }
            CommandLineHostEvent::LifecycleRequested(request) => {
                self.window.output.push_back(AppToShell::ShellAction(
                    HostAction::SessionLifecycle(request),
                ));
            }
            CommandLineHostEvent::None => {}
        }
    }

    fn observe_action(&mut self, action: ShellAction) {
        let request = match action {
            ShellAction::PowerOff => Some(HostAction::PowerOff),
            ShellAction::Reboot => Some(HostAction::Reboot),
            ShellAction::Exit if self.state.restart_requested() => Some(HostAction::Restart),
            ShellAction::Exit => Some(HostAction::Exit),
            ShellAction::Redraw => None,
        };
        if let Some(request) = request {
            self.window
                .output
                .push_back(AppToShell::ShellAction(request));
        }
    }

    fn request_close(&mut self) {
        if self.state.begin_window_close_request() {
            self.window.output.push_back(AppToShell::CloseDeferred);
            self.redraw.request_redraw();
        }
    }

    fn has_running_operations(&self) -> bool {
        self.state.tasks.has_running_operations()
            || self.state.pages.browser.selected_id().is_some()
                && self.browser.as_ref().is_some_and(|browser| {
                    browser.has_running_operations(&self.state.pages.browser)
                })
    }

    fn check_close(&mut self) {
        use tundra_sdk::Close;

        if self.state.window_close != WindowClose::Checking
            || !self.state.interactive_overlays().is_empty()
        {
            return;
        }
        let dirty = self.state.pages.editor.ids().into_iter().find(|&id| {
            self.state
                .with_page_context(id, |state| {
                    state.dirty_editor_revision().is_some_and(|current| {
                        !state.approved_editor_closes.get(&id).is_some_and(
                            |&(revision, discard)| discard && revision == Some(current),
                        )
                    })
                })
                .unwrap_or(false)
        });
        if let Some(id) = dirty {
            if self
                .state
                .pages
                .editor
                .get(id)
                .is_some_and(|page| page.after_save() == Some(tundra_sdk::document::Next::Close))
            {
                return;
            }
            self.state.activate_task_page(id);
            self.state.confirm_editor_close();
            self.redraw.request_redraw();
            return;
        }
        let terminal = self
            .command_lines
            .as_mut()
            .map(CommandLineHosts::request_close);
        let mut confirm_task = terminal == Some(Close::Wait);
        let mut cancel = terminal == Some(Close::Cancel);
        let mut saving = false;
        for id in self.state.pages.common.ids() {
            match self.state.page_app_close(id) {
                Some(Close::Cancel) => cancel = true,
                Some(Close::Wait) if self.state.tasks.page_can_stop_operation(id) => {
                    confirm_task = true;
                }
                Some(Close::Wait) => saving = true,
                _ => {}
            }
        }
        if cancel {
            self.state.approved_editor_closes.clear();
            self.state.window_close = WindowClose::Cancelled;
            return;
        }
        // Recheck pending saves on the next poll. Only interruptible jobs offer Stop and close.
        if saving {
            return;
        }
        if confirm_task
            || self.has_running_operations()
            || self
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running)
            || self.state.auto_admin_running()
        {
            self.state.notify_modal_with_options(
                ShellNotification::modal(
                    i18n::msg!("workspace-close-task-title"),
                    i18n::msg!("workspace-close-task-message"),
                    ui::NotificationTone::Warning,
                    vec![
                        ShellNotificationAction::new(
                            "stop-and-close",
                            i18n::msg!("workspace-close-task-confirm"),
                        )
                        .with_follow_up(ShellCommand::ConfirmWindowClose),
                        ShellNotificationAction::new("cancel", i18n::msg!("shell-cancel"))
                            .with_shortcut(InputKey::Escape)
                            .with_follow_up(ShellCommand::CancelWindowClose)
                            .cancel(),
                    ],
                )
                .with_key(WINDOW_CLOSE_TASK_KEY),
            );
            self.redraw.request_redraw();
        } else {
            self.state.window_close = WindowClose::Confirmed;
        }
    }

    fn background_poll_timeout(&self, now: Instant) -> Duration {
        let next_poll =
            HOST_TICK.saturating_sub(now.saturating_duration_since(self.last_background_poll));
        let work = if session_has_background_work(&self.state) {
            next_poll
        } else {
            Duration::MAX
        };
        let timers = self
            .state
            .background_timer_timeout(now, Duration::MAX)
            .max(next_poll);
        self.state.notification_poll_timeout(now, work.min(timers))
    }

    fn render_context(&self, now: Instant) -> ui::RenderContext {
        ui::RenderContext::from_theme_with_transitions(
            &self.theme,
            self.redraw.frame(now, animation_speed_percent(&self.state)),
            self.redraw.transitions(now),
            self.state.render_capabilities(),
        )
    }

    fn cursor_shape(&self) -> CursorShape {
        let style = if let Some(terminal) = &self.command_lines
            && self.state.active_screen() == ShellScreen::CommandLine
        {
            terminal
                .visible_host(&self.state)
                .view_model()
                .terminal
                .cursor_style
        } else {
            self.state
                .editor_vim_terminal
                .as_ref()
                .map_or(ui::CommandLineCursorStyle::Default, |terminal| {
                    terminal.cursor_style
                })
        };
        use ui::CommandLineCursorStyle as Native;
        match style {
            Native::Default => CursorShape::Default,
            Native::BlinkingBlock => CursorShape::BlinkingBlock,
            Native::SteadyBlock => CursorShape::SteadyBlock,
            Native::BlinkingUnderline => CursorShape::BlinkingUnderline,
            Native::SteadyUnderline => CursorShape::SteadyUnderline,
            Native::BlinkingBar => CursorShape::BlinkingBar,
            Native::SteadyBar => CursorShape::SteadyBar,
        }
    }
}

impl HostSession for AppHostSession {
    fn window(&mut self) -> &mut HostWindow {
        &mut self.window
    }

    fn receive(&mut self, message: ShellToApp) -> io::Result<()> {
        self.status_dirty = true;
        match message {
            ShellToApp::Viewport {
                layout,
                size,
                visible,
                focused,
            } => {
                self.update_viewport(layout, size, visible, focused);
            }
            ShellToApp::Input {
                serial,
                layout,
                event,
            } if layout == self.layout && self.window.visible && !self.window.frozen => {
                self.window.input_fences.observe_input(serial);
                let mut input = serde_json::from_value(event)?;
                if let InputEvent::Mouse(mouse) = &mut input {
                    mouse.position.row = mouse.position.row.saturating_add(self.content_top());
                }
                self.dispatch(input, false);
            }
            ShellToApp::Back { layout, action }
                if layout == self.layout
                    && self.focused
                    && !self.window.frozen
                    && self.state.back_action() == Some(action) =>
            {
                self.dispatch(InputEvent::key(InputKey::Escape), true);
            }
            ShellToApp::Keyboard { layout }
                if layout == self.layout && self.focused && !self.window.frozen =>
            {
                self.state.toggle_input_keyboard();
                self.redraw.request_input_redraw();
            }
            ShellToApp::Help { layout }
                if layout == self.layout && self.focused && !self.window.frozen =>
            {
                self.state.open_page_help();
                self.redraw.request_input_redraw();
            }
            ShellToApp::CancelPointer { layout } if layout == self.layout => {
                self.state.cancel_pointer_gestures_for_modal();
                self.state.interaction.pointer_position = None;
                self.state.hovered_component = None;
                self.redraw.request_input_redraw();
            }
            ShellToApp::DismissNotificationReports { ids } => {
                for id in ids {
                    self.state.app.dismiss_notification_report(id);
                }
                self.redraw.request_redraw();
            }
            ShellToApp::MediaHeight(height) if self.state.jpeg_height.is_some() => {
                self.state.jpeg_height = Some(height);
            }
            ShellToApp::RequestClose => self.request_close(),
            ShellToApp::InputFence { serial } => {
                self.window
                    .input_fences
                    .receive(serial, self.window.services.input_effect_fence());
                self.redraw.request_input_redraw();
            }
            ShellToApp::TaskAction { id, cancel } => {
                if let Some((domain, request, page)) = self.state.tasks.history_task(&id) {
                    if cancel {
                        self.state.tasks.cancel(domain, request);
                    } else if let Some(page) = page {
                        self.state.activate_task_page(page);
                    }
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::TaskCatalog { ids } => {
                self.state.window_task_ids = ids.into_iter().collect();
                self.redraw.request_redraw();
            }
            ShellToApp::ShowBrowserSettings
                if self.state.active_screen() == ShellScreen::Settings =>
            {
                self.state.open_browser_settings();
                self.redraw.request_redraw();
            }
            ShellToApp::BrowserStatus(status)
                if self.state.pages.settings.selected_id().is_some() =>
            {
                self.state.receive_browser_status(status);
                self.redraw.request_redraw();
            }
            ShellToApp::BrowserAction(action)
                if self.state.pages.browser.selected_id().is_some() =>
            {
                self.state.pages.browser.settings_actions.push_back(action);
            }
            ShellToApp::OpenUrl(url) if self.state.pages.browser.selected_id().is_some() => {
                self.state.open_browser(Some(url));
                self.redraw.request_redraw();
            }
            ShellToApp::FilePickerResult { request, paths } => {
                let _language = i18n::enter_snapshot(self.state.language.clone());
                self.state.finish_file_picker(
                    request,
                    paths.into_iter().map(|p| p.0).collect(),
                    self.platform.as_ref(),
                );
                self.redraw.request_redraw();
            }
            _ => {}
        }
        Ok(())
    }

    fn poll(&mut self, now: Instant) -> io::Result<()> {
        let _language = i18n::enter_snapshot(self.state.language.clone());
        let mut changed = false;
        if now >= self.window.next_service_sync || self.window.services.has_updates() {
            changed |= self.window.services.sync_session(&mut self.state);
            self.window.next_service_sync = now + SERVICE_TICK;
            if self.state.auth_session().is_none() {
                self.state.window_close = WindowClose::Confirmed;
                self.window.close_status = WindowClose::Confirmed;
                return Ok(());
            }
        }
        if changed || self.background_poll_timeout(now).is_zero() {
            let (action, background_changed) =
                self.state.poll_background_at(self.platform.as_ref(), now);
            self.observe_action(action);
            changed |= background_changed;
            self.last_background_poll = now;
        }
        if self.state.pages.editor.selected_id().is_some() {
            changed |= self
                .state
                .poll_editor_video(self.window.visible && !self.window.frozen);
        }
        if let Some(browser) = &mut self.browser
            && self.state.pages.browser.selected_id().is_some()
        {
            changed |= browser.poll(
                &mut self.state,
                self.platform.as_ref(),
                &self.watchdog,
                self.window.visible && !self.window.frozen,
            );
        }
        changed |= self.state.poll_input_keyboard(now);
        if self
            .theme_reloader
            .poll_at(now, &mut self.theme, &mut self.state)
        {
            if self.vim.is_some() {
                self.state.set_editor_media_theme(&self.theme);
            }
            changed = true;
        }
        if let Some(terminal) = &mut self.command_lines {
            let accent = self
                .theme
                .tokens()
                .for_capability(self.state.render_capabilities().color)
                .accent;
            let (terminal_changed, event) = terminal.poll(&mut self.state, &self.platform, accent);
            self.command_line_event(event);
            changed |= terminal_changed;
        }
        if let Some(vim) = &mut self.vim {
            changed |= vim.poll(&mut self.state, self.platform.as_ref());
        }
        if self.scripts.is_none()
            && self
                .state
                .pages
                .editor
                .iter()
                .any(|(_, page)| page.script_enabled())
            && let WindowOwner::App(owner) = self.state.window_owner
            && owner.needs(HostService::Script)
        {
            let mut scripts = script_host::ScriptHosts::new(self.watchdog.clone());
            let [width, height] = self.state.terminal_image_cell_size;
            scripts.set_cell_size(width, height);
            scripts.observe_window_focus(&self.state, self.focused);
            self.scripts = Some(scripts);
        }
        if let Some(scripts) = &mut self.scripts {
            changed |= scripts.poll(&mut self.state, self.platform.as_ref());
        }
        changed |= self
            .icons
            .as_mut()
            .is_some_and(LauncherIconRuntime::poll_results);
        if let Some(routed) = self.compositor.take_deferred_close(&self.state) {
            let action = self
                .state
                .apply_routed_event(routed, self.platform.as_ref(), now);
            self.observe_action(action);
            self.redraw.request_redraw();
        }
        if self.state.content_screen() == ShellScreen::Home
            && self.state.window_owner != WindowOwner::App(WindowApplication::Home)
            && self.state.window_close == WindowClose::Idle
        {
            self.state.window_close = WindowClose::Confirmed;
        }
        self.check_close();
        if self.state.window_close == WindowClose::Cancelled {
            self.state.window_close_explicit = false;
            self.state.window_close = WindowClose::Idle;
            self.window.output.push_back(AppToShell::CloseCancelled);
        }
        if let Some(request) = self.state.window_global_request.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(match request {
                    ShellCommand::Restart => HostAction::Restart,
                    ShellCommand::RestartWithArguments(args) => HostAction::SessionLifecycle(
                        workspace_protocol::SessionLifecycle::Reboot(Some(args)),
                    ),
                    _ => HostAction::Exit,
                }));
        }
        if let Some(target) = self.state.requested_reset.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::Reset(target)));
        }
        for launch in self.state.window_launches.drain(..) {
            self.window.output.push_back(match launch {
                WindowRequest::BrowserStatus(status) => AppToShell::BrowserStatus(status),
                WindowRequest::BrowserAction(action) => AppToShell::BrowserAction(action),
                launch => AppToShell::OpenApp(launch),
            });
        }
        if !self.state.window_picked_files.is_empty() {
            let paths = self
                .state
                .window_picked_files
                .drain(..)
                .map(workspace_protocol::NativePath)
                .collect();
            self.window.output.push_back(AppToShell::FilesPicked(paths));
        }
        if let Some((id, cancel)) = self.state.window_task_action.take() {
            self.window
                .output
                .push_back(AppToShell::TaskAction { id, cancel });
        }
        if std::mem::take(&mut self.state.window_tasks_requested) {
            self.window.output.push_back(AppToShell::ToggleTasks);
        }
        let config_revision = self.state.app.storage_config_revision();
        if self.last_storage_config_revision != config_revision {
            self.last_storage_config_revision = config_revision;
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::SettingsChanged));
        }
        // The durable receipt must precede any frame confirming this input.
        if let Some(commit) = self.state.automation_commit.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::AutomationChanged(
                    commit,
                )));
        }
        if let Some(code) = self.state.window_language_reloaded.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::LanguageReloaded {
                    code,
                }));
        }
        if let Some(manifest) = self.state.update_apply_manifest() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::UpdatePrepared(
                    manifest.to_owned(),
                )));
            self.state.window_close = WindowClose::Confirmed;
        }
        for report in self.state.app.take_notification_reports() {
            self.window
                .output
                .push_back(AppToShell::NotificationReport(report));
        }
        self.window.close_status = self.state.window_close;
        if self.window.close_status == WindowClose::Confirmed {
            return Ok(());
        }
        if self
            .window
            .input_fences
            .confirm_ready(|token| self.window.services.input_effect_fence_complete(token))
        {
            self.redraw.request_redraw();
        }
        let minimum = [
            self.command_lines
                .as_ref()
                .and_then(CommandLineHosts::minimum_content_size),
            self.vim
                .as_ref()
                .and_then(vim_host::EditorVimHost::minimum_content_size),
            self.scripts
                .as_ref()
                .and_then(script_host::ScriptHosts::minimum_content_size),
        ]
        .into_iter()
        .flatten()
        .fold(MIN_CONTENT_SIZE, |minimum, (width, height)| {
            Size::new(minimum.width.max(width), minimum.height.max(height))
        });
        let running_operations = self.has_running_operations();
        let busy = running_operations
            || self.state.tasks.has_running()
            || self.state.auto_admin_running()
            || self
                .command_lines
                .as_ref()
                .is_some_and(CommandLineHosts::has_running_processes)
            || self
                .vim
                .as_ref()
                .is_some_and(vim_host::EditorVimHost::running)
            || self
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running);
        let awaiting_approval = self.state.auto_admin.waiting_for_approval();
        let unresponsive = self
            .vim
            .as_ref()
            .is_some_and(vim_host::EditorVimHost::unresponsive);
        changed |= self.last_status.as_ref().is_none_or(|status| {
            status.minimum != minimum
                || status.busy != busy
                || status.running_operations != running_operations
                || status.awaiting_approval != awaiting_approval
                || status.unresponsive != unresponsive
        });
        if changed {
            self.redraw.request_redraw();
        }
        self.redraw.observe(
            now,
            RedrawIdentity::from_session(&self.state),
            reduced_motion_enabled(&self.state),
        );
        self.redraw.set_state_clock(
            now,
            self.window.visible && self.state.content_screen() == ShellScreen::Clock,
        );
        if !changed && !self.status_dirty {
            return Ok(());
        }
        self.status_dirty = false;
        let dirty = self.state.pages.editor.iter().any(|(id, _)| {
            self.state
                .app
                .editor_state_for_page(id)
                .is_some_and(EditorState::is_dirty)
        });
        let status = WindowStatus {
            minimum,
            busy,
            dirty,
            task_ids: self.state.tasks.window_task_ids(),
            running_operations,
            awaiting_approval,
            unresponsive,
        };
        if self.last_status.as_ref() != Some(&status) {
            self.last_status = Some(status.clone());
            self.window.output.push_back(AppToShell::Status(status));
        }
        Ok(())
    }

    fn poll_timeout(&self, now: Instant) -> Duration {
        if self.window.services.has_updates() {
            return Duration::ZERO;
        }
        let mut timeout = self
            .window
            .next_service_sync
            .saturating_duration_since(now)
            .min(
                self.theme_reloader
                    .next_check
                    .saturating_duration_since(now),
            )
            .min(self.background_poll_timeout(now));
        timeout = self.state.input_keyboard_poll_timeout(now, timeout);
        if self
            .command_lines
            .as_ref()
            .is_some_and(CommandLineHosts::has_running_processes)
            || self
                .vim
                .as_ref()
                .is_some_and(vim_host::EditorVimHost::running)
            || self
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running)
        {
            timeout = timeout.min(HOST_TICK);
        }
        if self.window.visible && !self.window.frozen {
            timeout = self.redraw.poll_timeout(now, timeout);
        }
        timeout
    }

    fn frame(&mut self, now: Instant) -> io::Result<Option<WindowFrame>> {
        if self.window.frozen || !self.window.visible || !self.redraw.is_due(now) {
            return Ok(None);
        }
        let _language = i18n::enter_snapshot(self.state.language.clone());
        let context = self.render_context(now);
        let prepared = self.compositor.prepare(
            &self.state,
            self.command_lines
                .as_ref()
                .map(|terminal| terminal.visible_host(&self.state)),
            now,
            ui::TerminalCellAspectRatio::default(),
            context,
            self.icons.as_mut(),
        );
        let content = Rect::new(0, self.content_top(), self.size.width, self.size.height);
        let headings = ui::components::WorkspaceHeadingCapture::begin(content);
        let icons = ui::WorkspaceIconCapture::begin(content);
        let mut animating = false;
        let rendered = self
            .terminal
            .draw(|frame| {
                animating = self.compositor.render(
                    frame,
                    &mut self.state,
                    &prepared,
                    self.icons.as_ref(),
                    None,
                );
            })
            .map_err(io::Error::other)?;
        let completed = Instant::now();
        self.redraw.did_draw_finished(now, completed);
        if prepared.rainbow_running() {
            self.redraw.request_continuous_frame(now);
        }
        if animating && let Some(interval) = self.compositor.next_redraw_in() {
            self.redraw.request_animation_frame_in(now, interval);
        }
        // The backend only receives changed cells and can keep old symbols under wide text.
        let mut frame = ui::capture_workspace_frame(self.layout, rendered.buffer, content, None);
        let backend = self.terminal.backend();
        let cursor = backend.cursor_position();
        frame.cursor =
            (self.focused && backend.cursor_visible() && content.contains(cursor)).then(|| {
                Cursor {
                    x: cursor.x,
                    y: cursor.y - content.y,
                    shape: self.cursor_shape(),
                }
            });
        let mut images = self.compositor.take_workspace_images();
        let media = self.compositor.take_workspace_media();
        let image_scroll = self.compositor.take_image_scroll(content);
        frame.modal = !self.state.interactive_overlays().is_empty();
        frame.back_action = self.state.back_action();
        if !frame.modal && !self.state.input_keyboard_open() && !self.compositor.toast_visible() {
            frame.image_scroll = image_scroll;
            frame.media = media;
            frame.headings = headings.finish();
            images.extend(icons.finish(&frame));
        }
        let mut next_ids = std::collections::HashSet::new();
        let mut total_bytes = 0;
        images.retain_mut(|image| {
            let repeated = next_ids.contains(&image.image_id);
            if !repeated {
                let next_bytes = total_bytes + image.rgba.len();
                if next_bytes > MAX_IMAGE_BYTES {
                    return false;
                }
                total_bytes = next_bytes;
                next_ids.insert(image.image_id);
            }
            if repeated {
                image.rgba = Default::default();
            }
            true
        });
        self.frame_sequence += 1;
        frame.sequence = self.frame_sequence;
        frame.processed_input_serial = self.window.input_fences.processed;
        frame.confirmed_input_fence = self.window.input_fences.confirmed;
        frame.images = images;
        if let Some(snapshot) = self.compositor.snapshot.take() {
            frame.page = snapshot.page;
            frame.animation_running = snapshot.animation_running;
            ui::capture_workspace_controls(
                &mut frame,
                content,
                &snapshot.nodes,
                &self.compositor.workspace_masks,
            );
        }
        frame.keyboard_available = !self.state.input_keyboard_open()
            && self.state.screen_keyboard.visibility == 0
            && self.state.keyboard_launcher_area().is_some();
        frame.status_report = self.state.app.notification_center().active_report_id();
        frame.status = if frame.status_report.is_some() {
            self.state.status()
        } else {
            self.state.displayed_status.clone().unwrap_or_default()
        };
        if !frame.modal {
            let native_area = if self.state.active_screen() == ShellScreen::CommandLine {
                self.state.command_line_input_area()
            } else if self.scripts.as_ref().is_some_and(|scripts| {
                scripts.captures_terminal_input(&self.state)
                    || self
                        .state
                        .pages
                        .editor
                        .script
                        .terminal_clipboard
                        .menu_open()
            }) {
                Some(self.state.script_layout().output_area)
            } else if (self.state.active_screen() == ShellScreen::Management
                && self.state.management_native_escape())
                || self.vim.as_ref().is_some_and(|vim| {
                    vim.captures_input(&self.state, &InputEvent::key(InputKey::Escape))
                })
            {
                Some(content)
            } else {
                None
            };
            if let Some(area) = native_area
                .map(|area| area.intersection(content))
                .filter(|area| !area.is_empty())
            {
                frame.native_escape.push(workspace_protocol::Rect {
                    x: area.x - content.x,
                    y: area.y - content.y,
                    width: area.width,
                    height: area.height,
                });
            }
        }
        frame.ctrl_w_passthrough = !frame.modal
            && (!frame.native_escape.is_empty()
                || self.state.active_screen() == ShellScreen::Editor
                    && self.state.pages.editor.editor_focus == ui::EditorFocus::Canvas);
        frame.ctrl_q_passthrough = self.vim.as_ref().is_some_and(|vim| {
            vim.captures_input(
                &self.state,
                &InputEvent::Key(KeyInput::with_modifiers(
                    InputKey::Char('q'),
                    crate::InputModifiers::CTRL,
                )),
            )
        });
        Ok(Some(frame))
    }

    fn shutdown(&mut self) -> io::Result<()> {
        let _language = i18n::enter_snapshot(self.state.language.clone());
        if let Some(vim) = &mut self.vim {
            vim.stop(&mut self.state);
        }
        if let Some(scripts) = &mut self.scripts {
            scripts.stop_all();
        }
        if let Some(browser) = &mut self.browser {
            if self.state.pages.browser.selected_id().is_some() {
                browser.remember_tabs(&mut self.state.pages.browser);
            }
            browser.stop();
        }
        if self.state.window_close == WindowClose::Confirmed {
            self.state
                .remember_explorer_directory(self.state.live_page_ids().into_iter().rev());
            for id in std::mem::take(&mut self.state.approved_editor_closes).into_keys() {
                self.state
                    .with_page_context(id, ShellSession::clear_editor_recovery);
            }
        }
        self.icons = None;
        let preserve_update = self.state.update_apply_manifest().is_some();
        stop_fullscreen_session_tasks(
            &mut self.state,
            self.command_lines.as_mut(),
            self.platform.as_ref(),
            &self.watchdog,
            preserve_update,
        )
    }
}

pub fn run_app_host(
    connection: &'static WorkerConnection,
    process: ProcessWatchdog,
) -> io::Result<()> {
    let endpoint = connection.endpoint().ok_or(io::ErrorKind::InvalidInput)?;
    let listener = {
        let _runtime = crate::process_host::event_loop::runtime().enter();
        platform::shell_control::AsyncLocalListener::bind(endpoint)?
    };
    connection.send(WorkerToSupervisor::Ready)?;
    connection.progress()?;
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    let mut stream = connection.accept_shell(
        &listener,
        deadline.saturating_duration_since(Instant::now()),
    )?;
    let (shell, shell_pid) = connection.shell_peer().ok_or(io::ErrorKind::InvalidInput)?;
    let mut hello_received = false;
    let (mut init, pending) = 'receive_init: loop {
        let generation = crate::process_host::event_loop::generation();
        connection.progress()?;
        let mut messages = stream.poll()?.into_iter();
        while let Some(message) = messages.next() {
            match message {
                ShellToApp::Hello(hello)
                    if !hello_received
                        && hello.worker == shell
                        && hello.pid == shell_pid
                        && hello.protocol == workspace_protocol::PROTOCOL_VERSION =>
                {
                    hello_received = true;
                    stream.queue(&AppToShell::Welcome {
                        worker: connection.worker(),
                    })?;
                }
                ShellToApp::Init(init) if hello_received => break 'receive_init (init, messages),
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        crate::process_host::event_loop::wait_since(
            generation,
            deadline
                .saturating_duration_since(Instant::now())
                .min(watchdog::WORKER_PROGRESS_INTERVAL),
        );
    };
    let services_started = Instant::now();
    let services = SessionServicesClient::connect(connection)?;
    services.install();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host"),
            "Tundra AppHost",
            env!("CARGO_PKG_VERSION"),
            AppCriticality::ProcessCritical,
        ))
        .map_err(io::Error::other)?;
    let session_started = Instant::now();
    let mut timings = AppStartupTimings {
        services_setup_us: session_started.duration_since(services_started).as_micros() as u64,
        ..Default::default()
    };
    let mut pending = pending.collect::<Vec<_>>();
    pending.extend(stream.poll()?);
    for message in &pending {
        init.update_viewport(message);
    }
    platform::task_events::install_notifier(crate::process_host::event_loop::wake);
    let host = (|| -> io::Result<Box<dyn HostSession>> {
        Ok(match init.launch.clone() {
            WindowLaunch::Sdk(app) => Box::new(sdk_host::SdkHost::new(
                init,
                app.registration(),
                watchdog,
                services,
                &mut timings,
            )?),
            launch => Box::new(AppHostSession::new(
                init,
                launch,
                process,
                watchdog,
                services,
                &mut timings,
            )?),
        })
    })();
    let mut host = match host {
        Ok(host) => host,
        Err(error) => {
            stream.queue(&AppToShell::LaunchFailed(error.to_string()))?;
            return flush_app_messages(&mut stream);
        }
    };
    let session_ready = Instant::now();
    timings.session_init_us = (session_ready.duration_since(session_started).as_micros() as u64)
        .saturating_sub(timings.resources_us);
    let mut startup = Some(timings);
    let mut first_poll_done = false;
    let execution = (|| -> io::Result<bool> {
        for message in pending {
            host.receive(message)?;
        }

        let mut outgoing_blocked = false;
        loop {
            let generation = crate::process_host::event_loop::generation();
            connection.progress()?;
            while let Some(command) = connection.try_recv()? {
                if matches!(
                    command,
                    SupervisorToWorker::Close | SupervisorToWorker::Exit
                ) {
                    return Ok(false);
                }
            }
            let now = Instant::now();
            if !outgoing_blocked {
                for message in stream.poll()? {
                    host.receive(message)?;
                }
                host.poll(now)?;
            }
            if let Some(timings) = &mut startup
                && !first_poll_done
            {
                timings.first_poll_us = now.elapsed().as_micros() as u64;
                first_poll_done = true;
            }
            let was_blocked = outgoing_blocked;
            outgoing_blocked = false;
            let window = host.window();
            while let Some(message) = window.output.pop_front() {
                if let Err(error) = stream.queue(&message) {
                    if error.kind() == io::ErrorKind::WouldBlock {
                        window.output.push_front(message);
                        outgoing_blocked = true;
                        break;
                    }
                    return Err(error);
                }
            }
            if was_blocked && !outgoing_blocked {
                continue;
            }
            if window.close_status == WindowClose::Confirmed
                && !window.services.has_pending_writes()
                && window.output.is_empty()
                && !stream.pending_write()
            {
                connection.send(WorkerToSupervisor::AppClosing)?;
                stream.queue(&AppToShell::CloseStarted)?;
                flush_app_messages(&mut stream)?;
                return Ok(true);
            }
            if window.output.is_empty() {
                let draw_started = startup.as_ref().map(|_| Instant::now());
                let frame = host.frame(now)?;
                let rendered = frame.is_some();
                if let Some(mut frame) = frame {
                    if let (Some(mut timings), Some(draw_started)) = (startup.take(), draw_started)
                    {
                        let frame_ready = Instant::now();
                        timings.first_frame_ready_us =
                            frame_ready.duration_since(session_ready).as_micros() as u64;
                        timings.first_draw_us =
                            frame_ready.duration_since(draw_started).as_micros() as u64;
                        frame.startup_timings = Some(timings);
                    }
                    stream.queue_owned(AppToShell::Frame(frame))?;
                }
                let window = host.window();
                if rendered || window.frozen || !window.visible {
                    for serial in window.input_fences.drain_confirmed() {
                        window.output.push_back(AppToShell::InputFence { serial });
                    }
                }
            }
            let window = host.window();
            if !window.output.is_empty() && !outgoing_blocked {
                continue;
            }
            let now = Instant::now();
            let timeout = if outgoing_blocked {
                let timeout = window.next_service_sync.saturating_duration_since(now);
                if timeout.is_zero() {
                    watchdog::WORKER_PROGRESS_INTERVAL
                } else {
                    timeout.min(watchdog::WORKER_PROGRESS_INTERVAL)
                }
            } else {
                host.poll_timeout(now)
                    .min(watchdog::WORKER_PROGRESS_INTERVAL)
            };
            crate::process_host::event_loop::wait_since(generation, timeout);
        }
    })();
    let shutdown = host.shutdown();
    let closed = execution?;
    shutdown?;
    if closed {
        stream.queue(&AppToShell::Closed)?;
        flush_app_messages(&mut stream)?;
    }
    Ok(())
}

fn flush_app_messages(stream: &mut crate::process_host::AppWindowConnection) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    while stream.pending_write() {
        let generation = crate::process_host::event_loop::generation();
        let _ = stream.poll()?;
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if stream.pending_write() {
            crate::process_host::event_loop::wait_since(
                generation,
                deadline.saturating_duration_since(Instant::now()),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/session/app_host.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/session/app_host_shutdown.rs"]
mod shutdown_tests;
