use crate::process_host::registry::explorer_locations;
use crate::session::*;
use ui::{ExplorerFocus, ExplorerSaveFocus};

impl ShellSession {
    pub(in crate::session) fn configure_editor_picker(
        &mut self,
        suggested_name: Option<String>,
        snapshot: Option<document_engine::SaveSnapshot>,
    ) {
        self.pages.explorer.editor_picker_owner = self.pages.editor.selected_id();
        self.pages.explorer.editor_picker_save_submitted = false;
        let Some(suggested_name) = suggested_name else {
            self.pages.explorer.explorer_purpose = ExplorerPurpose::EditorOpen;
            self.notify_status(explorer_locations::document_hint(false));
            return;
        };
        let mut input = ui::components::TextInput::new("explorer.save.filename")
            .with_horizontal_scroll(true)
            .with_capture_name(i18n::tr!("ui-explorer-save-filename"));
        input.set_value(suggested_name);
        input.set_cursor(input.value().chars().count());
        input.set_selection_anchor(Some(0));
        input.set_focused(true);
        self.pages.explorer.explorer_purpose = ExplorerPurpose::EditorSaveAs { snapshot, input };
        self.set_explorer_focus(ui::ExplorerFocus::SavePicker(
            ui::ExplorerSaveFocus::Filename,
        ));
        self.notify_status(explorer_locations::document_hint(true));
    }

    pub(in crate::session) fn submit_editor_save_as_from_explorer(
        &mut self,
        platform: &dyn Platform,
    ) -> bool {
        let ExplorerPurpose::EditorSaveAs {
            snapshot, input, ..
        } = self.pages.explorer.explorer_purpose.clone()
        else {
            return false;
        };
        let name = match explorer_locations::save_filename(input.value()) {
            Ok(name) => name,
            Err(message) => {
                let _ = self.update_explorer_state(|state| {
                    state.error = Some(message);
                    state.message = None;
                });
                return true;
            }
        };
        let Some(directory) = self
            .app
            .explorer_state()
            .map(|state| state.current_path.clone())
        else {
            self.report_editor_error(i18n::LocalizedText::from(i18n::msg!(
                "app-explorer-save-unavailable"
            )));
            return true;
        };
        let path = directory.join(name);
        if let Some(snapshot) = snapshot {
            self.save_editor_document(path, snapshot, platform);
        } else {
            self.window_picked_files = vec![path];
        }
        true
    }

    pub(in crate::session) fn select_explorer_save_filename(
        &mut self,
        platform: &dyn Platform,
    ) -> bool {
        if !matches!(
            self.pages.explorer.explorer_purpose,
            ExplorerPurpose::EditorSaveAs { .. }
        ) {
            return false;
        }
        let Some(entry) = self
            .app
            .explorer_state()
            .and_then(ExplorerState::single_selected_entry)
        else {
            return false;
        };
        if entry.kind == file_service::ExplorerEntryKind::Directory {
            return false;
        }
        let name = entry.name.clone();
        let path = entry.path.clone();
        if let Some(parent) = path.parent()
            && self
                .app
                .explorer_state()
                .is_some_and(|state| state.current_path != parent)
        {
            self.apply_explorer_command(ExplorerCommand::Navigate(parent.to_owned()), platform);
            if self
                .app
                .explorer_state()
                .is_none_or(|state| state.current_path != parent || state.error.is_some())
            {
                return true;
            }
            self.update_explorer_state(|state| {
                if let Some(index) = state.entries.iter().position(|entry| entry.path == path) {
                    state.select_index(index, file_service::ExplorerSelectionMode::Replace);
                }
            });
        }
        let ExplorerPurpose::EditorSaveAs { input, .. } = &mut self.pages.explorer.explorer_purpose
        else {
            return false;
        };
        input.set_value(name);
        input.set_cursor(input.value().chars().count());
        input.set_selection_anchor(Some(0));
        true
    }

    pub(in crate::session) fn handle_explorer_save_picker_input(
        &mut self,
        event: InputEvent,
        platform: &dyn Platform,
    ) {
        if !matches!(
            self.pages.explorer.explorer_purpose,
            ExplorerPurpose::EditorSaveAs { .. }
        ) {
            return;
        }
        let focus = self.pages.explorer.explorer_focus;
        let filename = focus == ExplorerFocus::SavePicker(ExplorerSaveFocus::Filename);
        if let InputEvent::Key(key) = &event {
            if key.phase == InputPhase::Release {
                return;
            }
            if key.phase == InputPhase::Press && key.is_unmodified_action_key() {
                match key.key {
                    _ if super::input::explorer_shortcuts(key).any(|id| id == "confirm-picker") => {
                        self.submit_editor_save_as_from_explorer(platform);
                        return;
                    }
                    InputKey::Enter if filename => {
                        self.submit_editor_save_as_from_explorer(platform);
                        return;
                    }
                    InputKey::Enter | InputKey::Space | InputKey::Char(' ') if !filename => {
                        match focus {
                            ExplorerFocus::SavePicker(ExplorerSaveFocus::Cancel) => {
                                self.close_explorer()
                            }
                            ExplorerFocus::SavePicker(ExplorerSaveFocus::Save) => {
                                self.submit_editor_save_as_from_explorer(platform);
                            }
                            _ => {}
                        }
                        return;
                    }
                    _ => {}
                }
            }
        }
        if !filename {
            return;
        }
        let layout = ui::explorer_layout(self.touch_main(), &self.to_explorer_layout_view_model());
        let ExplorerPurpose::EditorSaveAs { input, .. } = &mut self.pages.explorer.explorer_purpose
        else {
            return;
        };
        input.handle_event_borderless(event, layout.save_name);
    }

    pub(in crate::session) fn explorer_save_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.active_screen() != ShellScreen::Explorer || !self.interactive_overlays().is_empty()
        {
            return None;
        }
        let layout = ui::explorer_layout(self.touch_main(), &self.to_explorer_layout_view_model());
        let (id, area) = match layout.hit_test(point.0, point.1)? {
            ui::ExplorerHitTarget::SavePicker(ExplorerSaveFocus::Save) => {
                ("explorer.save", layout.save_button)
            }
            ui::ExplorerHitTarget::SavePicker(ExplorerSaveFocus::Cancel) => {
                ("explorer.save.cancel", layout.save_cancel)
            }
            _ => return None,
        };
        Some(ui::components::ButtonRegion {
            id: id.into(),
            area,
            disabled: false,
        })
    }
}
