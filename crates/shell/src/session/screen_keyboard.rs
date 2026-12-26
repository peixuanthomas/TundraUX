//! Live keyboard input stays attached to one job, page or management form.
use super::*;
use crate::previews::screen_keyboard::physical::PhysicalKeyboard;
use ui::{ScreenKeyboardAction as Action, ScreenKeyboardLayout, ScreenKeyboardModifiers};
mod page;

#[derive(Debug, Clone, PartialEq, Eq)]
enum KeyboardOwner {
    AutoAdmin(AutoAdminJob),
    Setup(PageInstanceId),
    CommandLine(PageInstanceId),
    Script(PageInstanceId),
    Management(PageInstanceId, String),
    Page(PageInstanceId, String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct InputKeyboard {
    owner: Option<KeyboardOwner>,
    target: String,
    pub open: bool,
    pub visibility: u16,
    pub(super) motion: ui::PanelMotion,
    pub modifiers: ScreenKeyboardModifiers,
    pub section: ui::ScreenKeyboardSection,
    pub physical: PhysicalKeyboard,
    pub pressed: Option<(ui::components::ButtonRegion, Instant)>,
}

impl ShellSession {
    /// Advance once per rendered frame. Input uses the last painted geometry.
    pub(super) fn advance_input_keyboard(&mut self, frame: ui::MotionFrame) -> bool {
        let target = if self.input_keyboard_open() { 1_000 } else { 0 };
        let frame = self.interaction_motion_frame(frame);
        let phases = ui::MotionPhases::from_millis(self.animation_timings().page);
        let (moved, animating) = self.screen_keyboard.advance(target, frame, phases);
        if moved {
            self.cancel_auto_admin_pointer();
            self.cancel_management_pointer_gesture();
            if !self.shell_chrome_visible() {
                self.interaction.button_capture = None;
                self.cancel_touch_pages_pointer();
            }
        }
        self.resize_auto_admin();
        animating
    }

    pub(super) fn input_keyboard_poll_timeout(&self, now: Instant, maximum: Duration) -> Duration {
        [
            self.screen_keyboard.physical.next_expiration(),
            self.screen_keyboard
                .pressed
                .as_ref()
                .map(|(_, at)| *at + Duration::from_millis(501)),
        ]
        .into_iter()
        .flatten()
        .map(|at| at.saturating_duration_since(now))
        .min()
        .unwrap_or(maximum)
        .min(maximum)
    }

    pub(super) fn poll_input_keyboard(&mut self, now: Instant) -> bool {
        let mut changed = self.sync_input_keyboard();
        changed |= self.screen_keyboard.physical.expire(now);
        if self
            .screen_keyboard
            .pressed
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) > Duration::from_millis(500))
        {
            self.screen_keyboard.pressed = None;
            changed = true;
        }
        changed
    }
    fn input_keyboard_owner(&self) -> Option<KeyboardOwner> {
        let owner = if self.auto_admin_visible() {
            self.auto_admin_keyboard_job().map(KeyboardOwner::AutoAdmin)
        } else if self.active_screen() == ShellScreen::FirstRunSetup
            && !self.managed_surface()
            && self.interactive_overlays().is_empty()
        {
            Some(KeyboardOwner::Setup(self.active_page_id()))
        } else if self.active_screen() == ShellScreen::Editor
            && self.pages.editor.script_enabled()
            && self.interactive_overlays().is_empty()
        {
            Some(KeyboardOwner::Script(self.active_page_id()))
        } else if self.active_screen() == ShellScreen::CommandLine
            && self.interactive_overlays().is_empty()
        {
            Some(KeyboardOwner::CommandLine(self.active_page_id()))
        } else if self.interactive_overlays().iter().all(|overlay| {
            overlay.component()
                == Some(if self.config_editor_form_visible() {
                    ShellComponent::Editor
                } else {
                    ShellComponent::Management
                })
        }) {
            self.management_keyboard_identity()
                .map(|identity| KeyboardOwner::Management(self.active_page_id(), identity))
        } else {
            None
        };
        owner.or_else(|| {
            self.page_keyboard_identity()
                .map(|id| KeyboardOwner::Page(self.active_page_id(), id))
        })
    }

    pub(super) fn sync_input_keyboard(&mut self) -> bool {
        let owner = self.input_keyboard_owner();
        let target = self.page_keyboard_target();
        if self.screen_keyboard.owner == owner {
            if self.screen_keyboard.target == target {
                return false;
            }
            self.screen_keyboard.target = target;
            self.screen_keyboard.pressed = None;
            self.screen_keyboard.physical.clear();
            return true;
        }
        let was_open = self.screen_keyboard.visibility > 0;
        self.screen_keyboard = InputKeyboard {
            owner,
            target,
            ..Default::default()
        };
        self.screen_keyboard.physical.reports_release = cfg!(windows);
        self.cancel_auto_admin_pointer();
        self.cancel_management_pointer_gesture();
        if was_open {
            self.resize_auto_admin();
        }
        true
    }

    pub(super) fn input_keyboard_open(&self) -> bool {
        self.screen_keyboard.open
            && self.screen_keyboard.owner == self.input_keyboard_owner()
            && self.screen_keyboard.owner.is_some()
    }

    pub(super) fn input_keyboard_layout(&self) -> ScreenKeyboardLayout {
        let visibility = self.input_keyboard_visibility();
        ui::screen_keyboard_input_layout_with_visibility(
            self.input_keyboard_bounds(visibility),
            self.input_keyboard_open(),
            visibility,
            self.auto_admin_visible(),
            self.screen_keyboard.section,
        )
    }

    fn input_keyboard_bounds(&self, visibility: u16) -> Rect {
        let mut bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        if !self.shell_chrome_visible() {
            return bounds;
        }
        if let ui::ShellLayout::Full { bottom, .. } = ui::compute_shell_layout(bounds) {
            // AppHost sends only the content rows to Shell.
            let slide = if self.window_owner.is_view() {
                0
            } else {
                (u32::from(bottom.height) * u32::from(visibility)).div_ceil(1_000) as u16
            };
            bounds.height = bottom.y + slide;
        }
        bounds
    }

    fn input_keyboard_visibility(&self) -> u16 {
        if self.screen_keyboard.owner == self.input_keyboard_owner() {
            self.screen_keyboard.visibility
        } else {
            0
        }
    }

    pub(super) fn auto_admin_available_area(&self) -> Rect {
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let visible = self.auto_admin_visible();
        let mut main = self
            .shell_frame_layout(bounds, None, &ui::RenderContext::default())
            .with_keyboard_launcher(visible && self.auto_admin_keyboard_job().is_some())
            .main;
        if visible {
            let bottom = self.input_keyboard_layout().keyboard.y.min(
                self.keyboard_launcher_area()
                    .filter(|area| area.y >= main.y)
                    .map_or(bounds.bottom(), |area| area.y),
            );
            main.height = main.height.min(bottom.saturating_sub(main.y));
        }
        main
    }

    pub(super) fn command_line_input_area(&self) -> Option<Rect> {
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let layout = self.input_keyboard_content_layout(self.shell_frame_layout(
            bounds,
            None,
            &ui::RenderContext::default(),
        ));
        ui::command_line_terminal_area_in(&layout)
    }

    pub(super) fn input_keyboard_content_layout(
        &self,
        layout: ui::ShellFrameLayout,
    ) -> ui::ShellFrameLayout {
        let owner = self.input_keyboard_owner();
        let layout = layout.with_keyboard_launcher(owner.is_some());
        let visibility = self.input_keyboard_visibility();
        if visibility == 0 {
            return layout;
        }
        if matches!(
            owner,
            Some(
                KeyboardOwner::Setup(_)
                    | KeyboardOwner::CommandLine(_)
                    | KeyboardOwner::Script(_)
                    | KeyboardOwner::Management(..)
                    | KeyboardOwner::Page(..)
            )
        ) {
            layout.with_input_keyboard(self.input_keyboard_layout().keyboard, visibility)
        } else {
            layout
        }
    }

    pub(super) fn keyboard_launcher_area(&self) -> Option<Rect> {
        if self.input_keyboard_owner().is_none() {
            return None;
        }
        if let Some(button) = self
            .input_keyboard_layout()
            .buttons
            .iter()
            .find(|button| button.action == ui::ScreenKeyboardAction::ToggleKeyboard)
        {
            return Some(button.area);
        }
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let visibility = self.input_keyboard_visibility();
        if visibility == 0 || !self.shell_chrome_visible() {
            if let Some(area) = self
                .frame_layout
                .filter(|layout| {
                    layout.bounds == bounds && layout.has_chrome() == self.shell_chrome_visible()
                })
                .and_then(|layout| layout.keyboard_launcher)
            {
                return Some(area);
            }
            return self
                .shell_frame_layout(
                    bounds,
                    self.status_time_button_label().as_deref(),
                    &ui::RenderContext::default(),
                )
                .with_keyboard_launcher(true)
                .keyboard_launcher;
        }
        Some(ui::screen_keyboard_launcher_area(
            self.input_keyboard_bounds(visibility),
        ))
    }

    pub(super) fn toggle_input_keyboard(&mut self) {
        self.sync_input_keyboard();
        if self.screen_keyboard.owner.is_none() {
            return;
        }
        let opening = !self.screen_keyboard.open;
        if opening
            && matches!(
                self.screen_keyboard.owner,
                Some(KeyboardOwner::Management(..))
            )
        {
            self.focus_management_keyboard_input();
            self.sync_input_keyboard();
        }
        if opening && matches!(self.screen_keyboard.owner, Some(KeyboardOwner::Page(..))) {
            self.focus_page_keyboard_input();
            self.sync_input_keyboard();
        }
        self.screen_keyboard.open = opening;
        self.screen_keyboard.modifiers = Default::default();
        self.screen_keyboard.physical.clear();
        self.screen_keyboard.pressed = None;
        self.interaction.button_capture = None;
        self.cancel_auto_admin_pointer();
        self.cancel_management_pointer_gesture();
        self.resize_auto_admin();
    }

    /// Returns a real key/paste event, or consumes a keyboard panel click.
    pub(super) fn route_screen_keyboard_input(
        &mut self,
        input: InputEvent,
        at: Instant,
    ) -> Option<InputEvent> {
        self.sync_input_keyboard();
        let layout = self.input_keyboard_layout();
        let launcher = self.keyboard_launcher_area();
        let clipboard = self.text_clipboard();
        let panel = self
            .screen_keyboard
            .route(&input, at, &layout, launcher, &clipboard);
        let Some(panel) = panel else {
            return Some(input);
        };
        self.update_button_input_mode(&input);
        // Crossing into the panel cannot finish a press started in the AA/page.
        self.cancel_auto_admin_pointer();
        self.cancel_management_pointer_gesture();
        self.interaction.button_capture = None;
        match panel {
            PanelInput::Consumed => {}
            PanelInput::Toggle => self.toggle_input_keyboard(),
            PanelInput::Status(message) => self.notify_status(message),
            PanelInput::Event(event) if self.auto_admin_visible() => {
                self.send_auto_admin_keyboard_input(&event)
            }
            PanelInput::Event(event) => return Some(event),
        }
        None
    }
}

pub(super) enum PanelInput {
    Consumed,
    Toggle,
    Status(i18n::LocalizedMessage),
    Event(InputEvent),
}

impl InputKeyboard {
    pub(super) fn advance(
        &mut self,
        target: u16,
        frame: ui::MotionFrame,
        phases: ui::MotionPhases,
    ) -> (bool, bool) {
        let animating = self.motion.update_with_phases(target, frame, phases);
        let visibility = self.motion.value();
        let moved = self.visibility != visibility;
        if moved {
            // A moving key must not finish a press at its former position.
            self.pressed = None;
        }
        self.visibility = visibility;
        (moved, animating)
    }

    pub(super) fn route(
        &mut self,
        input: &InputEvent,
        at: Instant,
        layout: &ScreenKeyboardLayout,
        launcher: Option<Rect>,
        clipboard: &dyn TextClipboard,
    ) -> Option<PanelInput> {
        if matches!(input, InputEvent::Key(_) | InputEvent::Paste(_)) {
            self.pressed = None;
        }
        if matches!(input, InputEvent::Resize { .. } | InputEvent::FocusLost) {
            self.pressed = None;
            self.physical.clear();
        }
        let InputEvent::Mouse(mouse) = &input else {
            return None;
        };
        let point = ratatui::layout::Position::from(mouse.coordinates());
        let key = layout
            .buttons
            .iter()
            .find(|button| button.area.contains(point));
        let launcher = launcher.filter(|area| area.contains(point));
        let region = key.map(|button| button.region()).or_else(|| {
            launcher.map(|area| ui::components::ButtonRegion {
                id: "input.keyboard".into(),
                area,
                disabled: false,
            })
        });
        if region.is_none()
            && !layout.keyboard.contains(point)
            && (layout.usable || !layout.hint.contains(point))
            && self.pressed.is_none()
        {
            return None;
        }
        let activated = match mouse.kind {
            ui::MouseEventKind::Down(ui::MouseButton::Left) => {
                self.pressed = region.clone().map(|region| (region, at));
                false
            }
            ui::MouseEventKind::Up(ui::MouseButton::Left) => {
                self.pressed.take().is_some_and(|(pressed, start)| {
                    Some(&pressed) == region.as_ref()
                        && at.saturating_duration_since(start) <= Duration::from_millis(500)
                })
            }
            ui::MouseEventKind::Click(ui::MouseButton::Left) => true,
            // Terminals report even a small held movement as Drag. Keep the
            // press while it stays on this key; leaving it cancels permanently.
            ui::MouseEventKind::Drag(ui::MouseButton::Left) | ui::MouseEventKind::Move => {
                if self
                    .pressed
                    .as_ref()
                    .is_some_and(|(pressed, _)| Some(pressed) != region.as_ref())
                {
                    self.pressed = None;
                }
                false
            }
            ui::MouseEventKind::Scroll(_)
            | ui::MouseEventKind::Down(_)
            | ui::MouseEventKind::Drag(_) => {
                self.pressed = None;
                false
            }
            _ => false,
        };
        if !activated {
            return Some(PanelInput::Consumed);
        }
        self.pressed = None;
        if launcher.is_some() {
            return Some(PanelInput::Toggle);
        }
        let Some(action) = key.map(|key| key.action) else {
            return Some(PanelInput::Consumed);
        };
        let modifiers = &mut self.modifiers;
        match action {
            Action::ToggleKeyboard => {
                return Some(PanelInput::Toggle);
            }
            Action::Letters | Action::Functions => {
                self.section = if action == Action::Letters {
                    ui::ScreenKeyboardSection::Letters
                } else {
                    ui::ScreenKeyboardSection::Functions
                };
                return Some(PanelInput::Consumed);
            }
            Action::Shift | Action::RightShift => modifiers.shift = !modifiers.shift,
            Action::CapsLock => modifiers.caps_lock = !modifiers.caps_lock,
            Action::LeftCtrl => modifiers.left_ctrl = !modifiers.left_ctrl,
            Action::RightCtrl => modifiers.right_ctrl = !modifiers.right_ctrl,
            Action::Alt | Action::RightAlt => modifiers.alt = !modifiers.alt,
            Action::Paste => {
                return Some(match clipboard.read() {
                    Ok(text) if text.is_empty() => {
                        PanelInput::Status(i18n::msg!("screen-keyboard-clipboard-empty"))
                    }
                    Ok(text) => PanelInput::Event(InputEvent::Paste(text)),
                    Err(error) => PanelInput::Status(i18n::msg!(
                        "screen-keyboard-clipboard-error",
                        error = error.to_string()
                    )),
                });
            }
            _ => {
                if let Some(key) = keyboard_key(action, *modifiers) {
                    return Some(PanelInput::Event(InputEvent::Key(key)));
                }
            }
        }
        Some(PanelInput::Consumed)
    }
}

fn keyboard_key(action: Action, modifiers: ScreenKeyboardModifiers) -> Option<KeyInput> {
    let key = match action {
        Action::Escape => InputKey::Escape,
        Action::Tab if modifiers.shift => InputKey::BackTab,
        Action::Tab => InputKey::Tab,
        Action::Backspace => InputKey::Backspace,
        Action::Enter => InputKey::Enter,
        Action::Space => InputKey::Char(' '),
        Action::Function(number) => InputKey::F(number),
        Action::Insert => InputKey::Insert,
        Action::Delete => InputKey::Delete,
        Action::Home => InputKey::Home,
        Action::End => InputKey::End,
        Action::PageUp => InputKey::PageUp,
        Action::PageDown => InputKey::PageDown,
        Action::Up => InputKey::Up,
        Action::Down => InputKey::Down,
        Action::Left => InputKey::Left,
        Action::Right => InputKey::Right,
        Action::Letter(_) | Action::Character(_) => InputKey::Char(action.character(modifiers)?),
        _ => return None,
    };
    Some(KeyInput::with_modifiers(
        key,
        ui::KeyModifiers::new(
            modifiers.left_ctrl || modifiers.right_ctrl,
            modifiers.alt,
            modifiers.shift,
        ),
    ))
}

#[cfg(test)]
#[path = "../../tests/unit/session/screen_keyboard.rs"]
mod tests;
