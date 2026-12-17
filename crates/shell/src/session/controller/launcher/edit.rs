use crate::session::*;
use tundra_sdk::grid::{Edit, Effect, Event};
use ui::LauncherEntryAction;
use ui::components::{ButtonRegion, TextInput};
use workspace_protocol::SessionId;

impl ShellSession {
    pub(in crate::session) fn open_taskbar_launcher_session(
        &mut self,
        command: LauncherCommand,
        platform: &dyn Platform,
    ) {
        self.apply_launcher_command_with_session(command, platform, true);
    }

    pub(in crate::session) fn remove_taskbar_launcher_entry(&mut self, entry_id: String) {
        let platform = platform::native_platform();
        self.apply_launcher_command(LauncherCommand::Remove(vec![entry_id]), platform.as_ref());
    }

    pub(in crate::session) fn confirm_taskbar_launcher_removal(
        &mut self,
        id: SessionId,
        entry_id: &str,
    ) {
        if !self.can_manage_launcher() {
            return;
        }
        let Some(entry) = self.current_launcher_entry(entry_id) else {
            return;
        };
        let label = launch_service::launcher_entry_name(entry).to_owned();
        self.notify_modal_with_options(
            ShellNotification::modal(
                i18n::msg!("shell-remove-from-launcher"),
                i18n::msg!("workspace-delete-launcher-window", name = label),
                ui::NotificationTone::Warning,
                vec![
                    ShellNotificationAction::new("delete", i18n::msg!("shell-delete"))
                        .with_follow_up(ShellCommand::DeleteLauncherWindow(id)),
                    ShellNotificationAction::new("cancel", i18n::msg!("shell-cancel"))
                        .with_shortcut(InputKey::Escape)
                        .cancel(),
                ],
            )
            .for_session()
            .with_cancel_default(),
        );
    }

    pub(super) fn confirm_saved_app_launch(
        &mut self,
        id: String,
        path: PathBuf,
        new_session: bool,
    ) {
        let path = path.display().to_string();
        let message: i18n::LocalizedText = if new_session {
            i18n::msg!("workspace-confirm-launcher-session", path = path).into()
        } else {
            path.into()
        };
        self.notify_modal_with_options(
            ShellNotification::modal(
                i18n::msg!("shell-confirm-launch"),
                message,
                ui::NotificationTone::Warning,
                vec![
                    ShellNotificationAction::new(
                        "launch",
                        if new_session {
                            i18n::msg!("ui-workspace-new-session")
                        } else {
                            i18n::msg!("app-launcher-open")
                        },
                    )
                    .with_follow_up(ShellCommand::ConfirmSavedApp { id, new_session }),
                    ShellNotificationAction::new("cancel", i18n::msg!("shell-cancel"))
                        .with_shortcut(InputKey::Escape)
                        .cancel(),
                ],
            )
            .for_session()
            .with_cancel_default(),
        );
    }

    fn launcher_main_area(&self) -> Option<Rect> {
        match self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1)) {
            ui::ShellLayout::Full { main, .. } => Some(main),
            _ => None,
        }
    }

    pub(in crate::session) fn open_launcher_context_menu(&mut self, point: CellPosition) {
        let Some(main) = self.launcher_main_area() else {
            return;
        };
        let model = self.to_launcher_view_model();
        let item = match ui::launcher_layout(main, &model).hit_test(point.0, point.1) {
            Some(ui::LauncherHitTarget::Item(index)) => {
                self.select_launcher_index(index);
                model.items.get(index)
            }
            Some(ui::LauncherHitTarget::EmptyContent) => None,
            _ => return,
        };
        self.load_launcher_shortcuts();
        let id = item.map(|item| item.id.clone());
        let Some(Effect::Menu(menu)) = self.launcher_action(Event::Context(id.clone())) else {
            return;
        };
        let toolbar = menu
            .toolbar
            .into_iter()
            .map(|(action, enabled)| {
                let mut button = model
                    .toolbar
                    .iter()
                    .find(|button| button.action == action)
                    .cloned()
                    .unwrap_or_else(|| ui::LauncherToolbarButtonViewModel::new(action, enabled));
                button.enabled = enabled;
                button
            })
            .collect();
        self.pages.launcher.search.set_focused(false);
        self.pages.launcher.launcher_drag = None;
        self.pages.launcher.context_menu = Some(page_state::LauncherContextMenuState {
            id,
            menu: ui::LauncherContextMenu {
                editable: menu.editable,
                image_icons: self.graphical_icons_enabled(),
                new_session: menu.new_session,
                move_item: menu.move_item,
                toolbar,
                anchor: point,
                selected: 0,
                command_enabled: menu.command_enabled,
                wait_for_enter: menu.wait_for_enter,
                add_to_home: menu.add_to_home,
            },
        });
        self.last_click = None;
    }

    fn activate_launcher_context_action(&mut self, index: usize, platform: &dyn Platform) {
        let Some(state) = self.pages.launcher.context_menu.as_ref() else {
            return;
        };
        let Some(action) = state.menu.actions().nth(index) else {
            return;
        };
        if !state.menu.enabled(action) {
            return;
        }
        if let LauncherEntryAction::Toolbar(action) = action {
            let open_item = state.id.is_some() && action == ui::LauncherToolbarAction::Open;
            self.pages.launcher.context_menu = None;
            if open_item {
                self.open_selected_launcher_item(platform, false);
            } else {
                self.activate_launcher_toolbar(action, platform);
            }
            return;
        }
        let Some(id) = state.id.clone() else {
            return;
        };
        if action == LauncherEntryAction::WaitForEnter {
            let wait = !state.menu.wait_for_enter.unwrap_or(false);
            let Some(Effect::Edit {
                id,
                change: Edit::WaitForEnter(wait),
            }) = self.launcher_action(Event::Edit {
                id,
                change: Edit::WaitForEnter(wait),
            })
            else {
                return;
            };
            self.apply_launcher_command(
                LauncherCommand::EditEntry {
                    id,
                    edit: launch_service::LauncherEntryEdit::WaitForEnter(wait),
                },
                platform,
            );
            if crate::session_services::SessionServicesClient::current().is_none()
                && self.storage_manager.is_some()
                && self
                    .app
                    .launcher_state()
                    .is_some_and(|state| state.error.is_none())
            {
                self.pages
                    .launcher
                    .context_menu
                    .as_mut()
                    .unwrap()
                    .menu
                    .wait_for_enter = Some(wait);
            }
            return;
        }
        self.pages.launcher.context_menu = None;
        if action == LauncherEntryAction::AddToHome {
            self.pin_launcher_shortcut(id);
            return;
        }
        if action == LauncherEntryAction::NewSession {
            self.open_selected_launcher_item(platform, true);
            return;
        }
        if action == LauncherEntryAction::Move {
            if !self.pages.launcher.organizing() {
                self.toggle_launcher_organize();
            }
            if let Some(index) = self
                .to_launcher_view_model()
                .items
                .iter()
                .position(|item| item.id == id)
            {
                self.select_launcher_index(index);
            }
            return;
        }
        if action == LauncherEntryAction::Remove {
            self.confirm_launcher_remove_entry(&id);
            return;
        }
        let Some(item) = self
            .app
            .launcher_state()
            .and_then(|state| state.items.iter().find(|item| item.record.id == id))
        else {
            return;
        };
        let record = &item.record;
        let values = match action {
            LauncherEntryAction::Name => {
                vec![launch_service::launcher_entry_name(record).to_owned()]
            }
            LauncherEntryAction::Command => vec![record.custom.as_ref().map_or_else(
                || {
                    let args = std::iter::once(record.path.as_str()).chain(
                        record
                            .terminal
                            .iter()
                            .flat_map(|settings| settings.arguments.iter().map(String::as_str)),
                    );
                    shell_words::join(args)
                },
                |custom| custom.command.clone(),
            )],
            LauncherEntryAction::IcoPath => vec![record.ico_path.clone().unwrap_or_default()],
            LauncherEntryAction::Icon => {
                let icon = launch_service::launcher_text_icon(record).unwrap_or_default();
                let mut lines = icon.split('\n');
                (0..launch_service::LAUNCHER_ICON_HEIGHT)
                    .map(|_| {
                        let mut line = String::new();
                        for character in lines
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .filter(|c| !c.is_control())
                        {
                            line.push(character);
                            if !launch_service::validate_launcher_icon(&line) {
                                line.pop();
                                break;
                            }
                        }
                        line
                    })
                    .collect()
            }
            LauncherEntryAction::Toolbar(_)
            | LauncherEntryAction::AddToHome
            | LauncherEntryAction::NewSession
            | LauncherEntryAction::Move
            | LauncherEntryAction::WaitForEnter
            | LauncherEntryAction::Remove => unreachable!(),
        };
        let inputs = values
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                let mut input = TextInput::new(format!("launcher.edit.{index}"))
                    .with_horizontal_scroll(action != LauncherEntryAction::Icon);
                input.set_value(value);
                input
            })
            .collect();
        self.begin_workspace_draft();
        self.pages.launcher.entry_editor = Some(ui::LauncherEntryEditor {
            id,
            action,
            inputs,
            selected: 0,
            error: None,
        });
    }

    pub(in crate::session) fn launcher_entry_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ButtonRegion> {
        let main = self.launcher_main_area()?;
        if let Some(state) = &self.pages.launcher.context_menu {
            let (_, rows) = ui::launcher_context_menu_layout(main, &state.menu);
            return rows
                .into_iter()
                .enumerate()
                .find(|(_, area)| rect_contains(*area, point))
                .map(|(index, area)| ButtonRegion {
                    id: format!("launcher.menu.{index}").into(),
                    area,
                    disabled: state
                        .menu
                        .actions()
                        .nth(index)
                        .is_none_or(|action| !state.menu.enabled(action)),
                });
        }
        let editor = self.pages.launcher.entry_editor.as_ref()?;
        if editor.action != LauncherEntryAction::Icon {
            return ui::management_button_regions(
                main,
                &ui::ManagementViewModel {
                    form: Some(editor.form()),
                    ..Default::default()
                },
            )
            .into_iter()
            .find(|button| rect_contains(button.area, point));
        }
        let layout = ui::launcher_entry_editor_layout(main, editor);
        [
            ("launcher.edit.save", layout.submit),
            ("launcher.edit.cancel", layout.cancel),
        ]
        .into_iter()
        .find(|(_, area)| rect_contains(*area, point))
        .map(|(id, area)| ButtonRegion {
            id: id.into(),
            area,
            disabled: false,
        })
    }

    pub(in crate::session) fn handle_launcher_entry_input(
        &mut self,
        input: InputEvent,
        platform: &dyn Platform,
    ) {
        let Some(main) = self.launcher_main_area() else {
            return;
        };
        if let Some(state) = &mut self.pages.launcher.context_menu {
            let (area, rows) = ui::launcher_context_menu_layout(main, &state.menu);
            let count = state.menu.actions().count();
            let action = match input {
                InputEvent::Key(key)
                    if key.phase.is_press_like() && !key.has_non_shift_modifier() =>
                {
                    match key.key {
                        InputKey::Escape => {
                            self.pages.launcher.context_menu = None;
                            None
                        }
                        InputKey::Up | InputKey::BackTab => {
                            state.menu.selected = (state.menu.selected + count - 1) % count;
                            None
                        }
                        InputKey::Down | InputKey::Tab => {
                            state.menu.selected = (state.menu.selected + 1) % count;
                            None
                        }
                        InputKey::Enter | InputKey::Space | InputKey::Char(' ')
                            if key.phase == InputPhase::Press =>
                        {
                            Some(state.menu.selected)
                        }
                        _ => None,
                    }
                }
                InputEvent::Mouse(mouse) => match mouse.kind {
                    ui::MouseEventKind::Down(_) if !rect_contains(area, mouse.coordinates()) => {
                        self.pages.launcher.context_menu = None;
                        None
                    }
                    ui::MouseEventKind::Down(PointerButton::Left) => rows
                        .iter()
                        .position(|row| rect_contains(*row, mouse.coordinates())),
                    _ => None,
                },
                _ => None,
            };
            if let Some(index) = action {
                self.activate_launcher_context_action(index, platform);
            }
            return;
        }
        let Some(editor) = self.pages.launcher.entry_editor.as_mut() else {
            return;
        };
        if editor.action != LauncherEntryAction::Icon {
            let mut form = editor.form();
            let result = match input {
                InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, main),
                input => form.handle_event(input, main),
            };
            editor.selected = form.selected;
            editor.inputs = form
                .fields
                .into_iter()
                .map(|field| field.input.unwrap())
                .collect();
            match result {
                ui::components::FormEvent::Action(ui::components::FormAction::Submit) => {
                    self.save_launcher_entry_edit(platform)
                }
                ui::components::FormEvent::Action(ui::components::FormAction::Cancel) => {
                    self.pages.launcher.entry_editor = None
                }
                _ => {}
            }
            return;
        }
        let layout = ui::launcher_entry_editor_layout(main, editor);
        let fields = editor.inputs.len();
        let mut save = false;
        let mut cancel = false;
        match input {
            InputEvent::Key(key) if key.phase.is_press_like() => match key.key {
                InputKey::Escape => cancel = true,
                InputKey::F(10) if key.phase == InputPhase::Press => save = true,
                InputKey::Tab | InputKey::Down => {
                    editor.selected = (editor.selected + 1) % (fields + 2)
                }
                InputKey::BackTab | InputKey::Up => {
                    editor.selected = (editor.selected + fields + 1) % (fields + 2)
                }
                InputKey::Enter if key.phase == InputPhase::Press => {
                    if editor.selected == fields + 1 {
                        cancel = true;
                    } else if editor.action == LauncherEntryAction::Icon
                        && editor.selected + 1 < fields
                    {
                        editor.selected += 1;
                    } else {
                        save = true;
                    }
                }
                _ => Self::edit_launcher_entry_text(editor, InputEvent::Key(key), Rect::default()),
            },
            InputEvent::Paste(value) => {
                Self::edit_launcher_entry_text(editor, InputEvent::Paste(value), Rect::default())
            }
            InputEvent::Mouse(mouse)
                if mouse.kind == ui::MouseEventKind::Down(PointerButton::Left) =>
            {
                let point = mouse.coordinates();
                if rect_contains(layout.submit, point) {
                    save = true;
                } else if rect_contains(layout.cancel, point) {
                    cancel = true;
                } else if let Some(index) = layout
                    .inputs
                    .iter()
                    .position(|area| rect_contains(*area, point))
                {
                    editor.selected = index;
                    Self::edit_launcher_entry_text(
                        editor,
                        InputEvent::Mouse(mouse),
                        layout.inputs[index],
                    );
                }
            }
            _ => {}
        }
        if cancel {
            self.pages.launcher.entry_editor = None;
        } else if save {
            self.save_launcher_entry_edit(platform);
        }
    }

    fn edit_launcher_entry_text(
        editor: &mut ui::LauncherEntryEditor,
        mut input: InputEvent,
        area: Rect,
    ) {
        if editor.selected >= editor.inputs.len() {
            return;
        }
        if let InputEvent::Key(key) = &input
            && ui::components::TextClipboardAction::for_key(key)
                == Some(ui::components::TextClipboardAction::Paste)
        {
            if key.phase != InputPhase::Press {
                return;
            }
            let Some(text) = ui::components::read_text_clipboard() else {
                return;
            };
            input = InputEvent::Paste(text);
        }
        let previous = editor.inputs.clone();
        if editor.action == LauncherEntryAction::Icon
            && let InputEvent::Paste(value) = &input
        {
            let value = value.replace("\r\n", "\n");
            let lines = value.split('\n').collect::<Vec<_>>();
            if editor.selected + lines.len() > editor.inputs.len()
                || value.chars().any(|c| c.is_control() && c != '\n')
            {
                editor.error = Some(i18n::tr!("launcher-service-icon-bounds"));
                return;
            }
            for (index, line) in lines.iter().enumerate() {
                let field = &mut editor.inputs[editor.selected + index];
                field.set_focused(true);
                field.handle_event_borderless(InputEvent::Paste((*line).to_owned()), area);
            }
        } else {
            let field = &mut editor.inputs[editor.selected];
            field.set_focused(true);
            field.handle_event_borderless(input, area);
        }
        if editor.action == LauncherEntryAction::Icon
            && editor
                .inputs
                .iter()
                .any(|input| !launch_service::validate_launcher_icon(input.value()))
        {
            editor.inputs = previous;
            editor.error = Some(i18n::tr!("launcher-service-icon-bounds"));
        } else {
            editor.error = None;
        }
    }

    fn save_launcher_entry_edit(&mut self, platform: &dyn Platform) {
        let Some(editor) = &self.pages.launcher.entry_editor else {
            return;
        };
        let change = match editor.action {
            LauncherEntryAction::Name => Edit::Name(editor.inputs[0].value().to_owned()),
            LauncherEntryAction::Command => Edit::Command(editor.inputs[0].value().to_owned()),
            LauncherEntryAction::IcoPath => Edit::IconPath(editor.inputs[0].value().to_owned()),
            LauncherEntryAction::Icon => Edit::Icon(
                editor
                    .inputs
                    .iter()
                    .map(TextInput::value)
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => unreachable!(),
        };
        let event = Event::Edit {
            id: editor.id.clone(),
            change,
        };
        match self.launcher_action(event) {
            Some(Effect::Invalid(error)) => {
                self.pages.launcher.entry_editor.as_mut().unwrap().error =
                    Some(error.render_current());
                return;
            }
            Some(Effect::Edit { id, change }) => {
                self.apply_launcher_command(
                    LauncherCommand::EditEntry { id, edit: change },
                    platform,
                );
            }
            _ => return,
        }
        if crate::session_services::SessionServicesClient::current().is_some() {
            return;
        }
        if let Some(error) = self
            .app
            .launcher_state()
            .and_then(|state| state.error.as_ref())
        {
            self.pages.launcher.entry_editor.as_mut().unwrap().error = Some(error.render_current());
        } else {
            self.pages.launcher.entry_editor = None;
        }
    }
}
