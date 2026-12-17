use super::*;
use crate::session::*;
use tundra_sdk::{document::commands::from_key, help::Key};

impl ShellSession {
    pub(in crate::session) fn editor_local_back(
        &self,
        escape: &KeyInput,
    ) -> Option<(workspace_protocol::BackAction, (RoutedTarget, ShellCommand))> {
        use workspace_protocol::BackAction;
        let editor = &self.pages.editor;
        let action = if editor.editor_search_bar.is_some()
            || editor.editor_load_state.is_some()
            || matches!(
                editor.editor_focus,
                ui::EditorFocus::MenuBar | ui::EditorFocus::MarkdownReadingToggle
            ) {
            BackAction::Cancel
        } else if editor.script.source_view.is_some() {
            BackAction::PreviousPage
        } else {
            return None;
        };
        Some((
            action,
            (
                RoutedTarget::Component(ShellComponent::Editor),
                ShellCommand::EditorKey(escape.clone()),
            ),
        ))
    }

    #[cfg(test)]
    pub(in crate::session) fn handle_editor_key(&mut self, key: KeyInput, platform: &dyn Platform) {
        self.handle_editor_key_at(key, platform, Instant::now());
    }

    pub(in crate::session) fn handle_editor_key_at(
        &mut self,
        key: KeyInput,
        platform: &dyn Platform,
        received_at: Instant,
    ) {
        if self.pages.editor.editor_video.is_some() && self.pages.editor.editor_load_state.is_none()
        {
            self.handle_editor_video_key(&key, platform);
            return;
        }
        if self.pages.editor.editor_pdf.is_some() && self.pages.editor.editor_load_state.is_none() {
            self.handle_editor_pdf_key(&key, platform);
            return;
        }
        if self.handle_script_key(&key, platform) {
            return;
        }
        if self.current_vim_install().is_some() {
            if key.phase == InputPhase::Press
                && matches!(
                    key.key,
                    InputKey::Escape | InputKey::Enter | InputKey::Space
                )
            {
                self.cancel_vim_install();
            }
            return;
        }
        if self.config_editor_form_visible() {
            self.handle_management_key(&key);
            return;
        }
        if key.phase == InputPhase::Press
            && key.modifiers.control
            && let InputKey::F(number) = key.key
            && let Some(ui::EditorMenuAction::Config(action)) = from_key(Key::CtrlFunction(number))
        {
            self.config_editor_action(action);
            return;
        }
        let cursor_direction = editor_cursor_direction(&key);
        if key.phase == InputPhase::Release {
            if self
                .pages
                .editor
                .editor_cursor_acceleration
                .is_some_and(|state| Some(state.direction) == cursor_direction)
            {
                self.pages.editor.editor_cursor_acceleration = None;
            }
            return;
        }
        if !key.phase.is_press_like() {
            return;
        }
        let repeated = key.phase == InputPhase::Repeat;
        if self.pages.editor.editor_settings_dialog.is_some() {
            self.pages.editor.editor_cursor_acceleration = None;
            self.handle_editor_settings_key(&key, repeated);
            return;
        }
        if self.handle_edit_menu_key(&key, platform) {
            return;
        }
        if self.handle_edit_search_key(&key) {
            return;
        }
        if cursor_direction.is_none() {
            self.pages.editor.editor_cursor_acceleration = None;
        }
        let vim_toggle = matches!(key.key, InputKey::F(number)
            if from_key(Key::function(number)) == Some(ui::EditorMenuAction::ToggleVim));
        if self.editor_vim_terminal.is_some()
            && vim_toggle
            && !key.has_non_shift_modifier()
            && !key.modifiers.shift
        {
            if !repeated {
                // The native host exports only after its pending save is acknowledged.
                // Queue the request now so an in-flight save cannot swallow F8.
                self.toggle_editor_vim();
            }
            return;
        }
        if self.pages.editor.editor_save_state.is_some() {
            if key.key == InputKey::Escape && !repeated {
                self.request_editor_close(platform);
            }
            return;
        }
        if self.pages.editor.editor_load_state.is_some() {
            if key.key == InputKey::Escape && !repeated {
                self.cancel_editor_load();
            }
            return;
        }
        if self.handle_editor_picture_key(&key) {
            return;
        }
        if vim_toggle && !key.has_non_shift_modifier() {
            if !repeated {
                self.toggle_editor_vim();
            }
            return;
        }
        if matches!(key.key, InputKey::Char('r' | 'R'))
            && key.modifiers == InputModifiers::none()
            && self
                .pages
                .editor
                .editor_read_session
                .as_ref()
                .is_some_and(|session| matches!(session.reload, EditorReloadPolicy::Log { .. }))
        {
            if !repeated {
                self.reload_log_editor();
            }
            return;
        }
        if let InputKey::F(number) = key.key
            && let Some(
                action @ (ui::EditorMenuAction::FindNext | ui::EditorMenuAction::FindPrevious),
            ) = from_key(if key.modifiers.shift {
                Key::ShiftFunction(number)
            } else {
                Key::function(number)
            })
        {
            self.activate_editor_menu_action(action, platform);
            return;
        }
        if let InputKey::Char(character) = key.key {
            let letter = character.to_ascii_lowercase();
            let early_action = if key.modifiers.alt {
                from_key(Key::Alt(letter))
            } else if key.modifiers.control && key.modifiers.shift {
                from_key(Key::CtrlShift(letter))
            } else {
                None
            };
            if let Some(action) = early_action {
                if !repeated || action == ui::EditorMenuAction::FormatJson {
                    self.activate_editor_menu_action(action, platform);
                }
                return;
            }
        }
        if key.key == InputKey::Escape {
            if repeated {
                return;
            }
            if self.pages.editor.editor_quick_menu_anchor.take().is_some() {
                self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                return;
            }
            if self.pages.editor.editor_open_menu.take().is_some()
                || self
                    .pages
                    .editor
                    .editor_selected_toolbar_action
                    .take()
                    .is_some()
            {
                self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                return;
            }
        }
        self.pages.editor.editor_open_menu = None;
        self.pages.editor.editor_selected_toolbar_action = None;
        self.pages.editor.editor_quick_menu_anchor = None;
        if key.key == InputKey::F(6) {
            self.pages.editor.editor_focus = match self.pages.editor.editor_focus {
                ui::EditorFocus::MenuBar | ui::EditorFocus::MarkdownReadingToggle => {
                    ui::EditorFocus::Canvas
                }
                ui::EditorFocus::Toolbar => ui::EditorFocus::Canvas,
                ui::EditorFocus::Canvas => ui::EditorFocus::MenuBar,
                ui::EditorFocus::StatusBar => ui::EditorFocus::MenuBar,
            };
            return;
        }
        // Keyboard editing always returns the live caret to the document after
        // a pointer interaction with a menu or toolbar.
        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
        if key.key == InputKey::Enter
            && key.modifiers.is_control_only()
            && let Some(state) = self.app.editor_state()
            && let Some(url) = state.rich_cursor().and_then(|pos| state.web_link_at(pos))
        {
            self.open_browser(Some(url));
            return;
        }
        if self.handle_editor_vim_key(&key, platform) {
            return;
        }
        if let Some(state) = self.app.editor_state().filter(|state| {
            state.is_scrollable_picture()
                || (state.is_markdown_reading() && state.mode == document_engine::EditorMode::Rich)
        }) && (key.modifiers == InputModifiers::default()
            || (key.modifiers.is_control_only()
                && matches!(key.key, InputKey::Home | InputKey::End)))
            && matches!(
                key.key,
                InputKey::Up
                    | InputKey::Down
                    | InputKey::PageUp
                    | InputKey::PageDown
                    | InputKey::Home
                    | InputKey::End
            )
        {
            let layout = self.editor_current_layout();
            let last = layout
                .document_line_count
                .saturating_sub(layout.visible_capacity);
            let page = layout.visible_capacity.saturating_sub(1).max(1);
            let top = match key.key {
                InputKey::Up => Some(layout.visible_start.saturating_sub(1)),
                InputKey::Down => Some(layout.visible_start.saturating_add(1).min(last)),
                InputKey::PageUp => Some(layout.visible_start.saturating_sub(page)),
                InputKey::PageDown => Some(layout.visible_start.saturating_add(page).min(last)),
                InputKey::Home => Some(0),
                InputKey::End => Some(last),
                _ => None,
            };
            if let Some(top_line) = top {
                if let Some(window) = layout.picture_window {
                    let offset = [window.offset[0], top_line as u32];
                    self.pages
                        .editor
                        .editor_picture_zoom
                        .as_mut()
                        .unwrap()
                        .pan_to(window, offset);
                } else {
                    let mut viewport = state.viewport;
                    viewport.top_line = top_line;
                    self.app.dispatch_at(
                        crate::host_state::SessionCommand::SetEditorViewport(viewport),
                        received_at,
                    );
                }
                return;
            }
        }
        let mac_command = platform.kind() == PlatformKind::Macos
            && key.modifiers.super_key
            && !key.modifiers.is_control()
            && !key.modifiers.alt;
        let mac_option = platform.kind() == PlatformKind::Macos
            && key.modifiers.alt
            && !key.modifiers.is_control()
            && !key.modifiers.super_key;
        if mac_command && key.key == InputKey::Backspace {
            if self
                .app
                .editor_state()
                .is_some_and(|state| state.is_read_only())
            {
                return;
            }
            if self
                .app
                .editor_state()
                .is_some_and(|state| !state.has_selection())
            {
                self.apply_editor_command(
                    document_engine::EditorCommand::MoveCursor {
                        movement: document_engine::CursorMove::LineStart,
                        extend_selection: true,
                    },
                    platform,
                );
            }
            self.apply_editor_command(document_engine::EditorCommand::DeleteSelection, platform);
            return;
        }
        if mac_option {
            let command = match key.key {
                InputKey::Left | InputKey::Right => document_engine::EditorCommand::MoveCursor {
                    movement: if key.key == InputKey::Left {
                        document_engine::CursorMove::WordLeft
                    } else {
                        document_engine::CursorMove::WordRight
                    },
                    extend_selection: key.modifiers.shift,
                },
                InputKey::Backspace | InputKey::Delete => {
                    document_engine::EditorCommand::DeleteWord {
                        backwards: key.key == InputKey::Backspace,
                    }
                }
                _ => return,
            };
            self.apply_editor_command(command, platform);
            return;
        }
        let command_key = key.modifiers.is_control()
            || (platform.kind() == PlatformKind::Macos && key.modifiers.super_key);
        if command_key {
            if matches!(key.key, InputKey::Tab | InputKey::BackTab) {
                let pages = self.editor_document_pages();
                if pages.len() > 1 {
                    self.activate_editor_document_page(
                        pages[if key.modifiers.shift {
                            pages.len() - 1
                        } else {
                            1
                        }],
                    );
                }
                return;
            }
            if matches!(key.key, InputKey::Backspace | InputKey::Delete) {
                self.apply_editor_command(
                    document_engine::EditorCommand::DeleteWord {
                        backwards: key.key == InputKey::Backspace,
                    },
                    platform,
                );
                return;
            }
            let navigation = match key.key {
                InputKey::Left if mac_command => Some(document_engine::CursorMove::LineStart),
                InputKey::Right if mac_command => Some(document_engine::CursorMove::LineEnd),
                InputKey::Up if mac_command => Some(document_engine::CursorMove::DocumentStart),
                InputKey::Down if mac_command => Some(document_engine::CursorMove::DocumentEnd),
                InputKey::Left => Some(document_engine::CursorMove::WordLeft),
                InputKey::Right => Some(document_engine::CursorMove::WordRight),
                InputKey::Home => Some(document_engine::CursorMove::DocumentStart),
                InputKey::End => Some(document_engine::CursorMove::DocumentEnd),
                _ => None,
            };
            if let Some(movement) = navigation {
                if mac_command && !key.modifiers.shift {
                    self.apply_editor_command(
                        document_engine::EditorCommand::ClearSelection,
                        platform,
                    );
                }
                self.apply_editor_command(
                    document_engine::EditorCommand::MoveCursor {
                        movement,
                        extend_selection: key.modifiers.shift,
                    },
                    platform,
                );
                return;
            }
            // Navigation and text editing may repeat while a key is held, but
            // document and clipboard actions must run once per physical key
            // press. In particular, a repeated Ctrl+W must never close a newly
            // opened document after the first close has already completed.
            if repeated {
                return;
            }
            if let InputKey::Char(character) = key.key
                && let Some(action) =
                    tundra_sdk::document::commands::primary_action(character, key.modifiers.shift)
            {
                self.activate_editor_menu_action(action, platform);
            }
            return;
        }

        if let Some(direction) = cursor_direction {
            let movement = match direction {
                EditorCursorDirection::Left => document_engine::CursorMove::Left,
                EditorCursorDirection::Right => document_engine::CursorMove::Right,
                EditorCursorDirection::Up => document_engine::CursorMove::Up,
                EditorCursorDirection::Down => document_engine::CursorMove::Down,
            };
            let step_count = self.editor_cursor_step_count(direction, key.phase, received_at);
            for _ in 0..step_count {
                self.apply_editor_command(
                    document_engine::EditorCommand::MoveCursor {
                        movement,
                        extend_selection: key.modifiers.shift,
                    },
                    platform,
                );
            }
            return;
        }

        let command = match key.key {
            InputKey::Escape => {
                return self
                    .request_document_action(tundra_sdk::document::Request::Close, platform);
            }
            InputKey::Enter => document_engine::EditorCommand::InsertNewline,
            InputKey::Backspace => document_engine::EditorCommand::Backspace,
            InputKey::Delete => document_engine::EditorCommand::DeleteForward,
            InputKey::Tab | InputKey::BackTab => document_engine::EditorCommand::Indent {
                width: self.pages.editor.editor_indent_width,
                tabs: self.pages.editor.editor_indent_tabs,
                outdent: key.key == InputKey::BackTab || key.modifiers.shift,
            },
            InputKey::Home => document_engine::EditorCommand::MoveCursor {
                movement: document_engine::CursorMove::LineStart,
                extend_selection: key.modifiers.shift,
            },
            InputKey::End => document_engine::EditorCommand::MoveCursor {
                movement: document_engine::CursorMove::LineEnd,
                extend_selection: key.modifiers.shift,
            },
            InputKey::PageUp | InputKey::PageDown => {
                let layout = self.editor_current_layout();
                let capacity = layout.visible_capacity.saturating_sub(2).max(1);
                let source_layout = (!self.pages.editor.script_enabled()
                    && self.editor_vim_terminal.is_none()
                    && layout.mode == document_engine::EditorMode::Source)
                    .then_some(&layout);
                let movement = if key.key == InputKey::PageUp {
                    document_engine::CursorMove::Up
                } else {
                    document_engine::CursorMove::Down
                };
                for _ in 0..capacity {
                    self.apply_editor_command_with_layout(
                        document_engine::EditorCommand::MoveCursor {
                            movement,
                            extend_selection: key.modifiers.shift,
                        },
                        source_layout,
                        platform,
                    );
                }
                return;
            }
            InputKey::Char(character) if !key.has_non_shift_modifier() => {
                document_engine::EditorCommand::InsertText(character.to_string())
            }
            _ => return,
        };
        self.apply_editor_command(command, platform);
    }

    pub(in crate::session) fn toggle_editor_wrap(&mut self) {
        if self
            .app
            .editor_state()
            .is_some_and(EditorState::is_markdown_reading)
        {
            return;
        }
        self.pages.editor.editor_soft_wrap = !self.pages.editor.editor_soft_wrap;
        if let Some(mut viewport) = self.app.editor_state().map(|s| s.viewport) {
            viewport.top_line = 0;
            viewport.left_column = 0;
            self.app.dispatch_at(
                crate::host_state::SessionCommand::SetEditorViewport(viewport),
                Instant::now(),
            );
        }
        self.reveal_source_caret();
    }

    pub(in crate::session) fn editor_cursor_step_count(
        &mut self,
        direction: EditorCursorDirection,
        phase: InputPhase,
        received_at: Instant,
    ) -> u8 {
        let config = self.current_editor_config();
        if !config.cursor_acceleration_enabled {
            self.pages.editor.editor_cursor_acceleration = None;
            return 1;
        }
        let starts_new_hold = self
            .pages
            .editor
            .editor_cursor_acceleration
            .is_none_or(|state| {
                state.direction != direction
                    || (phase == InputPhase::Press
                        && (state.reports_repeat
                            || received_at.saturating_duration_since(state.last_event_at)
                                > EDITOR_CURSOR_LEGACY_REPEAT_GAP))
            });
        if starts_new_hold {
            self.pages.editor.editor_cursor_acceleration = Some(EditorCursorAccelerationState {
                direction,
                started_at: received_at,
                last_event_at: received_at,
                reports_repeat: phase == InputPhase::Repeat,
            });
            return 1;
        }
        let Some(state) = self.pages.editor.editor_cursor_acceleration.as_mut() else {
            return 1;
        };
        state.last_event_at = received_at;
        state.reports_repeat |= phase == InputPhase::Repeat;
        let held_ms = received_at
            .saturating_duration_since(state.started_at)
            .as_millis();
        let delay_ms = u128::from(config.cursor_acceleration_delay_ms);
        if held_ms <= delay_ms {
            return 1;
        }
        let maximum = match direction {
            EditorCursorDirection::Left | EditorCursorDirection::Right => {
                config.cursor_horizontal_max_step
            }
            EditorCursorDirection::Up | EditorCursorDirection::Down => {
                config.cursor_vertical_max_step
            }
        }
        .max(1);
        let ramp_ms = u128::from(config.cursor_acceleration_ramp_ms.max(1));
        let accelerated_ms = held_ms.saturating_sub(delay_ms).min(ramp_ms);
        let numerator = u128::from(maximum.saturating_sub(1))
            .saturating_mul(accelerated_ms)
            .saturating_mul(accelerated_ms);
        let denominator = ramp_ms.saturating_mul(ramp_ms).max(1);
        let extra = numerator.saturating_add(denominator - 1) / denominator;
        1u8.saturating_add(extra as u8).min(maximum)
    }

    pub(in crate::session) fn handle_editor_paste(&mut self, value: String) {
        if self.pages.editor.editor_video.is_some() {
            return;
        }
        if self.pages.editor.editor_pdf.is_some() {
            self.handle_editor_pdf_form(InputEvent::Paste(value));
            return;
        }
        if self.script_paste(value.clone()) {
            return;
        }
        if self.config_editor_form_visible() {
            self.handle_management_paste(&value);
            return;
        }
        if self.handle_edit_search_paste(&value) {
            return;
        }
        self.pages.editor.editor_cursor_acceleration = None;
        self.pages.editor.editor_quick_menu_anchor = None;
        let platform = platform::native_platform();
        self.apply_editor_command(
            document_engine::EditorCommand::Paste(value),
            platform.as_ref(),
        );
    }

    pub(in crate::session) fn handle_editor_pointer(
        &mut self,
        mouse: MouseInput,
        platform: &dyn Platform,
    ) {
        if self.pages.editor.editor_video.is_some() && self.pages.editor.editor_load_state.is_none()
        {
            self.handle_editor_video_pointer(mouse, platform);
            return;
        }
        if self.pages.editor.editor_pdf.is_some() && self.pages.editor.editor_load_state.is_none() {
            self.handle_editor_pdf_pointer(mouse, platform);
            return;
        }
        if self.handle_script_pointer(mouse, platform) {
            return;
        }
        if self.current_vim_install().is_some() {
            let cancel = ui::editor_vim_install_layout(self.editor_current_layout().area).1;
            if matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
                && cancel.contains((mouse.column(), mouse.row()).into())
            {
                self.cancel_vim_install();
            }
            return;
        }
        if self.config_editor_form_visible() {
            self.handle_management_pointer(mouse);
            return;
        }
        let coordinates = mouse.coordinates();
        let (hit, document_hit) = self.editor_hit_targets_at(coordinates);
        let markdown_reading = self
            .app
            .editor_state()
            .is_some_and(EditorState::is_markdown_reading);
        if self.pages.editor.editor_context_menu_anchor.is_some()
            && self.pages.editor.editor_open_menu.is_some()
            && matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
            && !matches!(
                hit,
                Some(
                    ui::EditorHitTarget::MenuAction(_)
                        | ui::EditorHitTarget::MenuPopup
                        | ui::EditorHitTarget::MenuScroll
                )
            )
        {
            self.pages.editor.editor_open_menu = None;
            self.pages.editor.editor_context_menu_anchor = None;
            self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
            return;
        }
        if let Some(menu) = self.pages.editor.editor_open_menu {
            let count = ui::editor_menu_actions(menu).len();
            if let ui::MouseEventKind::Scroll(direction) = mouse.kind {
                self.pages.editor.editor_menu_index =
                    if matches!(direction, ScrollDirection::Up | ScrollDirection::Left) {
                        self.pages.editor.editor_menu_index.saturating_sub(1)
                    } else {
                        self.pages
                            .editor
                            .editor_menu_index
                            .saturating_add(1)
                            .min(count.saturating_sub(1))
                    };
                return;
            }
            if hit == Some(ui::EditorHitTarget::MenuScroll)
                && matches!(
                    mouse.kind,
                    ui::MouseEventKind::Down(PointerButton::Left)
                        | ui::MouseEventKind::Drag(PointerButton::Left)
                )
            {
                if let Some(track) = self.editor_current_layout().menu_scrollbar {
                    self.pages.editor.editor_menu_index =
                        usize::from(mouse.row().saturating_sub(track.y))
                            .saturating_mul(count.saturating_sub(1))
                            / usize::from(track.height.saturating_sub(1).max(1));
                }
                return;
            }
        }
        if !matches!(
            mouse,
            MouseInput {
                kind: ui::MouseEventKind::Moved,
                ..
            }
        ) {
            self.pages.editor.editor_cursor_acceleration = None;
        }
        if self.pages.editor.editor_settings_dialog.is_some() {
            self.handle_editor_settings_form(InputEvent::Mouse(mouse));
            return;
        }

        match mouse {
            MouseInput {
                kind: ui::MouseEventKind::Moved,
                ..
            } => {
                self.hovered_component = hit.map(|_| ShellComponent::Editor);
            }
            MouseInput {
                kind: ui::MouseEventKind::Scroll(direction),
                ..
            } => {
                self.pages.editor.editor_quick_menu_anchor = None;
                let delta = match direction {
                    ScrollDirection::Up => [0, -3],
                    ScrollDirection::Down => [0, 3],
                    ScrollDirection::Left => [-4, 0],
                    ScrollDirection::Right => [4, 0],
                };
                if self.pan_editor_picture(delta) {
                    return;
                }
                if let Some(state) = self.app.editor_state() {
                    if markdown_reading && state.mode == document_engine::EditorMode::Source {
                        return;
                    }
                    let mut viewport = state.viewport;
                    let max_top = if state.is_scrollable_picture() || markdown_reading {
                        let layout = self.editor_current_layout();
                        viewport.top_line = layout.visible_start;
                        layout
                            .document_line_count
                            .saturating_sub(layout.visible_capacity)
                    } else {
                        usize::MAX
                    };
                    match direction {
                        ScrollDirection::Up => {
                            viewport.top_line = viewport.top_line.saturating_sub(3);
                        }
                        ScrollDirection::Down => {
                            viewport.top_line = viewport.top_line.saturating_add(3).min(max_top);
                        }
                        ScrollDirection::Left => {
                            viewport.left_column = viewport.left_column.saturating_sub(4);
                        }
                        ScrollDirection::Right => {
                            viewport.left_column = viewport.left_column.saturating_add(4);
                        }
                    }
                    self.app.dispatch_at(
                        crate::host_state::SessionCommand::SetEditorViewport(viewport),
                        Instant::now(),
                    );
                }
            }
            MouseInput {
                kind: ui::MouseEventKind::Down(PointerButton::Left),
                modifiers,
                ..
            } => {
                if !matches!(hit, Some(ui::EditorHitTarget::QuickMenuPopup)) {
                    self.pages.editor.editor_quick_menu_anchor = None;
                }
                match hit {
                    Some(ui::EditorHitTarget::Search(control)) => {
                        self.focus_edit_search_pointer(control, mouse);
                    }
                    Some(ui::EditorHitTarget::QuickMenuAction(action)) => {
                        self.activate_editor_quick_action(action, platform);
                        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                    }
                    Some(ui::EditorHitTarget::QuickMenuPopup) => {}
                    Some(ui::EditorHitTarget::Menu(menu)) => {
                        self.pages.editor.editor_context_menu_anchor = None;
                        if menu == ui::EditorMenu::Settings {
                            self.open_editor_settings();
                        } else {
                            self.pages.editor.editor_selected_menu = menu;
                            self.pages.editor.editor_menu_index = 0;
                            self.pages.editor.editor_focus = ui::EditorFocus::MenuBar;
                            self.pages.editor.editor_open_menu =
                                (self.pages.editor.editor_open_menu != Some(menu)).then_some(menu);
                        }
                    }
                    Some(ui::EditorHitTarget::MenuAction(action)) => {
                        self.pages.editor.editor_open_menu = None;
                        self.pages.editor.editor_selected_toolbar_action = None;
                        self.activate_editor_menu_action(action, platform);
                    }
                    Some(ui::EditorHitTarget::MenuPopup) => {}
                    Some(ui::EditorHitTarget::MenuScroll) => {}
                    Some(ui::EditorHitTarget::Toolbar(action)) => {
                        self.pages.editor.editor_open_menu = None;
                        self.pages.editor.editor_selected_toolbar_action = Some(action);
                        self.activate_editor_toolbar(action, platform);
                        self.pages.editor.editor_selected_toolbar_action = None;
                        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                    }
                    Some(ui::EditorHitTarget::Mode(mode)) => {
                        self.pages.editor.editor_open_menu = None;
                        self.apply_editor_command(
                            document_engine::EditorCommand::SetMode(mode),
                            platform,
                        );
                        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                    }
                    Some(ui::EditorHitTarget::TableEdge { .. }) => {
                        self.notify_status(i18n::msg!(
                            "shell-switch-to-rich-mode-to-edit-table-structure"
                        ));
                    }
                    Some(ui::EditorHitTarget::RichTableEdge { table_id, edge }) => {
                        self.edit_editor_table_edge(
                            table_id,
                            edge,
                            document_engine::TableColumnEdit::Insert,
                            platform,
                        );
                    }
                    Some(ui::EditorHitTarget::TableResize { .. }) => {
                        self.notify_status(i18n::msg!(
                            "shell-switch-to-rich-mode-to-resize-table-columns"
                        ));
                    }
                    Some(ui::EditorHitTarget::RichTableResize {
                        table_id,
                        column_index,
                        width,
                    }) => {
                        self.pages.editor.editor_open_menu = None;
                        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                        self.pages.editor.editor_drag_anchor = None;
                        self.pages.editor.editor_table_resize = Some(EditorTableResizeState {
                            table_id,
                            column_index,
                            start_x: coordinates.0,
                            start_width: width,
                        });
                        self.notify_status(i18n::msg!(
                            "shell-resizing-table-column-arg1-width-cells",
                            arg1 = column_index + 1,
                            width = width
                        ));
                    }
                    Some(ui::EditorHitTarget::Canvas(position)) => {
                        if let Some(search) = &mut self.pages.editor.editor_search_bar {
                            search.focus = None;
                        }
                        self.pages.editor.editor_open_menu = None;
                        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                        let rich_mode = self
                            .app
                            .editor_state()
                            .is_some_and(|state| state.mode == document_engine::EditorMode::Rich);
                        let position = match document_hit {
                            Some(hit) if hit.editable => match hit.position {
                                ui::EditorDocumentPosition::Rich(position) => {
                                    document_engine::EditorPosition::Rich(position)
                                }
                                ui::EditorDocumentPosition::Source(offset) => {
                                    document_engine::EditorPosition::Source(offset)
                                }
                            },
                            _ if markdown_reading => return,
                            Some(_) => {
                                self.notify_status(i18n::msg!(
                                        "shell-this-rich-decoration-is-not-directly-editable-click-its-text"
                                    ));
                                return;
                            }
                            None if rich_mode => {
                                self.notify_status(i18n::msg!(
                                    "shell-this-rich-cell-has-no-editable-text-position"
                                ));
                                return;
                            }
                            None => self
                                .app
                                .editor_state()
                                .and_then(|state| {
                                    state.source_offset(position.line, position.column)
                                })
                                .map(document_engine::EditorPosition::Source)
                                .unwrap_or(document_engine::EditorPosition::Source(0)),
                        };
                        self.pages.editor.editor_drag_anchor = Some(position);
                        self.apply_editor_command(
                            document_engine::EditorCommand::MoveTo {
                                position,
                                extend_selection: modifiers.shift,
                            },
                            platform,
                        );
                    }
                    Some(ui::EditorHitTarget::Reload) => self.reload_log_editor(),
                    Some(ui::EditorHitTarget::StatusBar) => {
                        self.pages.editor.editor_open_menu = None;
                        self.pages.editor.editor_focus = ui::EditorFocus::StatusBar;
                    }
                    Some(ui::EditorHitTarget::VerticalScrollbar) => {
                        self.pages.editor.editor_open_menu = None;
                        self.begin_editor_scrollbar_drag(coordinates, ScrollbarAxis::Vertical);
                    }
                    Some(ui::EditorHitTarget::HorizontalScrollbar) => {
                        self.pages.editor.editor_open_menu = None;
                        self.begin_editor_scrollbar_drag(coordinates, ScrollbarAxis::Horizontal);
                    }
                    Some(ui::EditorHitTarget::Pdf(_))
                    | Some(ui::EditorHitTarget::SettingsControl(_))
                    | Some(ui::EditorHitTarget::SettingsField(_))
                    | Some(ui::EditorHitTarget::SettingsDialog) => {}
                    None => self.pages.editor.editor_open_menu = None,
                }
            }
            MouseInput {
                kind: ui::MouseEventKind::Down(PointerButton::Right),
                ..
            } => {
                self.pages.editor.editor_quick_menu_anchor = None;
                if let Some(ui::EditorHitTarget::RichTableEdge { table_id, edge }) = hit {
                    self.edit_editor_table_edge(
                        table_id,
                        edge,
                        document_engine::TableColumnEdit::Remove,
                        platform,
                    );
                    return;
                }
                if matches!(hit, Some(ui::EditorHitTarget::Canvas(_)))
                    && self.editor_quick_menu_is_available()
                {
                    self.pages.editor.editor_open_menu = None;
                    self.pages.editor.editor_selected_toolbar_action = None;
                    self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                    self.pages.editor.editor_quick_menu_anchor = Some(coordinates);
                } else if let Some(ui::EditorHitTarget::Canvas(position)) = hit {
                    if let Some(state) = self.app.editor_state()
                        && !state.has_selection()
                        && state.mode == document_engine::EditorMode::Source
                        && let Some(offset) = state.source_offset(position.line, position.column)
                    {
                        self.apply_editor_command(
                            document_engine::EditorCommand::MoveTo {
                                position: document_engine::EditorPosition::Source(offset),
                                extend_selection: false,
                            },
                            platform,
                        );
                    }
                    self.open_editor_context_menu(coordinates);
                }
            }
            MouseInput {
                kind: ui::MouseEventKind::Drag(PointerButton::Left),
                ..
            } => {
                self.pages.editor.editor_quick_menu_anchor = None;
                if matches!(self.scrollbar_drag, Some(ScrollbarDragState::Editor { .. })) {
                    self.drag_editor_scrollbar(coordinates);
                    return;
                }
                if self.pages.editor.editor_table_resize.is_some() {
                    self.resize_editor_table_column(coordinates.0);
                    return;
                }
                if let Some(ui::EditorHitTarget::Canvas(position)) = hit {
                    if markdown_reading && self.pages.editor.editor_drag_anchor.is_none() {
                        return;
                    }
                    let rich_mode = self
                        .app
                        .editor_state()
                        .is_some_and(|state| state.mode == document_engine::EditorMode::Rich);
                    let position = match document_hit {
                        Some(hit) if hit.editable => match hit.position {
                            ui::EditorDocumentPosition::Rich(position) => {
                                document_engine::EditorPosition::Rich(position)
                            }
                            ui::EditorDocumentPosition::Source(offset) => {
                                document_engine::EditorPosition::Source(offset)
                            }
                        },
                        _ if markdown_reading => return,
                        Some(_) => {
                            self.notify_status(i18n::msg!(
                                "shell-rich-selection-can-only-start-on-editable-text"
                            ));
                            return;
                        }
                        None if rich_mode => {
                            self.notify_status(i18n::msg!(
                                "shell-this-rich-cell-has-no-editable-text-position"
                            ));
                            return;
                        }
                        None => self
                            .app
                            .editor_state()
                            .and_then(|state| state.source_offset(position.line, position.column))
                            .map(document_engine::EditorPosition::Source)
                            .unwrap_or(document_engine::EditorPosition::Source(0)),
                    };
                    self.apply_editor_command(
                        document_engine::EditorCommand::MoveTo {
                            position,
                            extend_selection: true,
                        },
                        platform,
                    );
                }
            }
            MouseInput {
                kind: ui::MouseEventKind::Up(PointerButton::Left),
                ..
            } => {
                self.clear_editor_scrollbar_drag();
                let anchor = self.pages.editor.editor_drag_anchor.take();
                self.pages.editor.editor_table_resize = None;
                if (markdown_reading || mouse.modifiers.is_control())
                    && !mouse.modifiers.shift
                    && let Some(document_engine::EditorPosition::Rich(start)) = anchor
                    && let Some(ui::EditorDocumentHit {
                        position: ui::EditorDocumentPosition::Rich(end),
                        ..
                    }) = document_hit
                    && start == end
                    && let Some(url) = self
                        .app
                        .editor_state()
                        .and_then(|state| state.web_link_at(start))
                {
                    self.open_browser(Some(url));
                }
            }
            MouseInput {
                kind: ui::MouseEventKind::Down(_),
                ..
            }
            | MouseInput {
                kind: ui::MouseEventKind::Up(_),
                ..
            }
            | MouseInput {
                kind: ui::MouseEventKind::Drag(_),
                ..
            }
            | MouseInput {
                kind: ui::MouseEventKind::Click(_),
                ..
            }
            | MouseInput {
                kind: ui::MouseEventKind::DoubleClick(_),
                ..
            } => {}
        }
    }

    pub(in crate::session) fn resize_editor_table_column(&mut self, x: u16) {
        let Some(resize) = self.pages.editor.editor_table_resize else {
            return;
        };
        let delta = i32::from(x) - i32::from(resize.start_x);
        let width = (resize.start_width as i32 + delta).clamp(1, 120) as usize;
        let columns = self
            .pages
            .editor
            .editor_table_column_widths
            .entry(resize.table_id)
            .or_default();
        if columns.len() <= resize.column_index {
            columns.resize(resize.column_index + 1, 0);
        }
        columns[resize.column_index] = width;
        self.notify_status(i18n::msg!(
            "shell-table-column-arg1-width-width",
            arg1 = resize.column_index + 1,
            width = width
        ));
    }

    pub(in crate::session) fn edit_editor_table_edge(
        &mut self,
        table_id: ui::NodeId,
        edge: ui::EditorTableEdge,
        edit: document_engine::TableColumnEdit,
        platform: &dyn Platform,
    ) {
        let before = self.app.editor_state().map(EditorState::revision);
        let domain_edge = match edge {
            ui::EditorTableEdge::Left => document_engine::TableColumnEdge::Left,
            ui::EditorTableEdge::Right => document_engine::TableColumnEdge::Right,
        };
        self.apply_editor_command(
            document_engine::EditorCommand::EditTableColumn {
                table_id,
                edge: domain_edge,
                edit,
            },
            platform,
        );
        let changed = before != self.app.editor_state().map(EditorState::revision);
        if changed {
            if let Some(widths) = self
                .pages
                .editor
                .editor_table_column_widths
                .get_mut(&table_id)
            {
                widths.clear();
            }
            let action = match edit {
                document_engine::TableColumnEdit::Insert => {
                    i18n::LocalizedText::from(i18n::msg!("shell-added"))
                }
                document_engine::TableColumnEdit::Remove => {
                    i18n::LocalizedText::from(i18n::msg!("shell-removed"))
                }
            };
            let side = match edge {
                ui::EditorTableEdge::Left => i18n::LocalizedText::from(i18n::msg!("shell-left")),
                ui::EditorTableEdge::Right => i18n::LocalizedText::from(i18n::msg!("shell-right")),
            };
            self.notify_status(i18n::msg!(
                "shell-table-column-action-on-the-side",
                action = action,
                side = side
            ));
        } else if edit == document_engine::TableColumnEdit::Remove {
            self.notify_status(i18n::msg!("shell-a-table-must-keep-at-least-one-column"));
        }
        self.pages.editor.editor_open_menu = None;
        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
        self.pages.editor.editor_drag_anchor = None;
        self.pages.editor.editor_table_resize = None;
    }

    pub(in crate::session) fn editor_quick_menu_is_available(&self) -> bool {
        self.app.editor_state().is_some_and(|state| {
            state.mode == document_engine::EditorMode::Rich
                && state.document.kind == document_engine::DocumentKind::Markdown
                && state.has_selection()
        })
    }

    pub(in crate::session) fn activate_editor_quick_action(
        &mut self,
        action: ui::EditorQuickAction,
        platform: &dyn Platform,
    ) {
        use document_engine::{EditorCommand, FormatCommand};
        use ui::EditorQuickAction;

        if matches!(
            action,
            EditorQuickAction::Paragraph | EditorQuickAction::Heading(_)
        ) && !self
            .app
            .editor_state()
            .is_some_and(EditorState::can_apply_block_format_to_selection)
        {
            return;
        }
        let format = match action {
            EditorQuickAction::Bold => FormatCommand::Bold,
            EditorQuickAction::Italic => FormatCommand::Italic,
            EditorQuickAction::Paragraph => FormatCommand::Paragraph,
            EditorQuickAction::Heading(level) => FormatCommand::Heading(level),
        };
        self.apply_editor_command(EditorCommand::ApplyFormat(format), platform);
    }

    pub(in crate::session) fn activate_editor_toolbar(
        &mut self,
        action: ui::EditorToolbarAction,
        platform: &dyn Platform,
    ) {
        if self.config_editor_active()
            && matches!(
                action,
                ui::EditorToolbarAction::New | ui::EditorToolbarAction::Open
            )
        {
            self.notify_toast(i18n::msg!("config-editor-finish-document"));
            return;
        }
        use document_engine::EditorCommand;
        use tundra_sdk::document::{Effect, Event};
        self.sync_document();
        let selection = if action == ui::EditorToolbarAction::Image {
            self.app.editor_state().and_then(EditorState::selected_text)
        } else {
            None
        };
        for effect in self
            .pages
            .editor
            .document_event(Event::Toolbar { action, selection })
        {
            let command = match effect {
                Effect::New => {
                    self.new_edit_document();
                    return;
                }
                Effect::Find => {
                    self.open_editor_find();
                    return;
                }
                Effect::Save => return self.request_document_save(false, platform),
                Effect::Open => {
                    if self.pages.editor.editor_load_state.is_none()
                        && self.pages.editor.editor_save_state.is_none()
                        && self.pages.editor.editor_config.pending_action.is_none()
                        && self.app.editor_state().is_some()
                    {
                        self.open_editor_picker(platform);
                    }
                    return;
                }
                Effect::Undo => EditorCommand::Undo,
                Effect::Redo => EditorCommand::Redo,
                Effect::ApplyFormat(format) => EditorCommand::ApplyFormat(format),
                Effect::Status(message) => {
                    self.notify_status(message);
                    continue;
                }
                _ => continue,
            };
            self.apply_editor_command(command, platform);
        }
    }

    pub(in crate::session) fn editor_hit_targets_at(
        &self,
        coordinates: CellPosition,
    ) -> (Option<ui::EditorHitTarget>, Option<ui::EditorDocumentHit>) {
        let layout = self.editor_current_layout();
        (
            layout.hit_test(coordinates.0, coordinates.1),
            layout.hit_test_document(coordinates.0, coordinates.1),
        )
    }

    pub(in crate::session) fn editor_current_layout(&self) -> ui::EditorLayout {
        if self.pages.editor.script_enabled() {
            return self.script_layout().editor;
        }
        ui::editor_layout(self.editor_content_rect(), &self.to_editor_view_model())
    }

    pub(super) fn editor_content_rect(&self) -> Rect {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let editor_area = match self.shell_layout_for(area) {
            ui::ShellLayout::Compact(compact) => compact,
            ui::ShellLayout::Full { main, .. } => main,
        };
        self.editor_content_area(editor_area)
    }

    pub(in crate::session) fn begin_editor_scrollbar_drag(
        &mut self,
        coordinates: CellPosition,
        axis: ScrollbarAxis,
    ) {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let editor_area = match self.shell_layout_for(area) {
            ui::ShellLayout::Compact(compact) => compact,
            ui::ShellLayout::Full { main, .. } => main,
        };
        let layout = ui::editor_layout(
            self.editor_content_area(editor_area),
            &self.to_editor_view_model(),
        );
        let (scrollbar, orientation) = match axis {
            ScrollbarAxis::Vertical => (
                layout.vertical_scrollbar,
                ScrollbarOrientation::VerticalRight,
            ),
            ScrollbarAxis::Horizontal => (
                layout.horizontal_scrollbar,
                ScrollbarOrientation::HorizontalBottom,
            ),
        };
        let Some(scrollbar) = scrollbar else {
            return;
        };
        if !orientation.hit_test(scrollbar.thumb, coordinates) {
            self.clear_editor_scrollbar_drag();
            return;
        }
        let grab_offset = match axis {
            ScrollbarAxis::Vertical => coordinates.1.saturating_sub(scrollbar.thumb.y),
            ScrollbarAxis::Horizontal => coordinates.0.saturating_sub(scrollbar.thumb.x),
        };
        self.pages.editor.editor_drag_anchor = None;
        self.pages.editor.editor_table_resize = None;
        self.scrollbar_drag = Some(ScrollbarDragState::Editor { axis, grab_offset });
    }

    pub(in crate::session) fn drag_editor_scrollbar(&mut self, coordinates: CellPosition) {
        let Some(ScrollbarDragState::Editor { axis, grab_offset }) = self.scrollbar_drag else {
            return;
        };
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let editor_area = match self.shell_layout_for(area) {
            ui::ShellLayout::Compact(compact) => compact,
            ui::ShellLayout::Full { main, .. } => main,
        };
        let model = self.to_editor_view_model();
        let layout = ui::editor_layout(self.editor_content_area(editor_area), &model);
        let scrollbar = match axis {
            ScrollbarAxis::Vertical => layout.vertical_scrollbar,
            ScrollbarAxis::Horizontal => layout.horizontal_scrollbar,
        };
        let Some(scrollbar) = scrollbar else {
            self.clear_editor_scrollbar_drag();
            return;
        };

        let window_start = match axis {
            ScrollbarAxis::Vertical => scrollbar_window_start(
                coordinates.1,
                grab_offset,
                scrollbar.track.y,
                scrollbar.track.height,
                scrollbar.thumb.height,
                layout.document_line_count,
                layout.visible_capacity,
            ),
            ScrollbarAxis::Horizontal => {
                let visible_capacity = usize::from(layout.canvas.width);
                let content_width = layout
                    .horizontal_content_width
                    .max(layout.horizontal_scroll.saturating_add(visible_capacity));
                scrollbar_window_start(
                    coordinates.0,
                    grab_offset,
                    scrollbar.track.x,
                    scrollbar.track.width,
                    scrollbar.thumb.width,
                    content_width,
                    visible_capacity,
                )
            }
        };
        if let Some(window) = layout.picture_window {
            let mut offset = window.offset;
            let index = usize::from(matches!(axis, ScrollbarAxis::Vertical));
            offset[index] = window_start as u32;
            self.pages
                .editor
                .editor_picture_zoom
                .as_mut()
                .unwrap()
                .pan_to(window, offset);
        } else if let Some(mut viewport) = self.app.editor_state().map(|state| state.viewport) {
            match axis {
                ScrollbarAxis::Vertical => viewport.top_line = window_start,
                ScrollbarAxis::Horizontal => viewport.left_column = window_start,
            }
            self.app.dispatch_at(
                crate::host_state::SessionCommand::SetEditorViewport(viewport),
                Instant::now(),
            );
        }
    }

    pub(in crate::session) fn clear_editor_scrollbar_drag(&mut self) -> bool {
        if matches!(self.scrollbar_drag, Some(ScrollbarDragState::Editor { .. })) {
            self.scrollbar_drag = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/editor/platform_keys.rs"]
mod platform_keys;

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/editor/source_navigation.rs"]
mod source_navigation;
