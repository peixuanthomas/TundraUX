use super::interaction::ButtonPointerCapture;
use crate::session::overlays::ResolvedExplorerOverlay;
use crate::session::*;

const BUTTON_MAX_PRESS: Duration = Duration::from_millis(500);

impl ShellSession {
    fn active_form_dialog(&self) -> Option<ui::components::FormDialog> {
        self.page_overlay_descriptor()?;
        match self.content_screen() {
            ShellScreen::Settings => self.to_settings_view_model()?.form_dialog(),
            ShellScreen::Management => self.to_management_view_model().form,
            ShellScreen::Logs => self.pages.logs.logs_state.filter_form.clone(),
            ShellScreen::Launcher => self.launcher_run_settings_form().or_else(|| {
                self.pages
                    .launcher
                    .entry_editor
                    .as_ref()
                    .filter(|editor| editor.action != ui::LauncherEntryAction::Icon)
                    .map(ui::LauncherEntryEditor::form)
            }),
            ShellScreen::Explorer => match self.to_explorer_layout_view_model().overlay? {
                ui::ExplorerOverlayViewModel::Archive(form) => Some(form),
                ui::ExplorerOverlayViewModel::Name(dialog) => {
                    Some(dialog.form(self.pages.explorer.explorer_overlay_selection))
                }
                _ => None,
            },
            ShellScreen::Editor if self.config_editor_form_visible() => {
                self.to_management_view_model().form
            }
            ShellScreen::Editor => self
                .pages
                .editor
                .editor_pdf
                .as_ref()
                .and_then(|pdf| pdf.jump.clone())
                .or_else(|| {
                    self.editor_settings_view_model()
                        .map(|settings| settings.dialog())
                }),
            ShellScreen::Clock if !self.clock_read_only() => {
                Some(self.to_clock_view_model().create_dialog?.dialog())
            }
            _ => None,
        }
    }

    pub(in crate::session) fn button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.screen_keyboard.visibility > 0 {
            if let Some(button) = self
                .input_keyboard_layout()
                .buttons
                .iter()
                .find(|button| rect_contains(button.area, point))
            {
                return Some(button.region());
            }
        }
        if let Some(area) = self
            .keyboard_launcher_area()
            .filter(|area| rect_contains(*area, point))
        {
            return Some(ui::components::ButtonRegion {
                id: "input.keyboard".into(),
                area,
                disabled: false,
            });
        }
        if let Some(layout) = self.frame_layout {
            let chrome_button = match self.hit_map.target_at(point) {
                Some(ShellComponent::BackButton) => {
                    layout.back_button.map(|area| ("shell.back", area))
                }
                Some(ShellComponent::TopBar) => Some(("shell.power", layout.title)),
                Some(ShellComponent::FirstRunGuide) => {
                    return Some(ui::first_run_guide_close(layout.main));
                }
                None if self.focused_component() == ShellComponent::FirstRunGuide => return None,
                _ => None,
            };
            if let Some((id, area)) = chrome_button {
                return Some(ui::components::ButtonRegion {
                    id: id.into(),
                    area,
                    disabled: false,
                });
            }
        }
        if self.auto_admin_visible() {
            return self
                .button_regions
                .iter()
                .rev()
                .find(|button| {
                    button.id.as_str().starts_with("aa.") && rect_contains(button.area, point)
                })
                .cloned();
        }
        if self.active_screen() == ShellScreen::FirstRunSetup
            && self.interactive_overlays().is_empty()
        {
            return self.setup_button_at(point);
        }
        if let Some(id) = self.notification_active_modal_id() {
            let prefix = format!("notification.{id}.");
            return self
                .button_regions
                .iter()
                .rev()
                .find(|button| {
                    let notification_action = button.id.as_str().starts_with(&prefix);
                    let modal_back = button.id.as_str() == "shell.back"
                        && self.hit_map.target_at(point) == Some(ShellComponent::BackButton);
                    (notification_action || modal_back) && rect_contains(button.area, point)
                })
                .cloned();
        }
        if self.help_open {
            let ui::NotificationLayout::Dialog(layout) = self.page_help_layout() else {
                return None;
            };
            return layout
                .actions
                .iter()
                .find(|action| rect_contains(action.area, point))
                .map(|action| ui::components::ButtonRegion {
                    id: "notification.page-help.action.close".into(),
                    area: action.area,
                    disabled: false,
                });
        }
        if self.content_screen() == ShellScreen::Home && self.pages.home.context_menu.is_some() {
            return None;
        }
        if rect_contains(self.touch_main(), point)
            && let Some(form) = self.active_form_dialog()
        {
            let layout = form.layout(self.touch_main());
            if layout
                .scrollbars
                .iter()
                .any(|bar| layout.scrollbar_hit_test(bar, point))
            {
                return None;
            }
            return form
                .button_regions(self.touch_main())
                .into_iter()
                .find(|button| rect_contains(button.area, point));
        }
        if self.active_screen() == ShellScreen::Settings
            && self
                .pages
                .settings
                .settings_state
                .as_ref()
                .is_some_and(|state| state.picker.is_some())
            && let Some(layout) = self.current_settings_layout()
        {
            return layout.picker_button_at(point);
        }
        if self.touch_scrollbar_at(point) {
            return None;
        }
        if self.active_screen() == ShellScreen::Management {
            let layout =
                ui::management_layout(self.management_main(), &self.to_management_view_model());
            if self
                .visible_management_bars(&layout)
                .iter()
                .any(|bar| bar.hit_test(point))
            {
                return None;
            }
        }
        if self.active_screen() == ShellScreen::Logs
            && let Some(main) = self.logs_main_area()
            && matches!(
                ui::logs_hit_test(main, &self.to_logs_display_model(), point),
                Some(
                    ui::LogsHitTarget::Scrollbar
                        | ui::LogsHitTarget::DetailScrollbar
                        | ui::LogsHitTarget::MoreScrollbar
                )
            )
        {
            return None;
        }
        if self.active_screen() == ShellScreen::Editor {
            let layout = self.editor_current_layout();
            match layout.hit_test(point.0, point.1) {
                Some(
                    ui::EditorHitTarget::VerticalScrollbar
                    | ui::EditorHitTarget::HorizontalScrollbar
                    | ui::EditorHitTarget::MenuScroll,
                ) => return None,
                Some(ui::EditorHitTarget::MenuAction(
                    ui::EditorMenuAction::ToggleMarkdownReading,
                )) => {
                    return Some(ui::components::ButtonRegion {
                        id: "editor.markdown-reading-toggle".into(),
                        area: layout.markdown_reading_toggle,
                        disabled: false,
                    });
                }
                _ => {}
            }
        }
        if self.resolved_overlay_owner() == Some(ShellComponent::Explorer)
            && matches!(
                self.resolved_explorer_overlay(),
                Some(ResolvedExplorerOverlay::Semantic(
                    ExplorerOverlayMode::ContextMenu { .. } | ExplorerOverlayMode::MoreActions
                ))
            )
            && self.explorer_hit_target_at(point).is_none()
        {
            // Covered toolbar buttons must not consume the outside click.
            return None;
        }
        if self.active_screen() == ShellScreen::Logs
            && self.logs_has_active_overlay()
            && self
                .logs_main_area()
                .is_some_and(|main| rect_contains(main, point))
        {
            // A newly opened modal can still have the previous page's button
            // registry until the next frame. Never capture a covered button.
            return self.logs_button_at(point);
        }
        if self.management_overlay_contains(point) {
            return self.management_button_at(point);
        }
        if self.active_screen() == ShellScreen::Launcher
            && (self.pages.launcher.context_menu.is_some()
                || self.pages.launcher.entry_editor.is_some())
        {
            return self.launcher_entry_button_at(point);
        }
        if self.active_screen() == ShellScreen::Launcher
            && self.pages.launcher.launcher_run_settings.is_some()
            && let ui::ShellLayout::Full { main, .. } =
                self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1))
            && rect_contains(main, point)
        {
            return self.launcher_run_settings_button_at(point);
        }
        if self.resolved_overlay_owner() == Some(ShellComponent::Launcher)
            && self.pages.launcher.launcher_pending_confirmation.is_some()
            && let Some(layout) = self.launcher_content_layout()
            && rect_contains(layout.panel, point)
        {
            let confirmation = layout.confirmation?;
            return [
                ("launcher.confirmation.confirm", confirmation.confirm),
                ("launcher.confirmation.cancel", confirmation.cancel),
            ]
            .into_iter()
            .find(|(_, area)| rect_contains(*area, point))
            .map(|(id, area)| ui::components::ButtonRegion {
                id: id.into(),
                area,
                disabled: false,
            });
        }
        self.management_button_at(point)
            .or_else(|| self.logs_button_at(point))
            .or_else(|| self.table_sort_button_at(point))
            .or_else(|| self.explorer_selection_button_at(point))
            .or_else(|| self.explorer_action_button_at(point))
            .or_else(|| self.explorer_save_button_at(point))
            .or_else(|| {
                if self.active_screen() == ShellScreen::Settings
                    && self.interactive_overlays().is_empty()
                {
                    let layout = self.current_settings_layout()?;
                    if let Some(page) = layout.default_apps {
                        page.button_at(point)
                    } else {
                        layout.update_content?.graph?.button_at(point)
                    }
                } else {
                    None
                }
            })
            .or_else(|| {
                if (self.pages.editor.editor_pdf.is_some()
                    || self.pages.editor.editor_picture_zoom.is_some())
                    && self.hit_map.target_at(point) == Some(ShellComponent::Editor)
                {
                    let layout = self.editor_current_layout();
                    if let Some(pdf) = layout.pdf {
                        return pdf.button_at(point);
                    }
                    let item = layout.status_items.iter().find(|item| {
                        matches!(
                            item.action,
                            ui::EditorMenuAction::ZoomIn | ui::EditorMenuAction::ZoomOut
                        ) && rect_contains(item.area, point)
                    })?;
                    Some(ui::components::ButtonRegion {
                        id: format!("editor.status.{:?}", item.action).into(),
                        disabled: !item.enabled,
                        area: item.area,
                    })
                } else {
                    None
                }
            })
            .or_else(|| {
                self.button_regions
                    .iter()
                    .rev()
                    .find(|button| {
                        button.id.as_str() != "editor.markdown-reading-toggle"
                            && !button.id.as_str().starts_with("settings.update.commit.")
                            && !button.id.as_str().starts_with("settings.default-apps.")
                            && !button.id.as_str().starts_with("explorer.selection.")
                            && !button.id.as_str().starts_with("explorer.toolbar.")
                            && !button.id.as_str().starts_with("explorer.quick.")
                            && !button.id.as_str().starts_with("explorer.context.")
                            && rect_contains(button.area, point)
                    })
                    .cloned()
            })
            .or_else(|| {
                if self.hit_map.target_at(point) == Some(ShellComponent::StatusBar) {
                    return self.frame_layout.and_then(|layout| {
                        layout
                            .status_message
                            .filter(|area| rect_contains(*area, point))
                            .map(|area| ui::components::ButtonRegion {
                                id: "shell.status".into(),
                                area,
                                disabled: false,
                            })
                    });
                }
                // Details rows are drawn as a table, but launch on release just
                // like icon buttons. Use the same layout as their hit testing.
                if self.active_screen() != ShellScreen::Launcher
                    || self.hit_map.target_at(point) != Some(ShellComponent::Launcher)
                {
                    return None;
                }
                let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
                let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
                    return None;
                };
                let model = self.to_launcher_view_model();
                let layout = ui::launcher_layout(main, &model);
                let Some(ui::LauncherHitTarget::Item(index)) = layout.hit_test(point.0, point.1)
                else {
                    return None;
                };
                let item = model.items.get(index)?;
                Some(ui::components::ButtonRegion {
                    id: format!("launcher.item.{}", item.id).into(),
                    area: layout.items.iter().find(|item| item.index == index)?.area,
                    disabled: !model.organizing && item.status != ui::LauncherItemStatus::Ready,
                })
            })
    }

    /// Capture shared buttons before page routing. Existing page actions receive
    /// their press only after a matching release, while text selection and
    /// scrollbars retain their original down/drag/up stream.
    pub(in crate::session) fn prepare_button_input(
        &mut self,
        input: InputEvent,
        received_at: Instant,
    ) -> Option<InputEvent> {
        self.synchronize_overlay_focus();
        self.interaction.completed_button_click_at = None;
        if self.interaction.consumes_opening_repeat(&input) {
            return None;
        }
        self.update_button_input_mode(&input);
        let InputEvent::Mouse(mouse) = input else {
            let escape = matches!(&input, InputEvent::Key(key) if key.key == InputKey::Escape);
            if matches!(
                input,
                InputEvent::FocusLost
                    | InputEvent::Resize { .. }
                    | InputEvent::Key(_)
                    | InputEvent::Paste(_)
            ) {
                if escape {
                    self.interaction.button_capture = None;
                } else {
                    self.cancel_pointer_gestures_for_modal();
                }
                self.last_click = None;
            }
            if matches!(input, InputEvent::FocusLost) {
                self.interaction.pointer_position = None;
                if let Some(editor) = self.pages.editor.initialized_mut() {
                    editor.editor_cursor_acceleration = None;
                }
            }
            if matches!(input, InputEvent::Resize { .. }) {
                self.button_regions.clear();
            }
            return Some(input);
        };
        self.interaction.pointer_position = Some(mouse.coordinates());
        if matches!(
            mouse.kind,
            ui::MouseEventKind::Scroll(_) | ui::MouseEventKind::Down(_)
        ) && !self.is_back_button_press(&input)
        {
            self.pages.home.drag = None;
        }
        // Wheel reports are not button releases. A wheel or a move outside
        // the captured button cancels its pending action permanently.
        if matches!(mouse.kind, ui::MouseEventKind::Scroll(_))
            || (matches!(mouse.kind, ui::MouseEventKind::Moved)
                && self
                    .interaction
                    .button_capture
                    .as_ref()
                    .is_some_and(|capture| {
                        !rect_contains(capture.region.area, mouse.coordinates())
                    }))
        {
            self.interaction.button_capture = None;
            self.notification_pointer_capture = None;
            self.last_click = None;
        }
        if self.notification_has_active_modal() && self.handle_notification_scrollbar(mouse) {
            self.interaction.button_capture = None;
            return None;
        }
        if self.help_open
            && !self.notification_has_active_modal()
            && self.handle_help_scrollbar(mouse)
        {
            self.interaction.button_capture = None;
            return None;
        }
        if self.interactive_overlays().is_empty()
            && (self.handle_home_pointer_scrollbar(&mouse)
                || self.handle_launcher_pointer_scrollbar(&mouse)
                || self.handle_diagnostics_detail_pointer(mouse)
                || self.handle_explorer_scroll_pointer(mouse))
        {
            self.interaction.button_capture = None;
            return None;
        }
        match mouse.kind {
            ui::MouseEventKind::Down(PointerButton::Left) => {
                self.interaction.button_capture = None;
                if let Some(region) = self.button_at(mouse.coordinates()) {
                    if region.disabled {
                        return None;
                    }
                    // Notifications already validate releases; launcher cards
                    // need the original stream to support drag and drop.
                    let text_field = self.active_form_dialog().is_some_and(|form| {
                        form.choice.is_none()
                            && form.fields.iter().enumerate().any(|(index, field)| {
                                field.is_text()
                                    && !field.read_only
                                    && !field.disabled
                                    && ui::management_field_id(&form, index) == region.id.as_str()
                            })
                    });
                    let native_release = text_field
                        || region.id.as_str().starts_with("notification.")
                            && region.id.as_str() != "notification.page-help.action.close"
                        || self.pages.home.editing()
                            && region.id.as_str().starts_with("home.entry.")
                        || region.id.as_str().starts_with("launcher.item.")
                        || region.id.as_str().starts_with("editor.video.")
                        || region.id.as_str().starts_with("web.")
                        || region.id.as_str().starts_with("script.");
                    let point = mouse.coordinates();
                    self.interaction.button_capture = Some(ButtonPointerCapture {
                        item: self.content_item_at(self.hit_map.target_at(point), point),
                        region,
                        page: self.active_page_id(),
                        overlay: self
                            .active_overlay_descriptor()
                            .filter(|overlay| overlay.kind != ui::MotionOverlayKind::Toast)
                            .map(|overlay| overlay.id),
                        input: mouse,
                        pressed_at: received_at,
                        native_release,
                        activate_on_release: false,
                    });
                    if !native_release {
                        return None;
                    }
                }
            }
            ui::MouseEventKind::Up(PointerButton::Left) => {
                if let Some(capture) = self.interaction.button_capture.take() {
                    let held = received_at.saturating_duration_since(capture.pressed_at);
                    let matches_button = held <= BUTTON_MAX_PRESS
                        && capture.page == self.active_page_id()
                        && capture.overlay
                            == self
                                .active_overlay_descriptor()
                                .filter(|overlay| overlay.kind != ui::MotionOverlayKind::Toast)
                                .map(|overlay| overlay.id)
                        && self.button_at(mouse.coordinates()).as_ref() == Some(&capture.region)
                        && capture.item
                            == self.content_item_at(
                                self.hit_map.target_at(mouse.coordinates()),
                                mouse.coordinates(),
                            );
                    if capture.native_release {
                        if capture.activate_on_release && matches_button {
                            return Some(InputEvent::Mouse(MouseInput {
                                kind: ui::MouseEventKind::Click(PointerButton::Left),
                                ..mouse
                            }));
                        }
                        if !matches_button {
                            self.notification_history.pressed = None;
                            self.notification_pointer_capture = None;
                        }
                        return Some(input);
                    }
                    if matches_button {
                        self.interaction.completed_button_click_at = Some(received_at);
                        return Some(InputEvent::Mouse(MouseInput {
                            position: mouse.position,
                            ..capture.input
                        }));
                    }
                    return None;
                }
            }
            ui::MouseEventKind::Down(_) => {
                self.interaction.button_capture = None;
                self.notification_pointer_capture = None;
            }
            ui::MouseEventKind::Drag(PointerButton::Left) => {
                self.last_click = None;
                if self
                    .interaction
                    .button_capture
                    .as_ref()
                    .is_some_and(|capture| capture.region.id.as_str().starts_with("notification."))
                {
                    self.interaction.button_capture = None;
                }
                if let Some(capture) = &mut self.interaction.button_capture {
                    capture.activate_on_release = false;
                }
                if let Some(capture) = &self.interaction.button_capture
                    && !capture.native_release
                {
                    self.interaction.button_capture = None;
                    return None;
                }
            }
            _ => {}
        }
        Some(input)
    }
}
