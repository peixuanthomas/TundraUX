use super::*;

#[derive(Debug, Default)]
pub(super) struct ExplorerFileOperations {
    pub clipboard: Option<ExplorerClipboard>,
    pub(super) history: Vec<Vec<ExplorerUndoMove>>,
    pub busy: bool,
    undo_in_progress: bool,
    pub shared_can_undo: bool,
}

impl ExplorerFileOperations {
    pub(super) fn busy(&self) -> bool {
        self.busy || self.undo_in_progress
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExplorerUndoMove {
    #[serde(with = "workspace_protocol::native_path")]
    source: PathBuf,
    #[serde(with = "workspace_protocol::native_path")]
    target: PathBuf,
    source_parent: platform::FileIdentity,
    target_parent: platform::FileIdentity,
    identity: platform::FileIdentity,
}

impl ExplorerUndoMove {
    pub(super) fn prepare(source: &Path, target: &Path) -> Result<Self, ExplorerError> {
        platform::validate_no_follow_path(source, true)?;
        platform::validate_no_follow_path(target, false)?;
        let source_parent = source.parent().ok_or_else(|| undo_error(source))?;
        let target_parent = target.parent().ok_or_else(|| undo_error(target))?;
        Ok(Self {
            source: source.to_path_buf(),
            target: target.to_path_buf(),
            source_parent: platform::file_identity(source_parent)?,
            target_parent: platform::file_identity(target_parent)?,
            identity: platform::file_identity(source)?,
        })
    }

    pub(super) fn target_matches(&self) -> bool {
        platform::file_identity(&self.target).is_ok_and(|identity| identity == self.identity)
    }

    fn validate(&self) -> Result<(), ExplorerError> {
        platform::validate_no_follow_path(&self.source, false)?;
        platform::validate_no_follow_path(&self.target, true)?;
        if path_exists_no_follow(&self.source)?
            || platform::file_identity(self.source.parent().unwrap())? != self.source_parent
            || platform::file_identity(self.target.parent().unwrap())? != self.target_parent
            || !self.target_matches()
        {
            return Err(undo_error(&self.target));
        }
        Ok(())
    }
}

fn undo_error(path: &Path) -> ExplorerError {
    ExplorerError::Localized(LocalizedError::new(
        "EXPLORER_UNDO_CHANGED",
        msg!(
            "file-operation-undo-changed",
            path = path.display().to_string()
        ),
    ))
}

impl ExplorerFileService {
    pub fn can_undo(&self) -> bool {
        self.shared_status().can_undo
    }

    pub fn clipboard(&self) -> Option<ExplorerClipboard> {
        self.operations
            .lock()
            .expect("Explorer operations lock poisoned")
            .clipboard
            .clone()
    }

    pub(super) fn set_clipboard(
        &self,
        clipboard: Option<ExplorerClipboard>,
    ) -> Result<(), ExplorerError> {
        if let Some(shared) = &self.shared {
            self.apply_shared_snapshot(
                shared.execute(ExplorerSharedRequest::SetClipboard(clipboard))?,
            );
            return Ok(());
        }
        self.operations
            .lock()
            .expect("Explorer operations lock poisoned")
            .clipboard = clipboard;
        Ok(())
    }

    pub fn consume_cut_paths(&self, paths: &[PathBuf]) -> Result<(), ExplorerError> {
        if let Some(shared) = &self.shared {
            self.apply_shared_snapshot(
                shared.execute(ExplorerSharedRequest::ConsumeCutPaths(paths.to_vec()))?,
            );
            return Ok(());
        }
        let mut operations = self
            .operations
            .lock()
            .expect("Explorer operations lock poisoned");
        if let Some(clipboard) = &mut operations.clipboard
            && clipboard.mode == ExplorerClipboardMode::Cut
        {
            let consumed: std::collections::HashSet<_> = paths.iter().collect();
            clipboard.paths.retain(|path| !consumed.contains(path));
            if clipboard.paths.is_empty() {
                operations.clipboard = None;
            }
        }
        Ok(())
    }

    pub fn set_operation_busy(&self, busy: bool) -> Result<(), ExplorerError> {
        if self.apply_shared(ExplorerSharedRequest::SetBusy(busy))? {
            return Ok(());
        }
        let mut operations = self
            .operations
            .lock()
            .expect("Explorer operations lock poisoned");
        if busy && operations.undo_in_progress {
            return Err(undo_busy());
        }
        operations.busy = busy;
        Ok(())
    }

    pub fn record_moves(&self, moves: Option<Vec<ExplorerUndoMove>>) -> Result<(), ExplorerError> {
        if let Some(shared) = &self.shared {
            self.apply_shared_snapshot(shared.execute(ExplorerSharedRequest::RecordMoves(moves))?);
            return Ok(());
        }
        let mut operations = self
            .operations
            .lock()
            .expect("Explorer operations lock poisoned");
        match moves {
            Some(moves) if !moves.is_empty() => operations.history.push(moves),
            None => operations.history.clear(),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn undo(
        &self,
        state: &mut ExplorerState,
        session: Option<&AuthSession>,
        platform: &dyn Platform,
        storage: &StorageManager,
    ) -> Result<(), ExplorerError> {
        let count = if let Some(shared) = &self.shared {
            let snapshot = shared.execute(ExplorerSharedRequest::Undo)?;
            let count = snapshot.undone;
            self.apply_shared_snapshot(snapshot);
            count
        } else {
            self.undo_batch(session, platform)?
        };
        state.set_success(msg!("file-operation-undone", count = count as i64));
        self.refresh(state, session, platform, storage)
    }

    pub fn undo_batch(
        &self,
        session: Option<&AuthSession>,
        platform: &dyn Platform,
    ) -> Result<usize, ExplorerError> {
        self.begin_undo()?.run(session, platform, || true)
    }

    pub fn undo_in_progress(&self) -> bool {
        self.operations
            .lock()
            .expect("Explorer operations lock poisoned")
            .undo_in_progress
    }

    pub fn begin_undo(&self) -> Result<ExplorerUndoBatch, ExplorerError> {
        let mut operations = self
            .operations
            .lock()
            .expect("Explorer operations lock poisoned");
        if operations.busy() {
            return Err(undo_busy());
        }
        let moves = operations.history.pop().ok_or_else(|| {
            ExplorerError::Localized(LocalizedError::new(
                "EXPLORER_UNDO_EMPTY",
                msg!("file-operation-undo-empty"),
            ))
        })?;
        operations.undo_in_progress = true;
        Ok(ExplorerUndoBatch {
            service: self.clone(),
            moves,
        })
    }
}

fn undo_busy() -> ExplorerError {
    ExplorerError::Localized(LocalizedError::new(
        "EXPLORER_UNDO_BUSY",
        msg!("file-operation-undo-busy"),
    ))
}

/// A reserved history entry. Filesystem work runs without holding the operations lock.
pub struct ExplorerUndoBatch {
    service: ExplorerFileService,
    moves: Vec<ExplorerUndoMove>,
}

impl ExplorerUndoBatch {
    pub fn run(
        mut self,
        session: Option<&AuthSession>,
        platform: &dyn Platform,
        current: impl Fn() -> bool,
    ) -> Result<usize, ExplorerError> {
        for movement in &self.moves {
            if !current() {
                return Err(undo_error(&movement.target));
            }
            self.service
                .authorize(session, PermissionAction::DeleteFile, &movement.target)?;
            self.service
                .authorize(session, PermissionAction::WriteFile, &movement.source)?;
            movement.validate()?;
        }
        let count = self.moves.len();
        while let Some(movement) = self.moves.last() {
            movement.validate()?;
            if !current() {
                return Err(undo_error(&movement.target));
            }
            platform.rename_path_no_replace(&movement.target, &movement.source)?;
            self.moves.pop();
        }
        Ok(count)
    }
}

impl Drop for ExplorerUndoBatch {
    fn drop(&mut self) {
        let mut operations = self
            .service
            .operations
            .lock()
            .expect("Explorer operations lock poisoned");
        if !self.moves.is_empty() {
            operations.history.push(std::mem::take(&mut self.moves));
        }
        operations.undo_in_progress = false;
    }
}
