use super::*;
use crate::session::screen_keyboard::PanelInput;
use crate::session::text_clipboard::SessionTextClipboard;

impl AppHost<Controls> {
    pub(super) fn keyboard_layout(&self) -> ui::ScreenKeyboardLayout {
        ui::screen_keyboard_input_layout_with_visibility(
            self.bounds(),
            self.view.keyboard.open,
            self.view.keyboard.visibility(),
            self.view.content.dialog_visible(),
            self.view.keyboard.section,
        )
    }

    pub(super) fn area(&self) -> Rect {
        let mut area = self.bounds();
        if self.view.keyboard.visibility() != 0 {
            let layout = self.keyboard_layout();
            if layout.usable {
                area.height = layout.keyboard.y;
            }
        }
        area
    }

    pub(super) fn accepts_keyboard(&self) -> bool {
        self.window.close_status == WindowClose::Idle
            && match &self.view.content {
                Content::List(list) => list.services.as_ref().filter(|s| s.visible()).map_or_else(
                    || list.view.accepts_text_input(),
                    Services::accepts_keyboard,
                ),
                Content::Player(_) | Content::Video(_) => false,
            }
    }

    pub(super) fn sync_keyboard(&mut self) {
        if self.view.keyboard.open && !self.accepts_keyboard() {
            self.toggle_keyboard();
        }
    }

    pub(super) fn toggle_keyboard(&mut self) {
        if self.view.keyboard.open || self.accepts_keyboard() {
            self.clear_pointer();
            self.view.keyboard.open = !self.view.keyboard.open;
            self.view.keyboard.modifiers = Default::default();
            self.view.keyboard.physical.clear();
            if let Content::List(list) = &self.view.content
                && let Some(service) = &list.services
            {
                service.resize(self.area());
            }
            self.redraw.request_input_redraw();
        }
    }

    pub(super) fn control_back_action(&self) -> Option<BackAction> {
        if self.view.close_dialog.is_some() || self.view.keyboard.open {
            Some(BackAction::Cancel)
        } else {
            match &self.view.content {
                Content::List(list) => list.services.as_ref().filter(|s| s.visible()).map_or_else(
                    || list.view.can_go_back().then_some(BackAction::Cancel),
                    Services::back_action,
                ),
                Content::Video(video) => video.help.is_some().then_some(BackAction::Cancel),
                Content::Player(player) => player.view.can_go_back().then_some(BackAction::Cancel),
            }
        }
    }

    pub(super) fn clear_pointer(&mut self) {
        match &mut self.view.content {
            Content::List(list) => {
                list.view.cancel_pointer();
                if let Some(service) = &mut list.services {
                    service.cancel_pointer();
                }
            }
            Content::Player(player) => player.view.cancel_pointer(),
            Content::Video(video) => video.cancel_pointer(),
        }
        self.view.keyboard.pressed = None;
        if let Some(form) = &mut self.view.close_dialog {
            form.interaction.cancel_pointer();
        }
        self.redraw.request_input_redraw();
    }

    pub(super) fn set_focus(&mut self, focused: bool) {
        self.clear_pointer();
        let event = if focused {
            InputEvent::FocusGained
        } else {
            InputEvent::FocusLost
        };
        let area = self.area();
        match &mut self.view.content {
            Content::List(list) => {
                list.view.handle_event(&list.app.page(), event, area);
            }
            Content::Player(player) => {
                player.view.handle_event(&player.app.page(), event, area);
            }
            Content::Video(video) => {
                video.cancel_pointer();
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

    pub(super) fn cancel_close(&mut self) {
        self.view.close_dialog = None;
        self.window.cancel_close();
        self.clear_pointer();
    }

    pub(super) fn dispatch(&mut self, input: InputEvent, now: Instant) -> io::Result<()> {
        self.redraw.request_input_redraw();
        let area = self.area();
        if let Some(form) = &mut self.view.close_dialog {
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
        let keyboard = self.view.keyboard.open.then(|| self.keyboard_layout());
        let list = match &mut self.view.content {
            Content::Player(player) => {
                if let Some(event) = player.view.handle_event(&player.app.page(), input, area) {
                    player.update(event, &mut self.view.notifications);
                }
                return Ok(());
            }
            Content::Video(video) => {
                video.input(input, area);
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
            if let Some(panel) = self.view.keyboard.route(
                &event,
                now,
                &layout,
                None,
                &SessionTextClipboard::authenticated(&self.view.auth),
            ) {
                if let Some(service) = &mut list.services {
                    service.cancel_pointer();
                }
                list.view.cancel_pointer();
                match panel {
                    PanelInput::Consumed => return Ok(()),
                    PanelInput::Toggle => {
                        self.toggle_keyboard();
                        return Ok(());
                    }
                    PanelInput::Status(message) => {
                        self.view.notifications.notify_status(message);
                        return Ok(());
                    }
                    PanelInput::Event(key) => {
                        if let Some(service) = list.services.as_mut().filter(|s| s.visible()) {
                            service.handle_keyboard(&key);
                            return Ok(());
                        }
                        event = key;
                    }
                }
            }
        }
        if let Some(service) = &mut list.services
            && service.handle_event(&event, area, now)
        {
            list.view.cancel_pointer();
            if service.take_launcher_request() {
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
                        &mut self.view.notifications,
                    )?;
                }
            }
        } else {
            let opening_key = match &event {
                InputEvent::Key(key)
                    if !list
                        .services
                        .as_ref()
                        .is_some_and(Services::awaiting_approval) =>
                {
                    Some(key.clone())
                }
                _ => None,
            };
            if let Some(action) = list.view.handle_event(&list.app.page(), event, area) {
                list.update(
                    action.into(),
                    &mut self.window,
                    &mut self.view.notifications,
                )?;
                if let Some(service) = &mut list.services
                    && service.awaiting_approval()
                    && let Some(key) = opening_key
                {
                    service.guard_opening_key(&key, now);
                }
            }
        }
        self.sync_keyboard();
        Ok(())
    }
}
