use super::{FileEffect, FileEvent};
use crate::session::*;
use app::explorer::PickerFilter;
use window_launch::PickMode;

impl ShellSession {
    pub(in crate::session) fn open_file_picker(&mut self, platform: &dyn Platform, mode: PickMode) {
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
        let preferred = self
            .explorer_user_dirs(platform)
            .ok()
            .and_then(|dirs| match &mode {
                PickMode::Download(_) => Some(dirs.downloads().to_owned()),
                PickMode::Folder => Some(dirs.music().to_owned()),
                _ => None,
            });
        if let Some(path) = preferred.filter(|p| p.is_dir())
            && let Some(storage) = self.storage_manager.clone()
        {
            self.open_explorer_at(platform, &storage, path, purpose);
        } else {
            self.open_default_explorer(platform, purpose);
        }
        if self.active_screen() != ShellScreen::Explorer {
            return;
        }
        match mode {
            PickMode::Editor(name) => self.configure_editor_picker(name, None),
            PickMode::Download(name) => self.configure_editor_picker(Some(name), None),
            PickMode::Folder | PickMode::Files { .. } => {
                self.update_explorer_state(|state| {
                    state.picker_filter = filter;
                    state.apply_projection();
                });
                self.refresh_hit_map();
            }
        }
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
        // Recheck the current selection and native file identity before replying to another window.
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
            self.window_picked_files = paths;
        } else {
            self.notify_toast(i18n::msg!("picker-invalid-files"));
        }
    }

    pub(in crate::session) fn finish_file_picker(
        &mut self,
        request: u64,
        paths: Vec<PathBuf>,
        platform: &dyn Platform,
    ) {
        if let Some((_, panel)) = self.pages.browser.picker.take_if(|(id, _)| *id == request) {
            self.finish_browser_picker(panel, paths);
            return;
        }
        self.finish_editor_file_picker(request, paths.into_iter().next(), platform);
    }
}
