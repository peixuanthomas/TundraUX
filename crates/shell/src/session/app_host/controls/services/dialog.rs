use super::{Operation, Services};
use auto_admin::{AutoAdminJob, JobPhase};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use storage::AutoAdminPolicy;
use ui::{
    AutoAdminStopState, AutoAdminViewModel, InputEvent, InputPhase, Key, KeyEvent, MouseButton,
    MouseEvent, MouseEventKind, RenderContext, ScrollDirection, components::ScrollbarOrientation,
};
use workspace_protocol::BackAction;

const ACTION_KEY_QUIET_TIME: Duration = Duration::from_millis(750);

struct ButtonPress {
    index: usize,
    area: Rect,
    phase: u8,
    time: Instant,
}

#[derive(Default)]
pub(super) struct Dialog {
    pub(super) visible: bool,
    approve: bool,
    focus: Option<usize>,
    scroll: u16,
    key_guard: Option<(Key, Instant)>,
    pointer: Option<(u16, u16)>,
    mouse_mode: bool,
    press: Option<ButtonPress>,
    scrollbar: Option<(u16, u8)>,
    terminal_area: Cell<Option<Rect>>,
}

impl Dialog {
    pub(super) fn invalidate_terminal_area(&self) {
        self.terminal_area.set(None);
    }

    pub(super) fn show_stop_warning(&mut self) {
        self.visible = true;
        self.focus = Some(0);
        self.scroll = 0;
        self.press = None;
        self.scrollbar = None;
    }

    pub(super) fn reset_result_focus(&mut self) {
        self.focus = None;
        self.press = None;
        self.scrollbar = None;
    }

    fn repeat(&mut self, key: &KeyEvent, now: Instant) -> bool {
        let Some((action, last_seen)) = &mut self.key_guard else {
            return false;
        };
        if key.key != *action {
            if key.phase.is_press_like() {
                self.key_guard = None;
            }
            return false;
        }
        if key.phase == InputPhase::Release {
            self.key_guard = None;
            return true;
        }
        if key.phase == InputPhase::Repeat
            || now.saturating_duration_since(*last_seen) < ACTION_KEY_QUIET_TIME
        {
            *last_seen = now;
            return true;
        }
        self.key_guard = None;
        false
    }

    fn scroll(&mut self, job: &AutoAdminJob, up: bool, rows: u16) {
        if job.phase() == JobPhase::Waiting || job.stop_warning() {
            self.scroll = if up {
                self.scroll.saturating_sub(rows)
            } else {
                self.scroll.saturating_add(rows)
            };
        } else {
            job.scroll_terminal(up, usize::from(rows));
        }
    }
}

impl Services {
    pub(in crate::session::app_host::controls) fn visible(&self) -> bool {
        self.dialog.visible
    }

    pub(in crate::session::app_host::controls) fn awaiting_approval(&self) -> bool {
        self.operation
            .as_ref()
            .is_some_and(|operation| operation.job.phase() == JobPhase::Waiting)
    }

    pub(in crate::session::app_host::controls) fn accepts_keyboard(&self) -> bool {
        self.visible()
            && self
                .operation
                .as_ref()
                .is_some_and(|operation| operation.job.accepts_input())
    }

    pub(in crate::session::app_host::controls) fn back_action(&self) -> Option<BackAction> {
        let job = &self.operation.as_ref()?.job;
        (self.visible()
            && (job.phase() != JobPhase::Running
                || self.dialog.focus.is_some()
                || job.stop_warning()))
        .then_some(BackAction::Cancel)
    }

    pub(super) fn show_dialog(&mut self) {
        if !self.stopping {
            self.dialog.visible = true;
            self.cancel_pointer();
            self.redraw = true;
        }
    }

    pub(super) fn hide_dialog(&mut self) {
        self.redraw |= self.visible();
        self.dialog.visible = false;
        self.cancel_pointer();
    }

    pub(in crate::session::app_host::controls) fn cancel_pointer(&mut self) {
        self.dialog.press = None;
        self.dialog.scrollbar = None;
        self.dialog.pointer = None;
    }

    pub(in crate::session::app_host::controls) fn guard_opening_key(
        &mut self,
        key: &KeyEvent,
        now: Instant,
    ) {
        self.dialog.key_guard = Some((key.key.clone(), now));
    }

    fn model(&self, operation: &Operation) -> AutoAdminViewModel {
        let mut model =
            operation
                .job
                .view_model(self.dialog.approve, self.dialog.focus, self.dialog.scroll);
        model.description = operation.description();
        model.can_stop = operation.job.phase() == JobPhase::Running;
        if model.confirming && operation.policy == AutoAdminPolicy::Automatic {
            model.status = i18n::tr!("sdk-operation-confirm-question");
        }
        model.add_to_launcher = model.finished && self.launcher_available && operation.can_launch();
        model
    }

    pub(in crate::session::app_host::controls) fn render(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        context: &RenderContext,
    ) {
        if let Some(operation) = self.operation.as_ref().filter(|_| self.visible()) {
            let mut model = self.model(operation);
            if model.confirming || model.stop == AutoAdminStopState::Warning {
                model.scroll = model.scroll.min(ui::auto_admin_max_scroll_in(area, &model));
            }
            let target_confirmation =
                model.confirming && operation.policy == AutoAdminPolicy::Automatic;
            let mut context = context.clone();
            if let Some(buttons) = &mut context.buttons {
                buttons.keyboard_focus_visible = !self.dialog.mouse_mode;
                buttons.set_surface_hover_position(self.dialog.pointer);
                buttons.pressed = self
                    .dialog
                    .press
                    .as_ref()
                    .filter(|press| press.phase == operation.job.interaction_phase())
                    .and_then(|press| {
                        ui::auto_admin_button_region(area, &model, target_confirmation, press.index)
                            .filter(|region| region.area == press.area)
                    });
            }
            ui::dim_modal_backdrop(frame.buffer_mut(), area, &context);
            if target_confirmation {
                ui::render_auto_admin_target_confirmation(frame, area, &model, &context);
            } else {
                ui::render_auto_admin_in(frame, area, area, &model, &context);
            }
        }
    }

    pub(in crate::session::app_host::controls) fn resize(&self, area: Rect) {
        if let Some(operation) = self
            .operation
            .as_ref()
            .filter(|operation| operation.job.running())
            && self.dialog.terminal_area.replace(Some(area)) != Some(area)
        {
            let mut model = self.model(operation);
            // The running PTY must keep its size while compact dialogs are open.
            model.confirming = false;
            model.finished = false;
            model.can_stop = true;
            model.stop = AutoAdminStopState::None;
            operation
                .job
                .resize(ui::auto_admin_layout_in(area, &model).terminal);
        }
    }

    pub(in crate::session::app_host::controls) fn handle_keyboard(&mut self, input: &InputEvent) {
        if !self.accepts_keyboard() {
            return;
        }
        let job = &self.operation.as_ref().unwrap().job;
        self.dialog.focus = None;
        self.dialog.key_guard = None;
        match input {
            InputEvent::Key(key) => {
                job.key(key);
            }
            InputEvent::Paste(text) => job.paste(text),
            _ => return,
        }
        self.redraw = true;
    }

    pub(in crate::session::app_host::controls) fn handle_event(
        &mut self,
        input: &InputEvent,
        area: Rect,
        now: Instant,
    ) -> bool {
        if let InputEvent::Key(key) = input
            && self.dialog.repeat(key, now)
        {
            return true;
        }
        if let InputEvent::Key(key) = input
            && key.key == Key::F(12)
            && key.phase == InputPhase::Press
            && self.operation.is_some()
            && !self.visible()
            && !self.stopping
        {
            self.show_dialog();
            self.guard_opening_key(key, now);
            return true;
        }
        let Some(operation) = self.operation.as_ref().filter(|_| self.visible()) else {
            return false;
        };
        let job = operation.job.clone();
        match input {
            InputEvent::Tick | InputEvent::Shutdown => return false,
            InputEvent::Resize { .. } => {
                self.cancel_pointer();
                return false;
            }
            InputEvent::FocusLost => self.cancel_pointer(),
            InputEvent::FocusGained => {}
            InputEvent::Key(key) => {
                self.cancel_pointer();
                self.dialog.mouse_mode = false;
                self.handle_dialog_key(&job, key, now);
            }
            InputEvent::Paste(text) if self.dialog.focus.is_none() => {
                self.cancel_pointer();
                self.dialog.key_guard = None;
                job.paste(text);
            }
            InputEvent::Paste(_) => {}
            InputEvent::Mouse(mouse) => {
                self.handle_dialog_mouse(&job, mouse, area, now);
                self.dialog.pointer = Some(mouse.coordinates());
                self.dialog.mouse_mode = true;
            }
        }
        if job.phase() == JobPhase::Waiting || job.stop_warning() {
            let model = self.model(self.operation.as_ref().unwrap());
            self.dialog.scroll = self
                .dialog
                .scroll
                .min(ui::auto_admin_max_scroll_in(area, &model));
        }
        self.redraw = true;
        true
    }

    fn handle_dialog_key(&mut self, job: &AutoAdminJob, key: &KeyEvent, now: Instant) {
        if !key.phase.is_press_like() {
            return;
        }
        if matches!(key.key, Key::PageUp | Key::PageDown)
            && (key.modifiers.shift || job.phase() != JobPhase::Running || job.stop_warning())
        {
            self.dialog.scroll(job, key.key == Key::PageUp, 8);
            return;
        }
        let selected = self.dialog.focus.unwrap_or(0);
        let navigate = matches!(key.key, Key::Tab | Key::BackTab | Key::Left | Key::Right);
        let accept = matches!(key.key, Key::Enter | Key::Space);
        let back = matches!(key.key, Key::Escape | Key::F(12));
        let pressed = key.phase == InputPhase::Press;
        let button = if job.phase() == JobPhase::Waiting && pressed {
            if navigate {
                self.dialog.approve = !self.dialog.approve;
            } else if matches!(key.key, Key::Up | Key::Down) {
                self.dialog.scroll(job, key.key == Key::Up, 3);
            }
            (accept || back).then_some(usize::from(back || !self.dialog.approve))
        } else if job.stop_warning() && pressed {
            if (navigate || matches!(key.key, Key::Up | Key::Down)) && job.can_kill() {
                self.dialog.focus = Some(1 - selected.min(1));
            }
            (accept || back).then_some(if back { 0 } else { selected })
        } else if matches!(job.phase(), JobPhase::Denied | JobPhase::Finished) && pressed {
            if navigate
                && self.launcher_available
                && self.operation.as_ref().is_some_and(Operation::can_launch)
            {
                self.dialog.focus = Some(1 - selected.min(1));
            }
            (accept || back).then_some(if back { 0 } else { selected })
        } else if job.accepts_input() {
            if key.key == Key::F(6) && pressed {
                self.dialog.focus = self.dialog.focus.is_none().then_some(1);
                self.guard_opening_key(key, now);
                None
            } else if self.dialog.focus.is_some() {
                if key.key == Key::Escape && pressed {
                    self.dialog.focus = None;
                    self.guard_opening_key(key, now);
                }
                (accept && pressed).then_some(1)
            } else {
                if job.key(key) {
                    self.guard_opening_key(key, now);
                }
                None
            }
        } else {
            None
        };
        if let Some(index) = button {
            self.activate_dialog_button(job, index);
            self.guard_opening_key(key, now);
        }
    }

    fn handle_dialog_mouse(
        &mut self,
        job: &AutoAdminJob,
        mouse: &MouseEvent,
        area: Rect,
        now: Instant,
    ) {
        let model = self.model(self.operation.as_ref().unwrap());
        let layout = ui::auto_admin_layout_in(area, &model);
        let phase = job.interaction_phase();
        if let Some(bar) = layout.terminal_scrollbar {
            let orientation = ScrollbarOrientation::VerticalRight;
            let grab = match mouse.kind {
                MouseEventKind::Down(MouseButton::Left)
                    if orientation.hit_test(bar.track, mouse.coordinates()) =>
                {
                    self.cancel_pointer();
                    let grab = orientation
                        .hit_test(bar.thumb, mouse.coordinates())
                        .then(|| mouse.row().saturating_sub(bar.thumb.y))
                        .unwrap_or(0);
                    self.dialog.scrollbar = Some((grab, phase));
                    Some(grab)
                }
                MouseEventKind::Drag(MouseButton::Left) => self
                    .dialog
                    .scrollbar
                    .filter(|(_, captured)| *captured == phase)
                    .map(|(grab, _)| grab),
                _ => None,
            };
            if let Some(grab) = grab {
                let start = crate::session::ui_state::scrollbar_window_start(
                    mouse.row(),
                    grab,
                    bar.track.y,
                    bar.track.height,
                    bar.thumb.height,
                    model.terminal.scrollback_rows,
                    0,
                );
                let target = model.terminal.scrollback_rows.saturating_sub(start);
                let current = model.terminal.scrollback_offset;
                job.scroll_terminal(target > current, target.abs_diff(current));
                return;
            }
        }
        let point = Position::from(mouse.coordinates());
        let hit = layout
            .buttons
            .iter()
            .position(|button| button.contains(point));
        let activated = match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.cancel_pointer();
                self.dialog.focus = None;
                if model.input.is_some() && layout.input.contains(point) {
                    job.click_input(mouse.coordinates(), layout.input);
                }
                if let Some(index) = hit {
                    self.dialog.press = Some(ButtonPress {
                        index,
                        area: layout.buttons[index],
                        phase,
                        time: now,
                    });
                }
                None
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.dialog.scrollbar = None;
                let press = self.dialog.press.take();
                hit.filter(|&index| {
                    press.is_some_and(|press| {
                        press.index == index
                            && press.area == layout.buttons[index]
                            && press.phase == phase
                            && now.saturating_duration_since(press.time)
                                <= Duration::from_millis(500)
                    })
                })
            }
            MouseEventKind::Click(MouseButton::Left) => hit,
            MouseEventKind::Scroll(direction) => {
                self.cancel_pointer();
                if matches!(direction, ScrollDirection::Up | ScrollDirection::Down) {
                    self.dialog.scroll(job, direction == ScrollDirection::Up, 3);
                }
                None
            }
            MouseEventKind::Drag(_) | MouseEventKind::Down(_) | MouseEventKind::Up(_) => {
                self.cancel_pointer();
                None
            }
            _ => None,
        };
        if let Some(index) = activated {
            self.activate_dialog_button(job, index);
        }
    }

    fn activate_dialog_button(&mut self, job: &AutoAdminJob, index: usize) {
        self.cancel_pointer();
        self.dialog.focus = None;
        if job.stop_warning() {
            if index == 0 {
                job.continue_waiting();
            } else if index == 1 && job.can_kill() {
                job.request_stop(true);
            }
            return;
        }
        match job.phase() {
            JobPhase::Waiting => {
                job.decide(index == 0);
                if index != 0 {
                    self.hide_dialog();
                }
            }
            JobPhase::Running if index == 1 => {
                if let Some(operation) = &self.operation {
                    operation.cancel();
                }
            }
            JobPhase::Denied | JobPhase::Finished => {
                self.launcher_requested = index == 1
                    && self.launcher_available
                    && self.operation.as_ref().is_some_and(Operation::can_launch);
                self.hide_dialog();
            }
            _ => {}
        }
    }
}
