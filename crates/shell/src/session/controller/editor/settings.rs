use super::*;
use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn handle_editor_settings_form(&mut self, event: InputEvent) {
        use ui::components::{FormAction, FormEvent};
        let Some(model) = self.editor_settings_view_model() else {
            return;
        };
        let mut form = model.dialog();
        let main = self.touch_main();
        let result = match event {
            InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, main),
            InputEvent::Key(key) => {
                if let Some(result) = model.activate_shortcut(&mut form, &key) {
                    if result == FormEvent::None
                        && key.phase == InputPhase::Press
                        && !model.description.editable
                    {
                        self.reject_editor_settings_change();
                    }
                    result
                } else {
                    form.handle_event(InputEvent::Key(key), main)
                }
            }
            event => form.handle_event(event, main),
        };
        self.update_editor_settings_form(&model.description, form);
        match result {
            FormEvent::Action(FormAction::Submit) => self.save_editor_settings(),
            FormEvent::Action(FormAction::Cancel) => {
                self.pages.editor.editor_settings_dialog = None;
            }
            FormEvent::Action(FormAction::Custom(_)) if self.can_change_editor_settings() => {
                if let Some(dialog) = self.pages.editor.editor_settings_dialog.as_mut() {
                    dialog.draft = cursor_preferences(&storage::EditorConfig::default());
                }
            }
            _ => {}
        }
    }

    pub(in crate::session) fn open_editor_settings(&mut self) {
        self.pages.editor.editor_open_menu = None;
        self.pages.editor.editor_selected_toolbar_action = None;
        self.pages.editor.editor_quick_menu_anchor = None;
        self.pages.editor.editor_cursor_acceleration = None;
        self.begin_workspace_draft();
        self.pages.editor.editor_settings_dialog = Some(EditorSettingsDialogState {
            interaction: Default::default(),
            draft: cursor_preferences(&self.app.storage_config().editor),
            selected: 0,
        });
        if !self.can_change_editor_settings() {
            self.reject_editor_settings_change();
        }
    }

    fn update_editor_settings_form(
        &mut self,
        description: &editor_cursor::Form,
        form: ui::components::FormDialog,
    ) {
        use editor_cursor::Value;

        let editable = self.can_change_editor_settings();
        let dialog = self.pages.editor.editor_settings_dialog.as_mut().unwrap();
        dialog.interaction = form.interaction_state();
        dialog.selected = form.selected;
        if editable {
            for (field, edited) in description.fields.iter().zip(form.fields) {
                match field.value {
                    Value::Enabled(_) => dialog.draft.enabled = edited.value == "true",
                    Value::Number {
                        preference, value, ..
                    } => {
                        if let Ok(edited) = edited.value.parse::<u32>()
                            && edited != value
                        {
                            dialog.draft = dialog.draft.with_number(preference, edited);
                        }
                    }
                }
            }
        }
    }

    pub(in crate::session) fn save_editor_settings(&mut self) {
        if !self.can_change_editor_settings() {
            self.reject_editor_settings_change();
            return;
        }
        let Some(dialog) = self.pages.editor.editor_settings_dialog.clone() else {
            return;
        };
        let config = if let Some(storage) = self.storage_manager.clone() {
            let mut config = match storage.load_config() {
                Ok(config) => config,
                Err(error) => {
                    self.notify_page_error(i18n::msg!(
                        "shell-could-not-save-editor-settings-error",
                        error = error.to_string()
                    ));
                    return;
                }
            };
            store_cursor_preferences(&mut config.editor, dialog.draft);
            let draft = (
                self.pages.common.workspace_draft,
                self.pages.editor.editor_settings_dialog.clone(),
            );
            if self.defer_workspace_config(config.clone(), move |state, result| match result {
                Ok(config) => {
                    state.replace_storage_config(config);
                    state.notify_status(i18n::msg!("shell-editor-settings-saved"));
                    if (
                        state.pages.common.workspace_draft,
                        state.pages.editor.editor_settings_dialog.clone(),
                    ) == draft
                    {
                        state.pages.editor.editor_cursor_acceleration = None;
                        state.pages.editor.editor_settings_dialog = None;
                    }
                }
                Err(error) => state.notify_page_error(i18n::msg!(
                    "shell-could-not-save-editor-settings-error",
                    error = error.to_string()
                )),
            }) {
                return;
            }
            if let Err(error) = storage.save_config(&config) {
                self.notify_page_error(i18n::msg!(
                    "shell-could-not-save-editor-settings-error",
                    error = error.to_string()
                ));
                return;
            }
            self.notify_status(i18n::msg!("shell-editor-settings-saved"));
            config
        } else {
            let mut config = self.app.storage_config().clone();
            store_cursor_preferences(&mut config.editor, dialog.draft);
            self.notify_status(i18n::msg!("shell-editor-settings-applied-for-this-session"));
            config
        };
        self.replace_storage_config(config);
        self.pages.editor.editor_cursor_acceleration = None;
        self.pages.editor.editor_settings_dialog = None;
    }
}
