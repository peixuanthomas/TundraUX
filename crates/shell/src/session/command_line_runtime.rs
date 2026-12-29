//! Connects the Command Line page to the independent terminal runtime.
use super::terminal_clipboard::{ChildInput, TerminalClipboard, TerminalClipboardAction};
use crate::process_host::registry::Entry;
use crate::{InputEvent, InputKey, PageInstanceId};
use platform::{Platform, SystemCommandShell};
use ratatui::layout::Rect;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use terminal_runtime::pty::{
    DEFAULT_COLUMNS, DEFAULT_ROWS, PtyConfig, PtyProcess, TaskRecorder, TerminalOutput,
};
use tundra_sdk::{
    App, Close, Instance,
    terminal::{
        Effect as TerminalEffect, Event as TerminalEvent, Status as TerminalStatus,
        TerminalTemplate,
    },
};
use ui::components::ScrollbarOrientation;
use watchdog::{AppWatchdog, ComponentId, ManagedTaskGroup};
mod startup;
use startup::PendingStart;

const SCROLL_LINES_PER_NOTCH: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExternalTerminalLaunch {
    #[serde(with = "workspace_protocol::native_path")]
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub wait_for_enter: Option<bool>,
}

impl ExternalTerminalLaunch {
    pub(super) fn associated(command: &str, paths: Vec<PathBuf>) -> Option<Self> {
        if paths.is_empty() {
            return None;
        }
        let mut words = storage::parse_file_command(command)?.into_iter();
        let program = PathBuf::from(words.next()?);
        let mut args = Vec::with_capacity(words.len() + paths.len() - 1);
        let mut files = paths.into_iter().map(PathBuf::into_os_string);
        for word in words {
            if word == "{file}" {
                // A path can contain quotes, shell syntax or non-Unicode bytes.
                args.extend(&mut files);
            } else {
                args.push(word.into());
            }
        }
        Some(Self {
            program,
            args,
            wait_for_enter: None,
        })
    }

    pub(super) fn title(&self) -> String {
        self.program
            .file_name()
            .unwrap_or(self.program.as_os_str())
            .to_string_lossy()
            .chars()
            .filter(|character| !character.is_control())
            .collect()
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandLineHostEvent {
    None,
    ExitToCaller,
    ResetRequested,
    PanicRequested,
    LifecycleRequested(workspace_protocol::SessionLifecycle),
}

#[derive(Debug)]
enum CommandLineHostState {
    Inactive,
    Starting(PendingStart),
    Running(PtyProcess),
    Stopped { pending_error: Option<String> },
}

/// Owns one page instance's PTY, including while another page covers it. The ordinary
/// Shell state remains cloneable and deterministic for controller tests.
pub struct CommandLineHost {
    state: CommandLineHostState,
    entry: Entry,
    app: OnceLock<Instance<TerminalTemplate>>,
    output: Option<TerminalOutput>,
    focused: bool,
    snapshot_revision: u64,
    ui_snapshot: Arc<ui::CommandLineTerminalSnapshot>,
    scrollbar_drag_offset: Option<u16>,
    clipboard: TerminalClipboard,
    child_mouse_buttons: Vec<ui::MouseButton>,
    reader_tasks: ManagedTaskGroup,
    history: Option<platform::task_history::TaskRecorder>,
    prompt: Option<startup::EmbeddedPrompt>,
}

impl CommandLineHost {
    fn app(&self) -> &Instance<TerminalTemplate> {
        self.app.get_or_init(|| self.entry.model())
    }

    fn app_mut(&mut self) -> &mut Instance<TerminalTemplate> {
        self.app();
        self.app.get_mut().unwrap()
    }

    #[cfg(test)]
    pub(super) fn new(watchdog: AppWatchdog) -> Self {
        Self::for_entry(watchdog, Entry::CommandLine)
    }

    fn for_entry(watchdog: AppWatchdog, entry: Entry) -> Self {
        let ui_snapshot = Arc::new(blank_terminal_snapshot());
        Self {
            state: CommandLineHostState::Inactive,
            entry,
            app: OnceLock::new(),
            output: None,
            focused: false,
            snapshot_revision: 0,
            ui_snapshot,
            scrollbar_drag_offset: None,
            clipboard: TerminalClipboard::default(),
            child_mouse_buttons: Vec::new(),
            history: None,
            prompt: None,
            reader_tasks: watchdog
                .child_component(ComponentId::from_static("command-line"))
                .task_group("pty-reader"),
        }
    }

    fn ensure_started_recorded(
        &mut self,
        platform: &Arc<dyn Platform>,
        username: &str,
        accent: ratatui::style::Color,
        shell: SystemCommandShell,
        directory: Option<&Path>,
        external: Option<&ExternalTerminalLaunch>,
        history: Option<platform::task_history::HistoryStore>,
    ) {
        if !matches!(self.state, CommandLineHostState::Inactive) {
            return;
        }
        self.app();
        if let Some(launch) = external {
            self.app_mut().update(TerminalEvent::Program {
                title: launch.title(),
                wait_for_enter: launch.wait_for_enter,
            });
        }
        self.history = None;
        self.output = None;
        self.child_mouse_buttons.clear();
        self.clipboard.clear();
        self.focused = false;
        self.prompt = None;
        let size = (self.ui_snapshot.columns, self.ui_snapshot.rows);
        let platform = Arc::clone(platform);
        let username = username.to_owned();
        let directory = directory.map(Path::to_owned);
        let launch = external.cloned();
        match PendingStart::spawn(&self.reader_tasks, history, external, move || {
            startup::pty_config(
                platform.as_ref(),
                &username,
                accent,
                shell,
                directory.as_deref(),
                launch.as_ref(),
                size,
            )
        }) {
            Ok(start) => self.state = CommandLineHostState::Starting(start),
            Err(error) => self.start_failed(error),
        }
    }

    fn start_failed(&mut self, error: io::Error) {
        self.prompt = None;
        self.app_mut().update(TerminalEvent::Failed);
        let program = self
            .app()
            .page()
            .program
            .unwrap_or("tundra-shell")
            .to_owned();
        if let Some(history) = &self.history {
            history.finish(
                platform::task_history::TaskStatus::Failed,
                error.to_string(),
            );
        }
        self.state = CommandLineHostState::Stopped {
            pending_error: Some(i18n::tr!(
                "shell-terminal-start-failed",
                program = program,
                reason = error.to_string()
            )),
        };
    }

    fn poll_start(&mut self) -> bool {
        let CommandLineHostState::Starting(start) = &mut self.state else {
            return false;
        };
        let Some((history, result)) = start.try_result() else {
            return false;
        };
        self.history = history;
        match result {
            Ok((pty, prompt)) => {
                let pending = std::mem::take(&mut start.input);
                let (snapshot, revision) = pty.ui_snapshot_with_revision();
                self.install_snapshot(snapshot, revision);
                self.prompt = prompt;
                self.state = CommandLineHostState::Running(pty);
                let focused = std::mem::take(&mut self.focused);
                self.set_focused(focused);
                if let CommandLineHostState::Running(pty) = &self.state
                    && let Err(error) = pending.iter().try_for_each(|input| input.send(pty))
                {
                    self.fail_running(i18n::tr!(
                        "shell-terminal-input-failed",
                        reason = error.to_string()
                    ));
                }
            }
            Err(error) => self.start_failed(error),
        }
        true
    }

    pub fn resize_terminal(&mut self, columns: u16, rows: u16) {
        // The drawable viewport already accounts for the window frame, scrollbar and keyboard.
        if columns == 0 || rows == 0 {
            return;
        }
        let needs_resize = self.ui_snapshot.columns != columns || self.ui_snapshot.rows != rows;
        if !needs_resize {
            return;
        }
        self.scrollbar_drag_offset = None;
        self.clipboard.clear();
        let result = match &self.state {
            CommandLineHostState::Running(pty) => pty.resize(columns, rows),
            _ => match &self.output {
                Some(output) => output.resize(columns, rows),
                None => return,
            },
        };
        match result {
            Ok(()) => {
                self.refresh_snapshot();
            }
            Err(error) => {
                self.fail_running(i18n::tr!(
                    "shell-terminal-resize-failed",
                    reason = error.to_string()
                ));
            }
        }
    }

    pub fn resize_to_area(&mut self, terminal_area: Rect) {
        let terminal_area = self.view_model().output_area(terminal_area);
        let content_area = ui::command_line_content_area(terminal_area, self.ui_snapshot.as_ref());
        self.resize_terminal(content_area.width, content_area.height);
    }

    pub fn poll(&mut self) -> CommandLineHostEvent {
        let status = match &self.state {
            CommandLineHostState::Running(pty) => match pty.try_wait() {
                Ok(status) => status,
                Err(error) => {
                    self.fail_running(i18n::tr!(
                        "shell-terminal-status-failed",
                        reason = error.to_string()
                    ));
                    return CommandLineHostEvent::None;
                }
            },
            _ => return CommandLineHostEvent::None,
        };

        let Some(status) = status else {
            self.refresh_snapshot();
            return CommandLineHostEvent::None;
        };
        self.clipboard.reset_pointer();

        let previous = std::mem::replace(&mut self.state, CommandLineHostState::Inactive);
        if let CommandLineHostState::Running(pty) = previous {
            match pty.into_output() {
                Ok(output) => {
                    self.install_snapshot(output.ui_snapshot(), self.snapshot_revision);
                    self.output = Some(output);
                }
                Err(error) => {
                    self.fail_running(i18n::tr!(
                        "shell-terminal-output-failed",
                        reason = error.to_string()
                    ));
                    return CommandLineHostEvent::None;
                }
            }
        }

        let prompt = self.prompt.take();
        if self.app().page().program.is_none() && status.code == crate::cli::lifecycle::EXIT_CODE {
            let result = prompt
                .as_ref()
                .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
                .and_then(|prompt| crate::cli::lifecycle::read(&prompt.lifecycle_file));
            match result {
                Ok(request) => {
                    if let Some(history) = &self.history {
                        history.finish(
                            platform::task_history::TaskStatus::Succeeded,
                            i18n::tr!("task-exit-code", code = 0),
                        );
                    }
                    self.app_mut().update(TerminalEvent::Exited {
                        code: 0,
                        success: true,
                    });
                    self.state = CommandLineHostState::Stopped {
                        pending_error: None,
                    };
                    return CommandLineHostEvent::LifecycleRequested(request);
                }
                Err(error) => {
                    self.fail_running(i18n::tr!(
                        "shell-lifecycle-request-failed",
                        reason = error.to_string()
                    ));
                    return CommandLineHostEvent::None;
                }
            }
        }

        if self.app().page().program.is_none()
            && status.code == crate::cli::EMBEDDED_RESET_EXIT_CODE as u32
        {
            if let Some(history) = &self.history {
                history.finish(
                    platform::task_history::TaskStatus::Succeeded,
                    i18n::tr!("task-exit-code", code = status.code),
                );
            }
            return CommandLineHostEvent::ResetRequested;
        }
        if self.app().page().program.is_none() && status.code == crate::COMMAND_LINE_PANIC_EXIT_CODE
        {
            if let Some(history) = &self.history {
                history.finish(
                    platform::task_history::TaskStatus::Failed,
                    i18n::tr!("task-exit-code", code = status.code),
                );
            }
            return CommandLineHostEvent::PanicRequested;
        }
        if let Some(history) = &self.history {
            history.finish(
                if status.success {
                    platform::task_history::TaskStatus::Succeeded
                } else {
                    platform::task_history::TaskStatus::Failed
                },
                i18n::tr!("task-exit-code", code = status.code),
            );
        }
        if self
            .app_mut()
            .update(TerminalEvent::Exited {
                code: status.code,
                success: status.success,
            })
            .contains(&TerminalEffect::Return)
        {
            self.install_blank_snapshot();
            self.output = None;
            return CommandLineHostEvent::ExitToCaller;
        }

        self.state = CommandLineHostState::Stopped {
            pending_error: None,
        };
        CommandLineHostEvent::None
    }

    pub fn handle_input(
        &mut self,
        input: &InputEvent,
        terminal_area: Option<Rect>,
    ) -> CommandLineHostEvent {
        if let Some(terminal_area) = terminal_area
            && let InputEvent::Mouse(mouse) = input
        {
            self.handle_mouse(*mouse, terminal_area);
            return CommandLineHostEvent::None;
        }
        if matches!(self.state, CommandLineHostState::Stopped { .. }) {
            if let InputEvent::Key(key) = input
                && key.phase.is_press_like()
            {
                let event = match key.key {
                    InputKey::Enter
                        if key.phase == ui::InputPhase::Press
                            || self.app().page().primary == Some(TerminalEffect::Restart) =>
                    {
                        TerminalEvent::Confirm
                    }
                    InputKey::F(12)
                        if key.modifiers == ui::KeyModifiers::NONE
                            && key.phase == ui::InputPhase::Press =>
                    {
                        TerminalEvent::Return
                    }
                    _ => return CommandLineHostEvent::None,
                };
                for effect in self.app_mut().update(event) {
                    match effect {
                        TerminalEffect::Return => return CommandLineHostEvent::ExitToCaller,
                        TerminalEffect::Restart => {
                            self.install_blank_snapshot();
                            self.output = None;
                            self.app.take();
                            self.state = CommandLineHostState::Inactive;
                        }
                    }
                }
            }
            return CommandLineHostEvent::None;
        }

        let Some(_) = terminal_area else {
            return CommandLineHostEvent::None;
        };

        let returns_to_live_output = match input {
            InputEvent::Key(key) => key.phase.is_press_like(),
            InputEvent::Paste(_) => true,
            _ => false,
        };
        if returns_to_live_output && self.ui_snapshot.scrollback_offset > 0 {
            self.set_scrollback(0);
        }
        if returns_to_live_output {
            self.clipboard.clear();
        }

        let write_result = match (&mut self.state, input) {
            (CommandLineHostState::Starting(start), InputEvent::Key(key)) => {
                start.queue_input(ChildInput::Key(key.clone()))
            }
            (CommandLineHostState::Starting(start), InputEvent::Paste(text)) => {
                start.queue_input(ChildInput::Paste(text.clone()))
            }
            (CommandLineHostState::Running(pty), InputEvent::Key(key)) => pty.send_key(key),
            (CommandLineHostState::Running(pty), InputEvent::Paste(text)) => pty.send_paste(text),
            _ => Ok(()),
        };
        if let Err(error) = write_result {
            self.fail_running(i18n::tr!(
                "shell-terminal-input-failed",
                reason = error.to_string()
            ));
        }

        CommandLineHostEvent::None
    }

    pub fn view_model(&self) -> ui::CommandLineViewModel {
        let page = self.app().page();
        let process_state = match page.status {
            TerminalStatus::Running => ui::CommandLineProcessState::Running,
            TerminalStatus::Exited(code) => ui::CommandLineProcessState::Exited { code },
            TerminalStatus::Failed => ui::CommandLineProcessState::Failed,
        };
        ui::CommandLineViewModel {
            title: page.program.map(str::to_owned),
            terminal: Arc::clone(&self.ui_snapshot),
            process_state,
            clipboard: self.clipboard.view(),
            message: if matches!(self.state, CommandLineHostState::Starting(_)) {
                Some(i18n::tr!("ui-workspace-starting"))
            } else {
                page.message.map(|message| message.render_current())
            },
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(
            self.state,
            CommandLineHostState::Starting(_) | CommandLineHostState::Running(_)
        )
    }

    pub fn reported_minimum_size(&self) -> Option<(u16, u16)> {
        match &self.state {
            CommandLineHostState::Running(pty) => pty.reported_minimum_size(),
            _ => None,
        }
    }

    /// A confirmed close must report a failure instead of hiding a live child.
    pub fn try_terminate(&mut self) -> io::Result<()> {
        if let CommandLineHostState::Running(pty) = &self.state {
            pty.force_terminate()?;
            if let Some(history) = &self.history {
                history.finish(
                    platform::task_history::TaskStatus::Cancelled,
                    i18n::tr!("task-status-cancelled"),
                );
            }
        }
        let previous = std::mem::replace(&mut self.state, CommandLineHostState::Inactive);
        drop(previous);
        self.prompt = None;
        self.output = None;
        self.child_mouse_buttons.clear();
        self.install_blank_snapshot();
        Ok(())
    }

    pub fn terminate(&mut self) {
        let _ = self.try_terminate();
    }

    fn handle_mouse(&mut self, mouse: ui::MouseEvent, terminal_area: Rect) {
        if matches!(mouse.kind, ui::MouseEventKind::Up(ui::MouseButton::Left))
            && self.scrollbar_drag_offset.is_some()
        {
            self.scrollbar_drag_offset = None;
            return;
        }

        let terminal_area = self.view_model().output_area(terminal_area);
        let scrollbar = ui::command_line_scrollbar_layout(terminal_area, self.ui_snapshot.as_ref());
        if let (
            Some(grab_offset),
            ui::MouseEventKind::Drag(ui::MouseButton::Left),
            Some(scrollbar),
        ) = (self.scrollbar_drag_offset, mouse.kind, scrollbar)
        {
            let offset = command_line_scrollback_offset_for_thumb(
                self.ui_snapshot.scrollback_rows,
                scrollbar,
                mouse.row(),
                grab_offset,
            );
            self.set_scrollback(offset);
            return;
        }

        if let (ui::MouseEventKind::Down(ui::MouseButton::Left), Some(scrollbar)) =
            (mouse.kind, scrollbar)
            && ScrollbarOrientation::VerticalRight.hit_test(scrollbar.thumb, mouse.coordinates())
        {
            self.scrollbar_drag_offset = Some(mouse.row().saturating_sub(scrollbar.thumb.y));
            return;
        }

        let content = ui::command_line_content_area(terminal_area, self.ui_snapshot.as_ref());
        let running = self.is_running();
        if self.clipboard.captures_pointer(mouse)
            && self.clipboard.handle_pointer(mouse, content, running)
        {
            return;
        }
        let captured = match mouse.kind {
            ui::MouseEventKind::Drag(button) | ui::MouseEventKind::Up(button) => {
                self.child_mouse_buttons.contains(&button)
            }
            _ => false,
        };
        if !captured && !rect_contains(terminal_area, mouse.column(), mouse.row()) {
            return;
        }

        if let CommandLineHostState::Running(pty) = &self.state {
            let mut forwarded = mouse;
            if captured && !content.is_empty() {
                forwarded.position = ui::Point::new(
                    mouse.column().clamp(content.x, content.right() - 1),
                    mouse.row().clamp(content.y, content.bottom() - 1),
                );
            }
            match pty.send_mouse(&forwarded, content) {
                Ok(consumed) => {
                    match mouse.kind {
                        ui::MouseEventKind::Down(button)
                            if consumed && !self.child_mouse_buttons.contains(&button) =>
                        {
                            self.child_mouse_buttons.push(button);
                        }
                        ui::MouseEventKind::Up(button) => {
                            self.child_mouse_buttons.retain(|held| *held != button);
                        }
                        _ => {}
                    }
                    if consumed {
                        return;
                    }
                }
                Err(error) => {
                    self.fail_running(i18n::tr!(
                        "shell-terminal-input-failed",
                        reason = error.to_string()
                    ));
                    return;
                }
            }
        }

        if self.clipboard.handle_pointer(mouse, content, running) {
            return;
        }

        match (mouse.kind, scrollbar) {
            (ui::MouseEventKind::Scroll(ui::ScrollDirection::Up), Some(_)) => {
                self.set_scrollback(
                    self.ui_snapshot
                        .scrollback_offset
                        .saturating_add(SCROLL_LINES_PER_NOTCH),
                );
            }
            (ui::MouseEventKind::Scroll(ui::ScrollDirection::Down), Some(_)) => {
                self.set_scrollback(
                    self.ui_snapshot
                        .scrollback_offset
                        .saturating_sub(SCROLL_LINES_PER_NOTCH),
                );
            }
            _ => {}
        }
    }

    fn set_scrollback(&mut self, offset: usize) {
        let result = match &self.state {
            CommandLineHostState::Running(pty) => pty.set_scrollback(offset),
            _ => match &self.output {
                Some(output) => output.set_scrollback(offset),
                None => return,
            },
        };
        match result {
            Ok(true) => self.refresh_snapshot(),
            Ok(false) => {}
            Err(error) => {
                self.fail_running(i18n::tr!(
                    "shell-terminal-scroll-failed",
                    reason = error.to_string()
                ));
            }
        }
    }

    fn fail_running(&mut self, message: String) {
        self.app_mut().update(TerminalEvent::Failed);
        self.child_mouse_buttons.clear();
        self.clipboard.reset_pointer();
        if let Some(history) = &self.history {
            history.finish(platform::task_history::TaskStatus::Failed, message.clone());
        }
        let previous = std::mem::replace(
            &mut self.state,
            CommandLineHostState::Stopped {
                pending_error: Some(message),
            },
        );
        if let CommandLineHostState::Running(pty) = previous {
            if let Ok(output) = pty.into_output() {
                self.install_snapshot(output.ui_snapshot(), self.snapshot_revision);
                self.output = Some(output);
            }
        }
        self.prompt = None;
    }

    fn refresh_snapshot(&mut self) {
        let update = match &self.state {
            CommandLineHostState::Running(pty) => {
                pty.ui_snapshot_if_changed(self.snapshot_revision)
            }
            _ => self
                .output
                .as_ref()
                .map(|output| (output.ui_snapshot(), self.snapshot_revision)),
        };
        if let Some((snapshot, revision)) = update {
            self.install_snapshot(snapshot, revision);
        }
    }

    fn install_snapshot(&mut self, snapshot: ui::CommandLineTerminalSnapshot, revision: u64) {
        if snapshot.scrollback_rows == 0 {
            self.scrollbar_drag_offset = None;
        }
        self.clipboard.update_snapshot(&self.ui_snapshot, &snapshot);
        self.ui_snapshot = Arc::new(snapshot);
        self.snapshot_revision = revision;
    }

    fn install_blank_snapshot(&mut self) {
        self.install_snapshot(blank_terminal_snapshot(), 0);
    }

    fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.child_mouse_buttons.clear();
            self.scrollbar_drag_offset = None;
            self.clipboard.reset_pointer();
        }
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if let CommandLineHostState::Running(pty) = &self.state
            && let Err(error) = pty.send_focus(focused)
        {
            self.fail_running(i18n::tr!(
                "shell-terminal-input-failed",
                reason = error.to_string()
            ));
        }
    }
}

impl Drop for CommandLineHost {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// Runtime resources follow page ids, rather than whichever page happens to be
/// visible. ShellSession can therefore save ordinary page state without cloning
/// a PTY, and covering a terminal never stops its process or output reader.
pub(super) struct CommandLineHosts {
    hosts: HashMap<PageInstanceId, CommandLineHost>,
    tasks: HashMap<PageInstanceId, CommandLineTask>,
    empty: OnceLock<CommandLineHost>,
    watchdog: AppWatchdog,
    window_focused: bool,
    cell_size: (u16, u16),
}

struct CommandLineTask {
    request: u64,
    cancelled: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl Drop for CommandLineHosts {
    fn drop(&mut self) {
        let _ = self.terminate_all();
    }
}

impl CommandLineHosts {
    pub(super) fn new(watchdog: AppWatchdog) -> Self {
        Self {
            hosts: HashMap::new(),
            tasks: HashMap::new(),
            empty: OnceLock::new(),
            watchdog,
            window_focused: true,
            cell_size: (8, 16),
        }
    }

    pub(super) fn visible_host(&self, state: &super::ShellSession) -> &CommandLineHost {
        self.hosts.get(&state.content_page_id()).unwrap_or_else(|| {
            self.empty.get_or_init(|| {
                CommandLineHost::for_entry(
                    self.watchdog.clone(),
                    state.window_owner.template_entry(Entry::CommandLine),
                )
            })
        })
    }

    pub(super) fn has_running_processes(&self) -> bool {
        self.hosts.values().any(CommandLineHost::is_running)
    }

    pub(super) fn request_close(&mut self) -> Close {
        let mut decision = Close::Allow;
        for host in self.hosts.values_mut() {
            if matches!(host.state, CommandLineHostState::Inactive) {
                continue;
            }
            match host.app_mut().request_close() {
                Close::Cancel => return Close::Cancel,
                Close::Wait if host.is_running() => decision = Close::Wait,
                _ => {}
            }
        }
        decision
    }

    pub(super) fn minimum_content_size(&self) -> Option<(u16, u16)> {
        self.hosts
            .values()
            .filter_map(|host| {
                let (columns, rows) = host.reported_minimum_size()?;
                let snapshot = host.view_model();
                let area = Rect::new(0, 0, snapshot.terminal.columns, snapshot.terminal.rows);
                let output = snapshot.output_area(area);
                let content = ui::command_line_content_area(output, &snapshot.terminal);
                Some((
                    columns.saturating_add(area.width.saturating_sub(content.width)),
                    rows.saturating_add(area.height.saturating_sub(content.height)),
                ))
            })
            .reduce(|left, right| (left.0.max(right.0), left.1.max(right.1)))
    }

    pub(super) fn set_cell_size(&mut self, width: u16, height: u16) {
        self.cell_size = (width.max(1), height.max(1));
    }

    pub(super) fn observe_window_focus(&mut self, focused: bool) {
        self.window_focused = focused;
        if !focused {
            for host in self.hosts.values_mut() {
                host.set_focused(false);
            }
        }
    }

    pub(super) fn terminate_all(&mut self) -> io::Result<()> {
        let mut first_error = None;
        for host in self.hosts.values_mut() {
            if let Err(error) = host.try_terminate() {
                first_error.get_or_insert(error);
            }
        }
        // Drop retries failed termination and releases each host's PTY handles. The
        // caller must propagate the error before allowing another session.
        self.hosts.clear();
        for task in self.tasks.values() {
            task.finished.store(true, Ordering::Relaxed);
        }
        first_error.map_or(Ok(()), Err)
    }

    fn sync_tasks(&mut self, state: &mut super::ShellSession) -> bool {
        use super::{TaskClass, TaskControl, TaskDomain, TaskOwner};
        let mut changed = false;
        self.tasks.retain(|id, task| {
            if self.hosts.get(id).is_some_and(CommandLineHost::is_running) {
                return true;
            }
            task.finished.store(true, Ordering::Relaxed);
            state.tasks.complete(TaskDomain::CommandLine, task.request);
            changed = true;
            false
        });
        for (id, host) in &self.hosts {
            if !matches!(host.state, CommandLineHostState::Running(_))
                || self.tasks.contains_key(id)
            {
                continue;
            }
            let request = PageInstanceId::new().get();
            let cancelled = Arc::new(AtomicBool::new(false));
            let finished = Arc::new(AtomicBool::new(false));
            let cancel_signal = cancelled.clone();
            let finished_signal = finished.clone();
            state.tasks.register_recorded(
                TaskDomain::CommandLine,
                request,
                TaskOwner::Page(*id),
                TaskClass::Operation,
                TaskControl::new(
                    move || cancel_signal.store(true, Ordering::Relaxed),
                    move || finished_signal.load(Ordering::Relaxed),
                )
                .without_history(),
                host.history.clone(),
            );
            self.tasks.insert(
                *id,
                CommandLineTask {
                    request,
                    cancelled,
                    finished,
                },
            );
            changed = true;
        }
        changed
    }

    pub(super) fn poll(
        &mut self,
        state: &mut super::ShellSession,
        platform: &Arc<dyn Platform>,
        accent: ratatui::style::Color,
    ) -> (bool, CommandLineHostEvent) {
        let mut changed = false;
        let visible_before = (state.content_screen() == crate::ShellScreen::CommandLine)
            .then(|| self.visible_host(state).view_model());
        let cancelled = self
            .tasks
            .iter()
            .filter(|(_, task)| task.cancelled.swap(false, Ordering::Relaxed))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in cancelled {
            if let Some(host) = self.hosts.get_mut(&id) {
                changed = true;
                match host.try_terminate() {
                    Ok(()) => state.close_page_instance(id),
                    Err(error) => state.notify_alert_with_tone(
                        i18n::msg!(
                            "shell-command-line-close-failed",
                            reason = error.to_string()
                        ),
                        ui::NotificationTone::Error,
                    ),
                }
            }
        }
        let live_ids = state.live_page_ids();
        self.hosts.retain(|id, _| live_ids.contains(id));

        if state.content_screen() == crate::ShellScreen::CommandLine {
            let id = state.content_page_id();
            let external = state
                .pages
                .command_line
                .get(id)
                .and_then(|page| page.command_line_external.clone());
            let host = self.hosts.entry(id).or_insert_with(|| {
                CommandLineHost::for_entry(
                    self.watchdog.clone(),
                    state.window_owner.template_entry(Entry::CommandLine),
                )
            });
            if matches!(host.state, CommandLineHostState::Inactive) {
                changed = true;
                if let Some(area) = state.command_line_input_area() {
                    host.install_snapshot(
                        ui::CommandLineTerminalSnapshot::blank(area.width, area.height),
                        0,
                    );
                }
                let _language = i18n::enter_snapshot(state.language.clone());
                host.ensure_started_recorded(
                    platform,
                    state.current_home_username().unwrap_or("tundra"),
                    accent,
                    state.app.storage_config().command_line.shell,
                    state.command_line_start_directory_for(id),
                    external.as_ref(),
                    state.tasks.history_store(),
                );
            }
            if let CommandLineHostState::Running(pty) = &host.state
                && let Err(error) = pty.set_cell_size(self.cell_size.0, self.cell_size.1)
            {
                host.fail_running(i18n::tr!(
                    "shell-terminal-resize-failed",
                    reason = error.to_string()
                ));
            }
        }

        let mut completed = Vec::new();
        let mut shell_event = CommandLineHostEvent::None;
        for (id, host) in &mut self.hosts {
            changed |= host.poll_start();
            let was_running = host.is_running();
            let event = host.poll();
            if let Some(prompt) = &mut host.prompt
                && let CommandLineHostState::Running(pty) = &host.state
            {
                prompt.poll_open(pty, |name| {
                    if !self.window_focused
                        || state.active_page_id() != *id
                        || !state.interactive_overlays().is_empty()
                    {
                        return Err(i18n::tr!("shell-lifecycle-unavailable"));
                    }
                    state.open_command_line_app(name, platform.as_ref())
                });
            }
            if let CommandLineHostState::Stopped { pending_error } = &mut host.state
                && let Some(error) = pending_error.take()
            {
                state.with_page_context(*id, |state| {
                    state.notify_page_alert_with_key(
                        "terminal.failure",
                        error,
                        ui::NotificationTone::Error,
                    )
                });
                changed = true;
            }
            changed |= was_running != host.is_running();
            match event {
                CommandLineHostEvent::None => {}
                CommandLineHostEvent::ExitToCaller => completed.push(*id),
                CommandLineHostEvent::PanicRequested => {
                    shell_event = CommandLineHostEvent::PanicRequested;
                }
                CommandLineHostEvent::ResetRequested
                    if shell_event != CommandLineHostEvent::PanicRequested =>
                {
                    shell_event = CommandLineHostEvent::ResetRequested;
                }
                CommandLineHostEvent::ResetRequested => {}
                CommandLineHostEvent::LifecycleRequested(request)
                    if shell_event == CommandLineHostEvent::None =>
                {
                    shell_event = CommandLineHostEvent::LifecycleRequested(request);
                }
                CommandLineHostEvent::LifecycleRequested(_) => {}
            }
        }
        for id in completed {
            self.hosts.remove(&id);
            state.close_page_instance(id);
        }

        let focused_id = (self.window_focused
            && !state.screen_saver_active()
            && state.active_screen() == crate::ShellScreen::CommandLine
            && state.interactive_overlays().is_empty())
        .then(|| state.active_page_id());
        for (id, host) in &mut self.hosts {
            host.set_focused(focused_id == Some(*id));
        }

        changed |= self.process_close_request(state);
        changed |= self.sync_tasks(state);
        if state.content_screen() == crate::ShellScreen::CommandLine {
            if let Some(host) = self.hosts.get_mut(&state.content_page_id())
                && let Some(area) = state.command_line_input_area()
            {
                host.resize_to_area(area);
            }
        }
        let visible_after = (state.content_screen() == crate::ShellScreen::CommandLine)
            .then(|| self.visible_host(state).view_model());
        (changed || visible_before != visible_after, shell_event)
    }

    fn process_close_request(&mut self, state: &mut super::ShellSession) -> bool {
        let Some((id, confirmed)) = state.command_line_close_request.take() else {
            return false;
        };
        if state.active_page_id() != id
            || state.active_screen() != crate::ShellScreen::CommandLine
            || (!confirmed && !state.interactive_overlays().is_empty())
        {
            return false;
        }
        if !confirmed
            && let Some(host) = self.hosts.get_mut(&id)
            && host.is_running()
            && host.app_mut().request_close() == Close::Wait
        {
            if let Some(prompt) = host.app().page().close {
                state.show_command_line_close_confirmation(id, prompt.clone());
            }
            return true;
        }
        if let Some(host) = self.hosts.get_mut(&id)
            && let Err(error) = host.try_terminate()
        {
            state.notify_alert_with_tone(
                i18n::msg!(
                    "shell-command-line-close-failed",
                    reason = error.to_string()
                ),
                ui::NotificationTone::Error,
            );
            return true;
        }
        self.hosts.remove(&id);
        state.close_page_instance(id);
        true
    }

    pub(super) fn handle_input(
        &mut self,
        state: &mut super::ShellSession,
        input: &InputEvent,
        terminal_area: Option<Rect>,
    ) -> CommandLineHostEvent {
        if state.active_screen() != crate::ShellScreen::CommandLine
            || !state.interactive_overlays().is_empty()
        {
            return CommandLineHostEvent::None;
        }
        let Some(host) = self.hosts.get_mut(&state.active_page_id()) else {
            return CommandLineHostEvent::None;
        };
        if let Some(area) = terminal_area {
            let area = host.view_model().output_area(area);
            let content = ui::command_line_content_area(area, &host.ui_snapshot);
            let running = host.is_running();
            let embedded = host.app().page().program.is_none();
            if let Some(action) =
                host.clipboard
                    .handle_shortcut(input, content, &host.ui_snapshot, running, embedded)
            {
                if matches!(
                    action,
                    TerminalClipboardAction::Paste | TerminalClipboardAction::Interrupt
                ) {
                    host.set_scrollback(0);
                }
                state.perform_terminal_clipboard_action(action, |input| match &mut host.state {
                    CommandLineHostState::Starting(start) => start.queue_input(input),
                    CommandLineHostState::Running(pty) => input.send(pty),
                    _ => Ok(()),
                });
                return CommandLineHostEvent::None;
            }
        }
        let event = host.handle_input(input, terminal_area);
        if matches!(host.state, CommandLineHostState::Inactive) {
            state.resolve_page_alert("terminal.failure");
        }
        event
    }
}

fn blank_terminal_snapshot() -> ui::CommandLineTerminalSnapshot {
    ui::CommandLineTerminalSnapshot::blank(DEFAULT_COLUMNS, DEFAULT_ROWS)
}

fn rect_contains(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x && column < area.right() && row >= area.y && row < area.bottom()
}

fn command_line_scrollback_offset_for_thumb(
    scrollback_rows: usize,
    scrollbar: ui::CommandLineScrollbarLayout,
    pointer_row: u16,
    grab_offset: u16,
) -> usize {
    let travel = usize::from(
        scrollbar
            .track
            .height
            .saturating_sub(scrollbar.thumb.height),
    );
    if travel == 0 || scrollback_rows == 0 {
        return 0;
    }
    let pointer_offset = usize::from(pointer_row.saturating_sub(scrollbar.track.y));
    let thumb_start = pointer_offset
        .saturating_sub(usize::from(grab_offset))
        .min(travel);
    let visible_start = scrollback_rows
        .saturating_mul(thumb_start)
        .saturating_add(travel / 2)
        / travel;
    scrollback_rows.saturating_sub(visible_start)
}

#[cfg(test)]
#[path = "../../tests/unit/session/command_line_runtime/tests.rs"]
mod tests;
