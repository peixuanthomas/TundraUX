use super::*;

impl ShellSession {
    pub(super) fn animation_timings(&self) -> storage::AnimationTimingsConfig {
        self.app
            .active_appearance()
            .map(|appearance| appearance.animation_timings.normalized())
            .unwrap_or_default()
    }

    pub(super) fn interaction_motion_frame(&self, frame: ui::MotionFrame) -> ui::MotionFrame {
        frame
    }

    pub(super) fn advance_management_details(&mut self, frame: ui::MotionFrame) -> bool {
        if self.content_screen() != ShellScreen::Management {
            self.details_motion = None;
            return false;
        }
        let page = self.active_page_id();
        let target = if self
            .pages
            .management
            .management_state
            .detail_pane
            .is_expanded()
        {
            1_000
        } else {
            0
        };
        if self
            .details_motion
            .as_ref()
            .is_none_or(|(id, _)| *id != page)
        {
            self.details_motion = Some((page, ui::PanelMotion::new(target)));
        }
        let frame = self.interaction_motion_frame(frame);
        let phases = ui::MotionPhases::from_millis(self.animation_timings().dialog);
        let drag_area = self.management_pointer_drag_area();
        let motion = &mut self.details_motion.as_mut().unwrap().1;
        let previous = motion.value();
        let running = motion.update_with_phases(target, frame, phases);
        if motion.value() != previous {
            let moved_button = self
                .interaction
                .button_capture
                .as_ref()
                .is_some_and(|capture| {
                    self.button_at(capture.input.coordinates()).as_ref() != Some(&capture.region)
                });
            if moved_button {
                self.interaction.button_capture = None;
            }
            if drag_area != self.management_pointer_drag_area() {
                self.cancel_management_pointer_gesture();
            }
        }
        running
    }
}
