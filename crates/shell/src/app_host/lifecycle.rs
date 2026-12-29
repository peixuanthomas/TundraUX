//! A window owns a view, a service context and its rendered frames.
use super::*;
use crate::process_host::registry::Factory;

impl HostLaunch {
    pub(super) fn authorize(
        init: WindowInit,
        services: &SessionServicesClient,
    ) -> io::Result<Self> {
        Self::authorize_on(init, services, Arc::from(platform::native_platform()))
    }

    pub(super) fn authorize_on(
        mut init: WindowInit,
        services: &SessionServicesClient,
        platform: Arc<dyn Platform>,
    ) -> io::Result<Self> {
        let auth: Option<AuthSession> = init
            .profile
            .take()
            .map(serde_json::from_value)
            .transpose()?;
        let (_, failed, snapshot) = services.snapshot()?;
        let (_, authoritative) =
            SessionServicesClient::decode::<Option<AuthSession>>(&snapshot.authorization)?;
        if auth != authoritative || failed {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let user = auth.as_ref().filter(|actor| actor.role != UserRole::Guest);
        let entry = init.launch.application();
        let config = SessionServicesClient::decode_config(&snapshot)?;
        if !entry.enabled(&config.1.launcher) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if let Some(app) = entry.registration() {
            let terminal = command_line_authorization(DebugPolicy::current_build(), user);
            if !app.available_on(platform.kind(), terminal.allowed)
                || (matches!(
                    app.factory,
                    Factory::List(_) | Factory::Player(_) | Factory::Video(_)
                ) && user.is_none())
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        } else if entry
            .metadata()
            .is_some_and(|item| !item.descriptor.available_on_platform(platform.kind()))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let profile = user
            .map(|_| SessionServicesClient::decode(&snapshot.profile))
            .transpose()?;
        Ok(Self {
            init,
            platform,
            session: WindowSession {
                auth,
                config,
                profile,
            },
        })
    }
}

pub(super) fn start(
    init: WindowInit,
    process: ProcessWatchdog,
    watchdog: AppWatchdog,
    services: Arc<SessionServicesClient>,
    timings: &mut AppStartupTimings,
    resources: Option<SharedResources>,
) -> io::Result<Box<dyn HostSession>> {
    if init.launch.runs_in_shell() != resources.is_some() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let registration = init.launch.application().registration();
    let context = HostLaunch::authorize(init, &services)?;
    let window = HostWindow::new(services, Instant::now());
    match registration {
        Some(app)
            if matches!(
                app.factory,
                Factory::List(_) | Factory::Player(_) | Factory::Video(_)
            ) =>
        {
            Ok(Box::new(AppHost::controls(
                context, window, app, watchdog, timings,
            )?))
        }
        _ => Ok(Box::new(AppHost::pages(
            context,
            window,
            pages::PageSource::Window(process),
            watchdog,
            timings,
            resources,
        )?)),
    }
}

impl<V> AppHost<V> {
    pub(super) fn new(
        window: HostWindow,
        view: V,
        init: &WindowInit,
        content_top: u16,
        redraw: RedrawScheduler,
    ) -> Self {
        let size = init.size;
        let height = size.height + 2 * content_top;
        Self {
            window,
            view,
            terminal: Terminal::new(TestBackend::new(size.width, height))
                .unwrap_or_else(|error| match error {}),
            redraw,
            size,
            layout: init.layout,
            focused: init.focused,
            status_dirty: true,
            last_status: None,
            content_top,
            frame_sequence: 0,
        }
    }

    pub(super) fn bounds(&self) -> Rect {
        Rect::new(0, self.content_top, self.size.width, self.size.height)
    }
}

impl<V> AppHost<V>
where
    Self: TemplateDriver,
{
    pub(super) fn viewport(
        &mut self,
        layout: LayoutGeneration,
        size: Option<Size>,
        visible: bool,
        focused: bool,
    ) {
        if layout < self.layout {
            return;
        }
        let resized = size.is_some_and(|size| self.size != size);
        let showing = visible && !self.window.visible;
        let changed = self.layout != layout
            || self.window.visible != visible
            || self.window.frozen != size.is_none()
            || self.focused != focused
            || resized;
        if !changed {
            return;
        }
        self.cancel_pointer(self.layout != layout || resized);
        self.window.frozen = size.is_none();
        self.window.visible = visible;
        self.layout = layout;
        if showing {
            self.reveal();
        }
        if let Some(size) = size
            && resized
        {
            self.size = Size::new(size.width, size.height.min(u16::MAX - 2 * self.content_top));
            let height = self.size.height + 2 * self.content_top;
            self.terminal.backend_mut().resize(self.size.width, height);
            self.resize(self.size.width, height);
        }
        if self.focused != focused {
            self.focused = focused;
            self.focus_changed(focused);
        }
        self.viewport_changed();
        self.redraw.request_input_redraw();
    }
}

impl<V> HostSession for AppHost<V>
where
    Self: TemplateDriver,
{
    fn window(&mut self) -> &mut HostWindow {
        &mut self.window
    }

    fn receive(&mut self, message: ShellToApp) -> io::Result<()> {
        let _language = i18n::enter_snapshot(self.language());
        self.status_dirty = true;
        let visible = self.window.visible
            && !self.window.frozen
            && self.window.close_status != WindowClose::Confirmed;
        let active = visible && self.focused;
        match message {
            ShellToApp::Viewport {
                layout,
                size,
                visible,
                focused,
            } => self.viewport(layout, size, visible, focused),
            ShellToApp::Input {
                serial,
                layout,
                event,
            } => {
                if !visible || layout != self.layout || serial <= self.window.input_fences.processed
                {
                    return Ok(());
                }
                let mut input = serde_json::from_value(event)?;
                // A split routes the wheel to the pane under the pointer without moving keyboard focus.
                if !self.focused
                    && !matches!(input, InputEvent::Mouse(mouse) if mouse.scroll_direction().is_some())
                {
                    return Ok(());
                }
                self.window.input_fences.observe_input(serial);
                if let InputEvent::Mouse(mouse) = &mut input {
                    mouse.position.row = mouse.position.row.saturating_add(self.content_top);
                }
                self.input(input, false)?;
            }
            ShellToApp::Back { layout, action } => {
                if active && layout == self.layout && self.back_action() == Some(action) {
                    self.input(InputEvent::key(InputKey::Escape), true)?;
                }
            }
            ShellToApp::Keyboard { layout } => {
                if active && layout == self.layout {
                    self.keyboard();
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::Help { layout } => {
                if active && layout == self.layout {
                    self.help()?;
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::CancelPointer { layout } => {
                if layout == self.layout {
                    self.cancel_pointer(false);
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::DismissNotificationReports { ids } => {
                for id in ids {
                    self.dismiss_report(id);
                }
                self.redraw.request_input_redraw();
            }
            ShellToApp::RequestClose => {
                if self.window.close_status == WindowClose::Idle {
                    self.window.output.push_back(AppToShell::CloseDeferred);
                    self.window.close_status = WindowClose::Checking;
                    self.begin_close();
                    self.redraw.request_input_redraw();
                }
            }
            ShellToApp::InputFence { serial } => {
                self.window
                    .input_fences
                    .receive(serial, self.window.services.input_effect_fence());
                self.redraw.request_input_redraw();
            }
            service => self.service_message(service)?,
        }
        Ok(())
    }

    fn poll(&mut self, now: Instant) -> io::Result<()> {
        let mut changed = false;
        if now >= self.window.next_service_sync || self.window.services.has_updates() {
            self.window.next_service_sync = now + SERVICE_TICK;
            let update = self.window.services.take_update()?;
            changed = self.sync(update)?;
        }
        if self.window.close_status == WindowClose::Confirmed {
            return Ok(());
        }
        let _language = i18n::enter_snapshot(self.language());
        if let Some(status) = self.advance(now, changed)?
            && self.last_status.as_ref() != Some(&status)
        {
            self.last_status = Some(status.clone());
            self.window.output.push_back(AppToShell::Status(status));
        }
        if self
            .window
            .input_fences
            .confirm_ready(|token| self.window.services.input_effect_fence_complete(token))
        {
            self.redraw.request_input_redraw();
        }
        Ok(())
    }

    fn poll_timeout(&self, now: Instant) -> Duration {
        if self.window.services.has_updates() {
            return Duration::ZERO;
        }
        let timeout = self
            .window
            .next_service_sync
            .saturating_duration_since(now)
            .min(self.service_timeout(now));
        if self.window.visible && !self.window.frozen {
            self.redraw.poll_timeout(now, timeout)
        } else {
            timeout
        }
    }

    fn frame(&mut self, now: Instant) -> io::Result<Option<WindowFrame>> {
        if self.window.frozen || !self.window.visible || !self.redraw.is_due(now) {
            return Ok(None);
        }
        let _language = i18n::enter_snapshot(self.language());
        let Paint {
            mut frame,
            animation,
            continuous,
        } = self.paint(now)?;
        self.redraw.did_draw_finished(now, Instant::now());
        if let Some(interval) = animation {
            self.redraw.request_animation_frame_in(now, interval);
        }
        if continuous {
            self.redraw.request_continuous_frame(now);
        }
        self.frame_sequence += 1;
        frame.sequence = self.frame_sequence;
        frame.processed_input_serial = self.window.input_fences.processed;
        frame.confirmed_input_fence = self.window.input_fences.confirmed;
        Ok(Some(frame))
    }

    fn shutdown(&mut self) -> io::Result<()> {
        let _language = i18n::enter_snapshot(self.language());
        self.stop_services()
    }
}

// The backend retains old symbols below wide characters. Capture the whole completed frame.
pub(super) fn draw_window(
    terminal: &mut Terminal<TestBackend>,
    layout: LayoutGeneration,
    content: Rect,
    cursor_area: Rect,
    cursor_shape: Option<CursorShape>,
    draw: impl FnOnce(&mut ratatui::Frame<'_>),
) -> io::Result<WindowFrame> {
    let rendered = terminal.draw(draw).map_err(io::Error::other)?;
    let mut frame = ui::capture_workspace_frame(layout, rendered.buffer, content, None);
    let backend = terminal.backend();
    let cursor = backend.cursor_position();
    if let Some(shape) = cursor_shape
        && backend.cursor_visible()
        && cursor_area.contains(cursor)
    {
        frame.cursor = Some(Cursor {
            x: cursor.x - content.x,
            y: cursor.y - content.y,
            shape,
        });
    }
    Ok(frame)
}
