use super::{FileEffect, FileEvent};
use crate::components::explorer;
use crate::session::*;
use file_service::PickerFilter;
use tundra_sdk::files::PickMode;

impl ShellSession {
    pub(in crate::session) fn open_file_picker(
        &mut self,
        platform: &dyn Platform,
        mode: PickMode,
        snapshot: Option<document_engine::SaveSnapshot>,
    ) -> Option<PageInstanceId> {
        if self.is_strict_guest() || self.auth_session().is_none() {
            return None;
        }
        let storage = self.storage_manager.clone()?;
        let filter = match &mode {
            PickMode::Files { accept, .. } => Some(PickerFilter::files(accept)),
            PickMode::Folder => Some(PickerFilter::Folders),
            _ => None,
        };
        let purpose = if filter.is_some() {
            ExplorerPurpose::Pick(mode.clone())
        } else {
            ExplorerPurpose::EditorOpen
        };
        let preferred = self.explorer_user_dirs(platform).ok().and_then(|dirs| {
            explorer::locations::picker(super::folders(&dirs), &mode).map(std::path::Path::to_owned)
        });
        let previous = self.active_page_id();
        if let Some(path) = preferred.filter(|p| p.is_dir()) {
            self.open_explorer_at(platform, &storage, path, purpose);
        } else {
            self.open_default_explorer(platform, purpose);
        }
        if self.active_screen() != ShellScreen::Explorer || previous == self.active_page_id() {
            return None;
        }
        match mode {
            PickMode::Editor(name) => {
                self.pages.explorer.editor_picker_owner = self
                    .pages
                    .editor
                    .selected_id()
                    .map(|id| (id, self.pages.editor.editor_document_generation));
                self.configure_editor_picker(name, snapshot);
            }
            PickMode::Download(name) => self.configure_editor_picker(Some(name), None),
            PickMode::Folder | PickMode::Files { .. } => {
                self.update_explorer_state(|state| {
                    state.picker_filter = filter;
                    state.apply_projection();
                });
                self.refresh_hit_map();
            }
        }
        Some(self.active_page_id())
    }

    pub(in crate::session) fn confirm_picker(&mut self) {
        let Some(state) = self.app.explorer_state() else {
            return;
        };
        let request = FileEvent::Choose {
            current: state.current_path.clone(),
            selected: state.effective_selected_paths(),
        };
        let paths = match self.file_event(request) {
            Some(FileEffect::ReturnPaths(paths)) => paths,
            Some(FileEffect::InvalidSelection(message)) => return self.notify_toast(message),
            _ => return,
        };
        // A file may have changed since its directory was listed.
        let Some(state) = self.app.explorer_state() else {
            return;
        };
        let valid = match &self.pages.explorer.explorer_purpose {
            ExplorerPurpose::Pick(PickMode::Folder) => {
                paths.as_slice() == [state.current_path.as_path()]
                    && platform::validate_no_follow_path(&state.current_path, true).is_ok()
                    && state.current_path.is_dir()
            }
            ExplorerPurpose::Pick(PickMode::Files { multiple, .. }) => {
                !paths.is_empty()
                    && (*multiple || paths.len() == 1)
                    && paths == state.effective_selected_paths()
                    && paths.iter().all(|path| {
                        state
                            .picker_filter
                            .as_ref()
                            .is_some_and(|filter| filter.accepts(path))
                            && platform::validate_no_follow_path(path, true).is_ok()
                            && path
                                .symlink_metadata()
                                .is_ok_and(|metadata| metadata.is_file())
                    })
                    && state
                        .entries
                        .iter()
                        .filter(|entry| state.is_selected(&entry.path))
                        .all(|entry| {
                            entry.attributes.is_file
                                && !entry.attributes.symlink
                                && !entry.attributes.junction
                                && !matches!(
                                    entry.open_policy,
                                    platform::FileOpenPolicy::Blocked { .. }
                                )
                        })
            }
            _ => false,
        };
        if valid
            && paths.iter().all(|p| {
                PermissionService::new(self.debug_policy)
                    .authorize(
                        self.auth_session(),
                        PermissionAction::ReadFile,
                        Some(&p.to_string_lossy()),
                    )
                    .allowed
            })
        {
            self.return_picker_paths(paths);
        } else {
            self.notify_toast(i18n::msg!("picker-invalid-files"));
        }
    }

    pub(super) fn return_picker_paths(&mut self, paths: Vec<PathBuf>) {
        if self.pages.explorer.picked_files.is_empty() {
            self.pages.explorer.picked_files = paths;
            if self.pages.browser.selected_id().is_some() {
                self.close_explorer();
            }
        }
    }
}
