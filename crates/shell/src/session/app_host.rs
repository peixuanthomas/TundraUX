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
    pub(super) fn cancel_close(&mut self) {
        self.close_status = WindowClose::Idle;
        self.output.push_back(AppToShell::CloseCancelled);
    }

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

pub(super) mod lifecycle;

pub(super) struct HostLaunch {
    pub init: WindowInit,
    pub platform: Arc<dyn Platform>,
    pub auth: Option<AuthSession>,
    pub snapshot: Arc<workspace_protocol::ServiceSessionSnapshot>,
    pub config: (u64, storage::StorageConfig),
    pub profile: Option<(u64, crate::session_services::SessionProfile)>,
}

pub(super) struct AppHost<V> {
    pub window: HostWindow,
    pub view: V,
    pub terminal: Terminal<TestBackend>,
    pub redraw: RedrawScheduler,
    pub size: Size,
    pub layout: LayoutGeneration,
    pub focused: bool,
    pub status_dirty: bool,
    pub last_status: Option<WindowStatus>,
    content_top: u16,
    frame_sequence: u64,
}

pub(super) struct Paint {
    pub frame: WindowFrame,
    pub animation: Option<Duration>,
    pub continuous: bool,
}

pub(super) trait TemplateDriver {
    fn language(&self) -> Arc<i18n::LanguageSnapshot>;
    fn focus_changed(&mut self, focused: bool);
    fn cancel_pointer(&mut self, bounds_changed: bool);
    fn resize(&mut self, width: u16, height: u16);
    fn reveal(&mut self) {}
    fn input(&mut self, input: InputEvent, back: bool) -> io::Result<()>;
    fn back_action(&self) -> Option<workspace_protocol::BackAction>;
    fn help(&mut self) -> io::Result<()>;
    fn keyboard(&mut self);
    fn dismiss_report(&mut self, id: u64);
    fn begin_close(&mut self);
    fn service_message(&mut self, message: ShellToApp) -> io::Result<()>;
    fn sync(&mut self, update: services_client::SessionUpdate) -> io::Result<bool>;
    fn advance(&mut self, now: Instant, changed: bool) -> io::Result<Option<WindowStatus>>;
    fn service_timeout(&self, now: Instant) -> Duration;
    fn paint(&mut self, now: Instant) -> io::Result<Paint>;
    fn stop_services(&mut self) -> io::Result<()>;
}

struct Pages {
    state: ShellSession,
    platform: Arc<dyn Platform>,
    watchdog: AppWatchdog,
    compositor: ScreenCompositor,
    icons: Option<LauncherIconRuntime>,
    command_lines: Option<CommandLineHosts>,
    vim: Option<vim_host::EditorVimHost>,
    scripts: Option<script_host::ScriptHosts>,
    browser: Option<browser_host::BrowserHost>,
    theme: ui::TundraTheme,
    theme_reloader: UserThemeReloader,
    last_background_poll: Instant,
    last_storage_config_revision: u64,
}

impl AppHost<Pages> {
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

    fn pages(
        context: HostLaunch,
        window: HostWindow,
        process: ProcessWatchdog,
        watchdog: AppWatchdog,
        timings: &mut AppStartupTimings,
    ) -> io::Result<Self> {
        let HostLaunch {
            mut init,
            auth,
            platform,
            config: (_, config),
            snapshot: session_snapshot,
            ..
        } = context;
        let launch = init.launch.clone();
        let application = launch.application();
        let document = application.needs(HostService::Document);
        let language_ready = init.language.take().map(|data| {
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
        init.size = Size::new(
            init.size.width.max(MIN_CONTENT_SIZE.width),
            init.size
                .height
                .max(MIN_CONTENT_SIZE.height)
                .min(u16::MAX - 2),
        );
        let content_top = u16::from(application != WindowApplication::Setup);
        let terminal_size = (init.size.width, init.size.height + 2 * content_top);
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
        window.services.sync_session(&mut state);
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
        let view = Pages {
            state,
            platform,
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
            theme,
            theme_reloader: UserThemeReloader::new(storage, now),
            watchdog,
            last_background_poll: now - HOST_TICK,
            last_storage_config_revision,
        };
        let mut host = Self::new(window, view, &init, content_top, redraw);
        if let Some([width, height]) = init.image_cell_size {
            if let Some(runtime) = &mut host.view.command_lines {
                runtime.set_cell_size(width, height);
            }
            if let Some(runtime) = &mut host.view.vim {
                runtime.set_cell_size(width, height);
            }
            host.enable_workspace_images(application, width, height);
        }
        host.view.compositor.capture_enabled = true;
        if !init.focused {
            host.focus_changed(false);
        }
        Ok(host)
    }

    fn enable_workspace_images(&mut self, application: WindowApplication, width: u16, height: u16) {
        self.view.compositor.capture_workspace_images = true;
        // AppHosts send pixels to Shell. Only Shell may write terminal graphics commands.
        let picker = ui::EditorImagePicker::for_workspace(width, height);
        match application {
            WindowApplication::Home | WindowApplication::Launcher => {
                self.view.icons = LauncherIconRuntime::spawn(
                    self.view.platform.clone(),
                    picker,
                    &self.view.watchdog,
                )
                .ok();
            }
            WindowApplication::Setup => {
                self.view.compositor.set_terminal_image_picker(Some(picker))
            }
            _ => {}
        }
    }

    fn dispatch(&mut self, input: InputEvent, from_back_button: bool) {
        let received_at = Instant::now();
        let before = RedrawIdentity::from_session(&self.view.state);
        let Some(input) = self.view.compositor.prepare_input(
            &mut self.view.state,
            input,
            self.view.platform.as_ref(),
            received_at,
        ) else {
            self.redraw.request_input_redraw();
            return;
        };
        let native = !from_back_button && !self.view.state.escape_cancels_action(&input);
        let action = if native
            && self
                .view
                .scripts
                .as_mut()
                .is_some_and(|scripts| scripts.handle_input(&mut self.view.state, &input))
        {
            ShellAction::Redraw
        } else if native
            && let Some(vim) = &mut self.view.vim
            && vim.captures_input(&self.view.state, &input)
        {
            if let Err(error) = vim.handle_input(&self.view.state, &input) {
                self.view.state.report_editor_error(i18n::msg!(
                    "shell-vim-runtime-error",
                    reason = error.to_string()
                ));
            }
            ShellAction::Redraw
        } else if native
            && let Some(terminal) = &mut self.view.command_lines
            && command_line_captures_input(&self.view.state, &input)
        {
            let terminal_area = self.view.state.command_line_input_area();
            let event = terminal.handle_input(&mut self.view.state, &input, terminal_area);
            self.command_line_event(event);
            ShellAction::Redraw
        } else {
            self.view
                .compositor
                .dispatch_input(
                    &mut self.view.state,
                    input,
                    self.view.platform.as_ref(),
                    received_at,
                )
                .0
        };
        synchronize_motion_hit_map_after_input(
            &mut self.view.state,
            &mut self.redraw,
            before,
            received_at,
        );
        let context = self.render_context(received_at);
        self.view
            .compositor
            .synchronize_after_input(&self.view.state, &context);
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
                self.view
                    .state
                    .close_page_instance(self.view.state.active_page_id());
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
            ShellAction::Exit if self.view.state.restart_requested() => Some(HostAction::Restart),
            ShellAction::Exit => Some(HostAction::Exit),
            ShellAction::Redraw => None,
        };
        if let Some(request) = request {
            self.window
                .output
                .push_back(AppToShell::ShellAction(request));
        }
    }

    fn has_running_operations(&self) -> bool {
        self.view.state.tasks.has_running_operations()
            || self.view.state.pages.browser.selected_id().is_some()
                && self.view.browser.as_ref().is_some_and(|browser| {
                    browser.has_running_operations(&self.view.state.pages.browser)
                })
    }

    fn poll_close(&mut self) {
        self.check_close();
        if self.view.state.window_close == WindowClose::Cancelled {
            self.view.state.window_close_explicit = false;
            self.view.state.window_close = WindowClose::Idle;
            self.window.cancel_close();
        }
    }

    fn check_close(&mut self) {
        use tundra_sdk::Close;

        if self.view.state.window_close != WindowClose::Checking
            || !self.view.state.interactive_overlays().is_empty()
        {
            return;
        }
        let dirty = self.view.state.pages.editor.ids().into_iter().find(|&id| {
            self.view
                .state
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
                .view
                .state
                .pages
                .editor
                .get(id)
                .is_some_and(|page| page.after_save() == Some(tundra_sdk::document::Next::Close))
            {
                return;
            }
            self.view.state.activate_task_page(id);
            self.view.state.confirm_editor_close();
            self.redraw.request_redraw();
            return;
        }
        let terminal = self
            .view
            .command_lines
            .as_mut()
            .map(CommandLineHosts::request_close);
        let mut confirm_task = terminal == Some(Close::Wait);
        let mut cancel = terminal == Some(Close::Cancel);
        let mut saving = false;
        for id in self.view.state.pages.common.ids() {
            match self.view.state.page_app_close(id) {
                Some(Close::Cancel) => cancel = true,
                Some(Close::Wait) if self.view.state.tasks.page_can_stop_operation(id) => {
                    confirm_task = true;
                }
                Some(Close::Wait) => saving = true,
                _ => {}
            }
        }
        if cancel {
            self.view.state.approved_editor_closes.clear();
            self.view.state.window_close = WindowClose::Cancelled;
            return;
        }
        // Recheck pending saves on the next poll. Only interruptible jobs offer Stop and close.
        if saving {
            return;
        }
        if confirm_task
            || self.has_running_operations()
            || self
                .view
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running)
            || self.view.state.auto_admin_running()
        {
            self.view.state.notify_modal_with_options(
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
            self.view.state.window_close = WindowClose::Confirmed;
        }
    }

    fn background_poll_timeout(&self, now: Instant) -> Duration {
        let next_poll =
            HOST_TICK.saturating_sub(now.saturating_duration_since(self.view.last_background_poll));
        let work = if session_has_background_work(&self.view.state) {
            next_poll
        } else {
            Duration::MAX
        };
        let timers = self
            .view
            .state
            .background_timer_timeout(now, Duration::MAX)
            .max(next_poll);
        self.view
            .state
            .notification_poll_timeout(now, work.min(timers))
    }

    fn render_context(&self, now: Instant) -> ui::RenderContext {
        ui::RenderContext::from_theme_with_transitions(
            &self.view.theme,
            self.redraw
                .frame(now, animation_speed_percent(&self.view.state)),
            self.redraw.transitions(now),
            self.view.state.render_capabilities(),
        )
    }

    fn cursor_shape(&self) -> CursorShape {
        let style = if let Some(terminal) = &self.view.command_lines
            && self.view.state.active_screen() == ShellScreen::CommandLine
        {
            terminal
                .visible_host(&self.view.state)
                .view_model()
                .terminal
                .cursor_style
        } else {
            self.view
                .state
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

impl TemplateDriver for AppHost<Pages> {
    fn language(&self) -> Arc<i18n::LanguageSnapshot> {
        self.view.state.language.clone()
    }

    fn focus_changed(&mut self, focused: bool) {
        if let Some(runtime) = &mut self.view.command_lines {
            runtime.observe_window_focus(focused);
        }
        if let Some(runtime) = &mut self.view.vim {
            runtime.observe_window_focus(&self.view.state, focused);
        }
        if let Some(runtime) = &mut self.view.scripts {
            runtime.observe_window_focus(&self.view.state, focused);
        }
        self.view.state.apply_input_with_platform(
            if focused {
                InputEvent::FocusGained
            } else {
                InputEvent::FocusLost
            },
            self.view.platform.as_ref(),
        );
    }

    fn cancel_pointer(&mut self, bounds_changed: bool) {
        self.view.state.cancel_pointer_gestures_for_modal();
        self.view.state.interaction.pointer_position = None;
        self.view.state.hovered_component = None;
        if bounds_changed {
            self.view.compositor.cancel_for_bounds_change();
        }
    }

    fn resize(&mut self, width: u16, height: u16) {
        self.view.state.apply_input_with_platform(
            InputEvent::Resize { width, height },
            self.view.platform.as_ref(),
        );
    }

    fn reveal(&mut self) {
        if self.view.state.window_owner == WindowOwner::App(WindowApplication::Home) {
            self.view.state.reload_home_on_focus();
        }
    }

    fn input(&mut self, input: InputEvent, back: bool) -> io::Result<()> {
        self.dispatch(input, back);
        Ok(())
    }

    fn back_action(&self) -> Option<workspace_protocol::BackAction> {
        self.view.state.back_action()
    }

    fn help(&mut self) -> io::Result<()> {
        self.view.state.open_page_help();
        Ok(())
    }

    fn keyboard(&mut self) {
        self.view.state.toggle_input_keyboard();
    }

    fn dismiss_report(&mut self, id: u64) {
        self.view.state.app.dismiss_notification_report(id);
    }

    fn begin_close(&mut self) {
        self.view.state.begin_window_close_request();
    }

    fn service_message(&mut self, message: ShellToApp) -> io::Result<()> {
        match message {
            ShellToApp::MediaHeight(height) if self.view.state.jpeg_height.is_some() => {
                self.view.state.jpeg_height = Some(height);
            }
            ShellToApp::TaskAction { id, cancel } => {
                if let Some((domain, request, page)) = self.view.state.tasks.history_task(&id) {
                    if cancel {
                        self.view.state.tasks.cancel(domain, request);
                    } else if let Some(page) = page {
                        self.view.state.activate_task_page(page);
                    }
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::TaskCatalog { ids } => {
                self.view.state.window_task_ids = ids.into_iter().collect();
                self.redraw.request_redraw();
            }
            ShellToApp::ShowBrowserSettings
                if self.view.state.active_screen() == ShellScreen::Settings =>
            {
                self.view.state.open_browser_settings();
                self.redraw.request_redraw();
            }
            ShellToApp::BrowserStatus(status)
                if self.view.state.pages.settings.selected_id().is_some() =>
            {
                self.view.state.receive_browser_status(status);
                self.redraw.request_redraw();
            }
            ShellToApp::BrowserAction(action)
                if self.view.state.pages.browser.selected_id().is_some() =>
            {
                self.view
                    .state
                    .pages
                    .browser
                    .settings_actions
                    .push_back(action);
            }
            ShellToApp::OpenUrl(url) if self.view.state.pages.browser.selected_id().is_some() => {
                self.view.state.open_browser(Some(url));
                self.redraw.request_redraw();
            }
            ShellToApp::FilePickerResult { request, paths } => {
                self.view.state.finish_file_picker(
                    request,
                    paths.into_iter().map(|p| p.0).collect(),
                    self.view.platform.as_ref(),
                );
                self.redraw.request_redraw();
            }
            _ => {}
        }
        Ok(())
    }

    fn sync(&mut self, update: services_client::SessionUpdate) -> io::Result<bool> {
        let changed = self
            .window
            .services
            .apply_update(&mut self.view.state, update);
        if self.view.state.auth_session().is_none() {
            self.view.state.window_close = WindowClose::Confirmed;
            self.window.close_status = WindowClose::Confirmed;
        }
        Ok(changed)
    }

    fn advance(&mut self, now: Instant, mut changed: bool) -> io::Result<Option<WindowStatus>> {
        if changed || self.background_poll_timeout(now).is_zero() {
            let (action, background_changed) = self
                .view
                .state
                .poll_background_at(self.view.platform.as_ref(), now);
            self.observe_action(action);
            changed |= background_changed;
            self.view.last_background_poll = now;
        }
        if self.view.state.pages.editor.selected_id().is_some() {
            changed |= self
                .view
                .state
                .poll_editor_video(self.window.visible && !self.window.frozen);
        }
        if let Some(browser) = &mut self.view.browser
            && self.view.state.pages.browser.selected_id().is_some()
        {
            changed |= browser.poll(
                &mut self.view.state,
                self.view.platform.as_ref(),
                &self.view.watchdog,
                self.window.visible && !self.window.frozen,
            );
        }
        changed |= self.view.state.poll_input_keyboard(now);
        if self
            .view
            .theme_reloader
            .poll_at(now, &mut self.view.theme, &mut self.view.state)
        {
            if self.view.vim.is_some() {
                self.view.state.set_editor_media_theme(&self.view.theme);
            }
            changed = true;
        }
        if let Some(terminal) = &mut self.view.command_lines {
            let accent = self
                .view
                .theme
                .tokens()
                .for_capability(self.view.state.render_capabilities().color)
                .accent;
            let (terminal_changed, event) =
                terminal.poll(&mut self.view.state, &self.view.platform, accent);
            self.command_line_event(event);
            changed |= terminal_changed;
        }
        if let Some(vim) = &mut self.view.vim {
            changed |= vim.poll(&mut self.view.state, self.view.platform.as_ref());
        }
        if self.view.scripts.is_none()
            && self
                .view
                .state
                .pages
                .editor
                .iter()
                .any(|(_, page)| page.script_enabled())
            && let WindowOwner::App(owner) = self.view.state.window_owner
            && owner.needs(HostService::Script)
        {
            let mut scripts = script_host::ScriptHosts::new(self.view.watchdog.clone());
            let [width, height] = self.view.state.terminal_image_cell_size;
            scripts.set_cell_size(width, height);
            scripts.observe_window_focus(&self.view.state, self.focused);
            self.view.scripts = Some(scripts);
        }
        if let Some(scripts) = &mut self.view.scripts {
            changed |= scripts.poll(&mut self.view.state, self.view.platform.as_ref());
        }
        changed |= self
            .view
            .icons
            .as_mut()
            .is_some_and(LauncherIconRuntime::poll_results);
        if let Some(routed) = self.view.compositor.take_deferred_close(&self.view.state) {
            let action =
                self.view
                    .state
                    .apply_routed_event(routed, self.view.platform.as_ref(), now);
            self.observe_action(action);
            self.redraw.request_redraw();
        }
        if self.view.state.content_screen() == ShellScreen::Home
            && self.view.state.window_owner != WindowOwner::App(WindowApplication::Home)
            && self.view.state.window_close == WindowClose::Idle
        {
            self.view.state.window_close = WindowClose::Confirmed;
        }
        self.poll_close();
        if let Some(request) = self.view.state.window_global_request.take() {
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
        if let Some(target) = self.view.state.requested_reset.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::Reset(target)));
        }
        for launch in self.view.state.window_launches.drain(..) {
            self.window.output.push_back(match launch {
                WindowRequest::BrowserStatus(status) => AppToShell::BrowserStatus(status),
                WindowRequest::BrowserAction(action) => AppToShell::BrowserAction(action),
                launch => AppToShell::OpenApp(launch),
            });
        }
        if !self.view.state.window_picked_files.is_empty() {
            let paths = self
                .view
                .state
                .window_picked_files
                .drain(..)
                .map(workspace_protocol::NativePath)
                .collect();
            self.window.output.push_back(AppToShell::FilesPicked(paths));
        }
        if let Some((id, cancel)) = self.view.state.window_task_action.take() {
            self.window
                .output
                .push_back(AppToShell::TaskAction { id, cancel });
        }
        if std::mem::take(&mut self.view.state.window_tasks_requested) {
            self.window.output.push_back(AppToShell::ToggleTasks);
        }
        let config_revision = self.view.state.app.storage_config_revision();
        if self.view.last_storage_config_revision != config_revision {
            self.view.last_storage_config_revision = config_revision;
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::SettingsChanged));
        }
        // The durable receipt must precede any frame confirming this input.
        if let Some(commit) = self.view.state.automation_commit.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::AutomationChanged(
                    commit,
                )));
        }
        if let Some(code) = self.view.state.window_language_reloaded.take() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::LanguageReloaded {
                    code,
                }));
        }
        if let Some(manifest) = self.view.state.update_apply_manifest() {
            self.window
                .output
                .push_back(AppToShell::ShellAction(HostAction::UpdatePrepared(
                    manifest.to_owned(),
                )));
            self.view.state.window_close = WindowClose::Confirmed;
        }
        for report in self.view.state.app.take_notification_reports() {
            self.window
                .output
                .push_back(AppToShell::NotificationReport(report));
        }
        self.window.close_status = self.view.state.window_close;
        if self.window.close_status == WindowClose::Confirmed {
            return Ok(None);
        }
        let minimum = [
            self.view
                .command_lines
                .as_ref()
                .and_then(CommandLineHosts::minimum_content_size),
            self.view
                .vim
                .as_ref()
                .and_then(vim_host::EditorVimHost::minimum_content_size),
            self.view
                .scripts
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
            || self.view.state.tasks.has_running()
            || self.view.state.auto_admin_running()
            || self
                .view
                .command_lines
                .as_ref()
                .is_some_and(CommandLineHosts::has_running_processes)
            || self
                .view
                .vim
                .as_ref()
                .is_some_and(vim_host::EditorVimHost::running)
            || self
                .view
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running);
        let awaiting_approval = self.view.state.auto_admin.waiting_for_approval();
        let unresponsive = self
            .view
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
            RedrawIdentity::from_session(&self.view.state),
            reduced_motion_enabled(&self.view.state),
        );
        self.redraw.set_state_clock(
            now,
            self.window.visible && self.view.state.content_screen() == ShellScreen::Clock,
        );
        if !changed && !self.status_dirty {
            return Ok(None);
        }
        self.status_dirty = false;
        let dirty = self.view.state.pages.editor.iter().any(|(id, _)| {
            self.view
                .state
                .app
                .editor_state_for_page(id)
                .is_some_and(EditorState::is_dirty)
        });
        let status = WindowStatus {
            minimum,
            busy,
            dirty,
            task_ids: self.view.state.tasks.window_task_ids(),
            running_operations,
            awaiting_approval,
            unresponsive,
        };
        Ok(Some(status))
    }

    fn service_timeout(&self, now: Instant) -> Duration {
        let mut timeout = self
            .view
            .theme_reloader
            .next_check
            .saturating_duration_since(now)
            .min(self.background_poll_timeout(now));
        timeout = self.view.state.input_keyboard_poll_timeout(now, timeout);
        if self
            .view
            .command_lines
            .as_ref()
            .is_some_and(CommandLineHosts::has_running_processes)
            || self
                .view
                .vim
                .as_ref()
                .is_some_and(vim_host::EditorVimHost::running)
            || self
                .view
                .scripts
                .as_ref()
                .is_some_and(script_host::ScriptHosts::running)
        {
            timeout = timeout.min(HOST_TICK);
        }
        timeout
    }

    fn paint(&mut self, now: Instant) -> io::Result<Paint> {
        let context = self.render_context(now);
        let prepared = self.view.compositor.prepare(
            &self.view.state,
            self.view
                .command_lines
                .as_ref()
                .map(|terminal| terminal.visible_host(&self.view.state)),
            now,
            ui::TerminalCellAspectRatio::default(),
            context,
            self.view.icons.as_mut(),
        );
        let content = self.bounds();
        let headings = ui::components::WorkspaceHeadingCapture::begin(content);
        let icons = ui::WorkspaceIconCapture::begin(content);
        let mut animating = false;
        let shape = self.focused.then(|| self.cursor_shape());
        let mut frame = lifecycle::draw_window(
            &mut self.terminal,
            self.layout,
            content,
            content,
            shape,
            |frame| {
                animating = self.view.compositor.render(
                    frame,
                    &mut self.view.state,
                    &prepared,
                    self.view.icons.as_ref(),
                    None,
                );
            },
        )?;
        let animation = if animating {
            self.view.compositor.next_redraw_in()
        } else {
            None
        };
        let mut images = self.view.compositor.take_workspace_images();
        let media = self.view.compositor.take_workspace_media();
        let image_scroll = self.view.compositor.take_image_scroll(content);
        frame.modal = !self.view.state.interactive_overlays().is_empty();
        frame.back_action = self.view.state.back_action();
        if !frame.modal
            && !self.view.state.input_keyboard_open()
            && !self.view.compositor.toast_visible()
        {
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
        frame.images = images;
        if let Some(snapshot) = self.view.compositor.snapshot.take() {
            frame.page = snapshot.page;
            frame.animation_running = snapshot.animation_running;
            ui::capture_workspace_controls(
                &mut frame,
                content,
                &snapshot.nodes,
                &self.view.compositor.workspace_masks,
            );
        }
        frame.keyboard_available = !self.view.state.input_keyboard_open()
            && self.view.state.screen_keyboard.visibility == 0
            && self.view.state.keyboard_launcher_area().is_some();
        frame.status_report = self.view.state.app.notification_center().active_report_id();
        frame.status = if frame.status_report.is_some() {
            self.view.state.status()
        } else {
            self.view.state.displayed_status.clone().unwrap_or_default()
        };
        if !frame.modal {
            let native_area = if self.view.state.active_screen() == ShellScreen::CommandLine {
                self.view.state.command_line_input_area()
            } else if self.view.scripts.as_ref().is_some_and(|scripts| {
                scripts.captures_terminal_input(&self.view.state)
                    || self
                        .view
                        .state
                        .pages
                        .editor
                        .script
                        .terminal_clipboard
                        .menu_open()
            }) {
                Some(self.view.state.script_layout().output_area)
            } else if (self.view.state.active_screen() == ShellScreen::Management
                && self.view.state.management_native_escape())
                || self.view.vim.as_ref().is_some_and(|vim| {
                    vim.captures_input(&self.view.state, &InputEvent::key(InputKey::Escape))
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
                || self.view.state.active_screen() == ShellScreen::Editor
                    && self.view.state.pages.editor.editor_focus == ui::EditorFocus::Canvas);
        frame.ctrl_q_passthrough = self.view.vim.as_ref().is_some_and(|vim| {
            vim.captures_input(
                &self.view.state,
                &InputEvent::Key(KeyInput::with_modifiers(
                    InputKey::Char('q'),
                    crate::InputModifiers::CTRL,
                )),
            )
        });
        Ok(Paint {
            frame,
            animation,
            continuous: prepared.rainbow_running(),
        })
    }

    fn stop_services(&mut self) -> io::Result<()> {
        if let Some(vim) = &mut self.view.vim {
            vim.stop(&mut self.view.state);
        }
        if let Some(scripts) = &mut self.view.scripts {
            scripts.stop_all();
        }
        if let Some(browser) = &mut self.view.browser {
            if self.view.state.pages.browser.selected_id().is_some() {
                browser.remember_tabs(&mut self.view.state.pages.browser);
            }
            browser.stop();
        }
        if self.view.state.window_close == WindowClose::Confirmed {
            self.view
                .state
                .remember_explorer_directory(self.view.state.live_page_ids().into_iter().rev());
            for id in std::mem::take(&mut self.view.state.approved_editor_closes).into_keys() {
                self.view
                    .state
                    .with_page_context(id, ShellSession::clear_editor_recovery);
            }
        }
        self.view.icons = None;
        let preserve_update = self.view.state.update_apply_manifest().is_some();
        stop_fullscreen_session_tasks(
            &mut self.view.state,
            self.view.command_lines.as_mut(),
            self.view.platform.as_ref(),
            &self.view.watchdog,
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
    let host = lifecycle::start(init, process, watchdog, services, &mut timings);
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
