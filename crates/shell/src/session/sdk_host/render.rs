use super::*;
use ui::components::ButtonFrame;

impl SdkHost {
    fn context(&self, now: Instant) -> ui::RenderContext {
        let color = if self.ansi || self.appearance.color_mode == storage::ColorMode::Classic {
            ui::ColorCapability::Ansi
        } else {
            ui::ColorCapability::TrueColor
        };
        let motion = ui::MotionFrame {
            now: now.saturating_duration_since(self.started),
            delta: now.saturating_duration_since(self.last_draw),
            reduced_motion: self.appearance.motion_preference == storage::MotionPreference::Reduced,
            animation_speed_percent: self.appearance.normalized_animation_speed_percent(),
        };
        let mut context = ui::RenderContext::from_theme(
            &self.theme,
            motion,
            ui::RenderCapabilities {
                color,
                ..Default::default()
            },
        );
        let mut buttons = ButtonFrame::new(
            None,
            self.keyboard
                .pressed
                .as_ref()
                .map(|(region, _)| region.clone()),
            &context.compatibility_theme(),
        );
        buttons.keyboard_focus_visible =
            self.view.keyboard_focus_visible() || self.close_dialog.is_some();
        buttons.hover_position = self.view.pointer_position();
        buttons.set_surface_hover_position(buttons.hover_position);
        context.buttons = Some(buttons);
        context
    }

    pub(super) fn draw(&mut self, now: Instant) -> io::Result<WindowFrame> {
        let bounds = self.bounds();
        let context = self.context(now);
        let (moved, animating) = self.keyboard.advance(
            if self.keyboard.open { 1000 } else { 0 },
            context.motion,
            ui::MotionPhases::from_millis(self.appearance.animation_timings.normalized().page),
        );
        if moved {
            self.cancel_pointer();
        }
        let area = self.area();
        let keyboard = (self.keyboard.visibility != 0).then(|| self.keyboard_layout());
        let page = self.app.page();
        let capture = ui::automation::FrameCapture::begin(bounds, page.id);
        let closing = self.close_dialog.is_some();
        let dialog = self.services.visible();
        if dialog {
            self.services.resize(area);
        }
        let rendered = self
            .terminal
            .draw(|frame| {
                capture.set_group("page", "page", area, closing || dialog);
                self.view.render(&page, frame, area, &context);
                if dialog {
                    capture.set_group("authorization", "dialog", area, closing);
                    self.services.render(frame, area, &context);
                }
                if let Some(form) = &self.close_dialog {
                    capture.set_group("modal", "dialog", area, false);
                    ui::dim_modal_backdrop(frame.buffer_mut(), area, &context);
                    form.render_frame(frame, area, &context);
                }
                if let Some(layout) = &keyboard {
                    capture.set_group("keyboard", "keyboard", bounds, false);
                    self.keyboard.render_panel(frame, layout, &context);
                }
            })
            .map_err(io::Error::other)?;
        let masks = capture.take_masks();
        let controls = capture.finish_controls();
        let mut frame = ui::capture_workspace_frame(self.layout, rendered.buffer, bounds, None);
        ui::capture_workspace_controls(&mut frame, bounds, &controls.nodes, &masks);
        let backend = self.terminal.backend();
        let cursor = backend.cursor_position();
        frame.cursor =
            (self.focused && !closing && backend.cursor_visible() && area.contains(cursor))
                .then_some(Cursor {
                    x: cursor.x,
                    y: cursor.y,
                    shape: CursorShape::BlinkingBar,
                });
        self.frame_sequence += 1;
        frame.sequence = self.frame_sequence;
        let interval = if animating {
            Some(ui::ANIMATION_FRAME_INTERVAL)
        } else if dialog || closing {
            None
        } else {
            self.view
                .redraw_interval(&page, context.motion, context.capabilities.color)
        };
        self.next_animation = interval.map(|delay| now + delay);
        frame.animation_running = animating;
        frame.page = controls.page;
        frame.processed_input_serial = self.window.input_fences.processed;
        frame.confirmed_input_fence = self.window.input_fences.confirmed;
        frame.modal = self.view.modal() || closing || dialog;
        frame.back_action = self.back_action();
        frame.keyboard_available =
            keyboard.is_none() && !self.keyboard.open && self.accepts_keyboard();
        frame.status_report = self.notifications.active_report_id();
        frame.status = self.notifications.status().render_current();
        self.redraw = false;
        self.last_draw = now;
        Ok(frame)
    }
}
