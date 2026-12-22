use crate::process_host::registry::editor_dialog::{Change, Dialog};
use crate::session::*;
use platform::management::ManagementField;

impl ShellSession {
    pub(in crate::session) fn new_edit_document(&mut self) {
        self.new_edit_document_as(
            self.active_screen() == ShellScreen::Editor && self.pages.editor.script_enabled(),
        );
    }

    pub(in crate::session) fn new_edit_document_as(&mut self, script_workspace: bool) {
        self.initialize_editor_vim_mode();
        if self.config_editor_active() {
            self.notify_toast(i18n::msg!("app-editor-config-finish-document"));
            return;
        }
        self.enter_new_page(ShellScreen::Editor);
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetEditorState(Some(EditorState::new())),
            Instant::now(),
        );
        self.pages.editor.set_script_workspace(script_workspace);
        if let Some(tools) = self.pages.editor.script_tools() {
            self.app.dispatch_at(
                crate::host_state::SessionCommand::Editor(
                    document_engine::EditorCommand::InsertText(tools.initial_text.into()),
                ),
                Instant::now(),
            );
            self.enable_script_workspace();
        }
        self.sync_document();
        self.pages.common.focused_component = ShellComponent::Editor;
        self.refresh_hit_map();
    }
    pub(in crate::session) fn activate_editor_menu_action(
        &mut self,
        action: ui::EditorMenuAction,
        platform: &dyn Platform,
    ) {
        use document_engine::EditorCommand as Command;
        use tundra_sdk::document::Request;
        use ui::EditorMenuAction as Action;
        if !matches!(action, Action::FindNext | Action::FindPrevious) {
            self.pages.editor.editor_open_menu = None;
            self.pages.editor.editor_context_menu_anchor = None;
            self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
        }
        if action.command().is_some()
            && !matches!(action, Action::Toolbar(_))
            && self
                .app
                .editor_state()
                .is_some_and(|editor| !self.document_snapshot(editor).allows(action))
        {
            return;
        }
        let command = match action {
            Action::ScriptWorkspace => {
                self.enable_script_workspace();
                return;
            }
            Action::ScriptSettings => {
                self.enable_script_workspace();
                self.activate_script_action(ui::ScriptAction::Settings, platform);
                return;
            }
            Action::ToggleVim => {
                self.toggle_editor_vim();
                return;
            }
            Action::ToggleMarkdownReading => {
                self.toggle_editor_markdown_reading();
                return;
            }
            Action::VimHelp => {
                self.notify_modal(
                    i18n::msg!("ui-editor-vim-help"),
                    i18n::msg!("ui-editor-vim-help-text"),
                    ui::NotificationTone::Info,
                    vec![
                        ShellNotificationAction::new("close", i18n::msg!("shell-close"))
                            .with_shortcut(InputKey::Escape)
                            .cancel(),
                    ],
                );
                return;
            }
            Action::SaveAs => return self.request_document_save(true, platform),
            Action::Close => return self.request_document_action(Request::Close, platform),
            Action::Exit => {
                self.pages.editor.editor_exit_group = true;
                return self.request_document_action(Request::Close, platform);
            }
            Action::Cut => return self.request_document_action(Request::Cut, platform),
            Action::Copy => return self.request_document_action(Request::Copy, platform),
            Action::Paste => return self.request_document_action(Request::Paste, platform),
            Action::SelectAll => Command::SelectAll,
            Action::FindNext | Action::FindPrevious => Command::FindNext {
                backwards: action == Action::FindPrevious,
            },
            Action::Replace => {
                self.open_editor_replace();
                return;
            }
            Action::ToggleWrap => {
                self.toggle_editor_wrap();
                return;
            }
            Action::ZoomIn | Action::ZoomOut => {
                self.change_editor_picture_zoom(action == Action::ZoomIn);
                return;
            }
            Action::FormatJson => Command::FormatJson,
            Action::Toolbar(action) => {
                self.activate_editor_toolbar(action, platform);
                return;
            }
            Action::Mode(mode) => Command::SetMode(mode),
            Action::Config(action) => {
                self.config_editor_action(action);
                return;
            }
            Action::Preferences => {
                self.open_editor_settings();
                return;
            }
            Action::FocusStatus => {
                self.pages.editor.editor_focus = ui::EditorFocus::StatusBar;
                self.pages.editor.editor_menu_index = 0;
                return;
            }
            Action::GoToLine
            | Action::GoToFile
            | Action::About
            | Action::Language
            | Action::LineEnding
            | Action::Encoding
            | Action::Indentation => {
                self.open_edit_dialog(action);
                return;
            }
        };
        self.apply_editor_command(command, platform);
    }

    /// Menu navigation consumes its keys before they can insert document text.
    pub(in crate::session) fn handle_edit_menu_key(
        &mut self,
        key: &KeyInput,
        platform: &dyn Platform,
    ) -> bool {
        if key.phase == InputPhase::Repeat
            && (key.modifiers.alt
                || matches!(
                    key.key,
                    InputKey::Enter | InputKey::Char(' ') | InputKey::Space | InputKey::F(10)
                ))
        {
            return true;
        }
        let menu_key = if key.modifiers.alt {
            match key.key {
                InputKey::Char('f' | 'F') => Some(ui::EditorMenu::File),
                InputKey::Char('e' | 'E') => Some(ui::EditorMenu::Edit),
                InputKey::Char('v' | 'V') => Some(ui::EditorMenu::View),
                InputKey::Char('s' | 'S') if self.script_available() => {
                    Some(ui::EditorMenu::Script)
                }
                InputKey::Char('h' | 'H') => Some(ui::EditorMenu::Help),
                _ => None,
            }
        } else {
            None
        };
        if let Some(menu) = menu_key {
            self.pages.editor.editor_context_menu_anchor = None;
            self.pages.editor.editor_selected_menu = menu;
            self.pages.editor.editor_open_menu = Some(menu);
            self.pages.editor.editor_focus = ui::EditorFocus::MenuBar;
            self.pages.editor.editor_menu_index = 0;
            return true;
        }
        if key.key == InputKey::F(10) && key.modifiers.shift && !key.has_non_shift_modifier() {
            let layout = self.editor_current_layout();
            self.open_editor_context_menu((layout.canvas.x, layout.canvas.y));
            return true;
        }
        if key.key == InputKey::F(10) {
            self.pages.editor.editor_context_menu_anchor = None;
            self.pages.editor.editor_focus = ui::EditorFocus::MenuBar;
            self.pages.editor.editor_open_menu = None;
            self.pages.editor.editor_menu_index = 0;
            return true;
        }
        if self.pages.editor.editor_focus == ui::EditorFocus::MarkdownReadingToggle {
            match key.key {
                InputKey::Enter | InputKey::Space | InputKey::Char(' ')
                    if !key.has_non_shift_modifier() =>
                {
                    self.activate_editor_menu_action(
                        ui::EditorMenuAction::ToggleMarkdownReading,
                        platform,
                    );
                    if self.editor_markdown_reading_toggle().is_some() {
                        self.pages.editor.editor_focus = ui::EditorFocus::MarkdownReadingToggle;
                    }
                }
                InputKey::Escape | InputKey::F(6) => {
                    self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
                }
                _ => return false,
            }
            return true;
        }
        if self.pages.editor.editor_focus == ui::EditorFocus::StatusBar {
            let actions = self.to_editor_view_model().status_actions;
            let len = actions.len().max(1);
            match key.key {
                InputKey::Tab | InputKey::Right => {
                    self.pages.editor.editor_menu_index =
                        (self.pages.editor.editor_menu_index + 1) % len
                }
                InputKey::BackTab | InputKey::Left => {
                    self.pages.editor.editor_menu_index =
                        (self.pages.editor.editor_menu_index + len - 1) % len
                }
                InputKey::Enter | InputKey::Char(' ') => {
                    if let Some((action, _)) = actions.get(self.pages.editor.editor_menu_index) {
                        self.activate_editor_menu_action(*action, platform);
                    }
                }
                InputKey::Escape | InputKey::F(6) => {
                    self.pages.editor.editor_focus = ui::EditorFocus::Canvas
                }
                _ => return false,
            }
            return true;
        }
        if self.pages.editor.editor_focus != ui::EditorFocus::MenuBar {
            return false;
        }
        let mut menus = vec![
            ui::EditorMenu::File,
            ui::EditorMenu::Edit,
            ui::EditorMenu::View,
            ui::EditorMenu::Help,
        ];
        if self.script_available() {
            menus.insert(3, ui::EditorMenu::Script);
        }
        let index = menus
            .iter()
            .position(|m| *m == self.pages.editor.editor_selected_menu)
            .unwrap_or(0);
        match key.key {
            InputKey::Left | InputKey::Right | InputKey::Tab | InputKey::BackTab => {
                self.pages.editor.editor_context_menu_anchor = None;
                let backwards = matches!(key.key, InputKey::Left | InputKey::BackTab);
                let menu =
                    menus[(index + if backwards { menus.len() - 1 } else { 1 }) % menus.len()];
                self.pages.editor.editor_selected_menu = menu;
                self.pages.editor.editor_open_menu =
                    self.pages.editor.editor_open_menu.map(|_| menu);
                self.pages.editor.editor_menu_index = 0;
            }
            InputKey::Down | InputKey::Up | InputKey::Home | InputKey::End => {
                let menu = self.pages.editor.editor_selected_menu;
                let len = ui::editor_menu_actions(menu).len();
                if self.pages.editor.editor_open_menu.is_none() {
                    self.pages.editor.editor_open_menu = Some(menu);
                    self.pages.editor.editor_menu_index = 0;
                } else if len > 0 {
                    let index = self.pages.editor.editor_menu_index.min(len - 1);
                    self.pages.editor.editor_menu_index = match key.key {
                        InputKey::Home => 0,
                        InputKey::End => len - 1,
                        InputKey::Up => (index + len - 1) % len,
                        _ => (index + 1) % len,
                    };
                }
            }
            InputKey::Enter | InputKey::Char(' ') => {
                if let Some(menu) = self.pages.editor.editor_open_menu {
                    let actions = ui::editor_menu_actions(menu);
                    if let Some(action) = actions.get(self.pages.editor.editor_menu_index) {
                        let layout = self.editor_current_layout();
                        if layout
                            .menu_items
                            .iter()
                            .any(|item| item.action == *action && item.enabled)
                        {
                            self.activate_editor_menu_action(*action, platform);
                        }
                    }
                } else {
                    self.pages.editor.editor_open_menu =
                        Some(self.pages.editor.editor_selected_menu);
                }
            }
            InputKey::Escape | InputKey::F(6) => {
                self.pages.editor.editor_context_menu_anchor = None;
                self.pages.editor.editor_open_menu = None;
                self.pages.editor.editor_focus = if key.key == InputKey::F(6)
                    && self.editor_markdown_reading_toggle().is_some()
                {
                    ui::EditorFocus::MarkdownReadingToggle
                } else {
                    ui::EditorFocus::Canvas
                };
            }
            _ => return false,
        }
        true
    }

    pub(in crate::session) fn open_editor_context_menu(&mut self, anchor: CellPosition) {
        if self.editor_vim_terminal.is_some() {
            return;
        }
        self.pages.editor.editor_quick_menu_anchor = None;
        self.pages.editor.editor_selected_toolbar_action = None;
        self.pages.editor.editor_selected_menu = ui::EditorMenu::Edit;
        self.pages.editor.editor_open_menu = Some(ui::EditorMenu::Edit);
        self.pages.editor.editor_context_menu_anchor = Some(anchor);
        self.pages.editor.editor_menu_index = 0;
        self.pages.editor.editor_focus = ui::EditorFocus::MenuBar;
    }

    pub(in crate::session) fn editor_documents(&self) -> impl Iterator<Item = (u64, &EditorState)> {
        self.editor_document_pages().into_iter().filter_map(|id| {
            self.app
                .editor_state_for_page(id)
                .map(|doc| (id.get(), doc))
        })
    }

    fn open_edit_dialog(&mut self, action: ui::EditorMenuAction) {
        let Some(state) = self.app.editor_state() else {
            return;
        };
        let Some(dialog) = Dialog::open(action, state.is_markdown_reading()) else {
            return;
        };
        let metadata = state.document.metadata;
        let (value, choices) = dialog.values(
            &self.pages.editor.editor_options,
            || state.source_display_position(state.cursor.byte_offset),
            || self.editor_documents().map(|(id, _)| id),
            || editor_line_ending_label(metadata),
            metadata.encoding.label(metadata.utf8_bom),
        );
        let fields = if dialog.dismiss_only() {
            vec![]
        } else {
            vec![ManagementField {
                id: "value".into(),
                label: dialog.title(),
                value,
                choices,
                ..Default::default()
            }]
        };
        self.config_form(dialog.id, dialog.message(), fields);
    }

    pub(in crate::session) fn submit_edit_dialog(
        &mut self,
        action: &str,
        fields: Vec<ManagementField>,
    ) {
        if action == "edit-script-settings" {
            self.submit_script_settings(&fields);
            return;
        }
        let value = fields
            .iter()
            .find(|f| f.id == "value")
            .map_or("", |f| f.value.as_str());
        use document_engine::{EditorCommand, EditorPosition};
        let Some(dialog) = Dialog::from_id(action) else {
            return;
        };
        let command = match dialog.submit(&mut self.pages.editor.editor_options, value) {
            Ok(Some(Change::GoTo { line, column })) => {
                let Some(offset) = self
                    .app
                    .editor_state()
                    .and_then(|s| s.source_offset(line, column))
                else {
                    return;
                };
                EditorCommand::MoveTo {
                    position: EditorPosition::Source(offset),
                    extend_selection: false,
                }
            }
            Ok(Some(Change::File(page))) => {
                if let Some(id) = self
                    .editor_document_pages()
                    .into_iter()
                    .find(|id| id.get() == page)
                {
                    self.activate_editor_document_page(id);
                }
                return;
            }
            Ok(Some(Change::Ending(ending))) => EditorCommand::NormalizeLineEndings(ending),
            Ok(Some(Change::Encoding(encoding, utf8_bom))) => {
                EditorCommand::SetEncoding { encoding, utf8_bom }
            }
            Ok(Some(Change::Options) | None) => return,
            Err(message) => return self.config_form(action, message.render_current(), fields),
        };
        self.apply_editor_command(command, platform::native_platform().as_ref());
    }
}
