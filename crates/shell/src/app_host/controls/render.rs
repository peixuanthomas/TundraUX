use super::*;
use ui::components::ButtonFrame;

impl AppHost<Controls> {
    fn context(&self, now: Instant) -> ui::RenderContext {
        let color =
            if self.view.ansi || self.view.appearance.color_mode == storage::ColorMode::Classic {
                ui::ColorCapability::Ansi
            } else {
                ui::ColorCapability::TrueColor
            };
        let motion = self.redraw.frame(
            now,
            self.view.appearance.normalized_animation_speed_percent(),
        );
        let mut context = ui::RenderContext::from_theme(
            &self.view.theme,
            motion,
            ui::RenderCapabilities {
                color,
                ..Default::default()
            },
        );
        let mut buttons = ButtonFrame::new(
            None,
            self.view
                .keyboard
                .pressed
                .as_ref()
                .map(|(region, _)| region.clone()),
            &context.compatibility_theme(),
        );
        let (keyboard, pointer) = match &self.view.content {
            Content::List(list) => (
                list.view.keyboard_focus_visible(),
                list.view.pointer_position(),
            ),
            Content::Video(video) => video.focus(),
            Content::Player(player) => (
                player.view.keyboard_focus_visible(),
                player.view.pointer_position(),
            ),
        };
        buttons.keyboard_focus_visible = keyboard || self.view.close_dialog.is_some();
        buttons.hover_position = pointer;
        buttons.set_surface_hover_position(buttons.hover_position);
        context.buttons = Some(buttons);
        context
    }

    pub(super) fn draw(&mut self, now: Instant) -> io::Result<Paint> {
        let bounds = self.bounds();
        let context = self.context(now);
        let (moved, animating) = self.view.keyboard.advance(
            if self.view.keyboard.open { 1000 } else { 0 },
            context.motion,
            ui::MotionPhases::from_millis(self.view.appearance.animation_timings.normalized().page),
        );
        if moved {
            self.clear_pointer();
        }
        let area = self.area();
        let keyboard = (self.view.keyboard.visibility() != 0).then(|| self.keyboard_layout());
        let mut captured = None;
        let closing = self.view.close_dialog.is_some();
        let dialog = self.view.content.dialog_visible();
        let mut interval = None;
        let mut modal = closing || dialog;
        let shape = (self.focused && !closing).then_some(CursorShape::BlinkingBar);
        let mut frame = draw_window(
            &mut self.terminal,
            self.layout,
            bounds,
            area,
            shape,
            |frame| {
                let begin = |id| {
                    let capture = ui::automation::FrameCapture::begin(bounds, id);
                    capture.set_group("page", "page", area, closing || dialog);
                    capture
                };
                let capture = match &mut self.view.content {
                    Content::List(list) => {
                        let page = list.app.page();
                        let capture = begin(page.id);
                        list.view.render(&page, frame, area, &context);
                        if let Some(service) = list.services.as_ref().filter(|s| s.visible()) {
                            service.resize(area);
                            capture.set_group("authorization", "dialog", area, closing);
                            service.render(frame, area, &context);
                        } else if !closing {
                            interval = list.view.redraw_interval(
                                &page,
                                context.motion,
                                context.capabilities.color,
                            );
                        }
                        modal |= list.view.modal();
                        capture
                    }
                    Content::Video(video) => {
                        let capture = ui::automation::FrameCapture::begin(bounds, "video");
                        modal |= video.help.is_some();
                        capture.set_group("page", "page", area, modal);
                        video.render(&capture, frame, area, &context);
                        capture
                    }
                    Content::Player(player) => {
                        let page = player.app.page();
                        let capture = begin(page.id);
                        player.view.sync(page.player, area);
                        player.view.render(&page, frame, area, &context);
                        modal |= player.view.modal();
                        capture
                    }
                };
                if let Some(form) = &self.view.close_dialog {
                    capture.set_group("modal", "dialog", area, false);
                    ui::dim_modal_backdrop(frame.buffer_mut(), area, &context);
                    form.render_frame(frame, area, &context);
                }
                if let Some(layout) = &keyboard {
                    capture.set_group("keyboard", "keyboard", bounds, false);
                    self.view.keyboard.render_panel(frame, layout, &context);
                }
                captured = Some((capture.take_masks(), capture.finish_controls()));
            },
        )?;
        if let Content::Video(video) = &mut self.view.content {
            frame.images = video.images.take_workspace_images();
            frame.media = video.images.take_workspace_media();
        }
        let (masks, controls) = captured.unwrap();
        ui::capture_workspace_controls(&mut frame, bounds, &controls.nodes, &masks);
        if animating {
            interval = Some(ui::ANIMATION_FRAME_INTERVAL);
        }
        frame.animation_running = animating;
        frame.page = controls.page;
        frame.modal = modal;
        frame.back_action = self.back_action();
        frame.keyboard_available =
            keyboard.is_none() && !self.view.keyboard.open && self.accepts_keyboard();
        frame.status_report = self.view.notifications.active_report_id();
        frame.status = if self.view.services_unavailable {
            i18n::tr!("workspace-services-unavailable")
        } else {
            self.view.notifications.status().render_current()
        };
        Ok(Paint {
            frame,
            animation: interval,
            continuous: false,
        })
    }
}
