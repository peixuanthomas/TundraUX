//! Owns script processes independently of the cloneable page/UI state.
use super::*;
use script_runtime::{RuntimeCommand, RuntimeEvent, ScriptSession};
use std::sync::atomic::{AtomicBool, Ordering};
use tundra_sdk::document::script::{ScriptEvent, ScriptEventKind as Event};
use tundra_sdk::document::{Effect as DocumentEffect, ScriptEvent as Input};

struct RunningScript {
    session: ScriptSession,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    finished: bool,
    request: u64,
    revision: u64,
    fingerprints: HashMap<PathBuf, DocumentFingerprint>,
    last_check: Instant,
    history_result: Option<(platform::task_history::TaskStatus, String)>,
}

struct CompletedScript {
    output: terminal_runtime::pty::TerminalOutput,
    view: Option<(u16, u16, usize)>,
}

pub(super) struct ScriptHosts {
    hosts: HashMap<PageInstanceId, RunningScript>,
    completed: HashMap<PageInstanceId, CompletedScript>,
    tasks: ManagedTaskGroup,
    next_request: u64,
    window_focused: bool,
    cell_size: (u16, u16),
}

impl ScriptHosts {
    pub(super) fn new(watchdog: AppWatchdog) -> Self {
        Self {
            hosts: HashMap::new(),
            completed: HashMap::new(),
            tasks: watchdog.task_group("script-editor"),
            next_request: 0,
            window_focused: true,
            cell_size: (8, 16),
        }
    }

    pub(super) fn poll(&mut self, state: &mut ShellSession, platform: &dyn Platform) -> bool {
        let cell_size = self.cell_size;
        let mut changed = false;
        for id in state.pages.editor.ids() {
            state.with_page_context(id, |state| {
                if !state.pages.editor.script_enabled() {
                    return;
                }
                if !state.pages.editor.script.process_running
                    && !state.pages.editor.script_state().status.is_active()
                    && state.editor_vim_terminal.is_none()
                {
                    changed |= state.pages.editor.script.vim_suspended
                        || state.pages.editor.script.vim_pending;
                    state.pages.editor.script.vim_suspended = false;
                    state.pages.editor.script.vim_pending = false;
                }
                let changes = state.app.take_editor_source_line_changes();
                if let Some(path) = state
                    .app
                    .editor_state()
                    .and_then(|editor| editor.document.path.clone())
                {
                    if !changes.is_empty() {
                        changed = true;
                        state
                            .pages
                            .editor
                            .script_event(Input::Remap { path, changes });
                    }
                }
                changed |= state.poll_script_launch(platform);
            });
        }
        while let Some((page, command)) = state.script_requests.pop_front() {
            changed = true;
            if let RuntimeCommand::Start {
                spec,
                debug,
                session_id,
            } = command
            {
                if state.page_screen(page) != Some(ShellScreen::Editor)
                    || self.hosts.contains_key(&page)
                {
                    continue;
                }
                self.completed.remove(&page);
                let (columns, rows) = state
                    .with_page_context(page, |state| {
                        state.pages.editor.script.terminal_clipboard.clear();
                        state.pages.editor.script.scrolls[ui::ScriptPane::Output.index()] = 0;
                        let area = state.script_layout().output_area;
                        (area.width.max(1), area.height.max(1))
                    })
                    .unwrap_or((80, 10));
                let history =
                    state
                        .tasks
                        .new_recorder("script", spec.path.display().to_string(), "script");
                match ScriptSession::spawn_recorded(
                    &spec,
                    debug,
                    session_id,
                    &self.tasks,
                    columns,
                    rows,
                    history.clone(),
                ) {
                    Ok(mut session) => {
                        let _ = session.terminal().set_cell_size(cell_size.0, cell_size.1);
                        let breakpoints = state
                            .with_page_context(page, |state| {
                                state.pages.editor.script_state().breakpoints.clone()
                            })
                            .unwrap_or_default();
                        if debug {
                            if let Err(error) =
                                session.command(RuntimeCommand::SetBreakpoints(breakpoints))
                            {
                                if let Some(history) = &history {
                                    history.finish(
                                        platform::task_history::TaskStatus::Failed,
                                        error.to_string(),
                                    );
                                }
                                fail(state, page, error);
                                let _ = session.stop();
                                continue;
                            }
                        }
                        state.with_page_context(page, |state| {
                            state.pages.editor.script.process_running = true
                        });
                        let cancel = Arc::new(AtomicBool::new(false));
                        let done = Arc::new(AtomicBool::new(false));
                        let cancel_task = cancel.clone();
                        let finished = done.clone();
                        self.next_request = self.next_request.wrapping_add(1).max(1);
                        let request = self.next_request;
                        state.tasks.register_recorded(
                            TaskDomain::Script,
                            request,
                            TaskOwner::Page(page),
                            TaskClass::Operation,
                            TaskControl::new(
                                move || cancel_task.store(true, Ordering::Release),
                                move || finished.load(Ordering::Acquire),
                            ),
                            history,
                        );
                        let mut fingerprints = HashMap::new();
                        if let Ok(value) = platform::document_fingerprint(&spec.path) {
                            fingerprints.insert(spec.path, value);
                        }
                        self.hosts.insert(
                            page,
                            RunningScript {
                                session,
                                cancel,
                                done,
                                finished: false,
                                request,
                                revision: u64::MAX,
                                fingerprints,
                                last_check: Instant::now(),
                                history_result: None,
                            },
                        );
                    }
                    Err(error) => {
                        if let Some(history) = &history {
                            history.finish(
                                platform::task_history::TaskStatus::Failed,
                                error.to_string(),
                            );
                        }
                        fail(state, page, error);
                    }
                }
            } else if let Some(host) = self.hosts.get_mut(&page) {
                if command == RuntimeCommand::Stop {
                    host.cancel.store(true, Ordering::Release);
                } else if let Err(error) = host.session.command(command) {
                    fail(state, page, error);
                    host.cancel.store(true, Ordering::Release);
                }
            } else if command == RuntimeCommand::Stop {
                state.with_page_context(page, |state| {
                    let session_id = state.pages.editor.script_state().session_id;
                    state
                        .pages
                        .editor
                        .script_event(Input::Terminated { session_id });
                    state.pages.editor.script.vim_suspended = false;
                    state.app.dispatch_at(
                        crate::host_state::SessionCommand::Editor(
                            document_engine::EditorCommand::SetExecutionReadOnly(false),
                        ),
                        Instant::now(),
                    );
                });
            }
        }
        let ids = self.hosts.keys().copied().collect::<Vec<_>>();
        for page in ids {
            let host = self.hosts.get_mut(&page).unwrap();
            if state.page_screen(page) != Some(ShellScreen::Editor) {
                host.cancel.store(true, Ordering::Release);
            }
            if state
                .pages
                .editor
                .get(page)
                .is_some_and(|page| page.script_state().debugging)
                && host.last_check.elapsed() >= Duration::from_millis(250)
            {
                host.last_check = Instant::now();
                if host.fingerprints.iter().any(|(path, expected)| {
                    platform::document_fingerprint(path).ok().as_ref() != Some(expected)
                }) {
                    changed = true;
                    state.with_page_context(page, |state| {
                        state.fail_script(i18n::msg!("script-external-change").into())
                    });
                    host.cancel.store(true, Ordering::Release);
                }
            }
            if host.cancel.load(Ordering::Acquire) {
                changed = true;
                match host.session.stop() {
                    Ok(()) => {
                        state.with_page_context(page, |state| {
                            state.pages.editor.script_event(Input::Terminated {
                                session_id: host.session.session_id(),
                            });
                        });
                    }
                    Err(error) => {
                        fail(state, page, error);
                        continue;
                    }
                }
                host.finished = true;
            }
            let events = if host.finished {
                Vec::new()
            } else {
                match host.session.poll() {
                    Ok(events) => events,
                    Err(error) => {
                        changed = true;
                        fail(state, page, error);
                        host.cancel.store(true, Ordering::Release);
                        Vec::new()
                    }
                }
            };
            for event in events {
                changed = true;
                let session_id = host.session.session_id();
                if let RuntimeEvent::Stopped {
                    ref stack,
                    ref location,
                    ..
                } = event
                {
                    for path in stack
                        .iter()
                        .map(|frame| &frame.path)
                        .chain(std::iter::once(&location.path))
                    {
                        if !host.fingerprints.contains_key(path) {
                            if let Ok(value) = platform::document_fingerprint(path) {
                                host.fingerprints.insert(path.clone(), value);
                            }
                        }
                    }
                }
                let finished =
                    matches!(event, RuntimeEvent::Exited { .. } | RuntimeEvent::Failed(_));
                let stopped = matches!(event, RuntimeEvent::Stopped { .. });
                match &event {
                    RuntimeEvent::Exited { code } => {
                        host.history_result = Some((
                            if *code == 0 {
                                platform::task_history::TaskStatus::Succeeded
                            } else {
                                platform::task_history::TaskStatus::Failed
                            },
                            i18n::tr!("task-exit-code", code = *code),
                        ))
                    }
                    RuntimeEvent::Failed(reason) => {
                        host.history_result =
                            Some((platform::task_history::TaskStatus::Failed, reason.clone()))
                    }
                    _ => {}
                }
                state.with_page_context(page, |state| {
                    let script = state.pages.editor.script_state();
                    if script.session_id != session_id {
                        return;
                    }
                    let (stop_id, kind) = match event {
                        RuntimeEvent::Started => (script.stop_id, Event::Started),
                        RuntimeEvent::Running => (script.stop_id, Event::Continued),
                        RuntimeEvent::Stopped {
                            stop_id,
                            location,
                            variables,
                            stack,
                            breakpoints,
                        } => {
                            let effects =
                                state.pages.editor.script_event(Input::Result(ScriptEvent {
                                    session_id,
                                    stop_id,
                                    kind: Event::Stopped(location),
                                }));
                            state.pages.editor.script_event(Input::Breakpoints {
                                session_id,
                                stop_id,
                                values: breakpoints,
                            });
                            state.pages.editor.script_event(Input::Result(ScriptEvent {
                                session_id,
                                stop_id,
                                kind: Event::Inspected { variables, stack },
                            }));
                            for effect in effects {
                                if let DocumentEffect::Locate(location) = effect {
                                    state.locate_script_source(&location.path, location.line);
                                }
                            }
                            return;
                        }
                        RuntimeEvent::Evaluation {
                            stop_id,
                            input,
                            output,
                        } => (stop_id, Event::Expression(format!("> {input}\n{output}"))),
                        RuntimeEvent::Exited { code } => (script.stop_id, Event::Finished(code)),
                        RuntimeEvent::Failed(reason) => (
                            script.stop_id,
                            Event::Failed(
                                i18n::msg!("script-runtime-error", reason = reason).into(),
                            ),
                        ),
                    };
                    let effects = state.pages.editor.script_event(Input::Result(ScriptEvent {
                        session_id,
                        stop_id,
                        kind,
                    }));
                    for effect in effects {
                        if let DocumentEffect::Error(error) = effect {
                            state.notify_page_alert_with_key(
                                "script.failure",
                                error,
                                ui::NotificationTone::Error,
                            );
                        }
                    }
                });
                if stopped && state.active_page_id() != page {
                    state.notify_modal(
                        i18n::msg!("script-paused-title"),
                        i18n::msg!("script-paused-background"),
                        ui::NotificationTone::Info,
                        vec![
                            ShellNotificationAction::new(
                                "return-script",
                                i18n::msg!("script-return"),
                            )
                            .with_follow_up(ShellCommand::ScriptReturn(page)),
                            ShellNotificationAction::new("close", i18n::msg!("shell-close"))
                                .cancel(),
                        ],
                    );
                }
                if finished {
                    if let Err(error) = host.session.stop() {
                        fail(state, page, error);
                        host.cancel.store(true, Ordering::Release);
                    } else {
                        host.finished = true;
                    }
                }
            }
            state.with_page_context(page, |state| {
                let area = state.script_layout().output_area;
                if area.width > 0 && area.height > 0 {
                    let _ = host
                        .session
                        .terminal()
                        .set_cell_size(cell_size.0, cell_size.1);
                    let _ = host.session.resize(area.width, area.height);
                }
                let offset = state.pages.editor.script.scrolls[ui::ScriptPane::Output.index()];
                let _ = host.session.terminal().set_scrollback(offset);
                if let Some((snapshot, revision)) = host
                    .session
                    .terminal()
                    .ui_snapshot_if_changed(host.revision)
                {
                    host.revision = revision;
                    state.pages.editor.script.set_output(snapshot);
                    changed = true;
                }
            });
            if host.finished {
                let request = host.request;
                let host = self.hosts.remove(&page).unwrap();
                let done = host.done.clone();
                let cancelled = host.cancel.load(Ordering::Acquire);
                let history_result = host.history_result;
                state.with_page_context(page, |state| {
                    state.pages.editor.script.process_running = false;
                    state.pages.editor.script.terminal_clipboard.reset_pointer();
                    state.pages.editor.script.source_view = None;
                    state.pages.editor.script.vim_suspended = false;
                    state.app.dispatch_at(
                        crate::host_state::SessionCommand::Editor(
                            document_engine::EditorCommand::SetExecutionReadOnly(false),
                        ),
                        Instant::now(),
                    );
                });
                match host.session.into_output() {
                    Ok(output) => {
                        let snapshot = output.ui_snapshot();
                        state.with_page_context(page, |state| {
                            state.pages.editor.script.set_output(snapshot);
                        });
                        self.completed
                            .insert(page, CompletedScript { output, view: None });
                    }
                    Err(error) => fail(state, page, error),
                }
                let failure = state
                    .pages
                    .editor
                    .get(page)
                    .and_then(|page| page.script_state().error.clone());
                if let Some(failure) = failure {
                    state.tasks.finish_history(
                        TaskDomain::Script,
                        request,
                        platform::task_history::TaskStatus::Failed,
                        failure.render_current(),
                    );
                } else if cancelled {
                    state.tasks.finish_history(
                        TaskDomain::Script,
                        request,
                        platform::task_history::TaskStatus::Cancelled,
                        i18n::tr!("task-status-cancelled"),
                    );
                } else if let Some((status, result)) = history_result {
                    state
                        .tasks
                        .finish_history(TaskDomain::Script, request, status, result);
                }
                done.store(true, Ordering::Release);
                state.tasks.complete(TaskDomain::Script, request);
                changed = true;
            }
        }
        self.completed
            .retain(|page, _| state.page_screen(*page) == Some(ShellScreen::Editor));
        for (page, completed) in &mut self.completed {
            state.with_page_context(*page, |state| {
                let area = state.script_layout().output_area;
                if area.width == 0 || area.height == 0 {
                    return;
                }
                let offset = state.pages.editor.script.scrolls[ui::ScriptPane::Output.index()];
                let view = (area.width, area.height, offset);
                if completed.view == Some(view) {
                    return;
                }
                let _ = completed.output.resize(area.width, area.height);
                let _ = completed.output.set_scrollback(offset);
                state
                    .pages
                    .editor
                    .script
                    .set_output(completed.output.ui_snapshot());
                completed.view = Some(view);
                changed = true;
            });
        }
        self.sync_focus(state);
        changed
    }

    pub(super) fn observe_window_focus(&mut self, state: &ShellSession, focused: bool) {
        self.window_focused = focused;
        self.sync_focus(state);
    }

    pub(super) fn set_cell_size(&mut self, width: u16, height: u16) {
        self.cell_size = (width.max(1), height.max(1));
    }

    fn sync_focus(&self, state: &ShellSession) {
        let visible = (self.window_focused
            && state.active_screen() == ShellScreen::Editor
            && state.pages.editor.script_enabled()
            && state.pages.editor.script.focus == ui::ScriptPane::Output
            && state.interactive_overlays().is_empty()
            && !state.auto_admin_visible())
        .then(|| state.active_page_id());
        for (page, host) in &self.hosts {
            let _ = host.session.terminal().send_focus(visible == Some(*page));
        }
    }

    pub(super) fn captures_terminal_input(&self, state: &ShellSession) -> bool {
        state.active_screen() == ShellScreen::Editor
            && state.pages.editor.script_enabled()
            && state.pages.editor.script.focus == ui::ScriptPane::Output
            && state.interactive_overlays().is_empty()
            && self.hosts.contains_key(&state.content_page_id())
    }

    pub(super) fn handle_input(&mut self, state: &mut ShellSession, input: &InputEvent) -> bool {
        if state.active_screen() != ShellScreen::Editor
            || !state.pages.editor.script_enabled()
            || !state.interactive_overlays().is_empty()
        {
            return false;
        }
        let Some(output) = state.pages.editor.script.output.clone() else {
            return false;
        };
        let area = state.script_layout().output_area;
        if area.is_empty() {
            return false;
        }
        let output_focused = state.pages.editor.script.focus == ui::ScriptPane::Output;
        if !output_focused
            && !matches!(input, InputEvent::Mouse(mouse) if area.contains(mouse.coordinates().into()))
        {
            return false;
        }
        let pty = self
            .hosts
            .get(&state.content_page_id())
            .map(|host| host.session.terminal());
        let clipboard = &mut state.pages.editor.script.terminal_clipboard;
        if let Some(action) = clipboard.handle_shortcut(input, area, &output, pty.is_some(), false)
        {
            state.perform_terminal_clipboard_action(action, |input| {
                pty.map_or(Ok(()), |pty| input.send(pty))
            });
            return true;
        }
        if let InputEvent::Mouse(mouse) = input {
            let host_pointer = clipboard.captures_pointer(*mouse);
            if host_pointer && clipboard.handle_pointer(*mouse, area, pty.is_some()) {
                state.pages.editor.script.focus = ui::ScriptPane::Output;
                return true;
            }
            if output_focused
                && let Some(pty) = pty
                && pty.send_mouse(mouse, area).unwrap_or(false)
            {
                return true;
            }
            if clipboard.handle_pointer(*mouse, area, pty.is_some()) {
                state.pages.editor.script.focus = ui::ScriptPane::Output;
                return true;
            }
            return false;
        }
        let Some(pty) = pty else { return false };
        match input {
            InputEvent::Key(key)
                if !state.script_host_key(key) && !matches!(key.key, InputKey::F(1 | 8 | 10)) =>
            {
                if key.phase.is_press_like() {
                    state.pages.editor.script.terminal_clipboard.clear();
                }
                let _ = pty.send_key(key);
                true
            }
            InputEvent::Paste(text) => {
                state.pages.editor.script.terminal_clipboard.clear();
                let _ = pty.send_paste(text);
                true
            }
            _ => false,
        }
    }
    pub(super) fn running(&self) -> bool {
        !self.hosts.is_empty()
    }

    pub(super) fn minimum_content_size(&self) -> Option<(u16, u16)> {
        self.hosts
            .values()
            .filter_map(|host| {
                let (columns, rows) = host.session.terminal().reported_minimum_size()?;
                // The Script layout gives output the trailing two fifths (one third when wide).
                Some((
                    columns.saturating_add(1),
                    rows.saturating_add(1).saturating_mul(3).saturating_add(4),
                ))
            })
            .reduce(|left, right| (left.0.max(right.0), left.1.max(right.1)))
    }
    pub(super) fn stop_all(&mut self) {
        for (_, host) in self.hosts.drain() {
            let done = host.done.clone();
            let _ = host.session.into_final_snapshot();
            done.store(true, Ordering::Release);
        }
    }
}

fn fail(state: &mut ShellSession, page: PageInstanceId, error: io::Error) {
    state.with_page_context(page, |state| {
        state.fail_script(i18n::msg!("script-runtime-error", reason = error.to_string()).into())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::{CommandLineCell, CommandLineTerminalSnapshot, KeyModifiers, MouseButton, MouseEvent};

    #[test]
    fn script_output_clipboard_copies_selection_after_the_child_exits() {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (144, 40),
            ShellHomeMode::User,
        );
        state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::Editor]);
        state.pages.editor.set_script_workspace(true);
        let mut hosts = ScriptHosts::new(default_editor_watchdog().unwrap());
        let area = state.script_layout().output_area;
        let mut output = CommandLineTerminalSnapshot::blank(area.width, area.height);
        for (column, symbol) in [(0, "中"), (2, "e\u{301}")] {
            output.set_cell(
                column,
                0,
                CommandLineCell {
                    symbol: symbol.into(),
                    ..Default::default()
                },
            );
        }
        state.pages.editor.script.set_output(output);
        for mouse in [
            MouseEvent::down(area.x, area.y, MouseButton::Left),
            MouseEvent::drag(area.x + 2, area.y, MouseButton::Left),
            MouseEvent::up(area.x + 2, area.y, MouseButton::Left),
        ] {
            assert!(hosts.handle_input(&mut state, &InputEvent::Mouse(mouse)));
        }
        assert!(hosts.handle_input(
            &mut state,
            &InputEvent::Key(KeyInput::with_modifiers(
                InputKey::F(10),
                KeyModifiers::SHIFT
            ))
        ));
        assert!(hosts.handle_input(&mut state, &InputEvent::key(InputKey::Enter)));
        assert_eq!(state.text_clipboard().read().unwrap(), "中e\u{301}");
    }
}
