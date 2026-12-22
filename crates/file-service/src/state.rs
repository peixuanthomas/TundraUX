use super::*;

impl std::ops::Deref for ExplorerState {
    type Target = BrowserState;
    fn deref(&self) -> &Self::Target {
        &self.browser
    }
}
impl std::ops::DerefMut for ExplorerState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.browser
    }
}

impl ExplorerEntry {
    pub(super) fn row(&self) -> FileRow<'_> {
        FileRow {
            path: &self.path,
            name: &self.name,
            kind: self.kind,
            size: self.size,
            modified: self.modified,
            type_label: &self.type_label,
            hidden: self.attributes.hidden,
            system: self.attributes.system,
            policy: match self.open_policy {
                FileOpenPolicy::SystemDefault => OpenPolicy::System,
                FileOpenPolicy::Blocked { .. } => OpenPolicy::Blocked,
                FileOpenPolicy::LauncherRequired {
                    kind: ExecutableKind::Script,
                    ..
                } => OpenPolicy::Script,
                FileOpenPolicy::LauncherRequired { .. } => OpenPolicy::Launcher,
            },
        }
    }
}

impl ExplorerState {
    pub fn new(
        current_path: impl Into<PathBuf>,
        show_hidden: bool,
        rules: &'static dyn BrowserRules,
    ) -> Self {
        let config = ExplorerConfig {
            show_hidden,
            ..ExplorerConfig::default()
        };
        Self::with_config(current_path, &config, rules)
    }

    pub fn with_config(
        current_path: impl Into<PathBuf>,
        config: &ExplorerConfig,
        rules: &'static dyn BrowserRules,
    ) -> Self {
        Self {
            rules,
            browser: rules.start(current_path.into(), config.clone()),
            picker_filter: None,
            all_entries: Vec::new(),
            entries: Vec::new(),
            subfolder_results: Default::default(),
            search_revision: 0,
            listing_warning_count: 0,
            quick_locations: Vec::new(),
            clipboard: None,
            can_undo: false,
            pending_dialog: None,
            pending_conflict: None,
            pending_restore: None,
            pending_transfer: None,
            operation: None,
            message: None,
            error: None,
        }
    }

    pub fn transfer_conflicts(
        &self,
        targets: Vec<(PathBuf, PathBuf)>,
    ) -> Option<(ExplorerConflict, ConflictQueue)> {
        self.rules.begin_conflicts(&self.browser, targets)
    }

    pub fn wait_for_transfer(
        &mut self,
        clipboard: ExplorerClipboard,
        destination: PathBuf,
        (prompt, conflicts): (ExplorerConflict, ConflictQueue),
    ) {
        self.pending_conflict = Some(prompt);
        self.operation = Some(ExplorerOperationProgress {
            operation: clipboard.mode.into(),
            phase: ExplorerOperationPhase::WaitingForConflict,
            label: msg!("file-operation-waiting-conflict").into(),
            completed_items: 0,
            total_items: None,
            completed_bytes: 0,
            total_bytes: None,
            cancellable: true,
        });
        self.pending_transfer = Some(ExplorerPendingTransfer {
            clipboard,
            destination,
            conflicts,
        });
    }

    pub fn resolve_transfer(
        &mut self,
        action: ExplorerConflictAction,
        apply_to_all: bool,
    ) -> Result<Option<ExplorerPendingTransfer>, ExplorerError> {
        let Some(pending) = self.pending_transfer.as_mut() else {
            return Err(ExplorerError::Localized(LocalizedError::new(
                "EXPLORER_INVALID_OPERATION",
                msg!("file-operation-no-transfer-conflict"),
            )));
        };
        if pending.conflicts.remaining.is_empty() {
            return Err(ExplorerError::Localized(LocalizedError::new(
                "EXPLORER_INVALID_OPERATION",
                msg!("file-operation-invalid-conflict"),
            )));
        }
        match self
            .rules
            .resolve_conflict(&mut pending.conflicts, action, apply_to_all)
        {
            ConflictStep::Cancel => {
                self.pending_conflict = None;
                self.pending_transfer = None;
                self.operation = None;
                self.set_success(msg!("file-operation-transfer-cancelled"));
            }
            ConflictStep::Prompt(prompt) => self.pending_conflict = Some(prompt),
            ConflictStep::Ready => {
                self.pending_conflict = None;
                return Ok(self.pending_transfer.take());
            }
        }
        Ok(None)
    }

    pub fn selected_entry(&self) -> Option<&ExplorerEntry> {
        self.entries.get(self.selected_index)
    }

    pub fn selected_path(&self) -> Option<PathBuf> {
        self.selected_entry().map(|entry| entry.path.clone())
    }

    fn selected(&self) -> Selected<'_> {
        self.rules.selected(
            self,
            self.selected_entry().map(|entry| entry.path.as_path()),
        )
    }

    pub fn effective_selected_count(&self) -> usize {
        self.selected().count()
    }

    pub fn single_selected_entry(&self) -> Option<&ExplorerEntry> {
        match self.selected() {
            Selected::Focus(_) => self.selected_entry(),
            Selected::Explicit(paths) if paths.len() == 1 => {
                let path = paths.first()?;
                self.selected_entry()
                    .filter(|entry| &entry.path == path)
                    .or_else(|| self.entries.iter().find(|entry| &entry.path == path))
            }
            _ => None,
        }
    }

    pub fn effective_selected_paths(&self) -> Vec<PathBuf> {
        match self.selected() {
            Selected::Empty => Vec::new(),
            Selected::Focus(path) => vec![path.to_owned()],
            Selected::Explicit(paths) => self
                .entries
                .iter()
                .filter(|entry| paths.contains(&entry.path))
                .map(|entry| entry.path.clone())
                .collect(),
        }
    }

    pub fn is_selected(&self, path: &Path) -> bool {
        self.selected().contains(path)
    }

    pub fn update_browser(&mut self, command: ExplorerCommand) -> BrowserEffect {
        let entries = &self.entries;
        self.rules.update(
            &mut self.browser,
            Directory {
                len: entries.len(),
                get: &|index| entries[index].row(),
            },
            command,
        )
    }

    pub fn select_index(&mut self, index: usize, mode: ExplorerSelectionMode) {
        self.update_browser(ExplorerCommand::SelectIndexWithMode(index, mode));
    }

    pub fn select_all(&mut self) {
        self.update_browser(ExplorerCommand::SelectAll);
    }

    pub fn clear_selection(&mut self) {
        self.update_browser(ExplorerCommand::ClearSelection);
    }

    pub fn invert_selection(&mut self) {
        self.update_browser(ExplorerCommand::InvertSelection);
    }

    pub fn reveal_and_select(&mut self, path: &Path) -> bool {
        if !self.entries.iter().any(|entry| entry.path == path) {
            self.project(Some(path));
        }
        let Some(index) = self.entries.iter().position(|entry| entry.path == path) else {
            return false;
        };
        self.select_index(index, ExplorerSelectionMode::Replace);
        true
    }

    pub fn apply_projection(&mut self) {
        self.project(None);
    }

    fn project(&mut self, reveal: Option<&Path>) {
        let root = &self.all_entries;
        let nested = self
            .subfolder_results
            .as_ref()
            .map_or(&[][..], |results| &results.entries[..]);
        let entry = |index: usize| {
            root.get(index)
                .unwrap_or_else(|| &nested[index - root.len()])
        };
        let focused = self
            .entries
            .get(self.browser.selected_index)
            .map(|entry| entry.path.as_path());
        let accepts = |path: &Path| {
            self.picker_filter
                .as_ref()
                .is_some_and(|filter| filter.accepts(path))
        };
        let picker = self
            .picker_filter
            .as_ref()
            .map(|_| &accepts as &dyn Fn(&Path) -> bool);
        let visible = self.rules.project(
            &mut self.browser,
            Directory {
                len: root.len() + nested.len(),
                get: &|index| entry(index).row(),
            },
            focused,
            reveal,
            picker,
        );
        self.entries = visible
            .into_iter()
            .map(|index| entry(index).clone())
            .collect();
    }

    pub fn to_config(&self) -> ExplorerConfig {
        self.browser.config.clone()
    }

    pub(super) fn set_success(&mut self, message: impl Into<LocalizedText>) {
        self.message = Some(message.into());
        self.error = None;
    }

    pub(super) fn set_error(&mut self, error: ExplorerError) {
        self.error = Some(error.localized().message.into());
        self.message = None;
    }
}
