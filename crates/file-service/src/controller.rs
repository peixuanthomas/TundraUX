use super::*;

impl ExplorerController {
    pub fn new(file_service: ExplorerFileService) -> Self {
        Self {
            file_service,
            editor_extensions: storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            default_associations: true,
            overrides: BTreeMap::new(),
        }
    }

    pub fn with_editor_extensions(mut self, extensions: Vec<String>) -> Self {
        self.editor_extensions.clear();
        for value in extensions {
            if let Some(extension) = storage::normalize_editor_explorer_open_extension(&value)
                && self.editor_extensions.len() < storage::MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS
                && !self.editor_extensions.contains(&extension)
            {
                self.editor_extensions.push(extension);
            }
        }
        self.default_associations =
            storage::uses_default_editor_explorer_extensions(&self.editor_extensions);
        self
    }

    pub fn with_file_associations(mut self, overrides: BTreeMap<String, FileHandler>) -> Self {
        self.overrides = overrides;
        self
    }

    pub fn associations(&self) -> Associations<'_> {
        Associations {
            extensions: &self.editor_extensions,
            defaults: self.default_associations,
            overrides: &self.overrides,
        }
    }

    pub fn can_open_music_queue(&self, state: &ExplorerState) -> bool {
        self.batch_target(state) == Some(ExplorerOpenTarget::Music)
    }

    pub fn batch_target(&self, state: &ExplorerState) -> Option<ExplorerOpenTarget> {
        state.rules.batch_target(
            state,
            Directory {
                len: state.entries.len(),
                get: &|index| state.entries[index].row(),
            },
            self.associations(),
        )
    }

    pub fn apply(
        &self,
        state: &mut ExplorerState,
        command: ExplorerCommand,
        session: Option<&AuthSession>,
        platform: &dyn Platform,
        storage: &StorageManager,
    ) -> ExplorerEffect {
        state.error = None;
        let operation = match &command {
            ExplorerCommand::Refresh => Some("refresh"),
            ExplorerCommand::Navigate(_)
            | ExplorerCommand::NavigateTrash
            | ExplorerCommand::OpenParent
            | ExplorerCommand::OpenBack
            | ExplorerCommand::OpenForward => Some("navigate"),
            ExplorerCommand::OpenSelected
            | ExplorerCommand::OpenSelectedInEditor
            | ExplorerCommand::ExtractSelected => Some("open"),
            ExplorerCommand::NewFolder(_) => Some("create_directory"),
            ExplorerCommand::NewTextFile(_) => Some("create_file"),
            ExplorerCommand::Rename(_) => Some("rename"),
            _ => None,
        };
        let log = operation.map(|operation| {
            let mut context = watchdog::AppWatchdog::current()
                .map(|app| app.log_context(operation))
                .unwrap_or_default();
            context.module = "ux.explorer".into();
            context.app = "explorer".into();
            context.operation = operation.into();
            context.owner_id = session.map(|session| session.user_id.clone());
            context.operation_id =
                watchdog::ProcessWatchdog::global().map(|process| process.new_log_operation_id());
            let mut event = runtime_log::RuntimeLogEvent::new(
                context,
                runtime_log::LogLevel::Info,
                runtime_log::LogPhase::Started,
                "Explorer operation started",
            );
            event.source_path = Some(state.current_path.clone());
            event.target_path = match &command {
                ExplorerCommand::Navigate(path) => Some(path.clone()),
                ExplorerCommand::NewFolder(name) | ExplorerCommand::NewTextFile(name) => {
                    Some(state.current_path.join(name))
                }
                ExplorerCommand::Rename(name) => state
                    .single_selected_entry()
                    .and_then(|entry| entry.path.parent())
                    .map(|parent| parent.join(name)),
                _ => None,
            };
            emit_explorer_event(event.clone());
            event
        });
        let result = self
            .file_service
            .refresh_shared()
            .and_then(|()| self.try_apply(state, command, session, platform, storage));
        state.clipboard = self.file_service.clipboard();
        state.can_undo = self.file_service.can_undo();
        if let Some(started) = log {
            let mut event = runtime_log::RuntimeLogEvent::new(
                started.context,
                if result.is_ok() {
                    runtime_log::LogLevel::Info
                } else {
                    runtime_log::LogLevel::Error
                },
                if result.is_ok() {
                    runtime_log::LogPhase::Succeeded
                } else {
                    runtime_log::LogPhase::Failed
                },
                "Explorer operation result",
            );
            event.source_path = started.source_path;
            event.target_path = started.target_path;
            if let Err(error) = &result {
                watchdog::capture_error(&mut event, error);
                if let ExplorerError::Platform(error) = error {
                    event.os_error_code = error.raw_os_error().map(i64::from);
                }
                event.error_code = Some("UX_EXPLORER_OPERATION_FAILED".into());
            }
            emit_explorer_event(event);
        }
        match result {
            Ok(effect) => effect,
            Err(error) => {
                state.set_error(error);
                ExplorerEffect::None
            }
        }
    }

    pub(super) fn try_apply(
        &self,
        state: &mut ExplorerState,
        command: ExplorerCommand,
        session: Option<&AuthSession>,
        platform: &dyn Platform,
        storage: &StorageManager,
    ) -> Result<ExplorerEffect, ExplorerError> {
        let old_hidden = state.show_hidden;
        let invalid = |message| {
            ExplorerError::Localized(LocalizedError::new("EXPLORER_INVALID_OPERATION", message))
        };
        let effect = match state.update_browser(command) {
            BrowserEffect::None => ExplorerEffect::None,
            BrowserEffect::Refresh => {
                self.file_service
                    .refresh(state, session, platform, storage)?;
                ExplorerEffect::None
            }
            BrowserEffect::Project {
                restart_search,
                persist,
            } => {
                if restart_search {
                    state.invalidate_subfolder_search();
                }
                state.apply_projection();
                if old_hidden != state.show_hidden {
                    state.set_success(if state.show_hidden {
                        msg!("file-operation-hidden-visible")
                    } else {
                        msg!("file-operation-hidden-hidden")
                    });
                }
                if persist {
                    ExplorerEffect::PersistConfig(state.to_config())
                } else {
                    ExplorerEffect::None
                }
            }
            BrowserEffect::Persist => ExplorerEffect::PersistConfig(state.to_config()),
            BrowserEffect::NoParent => return Err(invalid(msg!("file-operation-no-parent"))),
            BrowserEffect::NoBack => return Err(invalid(msg!("file-operation-no-back-history"))),
            BrowserEffect::NoForward => {
                return Err(invalid(msg!("file-operation-no-forward-history")));
            }
            BrowserEffect::NothingSelected => {
                return Err(invalid(msg!("file-operation-nothing-selected")));
            }
            BrowserEffect::FilesystemRequired => {
                return Err(invalid(msg!("file-operation-unavailable-in-trash")));
            }
            BrowserEffect::Navigate(target, navigation) => {
                match (target, navigation) {
                    (ExplorerLocation::Directory(path), Navigation::New) => self
                        .file_service
                        .navigate_directory(state, session, platform, storage, path)?,
                    (location, navigation) => self.file_service.navigate_location(
                        state, session, platform, storage, location, navigation,
                    )?,
                }
                ExplorerEffect::None
            }
            BrowserEffect::Open(intent) => {
                if intent == OpenIntent::Default
                    && let Some(target) = self.batch_target(state)
                {
                    let paths = state.effective_selected_paths();
                    return Ok(match target {
                        ExplorerOpenTarget::Music | ExplorerOpenTarget::Video => {
                            for path in &paths {
                                self.file_service.authorize(
                                    session,
                                    PermissionAction::ReadFile,
                                    path,
                                )?;
                            }
                            if target == ExplorerOpenTarget::Video {
                                ExplorerEffect::PlayVideos(paths)
                            } else {
                                ExplorerEffect::PlayFiles(paths)
                            }
                        }
                        ExplorerOpenTarget::Command(command) => {
                            for path in &paths {
                                self.file_service
                                    .authorize_command(session, platform, path)?;
                            }
                            ExplorerEffect::OpenCommand { command, paths }
                        }
                        _ => ExplorerEffect::None,
                    });
                }
                let Some(entry) = state.single_selected_entry().cloned() else {
                    return Ok(ExplorerEffect::None);
                };
                self.file_service.open_entry(
                    state,
                    session,
                    platform,
                    storage,
                    &entry,
                    self.associations(),
                    intent,
                )?
            }
            BrowserEffect::NewFolder(name) => {
                self.file_service
                    .create_folder(state, session, platform, storage, &name)?;
                ExplorerEffect::None
            }
            BrowserEffect::NewTextFile(name) => {
                self.file_service
                    .create_text_file(state, session, platform, storage, &name)?;
                ExplorerEffect::None
            }
            BrowserEffect::Rename(name) => {
                let paths = state.effective_selected_paths();
                if paths.len() != 1 {
                    return Err(ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-rename-selection"),
                    )));
                }
                self.file_service
                    .rename(state, session, platform, storage, &paths[0], &name)?;
                ExplorerEffect::None
            }
            BrowserEffect::Delete { confirm } => {
                let paths = selected_paths_or_error(state)?;
                if confirm {
                    state.pending_dialog = Some(ExplorerDialog::delete_many(&paths));
                } else {
                    self.file_service
                        .delete_many_to_trash(state, session, platform, storage, &paths)?;
                }
                ExplorerEffect::None
            }
            BrowserEffect::ConfirmDelete => {
                let dialog = state.pending_dialog.clone().ok_or_else(|| {
                    ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-no-delete-confirmation"),
                    ))
                })?;
                if dialog.kind != ExplorerDialogKind::DeleteToTrash || dialog.targets.is_empty() {
                    return Err(ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-wrong-delete-confirmation"),
                    )));
                }
                self.file_service.delete_many_to_trash(
                    state,
                    session,
                    platform,
                    storage,
                    &dialog.targets,
                )?;
                ExplorerEffect::None
            }
            BrowserEffect::DumpTrash => {
                ensure_trash_location(state)?;
                state.pending_dialog = Some(ExplorerDialog::dump_trash(state.entries.len()));
                ExplorerEffect::None
            }
            BrowserEffect::ConfirmDumpTrash => {
                ensure_trash_location(state)?;
                let dialog = state.pending_dialog.as_ref().ok_or_else(|| {
                    ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-no-dump-confirmation"),
                    ))
                })?;
                if dialog.kind != ExplorerDialogKind::DumpTrash {
                    return Err(ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-wrong-dump-confirmation"),
                    )));
                }
                if let Err(error) = platform.empty_trash() {
                    // Emptying may be partially completed by the native shell. Never leave a
                    // confirmation that can replay against a now-different Trash snapshot.
                    state.pending_dialog = None;
                    if let Err(refresh_error) =
                        self.file_service.refresh(state, session, platform, storage)
                    {
                        log_secondary_explorer(
                            "refresh_after_trash_failure",
                            session,
                            &refresh_error,
                            None,
                        );
                    }
                    return Err(error.into());
                }
                state.pending_dialog = None;
                match self.file_service.refresh(state, session, platform, storage) {
                    Ok(()) => state.set_success(msg!("file-operation-trash-emptied")),
                    Err(error) => {
                        state.message = None;
                        state.error = Some(
                            msg!(
                                "file-operation-dump-refresh-failed",
                                error = error.to_string()
                            )
                            .into(),
                        );
                    }
                }
                ExplorerEffect::None
            }
            BrowserEffect::Restore(None) => {
                ensure_trash_location(state)?;
                let entry = selected_trash_entry(state)?;
                let target = entry.original_path.clone().ok_or_else(|| {
                    ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-no-original-path"),
                    ))
                })?;
                self.file_service
                    .prepare_restore(state, session, platform, storage, &entry, target)?;
                ExplorerEffect::None
            }
            BrowserEffect::Restore(Some(directory)) => {
                ensure_trash_location(state)?;
                let entry = selected_trash_entry(state)?;
                let target = restore_target_in_directory(&directory, &entry.name)?;
                self.file_service
                    .prepare_restore(state, session, platform, storage, &entry, target)?;
                ExplorerEffect::None
            }
            BrowserEffect::ResolveRestoreConflict(action) => {
                ensure_trash_location(state)?;
                self.file_service
                    .resolve_restore_conflict(state, session, platform, storage, action)?;
                ExplorerEffect::None
            }
            BrowserEffect::Copy => {
                self.file_service
                    .set_clipboard(Some(prepare_explorer_clipboard(
                        state,
                        ExplorerClipboardMode::Copy,
                    )?))?;
                state.set_success(msg!("file-operation-copied-selection"));
                ExplorerEffect::None
            }
            BrowserEffect::Cut => {
                self.file_service
                    .set_clipboard(Some(prepare_explorer_clipboard(
                        state,
                        ExplorerClipboardMode::Cut,
                    )?))?;
                state.set_success(msg!("file-operation-cut-selection"));
                ExplorerEffect::None
            }
            BrowserEffect::Paste => {
                let clipboard = self.file_service.clipboard().ok_or_else(|| {
                    ExplorerError::Localized(LocalizedError::new(
                        "EXPLORER_INVALID_OPERATION",
                        msg!("file-operation-clipboard-empty"),
                    ))
                })?;
                self.file_service
                    .paste(state, session, platform, storage, clipboard)?;
                ExplorerEffect::None
            }
            BrowserEffect::Undo => {
                self.file_service.undo(state, session, platform, storage)?;
                ExplorerEffect::None
            }
            BrowserEffect::Transfer {
                sources,
                mode,
                destination,
            } => {
                self.file_service.start_transfer(
                    state,
                    session,
                    platform,
                    storage,
                    ExplorerClipboard {
                        paths: sources,
                        mode: mode.into(),
                    },
                    destination,
                )?;
                ExplorerEffect::None
            }
            BrowserEffect::ResolveConflict {
                action,
                apply_to_all,
            } => {
                self.file_service.resolve_pending_transfer(
                    state,
                    session,
                    platform,
                    storage,
                    action,
                    apply_to_all,
                )?;
                ExplorerEffect::None
            }
            BrowserEffect::CancelOperation => {
                if let Some(operation) = state.operation.as_mut() {
                    operation.phase = ExplorerOperationPhase::Cancelled;
                    operation.cancellable = false;
                }
                state.pending_conflict = None;
                state.pending_restore = None;
                ExplorerEffect::None
            }
        };

        Ok(effect)
    }
}
