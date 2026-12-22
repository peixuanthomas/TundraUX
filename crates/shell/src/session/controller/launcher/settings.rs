use crate::session::*;
use tundra_sdk::{
    App as _,
    grid::{Effect, Event},
};
use ui::components::{FormAction, FormEvent, TextInput};

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/launcher/run_settings.rs"]
mod tests;

impl ShellSession {
    pub(in crate::session) fn open_package_launcher_form(&mut self, name: String, command: String) {
        if !self.can_manage_launcher() || !self.can_execute_command_line() {
            return;
        }
        if self.launcher_is_remote() {
            self.window_launches
                .push_back(WindowRequest::AddLauncherCommand { name, command });
            return;
        }
        self.open_launcher(platform::native_platform().as_ref());
        if self.active_screen() == ShellScreen::Launcher {
            self.launcher_add_form(name, command);
        }
    }

    pub(in crate::session) fn open_launcher_add(&mut self) {
        self.launcher_add_form(String::new(), String::new());
    }

    fn launcher_add_form(&mut self, name: String, command: String) {
        let Some(Effect::Form { name, command }) =
            self.launcher_action(Event::Prefill { name, command })
        else {
            return;
        };
        self.begin_workspace_draft();
        self.pages.launcher.launcher_run_settings = Some(page_state::LauncherRunSettingsState {
            custom: true,
            wait_for_enter: false,
            id: String::new(),
            embedded: true,
            name: TextInput::new("launcher.custom.name").with_horizontal_scroll(true),
            arguments: TextInput::new("launcher.custom.command").with_horizontal_scroll(true),
            directory: TextInput::new("launcher.run.directory").with_horizontal_scroll(true),
            selected: 0,
            error: None,
            field_scroll: None,
            message_scroll: 0,
            interaction: Default::default(),
        });
        if let Some(form) = &mut self.pages.launcher.launcher_run_settings {
            form.name.set_value(name);
            form.arguments.set_value(command);
        }
        self.pages.launcher.launcher_drag = None;
    }

    pub(in crate::session) fn open_launcher_run_settings(&mut self) {
        if !self.can_manage_launcher() {
            return;
        }
        let grid = self.launcher_grid();
        let page = grid.page();
        let Some(selected) = page
            .selected
            .and_then(|id| page.item(id))
            .filter(|item| item.actions.configure)
        else {
            return;
        };
        let Some(item) = self.app.launcher_state().and_then(|state| {
            state
                .items
                .iter()
                .find(|item| item.record.id == selected.id)
        }) else {
            return;
        };
        let mut arguments = TextInput::new("launcher.run.arguments").with_horizontal_scroll(true);
        let mut directory = TextInput::new("launcher.run.directory").with_horizontal_scroll(true);
        if let Some(settings) = &item.record.terminal {
            arguments.set_value(shell_words::join(&settings.arguments));
            directory.set_value(settings.working_directory.as_deref().unwrap_or_default());
        }
        let id = item.record.id.clone();
        let embedded = item.record.terminal.is_some();
        self.begin_workspace_draft();
        self.pages.launcher.launcher_run_settings = Some(page_state::LauncherRunSettingsState {
            custom: false,
            wait_for_enter: false,
            name: TextInput::new("launcher.custom.name"),
            id,
            embedded,
            arguments,
            directory,
            selected: 0,
            error: None,
            field_scroll: None,
            message_scroll: 0,
            interaction: Default::default(),
        });
        self.pages.launcher.launcher_pending_confirmation = None;
        self.pages.launcher.launcher_drag = None;
    }

    pub(in crate::session) fn launcher_run_settings_form(&self) -> Option<ui::ManagementForm> {
        let state = self.pages.launcher.launcher_run_settings.as_ref()?;
        let description = self.launcher_grid().page().form?;
        let fields = description
            .fields
            .into_iter()
            .map(|(id, label)| {
                let input = match id {
                    "name" => Some(&state.name),
                    "command" | "arguments" => Some(&state.arguments),
                    "directory" => Some(&state.directory),
                    _ => None,
                };
                let mut field = ui::ManagementFormField {
                    id: id.into(),
                    label: label.render_current(),
                    input: input.cloned(),
                    ..Default::default()
                };
                if let Some(input) = input {
                    field.value = input.value().to_owned();
                } else {
                    field.control = ui::ManagementFormControl::Toggle;
                    field.value = if id == "exit" {
                        state.wait_for_enter
                    } else {
                        state.embedded
                    }
                    .to_string();
                }
                field
            })
            .collect();
        Some(ui::ManagementForm {
            identity: format!("launcher-run:{}", state.id),
            title: description.title.render_current(),
            message: state
                .error
                .as_ref()
                .unwrap_or(&description.help)
                .render_current(),
            fields,
            selected: state.selected,
            field_scroll: state.field_scroll,
            message_scroll: state.message_scroll,
            interaction: state.interaction.clone(),
            submit_label: Some(i18n::tr!("shell-save")),
            cancel_label: Some(i18n::tr!("shell-cancel")),
            ..Default::default()
        })
    }

    fn edit_launcher_form(
        &mut self,
        edit: impl FnOnce(&mut ui::components::FormDialog, Rect) -> FormEvent,
    ) -> FormEvent {
        let Some(mut form) = self.launcher_run_settings_form() else {
            return FormEvent::None;
        };
        let ui::ShellLayout::Full { main, .. } =
            self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1))
        else {
            return FormEvent::None;
        };
        let event = edit(&mut form, main);
        let state = self.pages.launcher.launcher_run_settings.as_mut().unwrap();
        state.selected = form.selected;
        state.field_scroll = form.field_scroll;
        state.message_scroll = form.message_scroll;
        state.interaction = form.interaction;
        let mut changed = false;
        for field in form.fields {
            let input = match field.id.as_str() {
                "name" => Some(&mut state.name),
                "command" | "arguments" => Some(&mut state.arguments),
                "directory" => Some(&mut state.directory),
                "exit" => {
                    let wait = field.value == "true";
                    changed |= state.wait_for_enter != wait;
                    state.wait_for_enter = wait;
                    None
                }
                "mode" => {
                    let embedded = field.value == "true";
                    changed |= state.embedded != embedded;
                    state.embedded = embedded;
                    None
                }
                _ => None,
            };
            if let (Some(target), Some(input)) = (input, field.input) {
                changed |= target.value() != input.value();
                *target = input;
            }
        }
        if changed {
            state.error = None;
            state.message_scroll = 0;
        }
        event
    }

    fn apply_launcher_form_event(&mut self, event: FormEvent, platform: &dyn Platform) {
        match event {
            FormEvent::Action(FormAction::Submit) => self.save_launcher_run_settings(platform),
            FormEvent::Action(FormAction::Cancel) => {
                self.pages.launcher.launcher_run_settings = None
            }
            _ => {}
        }
    }

    pub(in crate::session) fn handle_launcher_run_settings_key(
        &mut self,
        key: &KeyInput,
        platform: &dyn Platform,
    ) {
        let event = self
            .edit_launcher_form(|form, main| form.handle_event(InputEvent::Key(key.clone()), main));
        self.apply_launcher_form_event(event, platform);
    }

    pub(in crate::session) fn activate_launcher_run_setting(
        &mut self,
        index: usize,
        platform: &dyn Platform,
    ) {
        let event = self.edit_launcher_form(|form, _| {
            form.selected = index;
            form.field_scroll = None;
            if index < form.fields.len() {
                form.activate_field(index)
            } else {
                form.activate_button(index - form.fields.len())
            }
        });
        self.apply_launcher_form_event(event, platform);
    }

    pub(in crate::session) fn paste_launcher_run_settings(&mut self, value: &str) {
        self.edit_launcher_form(|form, main| {
            form.handle_event(InputEvent::Paste(value.to_owned()), main)
        });
    }

    pub(in crate::session) fn save_launcher_run_settings(&mut self, platform: &dyn Platform) {
        if self.storage_manager.is_none() {
            if let Some(state) = &mut self.pages.launcher.launcher_run_settings {
                state.error = Some(i18n::msg!("shell-storage-unavailable").into());
            }
            return;
        }
        let Some(state) = self.pages.launcher.launcher_run_settings.as_ref() else {
            return;
        };
        let event = if state.custom {
            Event::Add {
                name: state.name.value().to_owned(),
                command: state.arguments.value().to_owned(),
                wait_for_enter: state.wait_for_enter,
            }
        } else {
            Event::RunSettings {
                id: state.id.clone(),
                embedded: state.embedded,
                arguments: shell_words::split(state.arguments.value()).ok(),
                directory: state.directory.value().to_owned(),
            }
        };
        let command = match self.launcher_action(event) {
            Some(Effect::Invalid(error)) => {
                self.pages
                    .launcher
                    .launcher_run_settings
                    .as_mut()
                    .unwrap()
                    .error = Some(error);
                return;
            }
            Some(Effect::Add {
                name,
                command,
                wait_for_enter,
            }) => LauncherCommand::AddCustom(storage::LauncherCustomCommand {
                name,
                command,
                icon: String::new(),
                wait_for_enter,
            }),
            Some(Effect::SetTerminal { id, settings }) => LauncherCommand::SetTerminalSettings {
                id,
                settings: settings.map(|settings| storage::LauncherTerminalSettings {
                    arguments: settings.arguments,
                    working_directory: settings.working_directory,
                    wait_for_enter: settings.wait_for_enter,
                }),
            },
            _ => return,
        };
        self.apply_launcher_command(command, platform);
        if crate::session_services::SessionServicesClient::current().is_some() {
            return;
        }
        if let Some(error) = self
            .app
            .launcher_state()
            .and_then(|state| state.error.clone())
        {
            if let Some(form) = self.pages.launcher.launcher_run_settings.as_mut() {
                form.error = Some(error);
            }
        } else {
            self.pages.launcher.launcher_run_settings = None;
        }
    }

    pub(in crate::session) fn launcher_run_settings_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        let form = self.launcher_run_settings_form()?;
        let ui::ShellLayout::Full { main, .. } =
            self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1))
        else {
            return None;
        };
        ui::management_button_regions(
            main,
            &ui::ManagementViewModel {
                form: Some(form),
                ..Default::default()
            },
        )
        .into_iter()
        .find(|button| rect_contains(button.area, point))
    }

    pub(in crate::session) fn handle_launcher_run_settings_pointer(
        &mut self,
        mouse: MouseInput,
        platform: &dyn Platform,
    ) {
        let event =
            self.edit_launcher_form(|form, main| form.handle_confirmed_pointer(mouse, main));
        self.apply_launcher_form_event(event, platform);
    }
}
