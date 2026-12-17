mod archive;
pub(in crate::session) use archive::ExplorerArchiveDialog;
mod focus;
mod input;
mod picker;
mod save_picker;
mod search;
pub(in crate::session) mod tasks;
use crate::session::overlays::ResolvedExplorerOverlay;
use crate::session::*;
use app::explorer::ExplorerClipboardMode;
use tundra_sdk::App as _;
use tundra_sdk::files::{Effect as FileEffect, Event as FileEvent, Listing, Purpose};

impl ShellSession {
    pub(in crate::session) fn file_listing(&self, state: &ExplorerState) -> Listing {
        let purpose = match &self.pages.explorer.explorer_purpose {
            ExplorerPurpose::Browse => Purpose::Browse,
            ExplorerPurpose::DiagnosticsLogs => Purpose::Diagnostics,
            ExplorerPurpose::EditorOpen => Purpose::Edit,
            ExplorerPurpose::EditorSaveAs { .. } => Purpose::Save,
            ExplorerPurpose::Pick(window_launch::PickMode::Folder) => Purpose::Folder,
            ExplorerPurpose::Pick(window_launch::PickMode::Files { multiple, .. }) => {
                Purpose::Files {
                    multiple: *multiple,
                }
            }
            ExplorerPurpose::Pick(_) => Purpose::Edit,
        };
        let selected = state.effective_selected_count();
        let overlay = self.pages.explorer.explorer_overlay_mode;
        let menu = matches!(
            overlay,
            Some(ExplorerOverlayMode::ContextMenu { .. } | ExplorerOverlayMode::MoreActions)
        )
        .then(|| {
            let entry = state.single_selected_entry();
            tundra_sdk::files::MenuRequest {
                more: overlay == Some(ExplorerOverlayMode::MoreActions),
                archive: entry.is_some_and(|entry| {
                    entry.attributes.is_file
                        && app::explorer::archive::is_recognized_archive(&entry.path)
                }),
                can_add_launcher: selected > 0
                    && !state.current_location.is_trash()
                    && self.can_manage_launcher()
                    && if selected == 1 {
                        entry.is_some_and(|entry| entry.open_policy.requires_launcher())
                    } else {
                        state.entries.iter().any(|entry| {
                            entry.open_policy.requires_launcher() && state.is_selected(&entry.path)
                        })
                    },
                can_open_terminal: self.can_execute_command_line(),
            }
        });
        let settings = (overlay == Some(ExplorerOverlayMode::Options)).then(|| {
            let defaults = storage::ExplorerConfig::default();
            let binary = storage::ExplorerSizeFormat::HumanBinary;
            let configured = storage::ExplorerDateZone::ConfiguredTimezone;
            tundra_sdk::files::Settings {
                writable: self.can_change_explorer_settings(),
                hidden: (state.show_hidden, defaults.show_hidden),
                system: (state.show_system, defaults.show_system),
                extensions: (state.show_extensions, defaults.show_extensions),
                folders_first: (state.folders_first, defaults.folders_first),
                case_sensitive: (state.case_sensitive_sort, defaults.case_sensitive_sort),
                binary_sizes: (state.size_format == binary, defaults.size_format == binary),
                configured_zone: (
                    state.date_zone == configured,
                    defaults.date_zone == configured,
                ),
                confirm_delete: (state.confirm_delete, defaults.confirm_delete),
                confirm_conflicts: (
                    state.confirm_name_conflicts,
                    defaults.confirm_name_conflicts,
                ),
                sidebar: (state.show_sidebar, defaults.show_sidebar),
            }
        });
        Listing {
            menu,
            settings,
            input: self.pages.explorer.explorer_input_mode,
            restore_original: state.current_location.is_trash()
                && state
                    .single_selected_entry()
                    .is_some_and(|entry| entry.original_path.is_some()),
            purpose,
            trash: state.current_location.is_trash(),
            back: !state.back_history.is_empty(),
            forward: !state.forward_history.is_empty(),
            parent: state.current_path.parent().is_some(),
            busy: state.operation.is_some(),
            empty: state.entries.is_empty(),
            selected,
            can_play_selection: selected > 1
                && purpose == Purpose::Browse
                && self.app.explorer_controller().can_open_music_queue(state),
            clipboard: state.clipboard.is_some(),
            undo: state.can_undo,
            selection_mode: state.selection_mode,
            subfolders: state.include_subfolders,
        }
    }

    pub(in crate::session) fn file_page(
        &self,
        state: &ExplorerState,
        entries: Option<Vec<tundra_sdk::files::Entry>>,
    ) -> tundra_sdk::files::Page {
        let mut application = self.pages.explorer.application().clone();
        application.update(FileEvent::Listing(self.file_listing(state)));
        if let Some(entries) = entries {
            application.update(FileEvent::Records {
                root: state.current_path.clone(),
                entries,
                show_extensions: state.show_extensions,
                searching: !state.query.is_empty(),
            });
        }
        application.page()
    }

    fn file_event(&mut self, event: FileEvent) -> Option<FileEffect> {
        let listing = self.file_listing(self.app.explorer_state()?);
        let application = self.pages.explorer.application_mut();
        application.update(FileEvent::Listing(listing));
        application.update(event).into_iter().next()
    }

    pub(in crate::session) fn handle_explorer_locations_pointer(
        &mut self,
        mouse: MouseInput,
    ) -> bool {
        let dragging = matches!(
            self.scrollbar_drag,
            Some(ScrollbarDragState::ExplorerLocations { .. })
        );
        if self.active_screen() != ShellScreen::Explorer
            || self.pages.explorer.explorer_overlay_mode.is_some()
        {
            if dragging {
                self.scrollbar_drag = None;
            }
            return false;
        }
        if matches!(mouse.kind, ui::MouseEventKind::Up(PointerButton::Left)) && dragging {
            self.scrollbar_drag = None;
            return true;
        }
        if !matches!(
            mouse.kind,
            ui::MouseEventKind::Scroll(_) | ui::MouseEventKind::Down(PointerButton::Left)
        ) && !(dragging && matches!(mouse.kind, ui::MouseEventKind::Drag(PointerButton::Left)))
        {
            return false;
        }
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return false;
        };
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(main, &model);
        let Some(track) = layout.quick_location_scrollbar else {
            return false;
        };
        let count = model.quick_locations.len();
        let viewport = layout.quick_location_visible_capacity;
        let (start, thumb) =
            ui::components::Scrollbar::new(count, viewport, layout.quick_location_visible_start)
                .thumb_range(track);
        match mouse.kind {
            ui::MouseEventKind::Scroll(direction)
                if layout
                    .sidebar
                    .is_some_and(|sidebar| rect_contains(sidebar, mouse.coordinates())) =>
            {
                self.pages.explorer.explorer_locations_scroll = Some(match direction {
                    ScrollDirection::Up => layout.quick_location_visible_start.saturating_sub(1),
                    ScrollDirection::Down => layout
                        .quick_location_visible_start
                        .saturating_add(1)
                        .min(count.saturating_sub(viewport)),
                    _ => layout.quick_location_visible_start,
                });
                return true;
            }
            ui::MouseEventKind::Down(PointerButton::Left)
                if ScrollbarOrientation::VerticalRight.hit_test(track, mouse.coordinates()) =>
            {
                let relative = mouse.row().saturating_sub(track.y);
                let grab_offset = if (start..start + thumb).contains(&relative) {
                    relative - start
                } else {
                    thumb / 2
                };
                self.scrollbar_drag = Some(ScrollbarDragState::ExplorerLocations { grab_offset });
            }
            ui::MouseEventKind::Drag(PointerButton::Left) if dragging => {}
            _ => return false,
        }
        let Some(ScrollbarDragState::ExplorerLocations { grab_offset }) = self.scrollbar_drag
        else {
            return false;
        };
        self.pages.explorer.explorer_locations_scroll = Some(scrollbar_window_start(
            mouse.row(),
            grab_offset,
            track.y,
            track.height,
            thumb,
            count,
            viewport,
        ));
        true
    }

    pub(in crate::session) fn navigate_explorer_selection(
        &mut self,
        key: InputKey,
        mode: app::explorer::ExplorerSelectionMode,
        platform: &dyn Platform,
    ) {
        let model = self.to_explorer_layout_view_model();
        if model.entry_count() == 0 {
            return;
        }
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let page_size = match self.shell_layout_for(area) {
            ui::ShellLayout::Full { main, .. } => {
                ui::explorer_layout(main, &model).visible_capacity.max(1)
            }
            _ => 1,
        };
        let current = model.selected_index.unwrap_or(0);
        let last = model.entry_count() - 1;
        let index = match key {
            InputKey::Up => current.saturating_sub(1),
            InputKey::Down => current.saturating_add(1).min(last),
            InputKey::Home => 0,
            InputKey::End => last,
            InputKey::PageUp => current.saturating_sub(page_size),
            InputKey::PageDown => current.saturating_add(page_size).min(last),
            _ => return,
        };
        let mode = if self
            .app
            .explorer_state()
            .is_some_and(|state| state.selection_mode)
            && mode == app::explorer::ExplorerSelectionMode::Replace
        {
            app::explorer::ExplorerSelectionMode::FocusOnly
        } else {
            mode
        };
        self.apply_explorer_command(ExplorerCommand::SelectIndexWithMode(index, mode), platform);
    }

    pub(in crate::session) fn open_explorer_keyboard_context_menu(&mut self) {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let model = self.to_explorer_layout_view_model();
        let anchor = match self.shell_layout_for(area) {
            ui::ShellLayout::Full { main, .. } => ui::explorer_layout(main, &model)
                .rows
                .iter()
                .find(|row| Some(row.index) == model.selected_index)
                .map(|row| (row.area.x, row.area.y))
                .unwrap_or((main.x, main.y)),
            _ => (0, 0),
        };
        self.open_explorer_popup(ExplorerOverlayMode::ContextMenu { anchor }, anchor);
    }

    fn explorer_user_dirs(
        &self,
        platform: &dyn Platform,
    ) -> Result<platform::UserDirs, platform::PlatformError> {
        match self.app.auth_session() {
            Some(_) if platform::LaunchOptions::current().user.is_some() => platform.user_dirs(),
            Some(session) => platform.user_dirs_for_user(&session.username),
            None => Err(platform::PlatformError::InvalidInput {
                message: "Login required".to_string(),
            }),
        }
    }

    pub(in crate::session) fn replace_explorer_state(
        &mut self,
        explorer_state: Option<ExplorerState>,
    ) {
        if explorer_state.is_some() {
            self.pages.explorer.application();
        }
        let _ = self.app.dispatch_at(
            app::AppCommand::SetExplorerState(explorer_state),
            Instant::now(),
        );
    }

    pub(in crate::session) fn update_explorer_state<T>(
        &mut self,
        update: impl FnOnce(&mut ExplorerState) -> T,
    ) -> Option<T> {
        let mut explorer_state = self.app.explorer_state()?.clone();
        let result = update(&mut explorer_state);
        self.replace_explorer_state(Some(explorer_state));
        Some(result)
    }

    pub(in crate::session) fn can_change_explorer_settings(&self) -> bool {
        PermissionService::new(self.debug_policy)
            .authorize(
                self.app.auth_session(),
                PermissionAction::ChangeSettings,
                None,
            )
            .allowed
    }

    pub(in crate::session) fn open_explorer(&mut self, platform: &dyn Platform) {
        self.open_default_explorer(platform, ExplorerPurpose::Browse);
    }

    pub(in crate::session) fn open_default_explorer(
        &mut self,
        platform: &dyn Platform,
        purpose: ExplorerPurpose,
    ) {
        if self.is_strict_guest() {
            self.pages.common.error_message = None;
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "shell-guest-access-is-read-only"
            )));
            return;
        }
        if self.app.auth_session().is_none() {
            self.pages.common.error_message = Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-login-required"
            )));
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            self.pages.common.error_message = Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-storage-unavailable"
            )));
            return;
        };

        if purpose == ExplorerPurpose::Browse && self.route_window_launch(WindowLaunch::Explorer) {
            return;
        }
        if purpose == ExplorerPurpose::Browse
            && self.app.storage_config().explorer.reopen_last_directory
            && let Some(session) = self.app.auth_session()
            && let Some(path) = storage.load_explorer_directory(&session.user_id)
            && path.is_absolute()
            && std::fs::read_dir(&path).is_ok()
        {
            self.open_explorer_at(platform, &storage, path, purpose);
            return;
        }
        let user_dirs = match self.explorer_user_dirs(platform) {
            Ok(dirs) => dirs,
            Err(error) => {
                let message = error.to_string();
                self.pages.common.error_message = Some(message.clone().into());
                self.notify_page_alert_with_key(
                    EXPLORER_ALERT_KEY,
                    message,
                    ui::NotificationTone::Error,
                );
                return;
            }
        };
        let working_directory = std::env::current_dir().ok();
        let start_path = [
            user_dirs.documents(),
            user_dirs.desktop(),
            user_dirs.downloads(),
            user_dirs.pictures(),
            user_dirs.videos(),
            user_dirs.music(),
        ]
        .into_iter()
        .chain(working_directory.as_deref())
        .find(|path| std::fs::read_dir(path).is_ok())
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| {
            working_directory
                .clone()
                .unwrap_or_else(|| user_dirs.documents().to_path_buf())
        });
        let used_fallback = start_path != user_dirs.documents();

        self.open_explorer_at(platform, &storage, start_path, purpose);
        if used_fallback
            && let Some(explorer) = self.app.explorer_state()
            && explorer.error.is_none()
        {
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "shell-explorer-default-directory-fallback",
                path = explorer.current_path.display().to_string()
            )));
        }
    }

    pub(in crate::session) fn open_explorer_at(
        &mut self,
        platform: &dyn Platform,
        _storage: &StorageManager,
        start_path: std::path::PathBuf,
        purpose: ExplorerPurpose,
    ) {
        if self.route_window_launch(WindowLaunch::ExplorerPath {
            path: start_path.as_os_str().to_owned(),
            diagnostics: matches!(purpose, ExplorerPurpose::DiagnosticsLogs),
            open: false,
            select: None,
        }) {
            return;
        }
        self.enter_new_page(ShellScreen::Explorer);
        let explorer_config = self.app.storage_config().explorer.clone();
        self.replace_explorer_state(Some(ExplorerState::with_config(
            start_path,
            &explorer_config,
        )));
        self.pages.explorer.explorer_purpose = purpose;
        self.refresh_explorer_quick_locations(platform);
        self.pages.explorer.explorer_input_mode = ExplorerInputMode::Browse;
        self.pages.explorer.explorer_input.clear();
        self.pages.explorer.explorer_input_replace_all = false;
        self.pages.explorer.explorer_overlay_mode = None;
        self.pages.common.focused_component = ShellComponent::Explorer;
        self.notify_status(i18n::LocalizedText::from(i18n::msg!("shell-explorer")));
        self.apply_explorer_command(ExplorerCommand::Refresh, platform);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_explorer(&mut self) {
        self.return_from_screen(ShellScreen::Explorer);
    }

    pub(in crate::session) fn finish_explorer_page_close(&mut self, id: PageInstanceId) {
        let Some(picker) = self.pages.explorer.get(id) else {
            return;
        };
        if !matches!(
            picker.explorer_purpose,
            ExplorerPurpose::EditorOpen | ExplorerPurpose::EditorSaveAs { .. }
        ) {
            return;
        }
        let Some(owner) = picker.editor_picker_owner else {
            return;
        };
        let cancelled_save = !picker.editor_picker_save_submitted
            && matches!(
                picker.explorer_purpose,
                ExplorerPurpose::EditorSaveAs { .. }
            );
        let Some(editor) = self.pages.editor.get_mut(owner) else {
            return;
        };
        editor.close_document_picker();
        if cancelled_save {
            let close_after_save = editor.cancel_document_save();
            if close_after_save
                && self.window_close == crate::session::app_host::WindowClose::Checking
            {
                self.window_close = crate::session::app_host::WindowClose::Cancelled;
                self.approved_editor_closes.clear();
            }
        }
    }

    pub(in crate::session) fn remember_explorer_directory(
        &mut self,
        pages: impl IntoIterator<Item = PageInstanceId>,
    ) {
        let directory = pages.into_iter().find_map(|id| {
            if self.pages.explorer.get(id)?.explorer_purpose != ExplorerPurpose::Browse {
                return None;
            }
            self.with_page_context(id, |state| {
                state
                    .app
                    .explorer_state()
                    .map(|state| state.current_path.clone())
            })
            .flatten()
            .filter(|path| path.is_absolute())
        });
        if let Some(directory) = directory
            && let Some(session) = self.app.auth_session()
            && let Some(storage) = self.storage_manager.as_ref()
            && let Err(error) = storage.save_explorer_directory(&session.user_id, &directory)
        {
            self.notify_alert_with_tone(
                i18n::msg!(
                    "shell-could-not-save-arg1-error",
                    arg1 = i18n::tr!("settings-explorer-reopen-last-directory"),
                    error = error.to_string()
                ),
                ui::NotificationTone::Error,
            );
        }
    }

    pub(in crate::session) fn refresh_explorer_quick_locations(&mut self, platform: &dyn Platform) {
        let retained_volumes = self
            .app
            .explorer_state()
            .map(|state| {
                state
                    .quick_locations
                    .iter()
                    .filter(|location| {
                        location.kind == app::explorer::ExplorerQuickLocationKind::Volume
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut locations = Vec::new();
        if let Ok(dirs) = self.explorer_user_dirs(platform) {
            locations.extend([
                app::explorer::ExplorerQuickLocation::new(
                    "desktop",
                    i18n::LocalizedText::from(i18n::msg!("shell-desktop")),
                    dirs.desktop(),
                    "desktop",
                ),
                app::explorer::ExplorerQuickLocation::new(
                    "documents",
                    i18n::LocalizedText::from(i18n::msg!("shell-documents")),
                    dirs.documents(),
                    "documents",
                ),
                app::explorer::ExplorerQuickLocation::new(
                    "downloads",
                    i18n::LocalizedText::from(i18n::msg!("shell-downloads")),
                    dirs.downloads(),
                    "downloads",
                ),
                app::explorer::ExplorerQuickLocation::new(
                    "pictures",
                    i18n::LocalizedText::from(i18n::msg!("shell-pictures")),
                    dirs.pictures(),
                    "pictures",
                ),
                app::explorer::ExplorerQuickLocation::new(
                    "music",
                    i18n::LocalizedText::from(i18n::msg!("shell-music")),
                    dirs.music(),
                    "music",
                ),
                app::explorer::ExplorerQuickLocation::new(
                    "videos",
                    i18n::LocalizedText::from(i18n::msg!("shell-videos")),
                    dirs.videos(),
                    "videos",
                ),
            ]);
        }
        let volumes = platform
            .local_volumes()
            .map_or(retained_volumes, |volumes| {
                volumes
                    .into_iter()
                    .enumerate()
                    .map(|(index, volume)| {
                        let root_label = volume.root.display().to_string();
                        let label = volume
                            .label
                            .filter(|label| !label.trim().is_empty())
                            .map(|label| format!("{label} ({root_label})"))
                            .unwrap_or_else(|| root_label.clone());
                        app::explorer::ExplorerQuickLocation::volume(
                            format!("volume-{index}-{root_label}"),
                            label,
                            volume.root,
                        )
                    })
                    .collect()
            });
        locations.extend(volumes);
        locations.push(app::explorer::ExplorerQuickLocation::trash());
        let mut unique = Vec::with_capacity(locations.len());
        for mut location in locations {
            let duplicate = unique
                .iter()
                .any(|existing: &app::explorer::ExplorerQuickLocation| {
                    (existing.is_trash() && location.is_trash())
                        || (!existing.is_trash()
                            && !location.is_trash()
                            && existing.path == location.path)
                });
            if !duplicate {
                location.enabled = location.is_trash() || location.path.is_dir();
                unique.push(location);
            }
        }
        let _ = self.update_explorer_state(|state| {
            state.quick_locations = unique;
        });
    }

    pub(in crate::session) fn resolve_explorer_alert(&mut self) {
        let resolved_message = self.page_alert_message_for_key(EXPLORER_ALERT_KEY).cloned();
        if self.pages.common.error_message.as_ref() == resolved_message.as_ref() {
            self.pages.common.error_message = None;
        }
        self.resolve_page_alert(EXPLORER_ALERT_KEY);
    }

    fn activate_explorer_quick_location(&mut self, index: usize, platform: &dyn Platform) {
        self.pages.explorer.explorer_locations_scroll = None;
        let model = self.to_explorer_layout_view_model();
        let Some(command) = self
            .app
            .explorer_state()
            .and_then(|state| explorer_quick_location_command(&model, state, index))
        else {
            return;
        };
        if let ExplorerCommand::Navigate(path) = &command
            && !path.is_dir()
        {
            return;
        }
        self.apply_explorer_command(command, platform);
    }

    fn activate_explorer_breadcrumb(&mut self, index: usize, platform: &dyn Platform) {
        let model = self.to_explorer_layout_view_model();
        if let Some(path) = self.explorer_breadcrumb_path(&model, index) {
            self.apply_explorer_command(ExplorerCommand::Navigate(path), platform);
        }
    }

    fn explorer_breadcrumb_path(
        &self,
        model: &ui::ExplorerViewModel,
        index: usize,
    ) -> Option<PathBuf> {
        model.breadcrumbs.get(index).filter(|crumb| crumb.enabled)?;
        self.app
            .explorer_state()?
            .current_path
            .ancestors()
            .nth(model.breadcrumbs.len() - 1 - index)
            .map(PathBuf::from)
    }

    pub(in crate::session) fn refresh_explorers_containing(
        &mut self,
        path: &std::path::Path,
        platform: &dyn Platform,
    ) {
        for id in self.pages.explorer.ids() {
            self.with_page_context(id, |session| {
                let matching_directory = session.app.explorer_state().is_some_and(|state| {
                    matches!(&state.current_location,
                        app::explorer::ExplorerLocation::Directory(directory)
                            if Some(directory.as_path()) == path.parent() || (state.include_subfolders && !state.query.is_empty() && path.starts_with(directory)))
                });
                if matching_directory {
                    session.apply_explorer_command(ExplorerCommand::Refresh, platform);
                }
            });
        }
    }

    pub(in crate::session) fn complete_explorer_workspace_command(
        &mut self,
        explorer: ExplorerState,
    ) {
        let error = explorer.error.clone();
        let message = explorer.message.clone();
        let _ = self.update_explorer_state(|current| {
            if current.current_location == explorer.current_location {
                current.invalidate_subfolder_search();
                current.all_entries = explorer.all_entries;
                current.listing_warning_count = explorer.listing_warning_count;
                current.apply_projection();
            }
            current.error = explorer.error;
            current.message = explorer.message;
        });
        self.sync_explorer_search();
        let _ = self.app.refresh_shared_explorer();
        if let Some(error) = error {
            self.report_explorer_task_error(error);
        } else {
            self.resolve_explorer_alert();
            if let Some(message) = message {
                self.notify_status(message);
            }
        }
    }

    fn explorer_action_disabled(&mut self, action: tundra_sdk::files::Action) -> bool {
        let Some(state) = self.app.explorer_state() else {
            return true;
        };
        let page = self.file_page(state, None);
        let Some(binding) = page.commands.into_iter().find(|item| item.action == action) else {
            return true;
        };
        if let Some(reason) = binding.disabled_reason {
            self.report_explorer_task_error(reason);
        }
        !binding.enabled
    }

    pub(in crate::session) fn apply_explorer_command(
        &mut self,
        command: ExplorerCommand,
        platform: &dyn Platform,
    ) {
        // Keyboard and automation commands can arrive after the selection has changed.
        use tundra_sdk::files::Action;
        let action = match command {
            ExplorerCommand::Cut => Some(Action::Cut),
            ExplorerCommand::Copy => Some(Action::Copy),
            ExplorerCommand::Paste => Some(Action::Paste),
            ExplorerCommand::Undo => Some(Action::Undo),
            ExplorerCommand::DeleteToTrash => Some(Action::Delete),
            ExplorerCommand::DumpTrash => Some(Action::DumpTrash),
            _ => None,
        };
        if action.is_some_and(|action| self.explorer_action_disabled(action)) {
            return;
        }
        if matches!(command, ExplorerCommand::NavigateTrash)
            && matches!(
                self.pages.explorer.explorer_purpose,
                ExplorerPurpose::Pick(_) | ExplorerPurpose::EditorSaveAs { .. }
            )
        {
            return;
        }
        let command = if matches!(
            command,
            ExplorerCommand::OpenSelected | ExplorerCommand::OpenSelectedInEditor
        ) {
            let directory = self
                .app
                .explorer_state()
                .and_then(ExplorerState::single_selected_entry)
                .is_some_and(|entry| entry.attributes.is_dir);
            match self.file_event(FileEvent::OpenSelection {
                directory,
                in_editor: matches!(command, ExplorerCommand::OpenSelectedInEditor),
            }) {
                Some(FileEffect::ConfirmPicker) => return self.confirm_picker(),
                Some(FileEffect::SelectFilename) => {
                    self.select_explorer_save_filename(platform);
                    return;
                }
                Some(FileEffect::Open) => ExplorerCommand::OpenSelected,
                Some(FileEffect::Edit) => ExplorerCommand::OpenSelectedInEditor,
                _ => return,
            }
        } else {
            command
        };
        if matches!(
            command,
            ExplorerCommand::Paste
                | ExplorerCommand::RestoreSelected
                | ExplorerCommand::RestoreSelectedToDirectory(_)
                | ExplorerCommand::ResolveRestoreConflict(_)
                | ExplorerCommand::ResolveConflict { .. }
                | ExplorerCommand::DeleteToTrash
                | ExplorerCommand::DumpTrash
        ) {
            self.pages.explorer.explorer_overlay_selection = usize::from(matches!(
                command,
                ExplorerCommand::DeleteToTrash | ExplorerCommand::DumpTrash
            ));
        }
        if let ExplorerCommand::ResolveConflict { action, .. } = &command
            && self.pages.explorer.archive_dialog.is_some()
        {
            self.resolve_archive_conflict(*action);
            return;
        }
        if self.try_handle_explorer_background_command(&command, platform) {
            return;
        }
        let command_kind = command.clone();
        let can_change_settings = self.can_change_explorer_settings();
        let Some(storage) = self.storage_manager.clone() else {
            let message = i18n::LocalizedText::from(i18n::msg!("shell-storage-unavailable"));
            self.pages.common.error_message = Some(message.clone().into());
            self.notify_page_alert_with_key(
                EXPLORER_ALERT_KEY,
                message,
                ui::NotificationTone::Error,
            );
            return;
        };
        if self.app.explorer_state().is_none() {
            let message = i18n::LocalizedText::from(i18n::msg!("shell-explorer-unavailable"));
            self.pages.common.error_message = Some(message.clone().into());
            self.notify_page_alert_with_key(
                EXPLORER_ALERT_KEY,
                message,
                ui::NotificationTone::Error,
            );
            return;
        }

        // Explorer's advanced options are global defaults. A regular user may still
        // rearrange the current view, but must not be able to alter those defaults.
        if explorer_command_requires_global_settings_permission(&command_kind)
            && !can_change_settings
        {
            let _ = self.update_explorer_state(|state| {
                state.error = None;
                state.message = Some(i18n::LocalizedText::from(i18n::msg!(
                    "shell-explorer-options-are-read-only-administrator-permission-is-required"
                )));
            });
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "shell-explorer-options-are-read-only"
            )));
            self.refresh_hit_map();
            return;
        }

        if crate::session_services::SessionServicesClient::current().is_some()
            && matches!(command, ExplorerCommand::Copy | ExplorerCommand::Cut)
        {
            let Some(explorer) = self.app.explorer_state() else {
                return;
            };
            let cut = matches!(command, ExplorerCommand::Cut);
            let mode = if cut {
                ExplorerClipboardMode::Cut
            } else {
                ExplorerClipboardMode::Copy
            };
            let clipboard = match app::explorer::prepare_explorer_clipboard(explorer, mode) {
                Ok(clipboard) => clipboard,
                Err(error) => {
                    self.report_explorer_task_error(error.localized().message);
                    return;
                }
            };
            let operation = crate::session_services::SessionServicesClient::encode(
                &app::explorer::ExplorerSharedRequest::SetClipboard(Some(clipboard)),
            );
            let queued = operation.and_then(|operation| {
                self.submit_workspace_clipboard(
                    workspace_protocol::ServiceOperation::UpdateFileOperations { operation },
                    move |state, result| {
                        let result = result.and_then(|value| match value {
                            workspace_protocol::ServiceValue::Versioned { value, .. } => {
                                serde_json::from_value(value).map_err(io::Error::other)
                            }
                            workspace_protocol::ServiceValue::Empty => {
                                Err(io::ErrorKind::InvalidData.into())
                            }
                        });
                        match result {
                            Ok(snapshot) => {
                                state.app.apply_shared_explorer_snapshot(snapshot);
                                let message = if cut {
                                    i18n::msg!("file-operation-cut-selection")
                                } else {
                                    i18n::msg!("file-operation-copied-selection")
                                };
                                let _ = state.update_explorer_state(|current| {
                                    current.error = None;
                                    current.message = Some(message.clone().into());
                                });
                                state.pages.common.error_message = None;
                                state.resolve_explorer_alert();
                                state.notify_status(message);
                            }
                            Err(error) => state.report_explorer_task_error(error.to_string()),
                        }
                    },
                )
            });
            if let Err(error) = queued {
                self.report_explorer_task_error(error.to_string());
            }
            return;
        }
        if crate::session_services::SessionServicesClient::current().is_some()
            && matches!(command, ExplorerCommand::Undo | ExplorerCommand::Rename(_))
        {
            let Some(mut explorer) = self.app.explorer_state().cloned() else {
                return;
            };
            let controller = self.app.explorer_controller();
            let auth = self.app.auth_session().cloned();
            if let Err(error) = self.submit_workspace_job(
                move || {
                    let platform = platform::native_platform();
                    controller.apply(
                        &mut explorer,
                        command,
                        auth.as_ref(),
                        platform.as_ref(),
                        &storage,
                    );
                    explorer
                },
                |explorer| explorer.error.is_none(),
                Self::complete_explorer_workspace_command,
            ) {
                self.report_explorer_task_error(error.to_string());
            }
            return;
        }
        let (_, effect) =
            self.app
                .dispatch_explorer_at(command, platform, &storage, Instant::now());
        self.sync_explorer_search();
        self.handle_explorer_effect(effect, platform, &storage, can_change_settings);
        let (pending_dialog, pending_conflict, explorer_error, explorer_message) = self
            .app
            .explorer_state()
            .map(|state| {
                (
                    state.pending_dialog.clone(),
                    state.pending_conflict.clone(),
                    state.error.clone(),
                    state.message.clone(),
                )
            })
            .unwrap_or((None, None, None, None));
        if let Some(error) = explorer_error {
            self.pages.common.error_message = Some(error.clone());
            self.notify_page_alert_with_key(EXPLORER_ALERT_KEY, error, ui::NotificationTone::Error);
        } else {
            self.pages.common.error_message = None;
            self.resolve_explorer_alert();
            if let Some(message) = explorer_message {
                self.notify_status(message);
            }
        }

        if matches!(
            command_kind,
            ExplorerCommand::DeleteToTrash
                | ExplorerCommand::ConfirmDelete
                | ExplorerCommand::DumpTrash
                | ExplorerCommand::ConfirmDumpTrash
        ) && let Some(dialog) = pending_dialog
        {
            let (confirm_label, follow_up) = match dialog.kind {
                app::explorer::ExplorerDialogKind::DeleteToTrash => (
                    i18n::LocalizedText::from(i18n::msg!("shell-move")),
                    ShellCommand::ExplorerConfirmDelete,
                ),
                app::explorer::ExplorerDialogKind::DumpTrash => (
                    i18n::LocalizedText::from(i18n::msg!("shell-empty")),
                    ShellCommand::ExplorerConfirmDumpTrash,
                ),
            };
            self.notify_modal_with_options(
                ShellNotification::modal(
                    dialog.title,
                    dialog.message,
                    ui::NotificationTone::Warning,
                    vec![
                        ShellNotificationAction::new("confirm", confirm_label)
                            .with_shortcut(InputKey::Char('y'))
                            .with_follow_up(follow_up),
                        ShellNotificationAction::new(
                            "cancel",
                            i18n::LocalizedText::from(i18n::msg!("shell-cancel")),
                        )
                        .with_shortcut(InputKey::Char('n'))
                        .cancel()
                        .with_follow_up(ShellCommand::CancelExplorerInput),
                    ],
                )
                .with_key(EXPLORER_DELETE_NOTIFICATION_KEY)
                .with_cancel_default(),
            );
        }

        if matches!(
            command_kind,
            ExplorerCommand::Paste | ExplorerCommand::ResolveConflict { .. }
        ) {
            // Name conflicts are rendered and hit-tested by the Explorer itself. Keep the old
            // notification key clean so it cannot cover the clickable Ratatui conflict dialog.
            let _ = pending_conflict;
            self.notification_dismiss_modal_by_key(EXPLORER_CONFLICT_NOTIFICATION_KEY);
        }
    }

    pub(in crate::session) fn open_selected_download(&mut self, platform: &dyn Platform) {
        let Some(storage) = self.storage_manager.clone() else {
            return;
        };
        let (_, effect) = self.app.dispatch_explorer_at(
            ExplorerCommand::OpenSelected,
            platform,
            &storage,
            Instant::now(),
        );
        // A download may open only a built-in viewer. External launches stay in Explorer.
        if let ExplorerEffect::OpenRequested(request) = &effect
            && matches!(
                request.target,
                ExplorerOpenTarget::Music
                    | ExplorerOpenTarget::Editor
                    | ExplorerOpenTarget::Archive
            )
        {
            self.handle_explorer_effect(effect, platform, &storage, false);
        } else if let Some(message) = self.app.explorer_state().and_then(|s| s.error.clone()) {
            self.notify_status(message);
        } else {
            self.notify_toast(i18n::msg!("web-explorer-launch"));
        }
    }

    pub(in crate::session) fn handle_explorer_effect(
        &mut self,
        effect: ExplorerEffect,
        platform: &dyn Platform,
        storage: &StorageManager,
        can_change_settings: bool,
    ) {
        match effect {
            ExplorerEffect::None => {}
            ExplorerEffect::PlayFiles(paths) => self
                .window_launches
                .push_back(WindowRequest::OpenAudio(paths)),
            ExplorerEffect::PersistConfig(_explorer) if !can_change_settings => {
                // Sorting is deliberately session-local for non-admin users. The controller has
                // already updated the in-memory projection; skip persistence of shared defaults.
                let _ = self.update_explorer_state(|state| {
                    state.error = None;
                    state.message = Some(i18n::LocalizedText::from(i18n::msg!(
                        "shell-sort-applied-for-this-session-explorer-defaults-are-read-only"
                    )));
                });
            }
            ExplorerEffect::PersistConfig(explorer) => match storage.load_config() {
                Ok(mut config) => {
                    config.explorer = storage::ExplorerConfig {
                        reopen_last_directory: config.explorer.reopen_last_directory,
                        ..explorer
                    };
                    if self.defer_workspace_config(config.clone(), |state, result| match result {
                        Ok(config) => state.replace_storage_config(config),
                        Err(error) => {
                            state.report_explorer_task_error(i18n::msg!(
                                "shell-could-not-save-explorer-options-error",
                                error = error.to_string()
                            ));
                        }
                    }) {
                        return;
                    }
                    if let Err(error) = storage.save_config(&config) {
                        let _ = self.update_explorer_state(|state| {
                            state.error = Some(i18n::LocalizedText::from(i18n::msg!(
                                "shell-could-not-save-explorer-options-error",
                                error = error.to_string()
                            )));
                            state.message = None;
                        });
                    } else {
                        self.replace_storage_config(config);
                    }
                }
                Err(error) => {
                    let _ = self.update_explorer_state(|state| {
                        state.error = Some(i18n::LocalizedText::from(i18n::msg!(
                            "shell-could-not-load-explorer-options-error",
                            error = error.to_string()
                        )));
                        state.message = None;
                    });
                }
            },
            ExplorerEffect::OpenRequested(request) => match request.target {
                ExplorerOpenTarget::Music => {
                    self.window_launches
                        .push_back(WindowRequest::OpenAudio(vec![request.path]));
                }
                ExplorerOpenTarget::Archive => {
                    self.open_archive_extraction(request.path, None, None)
                }
                ExplorerOpenTarget::SystemDefault => {
                    let result = platform.open_path(&request.path);
                    let _ = self.update_explorer_state(|state| match result {
                        Ok(()) => {
                            state.message = Some(i18n::LocalizedText::from(i18n::msg!(
                                "shell-opened-arg1",
                                arg1 = request.path.display().to_string()
                            )));
                            state.error = None;
                        }
                        Err(error) => {
                            state.error = Some(error.to_string().into());
                            state.message = None;
                        }
                    });
                }
                ExplorerOpenTarget::Editor => {
                    if self.window_owner.is_app()
                        && self.pages.explorer.explorer_purpose == ExplorerPurpose::EditorOpen
                    {
                        self.window_picked_files = vec![request.path];
                    } else {
                        self.open_editor_path(request.path);
                    }
                }
                ExplorerOpenTarget::Launcher => self.open_launcher_for_path(request.path, platform),
            },
        }
    }
    pub(in crate::session) fn begin_explorer_input(&mut self, mode: ExplorerInputMode) {
        use tundra_sdk::files::Action;
        let action = match mode {
            ExplorerInputMode::NewFolder | ExplorerInputMode::NewTextFile => Some(Action::New),
            ExplorerInputMode::Rename => Some(Action::Rename),
            _ => None,
        };
        if action.is_some_and(|action| self.explorer_action_disabled(action)) {
            return;
        }
        self.prepare_explorer_input(mode);
        let _ = self.update_explorer_state(|state| {
            state.error = None;
        });
        if let Some(state) = self.app.explorer_state() {
            self.notify_status(self.file_page(state, None).input_prompt);
        }
    }

    fn prepare_explorer_input(&mut self, mode: ExplorerInputMode) {
        match mode {
            ExplorerInputMode::Address => self.set_explorer_focus(ui::ExplorerFocus::Address),
            ExplorerInputMode::Search => self.set_explorer_focus(ui::ExplorerFocus::Search),
            _ => {}
        }
        self.pages.explorer.explorer_overlay_selection = 0;
        self.pages.explorer.explorer_input_mode = mode;
        self.pages.explorer.explorer_input = match mode {
            ExplorerInputMode::Address => self
                .app
                .explorer_state()
                .map(|state| state.current_path.display().to_string())
                .unwrap_or_default(),
            ExplorerInputMode::Rename => self
                .app
                .explorer_state()
                .and_then(|state| state.single_selected_entry())
                .map(|entry| entry.name.clone())
                .unwrap_or_default(),
            ExplorerInputMode::Search => self
                .app
                .explorer_state()
                .map(|state| state.query.clone())
                .unwrap_or_default(),
            ExplorerInputMode::Browse
            | ExplorerInputMode::NewFolder
            | ExplorerInputMode::NewTextFile
            | ExplorerInputMode::RestoreDestination => String::new(),
        };
        self.pages.explorer.explorer_input_replace_all = false;
        self.pages.explorer.explorer_address_cursor =
            self.pages.explorer.explorer_input.chars().count();
        self.pages.explorer.explorer_address_selection_anchor =
            (mode == ExplorerInputMode::Address).then_some(0);
        if mode == ExplorerInputMode::Rename {
            let entry = self
                .app
                .explorer_state()
                .and_then(|state| state.single_selected_entry());
            let name = &self.pages.explorer.explorer_input;
            let basename = entry
                .filter(|entry| entry.kind != app::explorer::ExplorerEntryKind::Directory)
                .and_then(|_| std::path::Path::new(name).file_stem())
                .and_then(|stem| stem.to_str())
                .unwrap_or(name);
            self.pages.explorer.explorer_address_cursor = basename.chars().count();
            self.pages.explorer.explorer_address_selection_anchor = Some(0);
        }
    }

    pub(in crate::session) fn append_explorer_char(
        &mut self,
        character: char,
        platform: &dyn Platform,
    ) {
        self.edit_explorer_input(InputEvent::key(InputKey::Char(character)), platform);
    }

    pub(in crate::session) fn explorer_backspace(&mut self, platform: &dyn Platform) {
        self.edit_explorer_input(InputEvent::key(InputKey::Backspace), platform);
    }

    pub(in crate::session) fn edit_explorer_input(
        &mut self,
        mut event: InputEvent,
        platform: &dyn Platform,
    ) {
        if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Browse {
            return;
        }
        let mut input = ui::components::TextInput::new("explorer.input");
        input.set_value(&self.pages.explorer.explorer_input);
        input.set_cursor(self.pages.explorer.explorer_address_cursor);
        input.set_selection_anchor(self.pages.explorer.explorer_address_selection_anchor);
        if self.pages.explorer.explorer_input_replace_all {
            input.set_cursor(input.value().chars().count());
            input.set_selection_anchor(Some(0));
        }
        input.set_focused(true);
        if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Address {
            use ui::components::{TextClipboardAction, read_text_clipboard};
            if let InputEvent::Key(key) = &event
                && TextClipboardAction::for_key(key) == Some(TextClipboardAction::Paste)
            {
                if key.phase != InputPhase::Press {
                    return;
                }
                let Some(text) = read_text_clipboard() else {
                    return;
                };
                event = InputEvent::Paste(text);
            }
            match &mut event {
                InputEvent::Key(key) if matches!(key.key, InputKey::Char('/' | '\\')) => {
                    key.key = InputKey::Char(std::path::MAIN_SEPARATOR);
                }
                InputEvent::Paste(value) => {
                    *value = value.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
                }
                _ => {}
            }
        }
        if let Some(ui::ExplorerOverlayViewModel::Name(dialog)) =
            self.to_explorer_layout_view_model().overlay
        {
            use ui::components::{FormAction, FormEvent};
            let mut form = dialog.form(self.pages.explorer.explorer_overlay_selection);
            form.fields[0].input = Some(input);
            let result = match event {
                InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, self.touch_main()),
                event => form.handle_event(event, self.touch_main()),
            };
            let input = form.fields.remove(0).input.unwrap();
            self.pages.explorer.explorer_input = input.value().to_string();
            self.pages.explorer.explorer_input_replace_all = false;
            self.pages.explorer.explorer_address_cursor = input.cursor();
            self.pages.explorer.explorer_address_selection_anchor = input.selection_anchor();
            self.pages.explorer.explorer_overlay_selection = form.selected;
            match result {
                FormEvent::Action(FormAction::Submit) => self.submit_explorer_input(platform),
                FormEvent::Action(FormAction::Cancel) => self.cancel_explorer_input(),
                _ => {}
            }
            return;
        }
        input.handle_event_borderless(event, Rect::default());
        self.pages.explorer.explorer_input = input.value().to_string();
        self.pages.explorer.explorer_input_replace_all = false;
        self.pages.explorer.explorer_address_cursor = input.cursor();
        self.pages.explorer.explorer_address_selection_anchor = input.selection_anchor();
        self.apply_live_explorer_search(platform);
    }

    pub(in crate::session) fn apply_live_explorer_search(&mut self, platform: &dyn Platform) {
        if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Search {
            self.apply_explorer_command(
                ExplorerCommand::Search(self.pages.explorer.explorer_input.clone()),
                platform,
            );
        }
    }

    pub(in crate::session) fn submit_explorer_input(&mut self, platform: &dyn Platform) {
        let input = self.pages.explorer.explorer_input.clone();
        let command = match self.file_event(FileEvent::Submit(input)) {
            Some(FileEffect::Web(url)) => {
                self.cancel_explorer_input();
                self.open_browser(Some(url));
                return;
            }
            Some(FileEffect::Navigate(path)) => ExplorerCommand::Navigate(path),
            Some(FileEffect::Search(text)) => ExplorerCommand::Search(text),
            Some(FileEffect::CreateFolder(name)) => ExplorerCommand::NewFolder(name),
            Some(FileEffect::CreateText(name)) => ExplorerCommand::NewTextFile(name),
            Some(FileEffect::Rename(name)) => ExplorerCommand::Rename(name),
            Some(FileEffect::RestoreTo(path)) => ExplorerCommand::RestoreSelectedToDirectory(path),
            _ => return,
        };

        self.apply_explorer_command(command, platform);
        if self
            .app
            .explorer_state()
            .is_some_and(|state| state.error.is_some())
        {
            return;
        }
        if matches!(
            self.pages.explorer.explorer_input_mode,
            ExplorerInputMode::Address | ExplorerInputMode::Search
        ) {
            self.set_explorer_focus(ui::ExplorerFocus::Files);
        } else {
            self.finish_explorer_input();
        }
    }

    pub(in crate::session) fn restore_selected_explorer_item(&mut self, platform: &dyn Platform) {
        self.activate_explorer_toolbar(ui::ExplorerToolbarAction::Restore, (0, 0), platform);
    }

    pub(in crate::session) fn cancel_explorer_input(&mut self) {
        if self
            .app
            .explorer_state()
            .is_some_and(|state| state.pending_dialog.is_some())
        {
            let _ = self.update_explorer_state(|state| {
                state.pending_dialog = None;
                state.message = Some(i18n::LocalizedText::from(i18n::msg!("shell-cancelled")));
            });
            self.notification_dismiss_modal_by_key(EXPLORER_DELETE_NOTIFICATION_KEY);
            self.notify_status(i18n::LocalizedText::from(i18n::msg!("shell-cancelled")));
            return;
        }
        if matches!(
            self.pages.explorer.explorer_input_mode,
            ExplorerInputMode::Address | ExplorerInputMode::Search
        ) {
            self.set_explorer_focus(ui::ExplorerFocus::Files);
        } else {
            self.finish_explorer_input();
        }
        self.notify_status(i18n::LocalizedText::from(i18n::msg!("shell-explorer")));
    }

    fn finish_explorer_input(&mut self) {
        self.pages.explorer.explorer_input_mode = ExplorerInputMode::Browse;
        self.pages.explorer.explorer_input.clear();
        self.pages.explorer.explorer_input_replace_all = false;
    }

    pub(in crate::session) fn select_explorer_at(
        &mut self,
        coordinates: CellPosition,
        click: ClickKind,
        platform: &dyn Platform,
    ) {
        self.pointer_down_explorer_at(coordinates, click, InputModifiers::none(), platform);
        let _ = self.update_explorer_state(|state| {
            state.drag = None;
        });
    }

    pub(in crate::session) fn pointer_down_explorer_at(
        &mut self,
        coordinates: CellPosition,
        click: ClickKind,
        modifiers: InputModifiers,
        platform: &dyn Platform,
    ) {
        let Some(hit_target) = self.explorer_hit_target_at(coordinates) else {
            self.clear_explorer_scrollbar_drag();
            return;
        };
        if !matches!(&hit_target, ui::ExplorerHitTarget::Scrollbar) {
            self.clear_explorer_scrollbar_drag();
        }
        let index = match hit_target {
            ui::ExplorerHitTarget::SavePicker(focus) => {
                self.set_explorer_focus(ui::ExplorerFocus::SavePicker(focus));
                if focus == ui::ExplorerSaveFocus::Filename {
                    self.handle_explorer_save_picker_input(
                        InputEvent::mouse_down(PointerButton::Left, coordinates),
                        platform,
                    );
                } else {
                    self.handle_explorer_save_picker_input(
                        InputEvent::key(InputKey::Enter),
                        platform,
                    );
                }
                return;
            }
            ui::ExplorerHitTarget::Entry(index) => index,
            ui::ExplorerHitTarget::Toolbar(action) | ui::ExplorerHitTarget::PageAction(action) => {
                self.set_explorer_focus(ui::ExplorerFocus::Toolbar(action));
                self.activate_explorer_toolbar(action, coordinates, platform);
                return;
            }
            ui::ExplorerHitTarget::Address => {
                self.begin_explorer_input(ExplorerInputMode::Address);
                return;
            }
            ui::ExplorerHitTarget::Breadcrumb(index) => {
                self.set_explorer_focus(ui::ExplorerFocus::Breadcrumb(index));
                self.activate_explorer_breadcrumb(index, platform);
                return;
            }
            ui::ExplorerHitTarget::QuickLocation(index) => {
                self.set_explorer_focus(ui::ExplorerFocus::Sidebar);
                self.remember_explorer_location(index);
                self.activate_explorer_quick_location(index, platform);
                return;
            }
            ui::ExplorerHitTarget::Column(column) => {
                self.set_explorer_focus(ui::ExplorerFocus::Files);
                self.apply_explorer_command(
                    ExplorerCommand::SetSort(explorer_sort_field(column)),
                    platform,
                );
                return;
            }
            ui::ExplorerHitTarget::Search => {
                self.begin_explorer_input(ExplorerInputMode::Search);
                return;
            }
            ui::ExplorerHitTarget::CancelOperation => {
                self.set_explorer_focus(ui::ExplorerFocus::CancelOperation);
                self.apply_explorer_command(ExplorerCommand::CancelOperation, platform);
                return;
            }
            ui::ExplorerHitTarget::Overlay(control) => {
                self.activate_explorer_overlay_control(control, platform);
                return;
            }
            ui::ExplorerHitTarget::EmptyTable => {
                self.set_explorer_focus(ui::ExplorerFocus::Files);
                let _ = self.update_explorer_state(|state| {
                    state.clear_selection();
                });
                return;
            }
            ui::ExplorerHitTarget::Scrollbar => {
                self.begin_explorer_scrollbar_drag(coordinates);
                return;
            }
            ui::ExplorerHitTarget::OverlaySurface => return,
        };
        self.set_explorer_focus(ui::ExplorerFocus::Files);
        let selecting = self
            .app
            .explorer_state()
            .is_some_and(|state| state.selection_mode);
        let selection_mode = if selecting {
            app::explorer::ExplorerSelectionMode::Toggle
        } else if modifiers.shift && explorer_toggle_modifier(platform.kind(), modifiers) {
            app::explorer::ExplorerSelectionMode::AddRange
        } else if modifiers.shift {
            app::explorer::ExplorerSelectionMode::Range
        } else if explorer_toggle_modifier(platform.kind(), modifiers) {
            app::explorer::ExplorerSelectionMode::Toggle
        } else {
            app::explorer::ExplorerSelectionMode::Replace
        };
        self.apply_explorer_command(
            ExplorerCommand::SelectIndexWithMode(index, selection_mode),
            platform,
        );
        if matches!(
            self.pages.explorer.explorer_purpose,
            ExplorerPurpose::EditorSaveAs { .. }
        ) {
            if selection_mode == app::explorer::ExplorerSelectionMode::Replace
                && !self.select_explorer_save_filename(platform)
                && click == ClickKind::Double
            {
                self.apply_explorer_command(ExplorerCommand::OpenSelected, platform);
            }
            return;
        }
        if selecting {
            return;
        }
        if click == ClickKind::Double
            && selection_mode == app::explorer::ExplorerSelectionMode::Replace
        {
            self.apply_explorer_command(ExplorerCommand::OpenSelected, platform);
            return;
        }
        if self.app.explorer_state().is_none_or(|state| {
            state.current_location.is_trash() || state.effective_selected_paths().is_empty()
        }) {
            return;
        }
        self.apply_explorer_command(ExplorerCommand::BeginDrag, platform);
    }

    pub(in crate::session) fn activate_explorer_toolbar(
        &mut self,
        action: ui::ExplorerToolbarAction,
        anchor: CellPosition,
        platform: &dyn Platform,
    ) {
        if let Some(effect) = self.file_event(FileEvent::Activate(action)) {
            self.run_file_action(effect, anchor, platform);
        }
    }

    fn run_file_action(
        &mut self,
        effect: FileEffect,
        anchor: CellPosition,
        platform: &dyn Platform,
    ) {
        use ui::ExplorerToolbarAction;
        match effect {
            FileEffect::ConfirmPicker => return self.confirm_picker(),
            FileEffect::Begin(mode) => self.begin_explorer_input(mode),
            FileEffect::Restore => {
                self.apply_explorer_command(ExplorerCommand::RestoreSelected, platform)
            }
            FileEffect::Properties => {
                self.open_explorer_popup(ExplorerOverlayMode::Properties, anchor)
            }
            FileEffect::Compress => self.open_archive_creation(),
            FileEffect::AddLauncher => self.add_selected_explorer_to_launcher(platform),
            FileEffect::Terminal => {
                if let Some(directory) = self
                    .app
                    .explorer_state()
                    .and_then(|state| state.current_location.path())
                {
                    self.open_command_line_at(Some(directory.to_path_buf()));
                }
            }
            FileEffect::SelectAll => {
                self.apply_explorer_command(ExplorerCommand::SelectAll, platform)
            }
            FileEffect::InvertSelection => {
                self.apply_explorer_command(ExplorerCommand::InvertSelection, platform)
            }
            FileEffect::ClearSelection => {
                self.apply_explorer_command(ExplorerCommand::ClearSelection, platform)
            }
            FileEffect::Perform(action) => match action {
                ExplorerToolbarAction::Subfolders => {
                    self.apply_explorer_command(ExplorerCommand::ToggleSubfolders, platform)
                }
                ExplorerToolbarAction::SelectionMode => {
                    let _ = self.update_explorer_state(|state| {
                        state.selection_mode = !state.selection_mode;
                        if state.selection_mode {
                            state.selection_cleared = state.selected_paths.is_empty();
                        } else {
                            state.selected_paths.clear();
                            state.selection_cleared = false;
                        }
                        state.drag = None;
                    });
                }
                ExplorerToolbarAction::Open => {
                    self.apply_explorer_command(ExplorerCommand::OpenSelected, platform)
                }
                ExplorerToolbarAction::Menu => {
                    self.open_explorer_popup(ExplorerOverlayMode::MoreActions, anchor)
                }
                ExplorerToolbarAction::Back => {
                    self.apply_explorer_command(ExplorerCommand::OpenBack, platform)
                }
                ExplorerToolbarAction::Forward => {
                    self.apply_explorer_command(ExplorerCommand::OpenForward, platform)
                }
                ExplorerToolbarAction::Up => {
                    self.apply_explorer_command(ExplorerCommand::OpenParent, platform)
                }
                ExplorerToolbarAction::Refresh => {
                    self.refresh_explorer_quick_locations(platform);
                    self.apply_explorer_command(ExplorerCommand::Refresh, platform)
                }
                ExplorerToolbarAction::New
                | ExplorerToolbarAction::Rename
                | ExplorerToolbarAction::Restore => return,
                ExplorerToolbarAction::Cut => {
                    self.apply_explorer_command(ExplorerCommand::Cut, platform)
                }
                ExplorerToolbarAction::Copy => {
                    self.apply_explorer_command(ExplorerCommand::Copy, platform)
                }
                ExplorerToolbarAction::Paste => {
                    self.apply_explorer_command(ExplorerCommand::Paste, platform)
                }
                ExplorerToolbarAction::Undo => {
                    self.apply_explorer_command(ExplorerCommand::Undo, platform)
                }
                ExplorerToolbarAction::Delete => {
                    self.apply_explorer_command(ExplorerCommand::DeleteToTrash, platform)
                }
                ExplorerToolbarAction::DumpTrash => {
                    self.apply_explorer_command(ExplorerCommand::DumpTrash, platform)
                }
                ExplorerToolbarAction::Sort => {
                    self.open_explorer_popup(ExplorerOverlayMode::Sort { anchor }, anchor)
                }
                ExplorerToolbarAction::Options => {
                    self.open_explorer_popup(ExplorerOverlayMode::Options, anchor)
                }
            },
            _ => return,
        }
        self.refresh_hit_map();
    }

    pub(in crate::session) fn activate_explorer_overlay_at(
        &mut self,
        coordinates: CellPosition,
        platform: &dyn Platform,
    ) {
        if let Some(ui::ExplorerHitTarget::Overlay(control)) =
            self.explorer_hit_target_at(coordinates)
        {
            self.activate_explorer_overlay_control(control, platform);
        }
    }

    pub(in crate::session) fn activate_explorer_overlay_control(
        &mut self,
        control: ui::ExplorerOverlayControl,
        platform: &dyn Platform,
    ) {
        use ui::{ExplorerConflictChoice, ExplorerOverlayControl, ExplorerOverlayViewModel};

        match control {
            ExplorerOverlayControl::ContextItem(index) => {
                let item = match self.to_explorer_layout_view_model().overlay {
                    Some(ExplorerOverlayViewModel::ContextMenu(menu)) => {
                        menu.items.get(index).filter(|item| item.enabled).cloned()
                    }
                    _ => None,
                };
                let Some(item) = item else {
                    return;
                };
                let anchor = match self.pages.explorer.explorer_overlay_mode {
                    Some(ExplorerOverlayMode::ContextMenu { anchor })
                    | Some(ExplorerOverlayMode::Sort { anchor }) => anchor,
                    Some(ExplorerOverlayMode::MoreActions)
                    | Some(ExplorerOverlayMode::Options)
                    | Some(ExplorerOverlayMode::Properties)
                    | None => (0, 0),
                };
                let effect = self.file_event(FileEvent::Menu(item.id.clone()));
                self.close_explorer_popup();
                if let Some(effect) = effect {
                    self.run_file_action(effect, anchor, platform);
                    return;
                }
                match item.id.as_str() {
                    "sort-name" => self.apply_explorer_command(
                        ExplorerCommand::SetSort(app::explorer::ExplorerSortField::Name),
                        platform,
                    ),
                    "sort-type" => self.apply_explorer_command(
                        ExplorerCommand::SetSort(app::explorer::ExplorerSortField::Type),
                        platform,
                    ),
                    "sort-size" => self.apply_explorer_command(
                        ExplorerCommand::SetSort(app::explorer::ExplorerSortField::Size),
                        platform,
                    ),
                    "sort-modified" => self.apply_explorer_command(
                        ExplorerCommand::SetSort(app::explorer::ExplorerSortField::Modified),
                        platform,
                    ),
                    _ => {}
                }
            }
            ExplorerOverlayControl::NameInput => self.pages.explorer.explorer_overlay_selection = 0,
            ExplorerOverlayControl::Confirm => {
                let command = match self.resolved_explorer_overlay() {
                    Some(ResolvedExplorerOverlay::PendingDialog(kind)) => Some(match kind {
                        app::explorer::ExplorerDialogKind::DeleteToTrash => {
                            ExplorerCommand::ConfirmDelete
                        }
                        app::explorer::ExplorerDialogKind::DumpTrash => {
                            ExplorerCommand::ConfirmDumpTrash
                        }
                    }),
                    _ => None,
                };
                if let Some(command) = command {
                    self.apply_explorer_command(command, platform);
                } else {
                    self.submit_explorer_input(platform);
                }
            }
            ExplorerOverlayControl::Cancel => {
                self.close_explorer_popup();
                self.cancel_explorer_input();
            }
            ExplorerOverlayControl::Option(index) => {
                self.pages.explorer.explorer_overlay_selection = index;
                let option = match self.to_explorer_layout_view_model().overlay {
                    Some(ExplorerOverlayViewModel::Options(options)) => options
                        .options
                        .get(index)
                        .filter(|option| option.enabled)
                        .cloned(),
                    _ => None,
                };
                let Some(option) = option else {
                    return;
                };
                let Some(FileEffect::Toggle(field)) = self.file_event(FileEvent::Toggle(option.id))
                else {
                    return;
                };
                use tundra_sdk::settings::Field;
                let command = match field {
                    Field::ShowHidden => ExplorerCommand::ToggleHidden,
                    Field::ShowSystem => ExplorerCommand::ToggleSystem,
                    Field::ShowExtensions => ExplorerCommand::ToggleExtensions,
                    Field::FoldersFirst => ExplorerCommand::ToggleFoldersFirst,
                    Field::CaseSensitiveSort => ExplorerCommand::ToggleCaseSensitiveSort,
                    Field::SizeFormat => ExplorerCommand::ToggleSizeFormat,
                    Field::DateZone => ExplorerCommand::ToggleDateZone,
                    Field::ConfirmDelete => ExplorerCommand::ToggleDeleteConfirmation,
                    Field::ConfirmNameConflicts => ExplorerCommand::ToggleConflictConfirmation,
                    Field::ShowSidebar => ExplorerCommand::ToggleSidebar,
                    _ => return,
                };
                self.apply_explorer_command(command, platform);
                self.refresh_hit_map();
            }
            ExplorerOverlayControl::OptionsClose | ExplorerOverlayControl::PropertiesClose => {
                self.close_explorer_popup()
            }
            ExplorerOverlayControl::PropertiesPermissions => {
                if !cfg!(target_os = "linux") {
                    self.notify_status(i18n::msg!("permissions-unavailable"));
                    return;
                }
                let paths = self
                    .app
                    .explorer_state()
                    .map(|state| state.effective_selected_paths())
                    .unwrap_or_default();
                if paths.is_empty() {
                    return;
                }
                self.close_explorer_popup();
                #[cfg(target_os = "linux")]
                {
                    let mut query = platform::management::ManagementQuery::new(
                        platform::management::ManagementKind::FilePermissions,
                    );
                    query.options.insert(
                        "paths".into(),
                        platform::management::file_permissions::encode_paths(&paths),
                    );
                    self.open_management_query(query);
                }
            }
            ExplorerOverlayControl::ConflictChoice(choice) => {
                let action = match choice {
                    ExplorerConflictChoice::KeepBoth => ExplorerConflictAction::KeepBoth,
                    ExplorerConflictChoice::Replace => ExplorerConflictAction::Replace,
                    ExplorerConflictChoice::Skip => ExplorerConflictAction::Skip,
                    ExplorerConflictChoice::Cancel => ExplorerConflictAction::Cancel,
                };
                let restore_conflict = self
                    .app
                    .explorer_state()
                    .is_some_and(|state| state.pending_restore.is_some());
                if restore_conflict {
                    self.apply_explorer_command(
                        ExplorerCommand::ResolveRestoreConflict(action),
                        platform,
                    );
                } else {
                    self.apply_explorer_command(
                        ExplorerCommand::ResolveConflict {
                            action,
                            apply_to_all: self.pages.explorer.explorer_conflict_apply_to_remaining,
                        },
                        platform,
                    );
                }
                self.pages.explorer.explorer_conflict_apply_to_remaining = false;
            }
            ExplorerOverlayControl::ApplyToRemaining => {
                if let Some(ExplorerOverlayViewModel::Conflict(conflict)) =
                    self.to_explorer_layout_view_model().overlay
                {
                    self.pages.explorer.explorer_overlay_selection = conflict.choices.len();
                }
                if self
                    .app
                    .explorer_state()
                    .is_none_or(|state| state.pending_restore.is_none())
                {
                    self.pages.explorer.explorer_conflict_apply_to_remaining =
                        !self.pages.explorer.explorer_conflict_apply_to_remaining;
                }
            }
        }
        self.refresh_hit_map();
    }

    pub(in crate::session) fn open_explorer_popup(
        &mut self,
        mode: ExplorerOverlayMode,
        anchor: CellPosition,
    ) {
        self.pages.explorer.explorer_overlay_selection = match mode {
            ExplorerOverlayMode::Sort { .. } => self
                .app
                .explorer_state()
                .map(|state| match state.sort_field {
                    app::explorer::ExplorerSortField::Name => 0,
                    app::explorer::ExplorerSortField::Type => 1,
                    app::explorer::ExplorerSortField::Size => 2,
                    app::explorer::ExplorerSortField::Modified => 3,
                })
                .unwrap_or(0),
            ExplorerOverlayMode::ContextMenu { .. }
            | ExplorerOverlayMode::MoreActions
            | ExplorerOverlayMode::Options
            | ExplorerOverlayMode::Properties => 0,
        };
        self.pages.explorer.explorer_overlay_mode = Some(mode);
        self.pages.common.active_popup = Some(ShellPopup {
            owner: Some(ShellComponent::Explorer),
            anchor,
        });
        self.pages.common.focused_component = ShellComponent::ContextMenu;
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_explorer_popup(&mut self) {
        self.pages.common.active_popup = None;
        self.pages.explorer.explorer_overlay_mode = None;
        self.pages.explorer.explorer_overlay_selection = 0;
        self.pages.common.focused_component = ShellComponent::Explorer;
        self.refresh_hit_map();
    }

    pub(in crate::session) fn move_explorer_overlay_selection(&mut self, delta: isize) {
        let count = match self.to_explorer_layout_view_model().overlay {
            Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) => {
                let current = menu.selected_index.unwrap_or(0);
                let enabled = menu
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.enabled);
                let next = if delta < 0 {
                    enabled
                        .clone()
                        .rev()
                        .find(|(index, _)| *index < current)
                        .or_else(|| enabled.last())
                } else {
                    enabled
                        .clone()
                        .find(|(index, _)| *index > current)
                        .or_else(|| enabled.into_iter().next())
                };
                if let Some((index, _)) = next {
                    self.pages.explorer.explorer_overlay_selection = index;
                    self.refresh_hit_map();
                }
                return;
            }
            Some(ui::ExplorerOverlayViewModel::Options(options)) => options.options.len() + 1,
            Some(ui::ExplorerOverlayViewModel::Name(_)) => 3,
            Some(ui::ExplorerOverlayViewModel::Conflict(conflict)) => {
                conflict.choices.len() + usize::from(conflict.allow_apply_to_remaining)
            }
            None if self
                .app
                .explorer_state()
                .is_some_and(|state| state.pending_dialog.is_some()) =>
            {
                2
            }
            Some(ui::ExplorerOverlayViewModel::Properties(_)) => 2,
            _ => 0,
        };
        if count == 0 {
            return;
        }
        self.pages.explorer.explorer_overlay_selection = if delta < 0 {
            self.pages
                .explorer
                .explorer_overlay_selection
                .checked_sub(delta.unsigned_abs())
                .unwrap_or(count - 1)
        } else {
            (self.pages.explorer.explorer_overlay_selection + delta as usize) % count
        };
        self.refresh_hit_map();
    }

    pub(in crate::session) fn activate_selected_explorer_overlay(
        &mut self,
        platform: &dyn Platform,
    ) {
        let control = match self.to_explorer_layout_view_model().overlay {
            Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) => menu
                .selected_index
                .map(ui::ExplorerOverlayControl::ContextItem),
            Some(ui::ExplorerOverlayViewModel::Options(options))
                if self.pages.explorer.explorer_overlay_selection == options.options.len() =>
            {
                Some(ui::ExplorerOverlayControl::OptionsClose)
            }
            Some(ui::ExplorerOverlayViewModel::Name(_)) => {
                Some(match self.pages.explorer.explorer_overlay_selection {
                    0 | 1 => ui::ExplorerOverlayControl::Confirm,
                    _ => ui::ExplorerOverlayControl::Cancel,
                })
            }
            Some(ui::ExplorerOverlayViewModel::Conflict(conflict)) => conflict
                .choices
                .get(self.pages.explorer.explorer_overlay_selection)
                .copied()
                .map(ui::ExplorerOverlayControl::ConflictChoice)
                .or_else(|| {
                    conflict
                        .allow_apply_to_remaining
                        .then_some(ui::ExplorerOverlayControl::ApplyToRemaining)
                }),
            None if self
                .app
                .explorer_state()
                .is_some_and(|state| state.pending_dialog.is_some()) =>
            {
                Some(if self.pages.explorer.explorer_overlay_selection == 0 {
                    ui::ExplorerOverlayControl::Confirm
                } else {
                    ui::ExplorerOverlayControl::Cancel
                })
            }
            Some(ui::ExplorerOverlayViewModel::Options(options)) => options
                .options
                .get(self.pages.explorer.explorer_overlay_selection)
                .filter(|option| option.enabled)
                .map(|_| {
                    ui::ExplorerOverlayControl::Option(
                        self.pages.explorer.explorer_overlay_selection,
                    )
                }),
            Some(ui::ExplorerOverlayViewModel::Properties(_)) => {
                Some(if self.pages.explorer.explorer_overlay_selection == 0 {
                    ui::ExplorerOverlayControl::PropertiesPermissions
                } else {
                    ui::ExplorerOverlayControl::PropertiesClose
                })
            }
            _ => None,
        };
        if let Some(control) = control {
            self.activate_explorer_overlay_control(control, platform);
        }
    }

    pub(in crate::session) fn update_explorer_drag(
        &mut self,
        coordinates: CellPosition,
        modifiers: InputModifiers,
        platform: &dyn Platform,
    ) {
        if matches!(
            self.scrollbar_drag,
            Some(
                ScrollbarDragState::Explorer { .. } | ScrollbarDragState::ExplorerLocations { .. }
            )
        ) {
            self.drag_explorer_scrollbar(coordinates);
            return;
        }
        let left_start_cell = self
            .drag_tracker
            .filter(|tracker| tracker.button == PointerButton::Left)
            .is_some_and(|tracker| tracker.origin_coordinates != coordinates);
        if !left_start_cell {
            return;
        }
        if self
            .app
            .explorer_state()
            .and_then(|state| state.drag.as_ref())
            .is_none()
        {
            return;
        }
        let target = self.explorer_drop_destination_at(coordinates);
        let mode = if explorer_copy_modifier(platform.kind(), modifiers) {
            app::explorer::ExplorerTransferMode::Copy
        } else {
            app::explorer::ExplorerTransferMode::Move
        };
        self.apply_explorer_command(ExplorerCommand::UpdateDrag { target, mode }, platform);
    }

    pub(in crate::session) fn drop_explorer_drag(
        &mut self,
        coordinates: CellPosition,
        modifiers: InputModifiers,
        platform: &dyn Platform,
    ) {
        if self.clear_explorer_scrollbar_drag() {
            let _ = self.update_explorer_state(|state| {
                state.drag = None;
            });
            return;
        }
        // A normal click also creates a potential drag so keyboard/mouse selection stays unified.
        // Only a preceding terminal Drag event may activate it; mouse-up by itself must never turn
        // a click into a move (especially a self-drop on a directory row).
        let drag_active = self
            .app
            .explorer_state()
            .and_then(|state| state.drag.as_ref())
            .is_some_and(|drag| drag.active);
        if drag_active {
            self.update_explorer_drag(coordinates, modifiers, platform);
        }
        let has_target = self
            .app
            .explorer_state()
            .and_then(|state| state.drag.as_ref())
            .and_then(|drag| drag.target.as_ref())
            .is_some();
        self.apply_explorer_command(
            if has_target {
                ExplorerCommand::DropDrag
            } else {
                ExplorerCommand::CancelDrag
            },
            platform,
        );
    }

    pub(in crate::session) fn begin_explorer_scrollbar_drag(&mut self, coordinates: CellPosition) {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return;
        };
        let layout = ui::explorer_layout(main, &self.to_explorer_layout_view_model());
        let Some(scrollbar) = layout.scrollbar else {
            return;
        };
        if !ScrollbarOrientation::VerticalRight.hit_test(scrollbar.thumb, coordinates) {
            return;
        }
        let _ = self.update_explorer_state(|state| {
            state.drag = None;
        });
        self.scrollbar_drag = Some(ScrollbarDragState::Explorer {
            grab_offset: coordinates.1.saturating_sub(scrollbar.thumb.y),
        });
    }

    pub(in crate::session) fn drag_explorer_scrollbar(&mut self, coordinates: CellPosition) {
        let Some(ScrollbarDragState::Explorer { grab_offset }) = self.scrollbar_drag else {
            return;
        };
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return;
        };
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(main, &model);
        let Some(scrollbar) = layout.scrollbar else {
            self.clear_explorer_scrollbar_drag();
            return;
        };
        let window_start = scrollbar_window_start(
            coordinates.1,
            grab_offset,
            scrollbar.track.y,
            scrollbar.track.height,
            scrollbar.thumb.height,
            model.entry_count(),
            layout.visible_capacity,
        );
        let _ = self.update_explorer_state(|state| {
            state.viewport_offset = window_start;
            state.viewport_follows_focus = false;
        });
    }

    pub(in crate::session) fn clear_explorer_scrollbar_drag(&mut self) -> bool {
        if matches!(
            self.scrollbar_drag,
            Some(ScrollbarDragState::Explorer { .. })
        ) {
            self.scrollbar_drag = None;
            true
        } else {
            false
        }
    }

    pub(in crate::session) fn explorer_index_at(&self, coordinates: CellPosition) -> Option<usize> {
        match self.explorer_hit_target_at(coordinates) {
            Some(ui::ExplorerHitTarget::Entry(index)) => Some(index),
            _ => None,
        }
    }

    pub(in crate::session) fn explorer_selection_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.active_screen() != ShellScreen::Explorer
            || !self.interactive_overlays().is_empty()
            || !self
                .app
                .explorer_state()
                .is_some_and(|state| state.selection_mode)
        {
            return None;
        }
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(bounds) else {
            return None;
        };
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(main, &model);
        let ui::ExplorerHitTarget::Entry(index) = layout.hit_test(point.0, point.1)? else {
            return None;
        };
        let entry = self.app.explorer_state()?.entries.get(index)?;
        Some(ui::components::ButtonRegion {
            id: format!("explorer.selection.{:?}", entry.path).into(),
            area: layout.rows.iter().find(|row| row.index == index)?.area,
            disabled: false,
        })
    }

    pub(in crate::session) fn explorer_action_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        if self.active_screen() != ShellScreen::Explorer {
            return None;
        }
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(self.touch_main(), &model);
        if model.overlay.is_some() {
            let control = layout.overlay?.controls.into_iter().find(|control| {
                matches!(control.control, ui::ExplorerOverlayControl::ContextItem(_))
                    && rect_contains(control.area, point)
            })?;
            let ui::ExplorerOverlayControl::ContextItem(index) = control.control else {
                return None;
            };
            return Some(ui::components::ButtonRegion {
                id: format!("explorer.context.{index}").into(),
                area: control.area,
                disabled: !control.enabled,
            });
        }
        if !self.interactive_overlays().is_empty() {
            return None;
        }
        layout
            .toolbar_buttons
            .iter()
            .chain(&layout.page_actions)
            .find(|button| rect_contains(button.area, point))
            .map(|button| ui::components::ButtonRegion {
                id: format!("explorer.toolbar.{:?}", button.action).into(),
                area: button.area,
                disabled: !button.enabled,
            })
    }

    pub(in crate::session) fn explorer_hit_target_at(
        &self,
        coordinates: CellPosition,
    ) -> Option<ui::ExplorerHitTarget> {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let ui::ShellLayout::Full { main, .. } = self.shell_layout_for(area) else {
            return None;
        };
        if !rect_contains(main, coordinates) {
            return None;
        }
        let explorer = self.to_explorer_layout_view_model();
        ui::explorer_layout(main, &explorer).hit_test(coordinates.0, coordinates.1)
    }

    pub(in crate::session) fn explorer_drop_destination_at(
        &self,
        coordinates: CellPosition,
    ) -> Option<std::path::PathBuf> {
        let target = self.explorer_hit_target_at(coordinates)?;
        let model = self.to_explorer_layout_view_model();
        match target {
            ui::ExplorerHitTarget::Entry(index) => self
                .app
                .explorer_state()
                .and_then(|state| state.entries.get(index))
                .filter(|entry| entry.kind == app::explorer::ExplorerEntryKind::Directory)
                .map(|entry| entry.path.clone()),
            ui::ExplorerHitTarget::QuickLocation(index) => model
                .quick_locations
                .get(index)
                .filter(|location| {
                    location.enabled
                        && location.kind != app::explorer::ExplorerQuickLocationKind::Trash
                })
                .and_then(|_| self.app.explorer_state()?.quick_locations.get(index))
                .map(|location| location.path.clone()),
            ui::ExplorerHitTarget::Breadcrumb(index) => {
                self.explorer_breadcrumb_path(&model, index)
            }
            ui::ExplorerHitTarget::EmptyTable => self
                .app
                .explorer_state()
                .filter(|state| !state.current_location.is_trash())
                .map(|state| state.current_path.clone()),
            _ => None,
        }
    }
}

fn explorer_quick_location_index(model: &ui::ExplorerViewModel, key: InputKey) -> Option<usize> {
    let enabled = model
        .quick_locations
        .iter()
        .enumerate()
        .filter_map(|(index, location)| location.enabled.then_some(index))
        .collect::<Vec<_>>();
    let current = enabled.iter().position(|&index| {
        model
            .quick_location_focus
            .map_or(model.quick_locations[index].current, |focus| focus == index)
    });
    match (key, current) {
        (InputKey::Down, Some(position)) => Some(enabled[(position + 1) % enabled.len()]),
        (InputKey::Up, Some(position)) => {
            Some(enabled[position.checked_sub(1).unwrap_or(enabled.len() - 1)])
        }
        (InputKey::Home | InputKey::Down, _) => enabled.first().copied(),
        (InputKey::End | InputKey::Up, _) => enabled.last().copied(),
        _ => None,
    }
}

fn explorer_quick_location_command(
    model: &ui::ExplorerViewModel,
    state: &app::explorer::ExplorerState,
    index: usize,
) -> Option<ExplorerCommand> {
    model
        .quick_locations
        .get(index)
        .is_some_and(|location| location.enabled)
        .then(|| state.quick_locations.get(index))
        .flatten()
        .map(|location| match location.kind {
            app::explorer::ExplorerQuickLocationKind::Trash => ExplorerCommand::NavigateTrash,
            app::explorer::ExplorerQuickLocationKind::Directory
            | app::explorer::ExplorerQuickLocationKind::Volume => {
                ExplorerCommand::Navigate(location.path.clone())
            }
        })
}

pub(in crate::session) fn explorer_toggle_modifier(
    kind: PlatformKind,
    modifiers: InputModifiers,
) -> bool {
    match kind {
        PlatformKind::Macos => modifiers.super_key || modifiers.control,
        PlatformKind::Windows | PlatformKind::Linux | PlatformKind::Unsupported => {
            modifiers.control
        }
    }
}

pub(in crate::session) fn explorer_copy_modifier(
    kind: PlatformKind,
    modifiers: InputModifiers,
) -> bool {
    match kind {
        PlatformKind::Macos => modifiers.alt,
        PlatformKind::Windows | PlatformKind::Linux | PlatformKind::Unsupported => {
            modifiers.control
        }
    }
}

pub(in crate::session) fn explorer_command_requires_global_settings_permission(
    command: &ExplorerCommand,
) -> bool {
    matches!(
        command,
        ExplorerCommand::ToggleHidden
            | ExplorerCommand::ToggleSystem
            | ExplorerCommand::ToggleExtensions
            | ExplorerCommand::ToggleFoldersFirst
            | ExplorerCommand::ToggleCaseSensitiveSort
            | ExplorerCommand::ToggleSidebar
            | ExplorerCommand::ToggleSizeFormat
            | ExplorerCommand::ToggleDateZone
            | ExplorerCommand::ToggleDeleteConfirmation
            | ExplorerCommand::ToggleConflictConfirmation
    )
}

pub(in crate::session) fn explorer_sort_field(
    column: ui::ExplorerSortColumn,
) -> app::explorer::ExplorerSortField {
    match column {
        ui::ExplorerSortColumn::Name => app::explorer::ExplorerSortField::Name,
        ui::ExplorerSortColumn::Type => app::explorer::ExplorerSortField::Type,
        ui::ExplorerSortColumn::Size => app::explorer::ExplorerSortField::Size,
        ui::ExplorerSortColumn::Modified => app::explorer::ExplorerSortField::Modified,
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/explorer/tests.rs"]
mod tests;
