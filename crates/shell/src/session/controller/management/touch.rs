use super::*;

fn management_form_is_menu(form: &ManagementEditor) -> bool {
    matches!(&form.purpose, FormPurpose::Menu(_))
        || matches!(&form.purpose, FormPurpose::Configuration(action) if action == "menu" || editor::dialog::Dialog::from_id(action).is_some_and(EditorDialog::is_choice))
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/management_touch/tests.rs"]
mod tests;

impl ShellSession {
    pub(super) fn handle_management_choice_key(&mut self, key: &KeyInput) -> bool {
        if self
            .pages
            .management
            .management_state
            .choice_field
            .is_none()
        {
            return false;
        }
        let Some(mut dialog) = self.to_management_view_model().form else {
            return false;
        };
        let state = &self.pages.management.management_state;
        let shortcut = state.form.as_ref().and_then(|form| {
            let FormPurpose::Menu(items) = &form.purpose else {
                return None;
            };
            state.shortcut_index(items, management_key(key)?)
        });
        let event = if let Some(index) = shortcut {
            if key.phase != InputPhase::Press {
                return true;
            }
            let event = dialog.activate_choice(index);
            if matches!(event, ui::components::FormEvent::Choice { .. }) {
                self.pages.management.management_state.shortcut_repeat_guard =
                    Some(key.key.clone());
            }
            event
        } else {
            dialog.handle_event(InputEvent::Key(key.clone()), self.management_main())
        };
        self.apply_management_choice(dialog, event);
        true
    }

    pub(super) fn open_management_choice_field(&mut self, index: usize) {
        let Some(field) = self
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .and_then(|form| form.fields.get(index))
        else {
            return;
        };
        if field.choices.is_empty() {
            return;
        }
        let count = field.choices.len();
        let selected = field
            .choices
            .iter()
            .position(|value| value == &field.value)
            .unwrap_or(0);
        self.pages.management.management_state.choice_field = Some(index);
        self.pages.management.management_state.choice_search.clear();
        self.pages.management.management_state.choice_editing = Default::default();
        self.pages.management.management_state.choice_selected = selected;
        self.pages.management.management_state.choice_scroll = 0;
        self.pages.management.management_state.choice_columns = 0;
        let model = self.to_management_view_model();
        let layout = ui::management_layout(self.management_main(), &model);
        let page = layout.choice_rows.len().max(1);
        self.pages.management.management_state.choice_scroll =
            ui::components::ListViewport::new(count, page, 0)
                .reveal(selected)
                .start();
    }

    pub(super) fn paste_management_choice(&mut self, value: &str) {
        let Some(mut dialog) = self.to_management_view_model().form else {
            return;
        };
        let event =
            dialog.handle_event(InputEvent::Paste(value.to_owned()), self.management_main());
        self.apply_management_choice(dialog, event);
    }

    fn apply_management_choice(
        &mut self,
        dialog: ui::ManagementForm,
        event: ui::components::FormEvent,
    ) {
        let state = &mut self.pages.management.management_state;
        state.form_interaction = dialog.interaction.clone();
        if let ui::components::FormEvent::Choice { field, index } = event {
            let Some(form) = state.form.as_mut() else {
                return;
            };
            let field = &mut form.fields[field];
            field.value = field.choices[index].clone();
            state.choice_field = None;
            state.choice_selected = index;
            if management_form_is_menu(form) {
                self.submit_management_form();
            }
        } else if let Some(choice) = dialog.choice {
            state.choice_selected = choice.original_index(choice.selected);
            state.choice_search = choice.search;
            state.choice_editing = choice.editing;
            state.choice_scroll = choice.scroll;
            state.choice_columns = choice.columns;
        } else {
            state.choice_field = None;
            if state.form.as_ref().is_some_and(management_form_is_menu) {
                state.form = None;
            }
        }
    }

    pub(in crate::session) fn cancel_management_pointer_gesture(&mut self) {
        let Some(page) = self.pages.management.initialized_mut() else {
            return;
        };
        page.management_state.scrollbar_grab = None;
        page.management_state.form_interaction.cancel_pointer();
    }
    pub(in crate::session) fn management_pointer_drag_area(&self) -> Option<Rect> {
        let state = &self.pages.management.management_state;
        let target = state.form_interaction.scrollbar_target();
        let list_grab = state.scrollbar_grab;
        if target.is_none() && list_grab.is_none() {
            return None;
        }
        let layout =
            ui::management_layout(self.management_main(), &self.to_management_view_model());
        if let Some(target) = target {
            layout
                .form_layout()
                .scrollbars
                .iter()
                .find(|bar| bar.target == target)
                .map(|bar| bar.track)
        } else {
            self.visible_management_bars(&layout)
                .into_iter()
                .find(|bar| Some(bar.target) == list_grab.map(|(target, _)| target))
                .map(|bar| bar.track)
        }
    }

    pub(in crate::session) fn management_pointer_drag_active(&self) -> bool {
        if self.active_screen() != ShellScreen::Management && !self.config_editor_form_visible() {
            return false;
        }
        let state = &self.pages.management.management_state;
        state.scrollbar_grab.is_some() || state.form_interaction.is_dragging()
    }
    pub(in crate::session) fn management_overlay_contains(&self, point: CellPosition) -> bool {
        (self.active_screen() == ShellScreen::Management || self.config_editor_form_visible())
            && self.pages.management.management_state.form.is_some()
            && !self.pages.management.management_state.terminal_mode
            && rect_contains(self.management_main(), point)
    }
    pub(in crate::session) fn management_overlay_id(&self) -> Option<&'static str> {
        if self.pages.management.management_state.terminal_mode
            || self.pages.management.management_state.form.is_none()
        {
            None
        } else if self
            .pages
            .management
            .management_state
            .choice_field
            .is_some()
        {
            Some("management-choice")
        } else {
            Some("management-form")
        }
    }
    pub(super) fn reset_management_form_view(&mut self) {
        self.pages.management.management_state.choice_search.clear();
        self.pages.management.management_state.permission_cell = 0;
        self.pages.management.management_state.form_field_scroll = None;
        self.pages.management.management_state.choice_field = None;
        self.pages.management.management_state.choice_scroll = 0;
        self.pages.management.management_state.choice_columns = 0;
        self.cancel_management_pointer_gesture();
    }
    pub(in crate::session) fn management_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.notification_has_active_modal()
            || self.time_sync_dialog_visible
            || self.pages.common.active_popup.is_some()
        {
            return None;
        }
        if self.active_screen() != ShellScreen::Management && !self.config_editor_form_visible() {
            return None;
        }
        ui::management_button_regions(self.management_main(), &self.to_management_view_model())
            .into_iter()
            .find(|button| rect_contains(button.area, point))
    }
    fn sync_management_filter(&mut self) {
        let state = &mut self.pages.management.management_state;
        if let Some(query) = &mut state.query
            && query.filter != state.filter_input
        {
            state.selection_anchor.set(None);
            state
                .application
                .update(AppEvent::Filter(state.filter_input.clone()));
            query.filter = state.application.page().state.filter.clone();
            query.target = None;
            query.options.remove("cursor");
            query.options.remove("anchor");
            state.list_scroll_explicit = false;
        }
    }
    pub(super) fn apply_management_filter(&mut self) {
        self.sync_management_filter();
        if let Some(query) = &mut self.pages.management.management_state.query {
            query.target = None;
        }
        self.pages.management.management_state.filtering = false;
        if self
            .management_workspace_model(&self.management_actions())
            .is_some()
        {
            self.focus_management_workspace(ui::components::WorkspaceFocus::List);
        }
        self.pages.management.management_state.list_scroll_explicit = false;
        self.refresh_management();
    }
    pub(super) fn management_touch_control(&mut self, control: ui::ManagementControl) {
        match control {
            ui::ManagementControl::Refresh => {
                self.pages.management.management_state.outcome = None;
                self.sync_management_filter();
                self.refresh_management();
            }
            ui::ManagementControl::Search => {
                self.pages.management.management_state.filtering = true;
                if self
                    .management_workspace_model(&self.management_actions())
                    .is_some()
                {
                    self.focus_management_workspace(ui::components::WorkspaceFocus::Search);
                }
            }
            ui::ManagementControl::ApplySearch => self.apply_management_filter(),
            ui::ManagementControl::ClearSearch => {
                self.pages.management.management_state.filter_input.clear();
                self.pages.management.management_state.filter_edit = Default::default();
                self.apply_management_filter();
            }
            ui::ManagementControl::Details => {
                self.toggle_management_details();
            }
            ui::ManagementControl::Terminal => {
                if let Some(job) = self
                    .pages
                    .management
                    .management_state
                    .auto_admin_job
                    .clone()
                {
                    self.show_auto_admin_job(job);
                    return;
                }
                self.pages.management.management_state.terminal_mode =
                    !self.pages.management.management_state.terminal_mode;
                self.resize_management_terminal();
            }
        }
    }
    pub(super) fn page_management_actions(&mut self, next: bool) {
        let model = self.to_management_view_model();
        let layout = ui::management_layout(self.management_main(), &model);
        let button = if next {
            layout.action_next
        } else {
            layout.action_previous
        };
        if button.is_empty()
            || (!next && layout.action_start == 0)
            || (next && layout.action_start + layout.actions.len() >= model.actions.len())
        {
            return;
        }
        let end = model.actions.len().saturating_sub(layout.actions.len());
        self.pages.management.management_state.action_scroll = Some(
            layout
                .action_start
                .saturating_add_signed(if next { 1 } else { -1 })
                .min(end),
        );
    }
    pub(super) fn scroll_management_details(&mut self, key: &KeyInput) {
        use ui::ManagementScrollTarget::{Details, DetailsColumns};
        self.scroll_management_by_key(key, &[Details, DetailsColumns]);
    }

    pub(super) fn scroll_management_by_key(
        &mut self,
        key: &KeyInput,
        targets: &[ui::ManagementScrollTarget],
    ) {
        let layout =
            ui::management_layout(self.management_main(), &self.to_management_view_model());
        for bar in layout.scrollbars {
            if targets.contains(&bar.target)
                && let Some(offset) = bar.offset_for_key(key)
            {
                self.set_management_scroll(bar.target, offset, bar);
                break;
            }
        }
    }

    fn set_management_scroll(
        &mut self,
        target: ui::ManagementScrollTarget,
        offset: usize,
        bar: ui::ManagementScrollbar,
    ) {
        let short = offset.min(u16::MAX as usize) as u16;
        match target {
            ui::ManagementScrollTarget::Rows => {
                self.pages.management.management_state.scroll = offset;
                self.pages.management.management_state.list_scroll_explicit = true;
            }
            ui::ManagementScrollTarget::Columns => {
                self.pages.management.management_state.table_scroll = offset
            }
            ui::ManagementScrollTarget::Details => {
                self.pages.management.management_state.details_scroll = short
            }
            ui::ManagementScrollTarget::DetailsColumns => {
                self.pages
                    .management
                    .management_state
                    .details_horizontal_scroll = short
            }
            ui::ManagementScrollTarget::Actions => {
                self.pages.management.management_state.action_scroll = Some(offset)
            }
            ui::ManagementScrollTarget::Output => {
                if let Some(parser) = &self.pages.management.management_state.parser {
                    if let Ok(mut parser) = parser.0.lock() {
                        parser.set_scrollback(
                            bar.content_len
                                .saturating_sub(bar.viewport_len)
                                .saturating_sub(offset),
                        );
                    }
                } else {
                    self.pages.management.management_state.output_scroll = short;
                }
            }
            _ => {}
        }
    }
    fn drag_management_scrollbar(&mut self, point: CellPosition) {
        let Some((target, grab)) = self.pages.management.management_state.scrollbar_grab else {
            return;
        };
        let layout =
            ui::management_layout(self.management_main(), &self.to_management_view_model());
        if let Some(bar) = layout
            .scrollbars
            .iter()
            .find(|bar| bar.target == target)
            .copied()
        {
            self.set_management_scroll(target, bar.offset_at(point, grab), bar);
        } else {
            self.cancel_management_pointer_gesture();
        }
    }
    pub(in crate::session) fn visible_management_bars(
        &self,
        layout: &ui::ManagementLayout,
    ) -> Vec<ui::ManagementScrollbar> {
        layout
            .scrollbars
            .iter()
            .copied()
            .filter(|bar| {
                if self
                    .pages
                    .management
                    .management_state
                    .choice_field
                    .is_some()
                {
                    matches!(
                        bar.target,
                        ui::ManagementScrollTarget::Choices
                            | ui::ManagementScrollTarget::ChoiceColumns
                    )
                } else if self.pages.management.management_state.form.is_some()
                    && !self.pages.management.management_state.terminal_mode
                {
                    matches!(
                        bar.target,
                        ui::ManagementScrollTarget::FormMessage
                            | ui::ManagementScrollTarget::FormFields
                    )
                } else if self.pages.management.management_state.terminal_mode {
                    bar.target == ui::ManagementScrollTarget::Output
                } else {
                    matches!(
                        bar.target,
                        ui::ManagementScrollTarget::Rows
                            | ui::ManagementScrollTarget::Columns
                            | ui::ManagementScrollTarget::Details
                            | ui::ManagementScrollTarget::DetailsColumns
                            | ui::ManagementScrollTarget::Actions
                    )
                }
            })
            .collect()
    }
    pub(super) fn clamp_management_scroll(&mut self) {
        let count = self.pages.management.management_state.snapshot.rows.len();
        self.pages.management.management_state.selected = self
            .pages
            .management
            .management_state
            .selected
            .min(count.saturating_sub(1));
        let layout =
            ui::management_layout(self.management_main(), &self.to_management_view_model());
        if layout.list_capacity > 0 {
            let state = &mut self.pages.management.management_state;
            state.scroll = if state.list_scroll_explicit {
                layout.list_window.start()
            } else {
                layout.list_window.reveal(state.selected).start()
            };
        }
        self.pages.management.management_state.selected_action = self
            .pages
            .management
            .management_state
            .selected_action
            .min(self.management_actions().len().saturating_sub(1));
        self.pages.management.management_state.details_scroll = layout
            .scrollbars
            .iter()
            .find(|bar| bar.target == ui::ManagementScrollTarget::Details)
            .map_or(0, |bar| bar.offset.min(u16::MAX as usize) as u16);
        self.pages
            .management
            .management_state
            .details_horizontal_scroll = layout
            .scrollbars
            .iter()
            .find(|bar| bar.target == ui::ManagementScrollTarget::DetailsColumns)
            .map_or(0, |bar| bar.offset.min(u16::MAX as usize) as u16);
        if let Some(form) = &mut self.pages.management.management_state.form {
            form.message_scroll = layout
                .scrollbars
                .iter()
                .find(|bar| bar.target == ui::ManagementScrollTarget::FormMessage)
                .map_or(0, |bar| bar.offset.min(u16::MAX as usize) as u16);
        }
    }
    pub(in crate::session) fn handle_management_pointer(&mut self, mouse: MouseInput) {
        let state = &self.pages.management.management_state;
        if state.form.is_some() && !state.terminal_mode {
            let model = self.to_management_view_model();
            let layout = ui::management_layout(self.management_main(), &model);
            if let Some(mut dialog) = model.form {
                if dialog.choice.is_some() {
                    let event = dialog.handle_confirmed_pointer_in(mouse, layout.form_layout());
                    self.apply_management_choice(dialog, event);
                } else {
                    self.handle_management_form_pointer(dialog, layout.form_layout(), mouse);
                }
            }
            return;
        }
        let point = mouse.coordinates();
        if matches!(mouse.kind, ui::MouseEventKind::Up(PointerButton::Left)) {
            self.cancel_management_pointer_gesture();
            return;
        }
        if matches!(mouse.kind, ui::MouseEventKind::Drag(PointerButton::Left))
            && self.management_pointer_drag_active()
        {
            self.drag_management_scrollbar(point);
            return;
        }
        let model = self.to_management_view_model();
        let layout = ui::management_layout(self.management_main(), &model);
        let position = ratatui::layout::Position::from(point);
        let bars = self.visible_management_bars(&layout);
        if let ui::MouseEventKind::Scroll(direction) = mouse.kind {
            let delta = if direction == ScrollDirection::Up {
                -3
            } else if direction == ScrollDirection::Down {
                3
            } else {
                0
            };
            let target = if self.pages.management.management_state.terminal_mode {
                ui::ManagementScrollTarget::Output
            } else if layout.details.contains(position) {
                ui::ManagementScrollTarget::Details
            } else if layout.actions_panel.contains(position) {
                ui::ManagementScrollTarget::Actions
            } else {
                ui::ManagementScrollTarget::Rows
            };
            if let Some(bar) = bars.iter().find(|bar| bar.target == target).copied() {
                let offset = bar
                    .offset
                    .saturating_add_signed(delta)
                    .min(bar.content_len.saturating_sub(bar.viewport_len));
                self.set_management_scroll(target, offset, bar);
            }
            return;
        }
        if matches!(
            mouse.kind,
            ui::MouseEventKind::Down(PointerButton::Right)
                | ui::MouseEventKind::Click(PointerButton::Right)
        ) {
            let state = &mut self.pages.management.management_state;
            if state.form.is_some() || state.terminal_mode {
                return;
            }
            let row = layout
                .row_at(point)
                .filter(|&index| index < state.snapshot.rows.len());
            if let Some(index) = row {
                let id = selection::row_id(
                    state.application.page().record_key,
                    &state.snapshot.rows[index],
                );
                if !state.selection().contains(&id) {
                    state.selection_anchor.set(Some(id.clone()));
                }
                state.application.update(AppEvent::Context(id));
                state.selected = index;
            }
            let mut items: Vec<_> = if row.is_some() {
                self.all_management_actions()
                    .into_iter()
                    .filter(|(action, _)| action.id != "selection_mode")
                    .collect()
            } else {
                self.management_global_actions()
            };
            items.push((
                ManagementAction {
                    id: "query_refresh".into(),
                    label: i18n::tr!("shell-refresh"),
                    ..Default::default()
                },
                None,
            ));
            self.open_management_action_menu(items);
            return;
        }
        if !matches!(
            mouse.kind,
            ui::MouseEventKind::Down(PointerButton::Left)
                | ui::MouseEventKind::Click(PointerButton::Left)
        ) {
            return;
        }
        if let Some(bar) = bars
            .iter()
            .find(|bar| layout.scrollbar_hit_test(bar, point))
            .copied()
        {
            self.pages.management.management_state.scrollbar_grab =
                Some((bar.target, bar.grab_at(point)));
            self.drag_management_scrollbar(point);
            return;
        }
        if let Some((control, _)) = layout
            .controls
            .iter()
            .find(|(_, area)| area.contains(position))
        {
            self.management_touch_control(*control);
            return;
        }
        if layout.filter.contains(position) {
            self.pages.management.management_state.filtering = true;
            if self
                .management_workspace_model(&self.management_actions())
                .is_some()
            {
                self.focus_management_workspace(ui::components::WorkspaceFocus::Search);
            }
            self.edit_management_filter(InputEvent::Mouse(mouse), layout.filter_input);
            return;
        }
        if self.pages.management.management_state.terminal_mode {
            return;
        }
        if let Some((column, _)) = layout
            .headers
            .iter()
            .find(|(_, area)| area.contains(position))
        {
            self.sort_management(*column);
            return;
        }
        if layout.action_previous.contains(position) || layout.action_next.contains(position) {
            self.page_management_actions(layout.action_next.contains(position));
            return;
        }
        if let Some(index) = layout
            .actions
            .iter()
            .position(|area| area.contains(position))
        {
            self.activate_management_action(layout.action_start + index);
        } else if let Some(index) = layout.row_at(point) {
            use ui::components::ListPointerSelection;
            let multi = self.management_multiselect_available();
            if multi && (mouse.modifiers.alt || mouse.modifiers.hyper || mouse.modifiers.meta) {
                return;
            }
            match ListPointerSelection::from_modifiers(mouse.modifiers, multi, model.selection_mode)
            {
                ListPointerSelection::Range { additive } => {
                    self.select_management_range(index, additive);
                }
                gesture => {
                    self.select_management_row(index, gesture == ListPointerSelection::Toggle)
                }
            }
            self.pages.management.management_state.actions_focused = false;
            self.pages.management.management_state.details_scroll = 0;
            self.pages
                .management
                .management_state
                .details_horizontal_scroll = 0;
            self.pages.management.management_state.action_scroll = None;
            if self
                .management_workspace_model(&self.management_actions())
                .is_some()
            {
                self.focus_management_workspace(ui::components::WorkspaceFocus::List);
            }
        } else if layout.details.contains(position)
            && self
                .management_workspace_model(&self.management_actions())
                .is_some()
        {
            self.focus_management_workspace(ui::components::WorkspaceFocus::Details);
        }
        self.clamp_management_scroll();
    }
}
