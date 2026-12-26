//! Local components and isolated windows share the same input, rendering and close rules.
mod controls;
mod lifecycle;
mod local;
mod pages;

use super::window_launch::{WindowApplication, WindowOwner};
use super::*;
use crate::process_host::{WorkerConnection, registry::HostService};
use crate::session_services::SessionServicesClient;
use local::SharedResources;
pub(super) use local::{is_view_path, start_component};
use ratatui::{Terminal, backend::TestBackend};
use watchdog::{AppCriticality, AppDescriptor, AppId};
use workspace_protocol::{
    AppStartupTimings, Cursor, CursorShape, LayoutGeneration, MAX_IMAGE_BYTES, MIN_CONTENT_SIZE,
    ShellAction as HostAction, Size, SupervisorToWorker, WindowFrame, WindowStatus,
    WorkerToSupervisor,
};

const HOST_TICK: Duration = Duration::from_millis(16);
const SERVICE_TICK: Duration = Duration::from_millis(250);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const WINDOW_CLOSE_TASK_KEY: &str = "workspace.window-close-task";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum WindowClose {
    #[default]
    Idle,
    Checking,
    Confirmed,
    Cancelled,
}

#[derive(Default)]
struct InputFences {
    pending: VecDeque<EffectInputFence>,
    processed: u64,
    confirmed: u64,
}

struct EffectInputFence {
    serial: u64,
    input_effect: u64,
}

impl InputFences {
    fn observe_input(&mut self, serial: u64) {
        self.processed = self.processed.max(serial);
    }

    fn receive(&mut self, serial: u64, input_effect: u64) {
        self.observe_input(serial);
        self.pending.push_back(EffectInputFence {
            serial,
            input_effect,
        });
    }

    fn confirm_ready(&mut self, mut complete: impl FnMut(u64) -> bool) -> bool {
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
    pub(super) fn begin_window_close_request(&mut self) -> bool {
        if self.window_close != WindowClose::Idle {
            return false;
        }
        self.window_close_explicit = false;
        self.window_close = WindowClose::Checking;
        true
    }
}

struct HostWindow {
    services: Arc<SessionServicesClient>,
    output: VecDeque<AppToShell>,
    input_fences: InputFences,
    close_status: WindowClose,
    next_service_sync: Instant,
    visible: bool,
    frozen: bool,
}

impl HostWindow {
    fn cancel_close(&mut self) {
        self.close_status = WindowClose::Idle;
        self.output.push_back(AppToShell::CloseCancelled);
    }

    fn new(services: Arc<SessionServicesClient>, now: Instant) -> Self {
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

trait HostSession {
    fn window(&mut self) -> &mut HostWindow;
    fn receive(&mut self, message: ShellToApp) -> io::Result<()>;
    fn poll(&mut self, now: Instant) -> io::Result<()>;
    fn frame(&mut self, now: Instant) -> io::Result<Option<WindowFrame>>;
    fn poll_timeout(&self, now: Instant) -> Duration;
    fn shutdown(&mut self) -> io::Result<()>;
}

struct HostLaunch {
    init: WindowInit,
    platform: Arc<dyn Platform>,
    session: WindowSession,
}

struct AppHost<V> {
    window: HostWindow,
    view: V,
    terminal: Terminal<TestBackend>,
    redraw: RedrawScheduler,
    size: Size,
    layout: LayoutGeneration,
    focused: bool,
    status_dirty: bool,
    last_status: Option<WindowStatus>,
    content_top: u16,
    frame_sequence: u64,
}

struct Paint {
    frame: WindowFrame,
    animation: Option<Duration>,
    continuous: bool,
}

trait TemplateDriver {
    fn language(&self) -> Arc<i18n::LanguageSnapshot>;
    fn focus_changed(&mut self, focused: bool);
    fn cancel_pointer(&mut self, bounds_changed: bool);
    fn resize(&mut self, width: u16, height: u16);
    fn viewport_changed(&mut self) {}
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
    let host = lifecycle::start(init, process, watchdog, services, &mut timings, None);
    serve_window(
        Owner::Process(connection),
        stream,
        host,
        pending,
        timings,
        session_started,
    )
}

enum Owner {
    Process(&'static WorkerConnection),
    Component(watchdog::ThreadCancellation),
}

impl Owner {
    fn stopping(&self) -> io::Result<bool> {
        match self {
            Self::Component(stop) => Ok(stop.is_cancelled()),
            Self::Process(connection) => {
                connection.progress()?;
                while let Some(command) = connection.try_recv()? {
                    if matches!(
                        command,
                        SupervisorToWorker::Close | SupervisorToWorker::Exit
                    ) {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}

fn serve_window(
    owner: Owner,
    mut stream: crate::process_host::AppWindowConnection,
    host: io::Result<Box<dyn HostSession>>,
    pending: Vec<ShellToApp>,
    mut timings: AppStartupTimings,
    session_started: Instant,
) -> io::Result<()> {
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
            if owner.stopping()? {
                return Ok(false);
            }
            let now = Instant::now();
            if !outgoing_blocked {
                for message in stream.poll()? {
                    // A forced close can arrive while handling an earlier input in this batch.
                    if stream.local_input_closed() {
                        return Ok(false);
                    }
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
                if let Owner::Process(connection) = &owner {
                    connection.send(WorkerToSupervisor::AppClosing)?;
                }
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
