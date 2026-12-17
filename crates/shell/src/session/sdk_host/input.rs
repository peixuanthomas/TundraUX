use super::*;
use crate::session::screen_keyboard::PanelInput;
use crate::session::text_clipboard::SessionTextClipboard;

impl SdkHost {
    pub(super) fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.size.width, self.size.height)
    }

    pub(super) fn keyboard_layout(&self) -> ui::ScreenKeyboardLayout {
        ui::screen_keyboard_input_layout_with_visibility(
            self.bounds(),
            self.keyboard.open,
            self.keyboard.visibility,
            self.content.dialog_visible(),
            self.keyboard.section,
        )
    }

    pub(super) fn area(&self) -> Rect {
        let mut area = self.bounds();
        if self.keyboard.visibility != 0 {
            let layout = self.keyboard_layout();
            if layout.usable {
                area.height = layout.keyboard.y;
            }
        }
        area
    }

    pub(super) fn accepts_keyboard(&self) -> bool {
        self.window.close_status == WindowClose::Idle
            && match &self.content {
                Content::List(list) if list.services.visible() => list.services.accepts_keyboard(),
                Content::List(list) => list.view.accepts_text_input(),
                Content::Player(_) => false,
            }
    }

    pub(super) fn sync_keyboard(&mut self) {
        if self.keyboard.open && !self.accepts_keyboard() {
            self.toggle_keyboard();
        }
    }

    fn toggle_keyboard(&mut self) {
        if self.keyboard.open || self.accepts_keyboard() {
            self.cancel_pointer();
            self.keyboard.open = !self.keyboard.open;
            self.keyboard.modifiers = Default::default();
            self.keyboard.physical.clear();
            if let Content::List(list) = &self.content {
                list.services.resize(self.area());
            }
            self.redraw = true;
        }
    }

    pub(super) fn back_action(&self) -> Option<BackAction> {
        if self.close_dialog.is_some() || self.keyboard.open {
            Some(BackAction::Cancel)
        } else {
            match &self.content {
                Content::List(list) if list.services.visible() => list.services.back_action(),
                Content::List(list) => list.view.can_go_back().then_some(BackAction::Cancel),
                Content::Player(player) => player.view.can_go_back().then_some(BackAction::Cancel),
            }
        }
    }

    pub(super) fn cancel_pointer(&mut self) {
        match &mut self.content {
            Content::List(list) => {
                list.view.cancel_pointer();
                list.services.cancel_pointer();
            }
            Content::Player(player) => player.view.cancel_pointer(),
        }
        self.keyboard.pressed = None;
        if let Some(form) = &mut self.close_dialog {
            form.interaction.cancel_pointer();
        }
        self.redraw = true;
    }

    pub(super) fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
        self.cancel_pointer();
        let event = if focused {
            InputEvent::FocusGained
        } else {
            InputEvent::FocusLost
        };
        let area = self.area();
        match &mut self.content {
            Content::List(list) => {
                list.view.handle_event(&list.app.page(), event, area);
            }
            Content::Player(player) => {
                player.view.handle_event(&player.app.page(), event, area);
            }
        }
    }

    pub(super) fn close_form() -> FormDialog {
        let mut form = FormDialog::new(
            WINDOW_CLOSE_TASK_KEY,
            i18n::tr!("workspace-close-task-title"),
            Vec::new(),
        );
        form.message = i18n::tr!("workspace-close-task-message");
        form.submit_label = Some(i18n::tr!("workspace-close-task-confirm"));
        form.cancel_label = Some(i18n::tr!("shell-cancel"));
        form.selected = 1;
        form
    }

    fn cancel_close(&mut self) {
        self.close_dialog = None;
        self.window.close_status = WindowClose::Idle;
        self.window.output.push_back(AppToShell::CloseCancelled);
        self.cancel_pointer();
    }

    fn request_close(&mut self) {
        if self.window.close_status != WindowClose::Idle {
            return;
        }
        self.window.output.push_back(AppToShell::CloseDeferred);
        let close = match &mut self.content {
            Content::List(list) => list.app.request_close(),
            Content::Player(player) => player.app.request_close(),
        };
        match close {
            Close::Cancel => self.cancel_close(),
            Close::Allow if !self.content.running() => self.stop(),
            _ => {
                self.cancel_pointer();
                self.window.close_status = WindowClose::Checking;
                self.close_dialog = Some(Self::close_form());
                self.sync_keyboard();
            }
        }
    }

    fn dispatch(&mut self, input: InputEvent, now: Instant) -> io::Result<()> {
        self.redraw = true;
        let area = self.area();
        if let Some(form) = &mut self.close_dialog {
            if matches!(&input, InputEvent::Key(key) if key.phase != ui::InputPhase::Press) {
                return Ok(());
            }
            match form.handle_event(input, area) {
                FormEvent::Action(FormAction::Submit) => self.stop(),
                FormEvent::Action(FormAction::Cancel) => self.cancel_close(),
                _ => {}
            }
            return Ok(());
        }
        if self.window.close_status != WindowClose::Idle {
            return Ok(());
        }
        let keyboard = self.keyboard.open.then(|| self.keyboard_layout());
        let list = match &mut self.content {
            Content::Player(player) => {
                if let Some(event) = player.view.handle_event(&player.app.page(), input, area) {
                    player.update(event, &mut self.window, &mut self.notifications)?;
                }
                return Ok(());
            }
            Content::List(list) => list,
        };
        let mut event = input;
        if let Some(layout) = keyboard {
            if matches!(&event, InputEvent::Key(key) if key.key == InputKey::Escape && key.is_press_like())
            {
                self.toggle_keyboard();
                return Ok(());
            }
            if let Some(panel) = self.keyboard.route(
                &event,
                now,
                &layout,
                None,
                &SessionTextClipboard::authenticated(&self.auth),
            ) {
                list.services.cancel_pointer();
                list.view.cancel_pointer();
                match panel {
                    PanelInput::Consumed => return Ok(()),
                    PanelInput::Toggle => {
                        self.toggle_keyboard();
                        return Ok(());
                    }
                    PanelInput::Status(message) => {
                        self.notifications.notify_status(message);
                        return Ok(());
                    }
                    PanelInput::Event(key) if list.services.visible() => {
                        list.services.handle_keyboard(&key);
                        return Ok(());
                    }
                    PanelInput::Event(key) => event = key,
                }
            }
        }
        if list.services.handle_event(&event, area, now) {
            list.view.cancel_pointer();
            if list.services.take_launcher_request() {
                let action = list
                    .app
                    .page()
                    .actions
                    .into_iter()
                    .find(|action| action.completion_action && action.disabled.is_none());
                if let Some(action) = action {
                    list.update(
                        Event::Command(action.id),
                        &mut self.window,
                        &mut self.notifications,
                    )?;
                }
            }
        } else {
            let opening_key = match &event {
                InputEvent::Key(key) if !list.services.awaiting_approval() => Some(key.clone()),
                _ => None,
            };
            if let Some(action) = list.view.handle_event(&list.app.page(), event, area) {
                list.update(action, &mut self.window, &mut self.notifications)?;
                if list.services.awaiting_approval()
                    && let Some(key) = opening_key
                {
                    list.services.guard_opening_key(&key, now);
                }
            }
        }
        self.sync_keyboard();
        Ok(())
    }

    pub(super) fn receive_message(&mut self, message: ShellToApp) -> io::Result<()> {
        let active = self.focused && self.window.visible && !self.window.frozen;
        match message {
            ShellToApp::Viewport {
                layout,
                size,
                visible,
                focused,
            } if layout >= self.layout => {
                if self.layout != layout
                    || self.window.visible != visible
                    || self.window.frozen != size.is_none()
                {
                    self.cancel_pointer();
                }
                self.layout = layout;
                self.window.visible = visible;
                self.window.frozen = size.is_none();
                if let Some(size) = size
                    && size != self.size
                {
                    self.size = size;
                    self.terminal.backend_mut().resize(size.width, size.height);
                    self.cancel_pointer();
                    if let Content::List(list) = &self.content {
                        list.services.resize(self.area());
                    }
                }
                if self.focused != focused {
                    self.set_focus(focused);
                }
            }
            ShellToApp::Input {
                serial,
                layout,
                event,
            } if active && layout == self.layout => {
                self.window.input_fences.observe_input(serial);
                self.dispatch(serde_json::from_value(event)?, Instant::now())?;
            }
            ShellToApp::Back { layout, action }
                if active && layout == self.layout && Some(action) == self.back_action() =>
            {
                self.dispatch(InputEvent::key(InputKey::Escape), Instant::now())?;
            }
            ShellToApp::Help { layout }
                if active && layout == self.layout && !self.content.dialog_visible() =>
            {
                self.dispatch(InputEvent::key(InputKey::F(1)), Instant::now())?;
            }
            ShellToApp::Keyboard { layout } if active && layout == self.layout => {
                self.toggle_keyboard()
            }
            ShellToApp::CancelPointer { layout } if layout == self.layout => self.cancel_pointer(),
            ShellToApp::InputFence { serial } => {
                self.window
                    .input_fences
                    .receive(serial, self.window.services.input_effect_fence());
                self.redraw = true;
            }
            ShellToApp::TaskAction { id, cancel } => {
                if let Content::List(list) = &mut self.content {
                    self.redraw |= list.services.task_action(&id, cancel);
                }
            }
            ShellToApp::DismissNotificationReports { ids } => {
                for id in ids {
                    self.notifications.dismiss_report(id);
                }
                self.redraw = true;
            }
            ShellToApp::RequestClose => self.request_close(),
            message => {
                if self.window.close_status == WindowClose::Idle
                    && let Content::Player(player) = &mut self.content
                {
                    self.redraw |=
                        player.receive(message, &mut self.window, &mut self.notifications)?;
                }
            }
        }
        Ok(())
    }
}
