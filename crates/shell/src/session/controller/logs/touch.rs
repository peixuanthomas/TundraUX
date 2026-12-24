use super::*;

impl ShellSession {
    pub(in crate::session) fn logs_overlay_id(&self) -> Option<&'static str> {
        if self.pages.logs.logs_state.filter_form.is_some() {
            Some("logs-filter")
        } else if self.pages.logs.logs_state.more_selected.is_some() {
            Some("logs-more")
        } else {
            None
        }
    }

    pub(in crate::session) fn logs_keyboard_target(&self) -> Option<(&str, bool)> {
        let form = self.pages.logs.logs_state.filter_form.as_ref()?;
        let (index, searching) = match &form.choice {
            Some(choice) if choice.hide_search => return None,
            Some(choice) => (choice.field, true),
            None => (form.selected, false),
        };
        let field = form.fields.get(index)?;
        (!field.disabled && !field.read_only && (searching || field.is_text()))
            .then_some((field.id.as_str(), searching))
    }

    pub(in crate::session) fn logs_has_active_overlay(&self) -> bool {
        self.logs_overlay_id().is_some()
    }
    pub(in crate::session) fn cancel_logs_pointer_gesture(&mut self) {
        let Some(page) = self.pages.logs.initialized_mut() else {
            return;
        };
        page.logs_state.scrollbar_grab = None;
        page.logs_state.detail_scrollbar_grab = None;
        page.logs_state.more_scrollbar_grab = None;
        if let Some(form) = &mut page.logs_state.filter_form {
            form.interaction.cancel_pointer();
        }
    }
    pub(in crate::session) fn logs_pointer_drag_active(&self) -> bool {
        self.active_screen() == ShellScreen::Logs
            && (self.pages.logs.logs_state.scrollbar_grab.is_some()
                || self.pages.logs.logs_state.detail_scrollbar_grab.is_some()
                || self.pages.logs.logs_state.more_scrollbar_grab.is_some()
                || self
                    .pages
                    .logs
                    .logs_state
                    .filter_form
                    .as_ref()
                    .is_some_and(|form| form.interaction.is_dragging()))
    }
    pub(in crate::session) fn logs_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.notification_has_active_modal()
            || self.time_sync_dialog_visible
            || self.pages.common.active_popup.is_some()
        {
            return None;
        }
        if self.active_screen() != ShellScreen::Logs {
            return None;
        }
        let main = self.logs_main_area()?;
        let model = self.to_logs_display_model();
        let layout = ui::logs_layout(main, &model);
        if let (Some(form), Some(form_layout)) = (&model.filter_form, &layout.filter_form) {
            return form
                .button_regions_in(form_layout)
                .into_iter()
                .find(|region| rect_contains(region.area, point));
        }
        let region = |id: String, area: Rect, disabled: bool| ui::components::ButtonRegion {
            id: id.into(),
            area,
            disabled,
        };
        if model.more_selected.is_some() {
            return layout
                .menu_controls
                .iter()
                .find(|control| rect_contains(control.area, point))
                .map(|control| {
                    region(
                        ui::logs_control_id(&model, control.target),
                        control.area,
                        !ui::logs_control_enabled(&model, control.target),
                    )
                });
        }
        for tab in &layout.category_tabs {
            if rect_contains(tab.area, point) {
                return Some(region(
                    format!("logs.category.{:?}", tab.category),
                    tab.area,
                    false,
                ));
            }
        }
        for control in &layout.controls {
            if rect_contains(control.area, point) {
                return Some(region(
                    ui::logs_control_id(&model, control.target),
                    control.area,
                    ui::logs_hit_test(main, &model, point) != Some(control.target),
                ));
            }
        }
        None
    }
    pub(super) fn logs_move_more_selection(&mut self, direction: isize, wrap: bool) {
        let Some(selected) = self.pages.logs.logs_state.more_selected else {
            return;
        };
        let options = ui::logs_more_controls();
        let model = self.to_logs_display_model();
        for distance in 1..=options.len() {
            let index = selected as isize + direction * distance as isize;
            if !wrap && !(0..options.len() as isize).contains(&index) {
                break;
            }
            let index = index.rem_euclid(options.len() as isize) as usize;
            if ui::logs_control_enabled(&model, options[index].0) {
                self.pages.logs.logs_state.more_selected = Some(index);
                break;
            }
        }
    }
    pub(in crate::session) fn handle_logs_pointer(&mut self, mouse: MouseInput) {
        let Some(main) = self.logs_main_area() else {
            return;
        };
        if let Some(form) = self.pages.logs.logs_state.filter_form.as_mut() {
            let event = form.handle_confirmed_pointer(mouse, main);
            self.logs_filter_event(event);
            return;
        }
        if mouse.kind == ui::MouseEventKind::Moved {
            return;
        }
        let model = self.to_logs_display_model();
        let layout = ui::logs_layout(main, &model);
        let point = mouse.coordinates();
        if matches!(mouse.kind, ui::MouseEventKind::Up(PointerButton::Left)) {
            self.cancel_logs_pointer_gesture();
            return;
        }
        if matches!(mouse.kind, ui::MouseEventKind::Drag(PointerButton::Left))
            && self.logs_pointer_drag_active()
        {
            self.drag_logs_scrollbar(point);
            return;
        }
        if let ui::MouseEventKind::Scroll(direction) = mouse.kind {
            let delta: isize = if direction == ScrollDirection::Up {
                -3
            } else if direction == ScrollDirection::Down {
                3
            } else {
                0
            };
            if self.pages.logs.logs_state.filter_form.is_some() {
                return;
            }
            if self.pages.logs.logs_state.more_selected.is_some() {
                if layout.menu.contains(point.into()) && delta != 0 {
                    self.logs_move_more_selection(delta.signum(), false);
                }
                return;
            }
            if layout.content.detail_panel.contains(point.into()) {
                if let Some(bar) = layout.detail_scrollbar {
                    self.pages.logs.logs_state.detail_scroll = bar
                        .offset
                        .saturating_add_signed(delta)
                        .min(bar.content_len.saturating_sub(bar.viewport_len));
                }
            } else {
                self.pages.logs.logs_state.scroll = layout
                    .visible_start
                    .saturating_add_signed(delta)
                    .min(self.logs_count().saturating_sub(layout.visible_capacity));
                self.pages.logs.logs_state.explicit_scroll = true;
                self.pause_log_following();
            }
            return;
        }
        if !matches!(
            mouse.kind,
            ui::MouseEventKind::Down(PointerButton::Left)
                | ui::MouseEventKind::Click(PointerButton::Left)
        ) {
            return;
        }
        let Some(target) = ui::logs_hit_test_with_layout(&model, &layout, point) else {
            if self.pages.logs.logs_state.more_selected.is_some()
                && !layout.menu.contains(point.into())
            {
                self.pages.logs.logs_state.more_selected = None;
            }
            return;
        };
        if self.pages.logs.logs_state.more_selected.is_some()
            && target != ui::LogsHitTarget::MoreScrollbar
        {
            self.pages.logs.logs_state.more_selected = None;
        }
        self.pages.logs.logs_state.expert_focus = self
            .pages
            .logs
            .logs_state
            .expert_open
            .then(|| {
                ui::logs_expert_controls()
                    .iter()
                    .position(|(control, _)| *control == target)
            })
            .flatten();
        match target {
            ui::LogsHitTarget::MoreScrollbar => {
                self.pages.logs.logs_state.scrollbar_grab = None;
                self.pages.logs.logs_state.detail_scrollbar_grab = None;
                self.pages.logs.logs_state.more_scrollbar_grab =
                    layout.menu_scrollbar.map(|bar| bar.grab_at(point));
                self.drag_logs_scrollbar(point);
            }
            ui::LogsHitTarget::Scrollbar => {
                self.pages.logs.logs_state.detail_scrollbar_grab = None;
                self.pages.logs.logs_state.scrollbar_grab = Some(
                    layout
                        .content
                        .list_scrollbar
                        .filter(|bar| {
                            ScrollbarOrientation::VerticalRight.hit_test(bar.thumb, point)
                        })
                        .map_or(0, |bar| point.1.saturating_sub(bar.thumb.y)),
                );
                self.drag_logs_scrollbar(point);
            }
            ui::LogsHitTarget::DetailScrollbar => {
                self.pages.logs.logs_state.scrollbar_grab = None;
                self.pages.logs.logs_state.detail_scrollbar_grab =
                    layout.detail_scrollbar.map(|bar| bar.grab_at(point));
                self.drag_logs_scrollbar(point);
            }
            ui::LogsHitTarget::Event(index) => {
                self.pages.logs.logs_state.expert_focus = None;
                let click = self.register_click(
                    Some(ShellComponent::Logs),
                    point,
                    PointerButton::Left,
                    Instant::now(),
                );
                self.pages.logs.logs_state.selected = index;
                self.pause_log_following();
                self.pages.logs.logs_state.detail_scroll = 0;
                if click == ClickKind::Double
                    && ui::logs_control_enabled(&model, ui::LogsHitTarget::Open)
                {
                    self.activate_logs_control(ui::LogsHitTarget::Open);
                }
            }
            _ => {
                self.cancel_logs_pointer_gesture();
                self.activate_logs_control(target);
            }
        }
    }
    fn drag_logs_scrollbar(&mut self, point: CellPosition) {
        let Some(main) = self.logs_main_area() else {
            return;
        };
        let layout = ui::logs_layout(main, &self.to_logs_display_model());
        if let Some(grab) = self.pages.logs.logs_state.more_scrollbar_grab {
            if let Some(bar) = layout.menu_scrollbar {
                let selected = bar.offset_at(point, grab) + bar.viewport_len.saturating_sub(1);
                self.pages.logs.logs_state.more_selected = Some(selected);
                if !ui::logs_control_enabled(
                    &self.to_logs_display_model(),
                    ui::logs_more_controls()[selected].0,
                ) {
                    self.logs_move_more_selection(1, false);
                }
            } else {
                self.cancel_logs_pointer_gesture();
            }
            return;
        }
        if let Some(grab) = self.pages.logs.logs_state.detail_scrollbar_grab {
            if let Some(bar) = layout.detail_scrollbar {
                self.pages.logs.logs_state.detail_scroll = bar.offset_at(point, grab);
            } else {
                self.cancel_logs_pointer_gesture();
            }
            return;
        }
        let Some(bar) = layout.content.list_scrollbar else {
            self.cancel_logs_pointer_gesture();
            return;
        };
        let count = self.logs_count();
        let scrollbar =
            ui::components::Scrollbar::new(count, layout.visible_capacity, layout.visible_start);
        let (_, thumb) = scrollbar.thumb_range(bar.track);
        self.pages.logs.logs_state.scroll = scrollbar_window_start(
            point.1,
            self.pages.logs.logs_state.scrollbar_grab.unwrap_or(0),
            bar.track.y,
            bar.track.height,
            thumb,
            count,
            layout.visible_capacity,
        );
        self.pages.logs.logs_state.explicit_scroll = true;
        self.pause_log_following();
    }
}
