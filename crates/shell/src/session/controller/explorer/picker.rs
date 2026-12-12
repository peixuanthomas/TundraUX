use crate::session::*;
use app::explorer::PickerFilter;
use window_launch::PickMode;

impl ShellSession {
    pub(in crate::session) fn pick_music(&mut self, folder: bool) {
        if self.pages.music.picker.is_some() {
            return;
        }
        let request = PageInstanceId::new().get();
        let mode = if folder {
            PickMode::Folder
        } else {
            PickMode::Files {
                multiple: true,
                accept: ".mp3,.wav,.flac,.ogg,.m4a,.aac".into(),
            }
        };
        if self.route_window_launch(WindowLaunch::ExplorerPicker { request, mode }) {
            self.pages.music.picker = Some((request, folder));
        }
    }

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
        let ExplorerPurpose::Pick(mode) = &self.pages.explorer.explorer_purpose else {
            return;
        };
        let Some(state) = self.app.explorer_state() else {
            return;
        };
        if state.current_location.is_trash() {
            return;
        }
        let paths = match mode {
            PickMode::Folder => vec![state.current_path.clone()],
            PickMode::Files { multiple, .. } => {
                let selected = state.effective_selected_paths();
                if selected.is_empty()
                    || (!*multiple && selected.len() != 1)
                    || selected.iter().any(|path| {
                        !state
                            .picker_filter
                            .as_ref()
                            .is_some_and(|filter| filter.accepts(path))
                            || platform::validate_no_follow_path(path, true).is_err()
                            || !path
                                .symlink_metadata()
                                .is_ok_and(|metadata| metadata.is_file())
                    })
                    || state
                        .entries
                        .iter()
                        .filter(|e| state.is_selected(&e.path))
                        .any(|entry| {
                            !entry.attributes.is_file
                                || entry.attributes.symlink
                                || entry.attributes.junction
                                || matches!(
                                    entry.open_policy,
                                    platform::FileOpenPolicy::Blocked { .. }
                                )
                        })
                {
                    self.notify_toast(i18n::msg!("picker-invalid-files"));
                    return;
                }
                selected
            }
            _ => return,
        };
        if paths.iter().all(|p| {
            PermissionService::new(self.debug_policy)
                .authorize(
                    self.auth_session(),
                    PermissionAction::ReadFile,
                    Some(&p.to_string_lossy()),
                )
                .allowed
        }) {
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
        if let Some((_, folder)) = self.pages.music.picker.take_if(|(id, _)| *id == request) {
            if !paths.is_empty() {
                self.pages.music.commands.push_back(if folder {
                    audio_runtime::Command::AddFolder(paths.into_iter().next().unwrap())
                } else {
                    audio_runtime::Command::Open(paths)
                });
            }
            return;
        }
        if let Some((_, panel)) = self.pages.browser.picker.take_if(|(id, _)| *id == request) {
            self.finish_browser_picker(panel, paths);
            return;
        }
        self.finish_editor_file_picker(request, paths.into_iter().next(), platform);
    }
}
