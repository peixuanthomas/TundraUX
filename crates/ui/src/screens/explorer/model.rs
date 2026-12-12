use crate::{AssetError, RuntimeAsciiAssets};

pub use app::explorer::{ExplorerQuickLocationKind, ExplorerSortDirection};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExplorerSortColumn {
    #[default]
    Name,
    Type,
    Size,
    Modified,
}

impl ExplorerSortColumn {
    pub const ALL: [Self; 4] = [Self::Name, Self::Type, Self::Size, Self::Modified];

    pub fn label(self) -> String {
        match self {
            Self::Name => i18n::tr!("ui-explorer-name"),
            Self::Type => i18n::tr!("ui-explorer-type"),
            Self::Size => i18n::tr!("ui-explorer-size"),
            Self::Modified => i18n::tr!("ui-explorer-modified"),
        }
    }
}

pub(crate) const fn explorer_sort_direction_icon_key(
    direction: ExplorerSortDirection,
) -> &'static str {
    match direction {
        ExplorerSortDirection::Ascending => "sort_asc",
        ExplorerSortDirection::Descending => "sort_desc",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerToolbarAction {
    SelectionMode,
    Open,
    Menu,
    Back,
    Forward,
    Up,
    Refresh,
    Subfolders,
    New,
    Cut,
    Copy,
    Paste,
    Rename,
    Undo,
    Delete,
    Restore,
    DumpTrash,
    Sort,
    Options,
}

impl ExplorerToolbarAction {
    pub const PATH_ACTIONS: [Self; 3] = [Self::Back, Self::Up, Self::Forward];

    pub const ALL: [Self; 19] = [
        Self::SelectionMode,
        Self::Open,
        Self::Menu,
        Self::Back,
        Self::Forward,
        Self::Up,
        Self::Refresh,
        Self::Subfolders,
        Self::New,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::Rename,
        Self::Undo,
        Self::Delete,
        Self::Restore,
        Self::DumpTrash,
        Self::Sort,
        Self::Options,
    ];

    pub const REGULAR: [Self; 17] = [
        Self::SelectionMode,
        Self::Open,
        Self::Menu,
        Self::Back,
        Self::Forward,
        Self::Up,
        Self::Refresh,
        Self::Subfolders,
        Self::New,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::Rename,
        Self::Undo,
        Self::Delete,
        Self::Sort,
        Self::Options,
    ];

    pub const TRASH: [Self; 10] = [
        Self::SelectionMode,
        Self::Menu,
        Self::Back,
        Self::Forward,
        Self::Up,
        Self::Refresh,
        Self::Restore,
        Self::DumpTrash,
        Self::Sort,
        Self::Options,
    ];

    pub fn label(self) -> String {
        match self {
            Self::SelectionMode => i18n::tr!("ui-explorer-select"),
            Self::Open => i18n::tr!("ui-explorer-open-selected"),
            Self::Menu => i18n::tr!("ui-explorer-actions-menu"),
            Self::Back => i18n::tr!("ui-explorer-back"),
            Self::Forward => i18n::tr!("ui-explorer-forward"),
            Self::Up => i18n::tr!("ui-explorer-up"),
            Self::Refresh => i18n::tr!("ui-explorer-refresh"),
            Self::Subfolders => i18n::tr!("ui-explorer-subfolders"),
            Self::New => i18n::tr!("ui-explorer-new"),
            Self::Cut => i18n::tr!("ui-explorer-cut"),
            Self::Copy => i18n::tr!("ui-explorer-copy"),
            Self::Paste => i18n::tr!("ui-explorer-paste"),
            Self::Rename => i18n::tr!("ui-explorer-rename"),
            Self::Undo => i18n::tr!("ui-explorer-undo"),
            Self::Delete => i18n::tr!("ui-explorer-delete"),
            Self::Restore => i18n::tr!("ui-explorer-restore"),
            Self::DumpTrash => i18n::tr!("ui-explorer-dump-trash"),
            Self::Sort => i18n::tr!("ui-explorer-sort"),
            Self::Options => i18n::tr!("ui-explorer-options"),
        }
    }

    pub const fn icon_key(self) -> &'static str {
        match self {
            Self::SelectionMode => "options",
            Self::Open => "forward",
            Self::Menu => "options",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Up => "up",
            Self::Refresh => "refresh",
            Self::Subfolders => "options",
            Self::New => "new",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::Rename => "rename",
            Self::Undo => "back",
            Self::Delete => "delete",
            Self::Restore => "refresh",
            Self::DumpTrash => "delete",
            Self::Sort => "sort_asc",
            Self::Options => "options",
        }
    }

    pub const fn shortcut_label(self) -> &'static str {
        match self {
            Self::SelectionMode => "",
            Self::Open => "Enter",
            Self::Menu => "Shift+F10",
            Self::Back => "Left",
            Self::Forward => "Right",
            Self::Up => "Backspace",
            Self::Refresh => "F5",
            Self::Subfolders => "",
            Self::New => "Ctrl+Shift+N",
            Self::Cut => {
                if cfg!(target_os = "macos") {
                    "Cmd+X"
                } else {
                    "Ctrl+X"
                }
            }
            Self::Copy => {
                if cfg!(target_os = "macos") {
                    "Cmd+C"
                } else {
                    "Ctrl+C"
                }
            }
            Self::Paste => {
                if cfg!(target_os = "macos") {
                    "Cmd+V"
                } else {
                    "Ctrl+V"
                }
            }
            Self::Rename => "F2",
            Self::Undo => {
                if cfg!(target_os = "macos") {
                    "Cmd+Z"
                } else {
                    "Ctrl+Z"
                }
            }
            Self::Delete => "Del",
            Self::Restore => "R",
            Self::DumpTrash => "",
            Self::Sort => "F6",
            Self::Options => "O",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerToolbarButtonViewModel {
    pub action: ExplorerToolbarAction,
    pub label: String,
    pub icon_key: String,
    pub enabled: bool,
    pub active: bool,
}

impl ExplorerToolbarButtonViewModel {
    pub fn new(action: ExplorerToolbarAction, enabled: bool) -> Self {
        Self {
            action,
            label: action.label().to_string(),
            icon_key: action.icon_key().to_string(),
            enabled,
            active: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExplorerToolbarViewModel {
    pub buttons: Vec<ExplorerToolbarButtonViewModel>,
}

impl ExplorerToolbarViewModel {
    pub fn standard(can_go_back: bool, can_go_forward: bool) -> Self {
        Self {
            buttons: ExplorerToolbarAction::REGULAR
                .into_iter()
                .map(|action| {
                    let enabled = match action {
                        ExplorerToolbarAction::Back => can_go_back,
                        ExplorerToolbarAction::Forward => can_go_forward,
                        _ => true,
                    };
                    ExplorerToolbarButtonViewModel::new(action, enabled)
                })
                .collect(),
        }
    }

    pub fn trash(
        can_go_back: bool,
        can_go_forward: bool,
        can_restore: bool,
        can_dump: bool,
    ) -> Self {
        Self {
            buttons: ExplorerToolbarAction::TRASH
                .into_iter()
                .map(|action| {
                    let enabled = match action {
                        ExplorerToolbarAction::Back => can_go_back,
                        ExplorerToolbarAction::Forward => can_go_forward,
                        ExplorerToolbarAction::Up => false,
                        ExplorerToolbarAction::Restore => can_restore,
                        ExplorerToolbarAction::DumpTrash => can_dump,
                        _ => true,
                    };
                    ExplorerToolbarButtonViewModel::new(action, enabled)
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerEntryViewModel {
    pub name: String,
    pub kind: String,
    pub size: Option<String>,
    pub modified: Option<String>,
    pub attributes: Vec<String>,
    pub selected: bool,
}

/// Optional stable identity and interaction state layered over a legacy entry.
/// The vector on [`ExplorerViewModel`] is index-aligned with `entries`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerEntryPresentationViewModel {
    pub id: String,
    pub path: String,
    pub icon_key: String,
    pub is_directory: bool,
    pub selected: bool,
    pub focused: bool,
    pub cut: bool,
    pub drop_target: bool,
    pub metadata_warning: Option<String>,
    pub original_path: Option<String>,
}

impl ExplorerEntryPresentationViewModel {
    pub fn new(
        id: impl Into<String>,
        path: impl Into<String>,
        icon_key: impl Into<String>,
        is_directory: bool,
    ) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            icon_key: icon_key.into(),
            is_directory,
            selected: false,
            focused: false,
            cut: false,
            drop_target: false,
            metadata_warning: None,
            original_path: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerQuickLocationViewModel {
    pub id: String,
    pub label: String,
    pub path: String,
    pub icon_key: String,
    pub kind: ExplorerQuickLocationKind,
    pub current: bool,
    pub enabled: bool,
    pub drop_target: bool,
}

impl ExplorerQuickLocationViewModel {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        path: impl Into<String>,
        icon_key: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            path: path.into(),
            icon_key: icon_key.into(),
            kind: ExplorerQuickLocationKind::Directory,
            current: false,
            enabled: true,
            drop_target: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerBreadcrumbViewModel {
    pub id: String,
    pub label: String,
    pub path: String,
    pub enabled: bool,
    pub drop_target: bool,
}

impl ExplorerBreadcrumbViewModel {
    pub fn new(id: impl Into<String>, label: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            path: path.into(),
            enabled: true,
            drop_target: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerProgressStage {
    Scanning,
    CheckingConflicts,
    Copying,
    Moving,
    Deleting,
    Compressing,
    Extracting,
    Finishing,
}

impl ExplorerProgressStage {
    pub fn label(self) -> String {
        match self {
            Self::Scanning => i18n::tr!("ui-explorer-scanning"),
            Self::CheckingConflicts => i18n::tr!("ui-explorer-checking-conflicts"),
            Self::Copying => i18n::tr!("ui-explorer-copying"),
            Self::Moving => i18n::tr!("ui-explorer-moving"),
            Self::Deleting => i18n::tr!("ui-explorer-deleting"),
            Self::Compressing => i18n::tr!("explorer-archive-compressing"),
            Self::Extracting => i18n::tr!("explorer-archive-extracting"),
            Self::Finishing => i18n::tr!("ui-explorer-finishing"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerOperationProgressViewModel {
    pub phase: ExplorerProgressStage,
    pub label: String,
    pub completed_items: u64,
    pub total_items: Option<u64>,
    pub completed_bytes: u64,
    pub total_bytes: Option<u64>,
    pub cancellable: bool,
    pub cancel_label: String,
}

impl ExplorerOperationProgressViewModel {
    pub fn percent(&self) -> Option<u16> {
        if let Some(total_bytes) = self.total_bytes.filter(|total| *total > 0) {
            return Some(
                self.completed_bytes
                    .saturating_mul(100)
                    .checked_div(total_bytes)
                    .unwrap_or(0)
                    .min(100) as u16,
            );
        }
        self.total_items.filter(|total| *total > 0).map(|total| {
            self.completed_items
                .saturating_mul(100)
                .checked_div(total)
                .unwrap_or(0)
                .min(100) as u16
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerContextMenuItemViewModel {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub enabled: bool,
    pub dangerous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerContextMenuViewModel {
    pub x: u16,
    pub y: u16,
    pub centered: bool,
    pub title: String,
    pub items: Vec<ExplorerContextMenuItemViewModel>,
    pub selected_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerNameDialogKind {
    NewFolder,
    NewTextFile,
    Rename,
    RestoreDestination,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerNameDialogViewModel {
    pub kind: ExplorerNameDialogKind,
    pub title: String,
    pub prompt: String,
    pub value: String,
    pub cursor: usize,
    pub selection_anchor: Option<usize>,
    pub error: Option<String>,
    pub confirm_label: String,
    pub cancel_label: String,
}

impl ExplorerNameDialogViewModel {
    pub fn form(&self, selected: usize) -> crate::components::FormDialog {
        use crate::components::{FormDialog, FormField, TextInput};
        let mut field = FormField::text("name", &self.prompt, &self.value);
        let mut input = TextInput::new("explorer.name.input").with_horizontal_scroll(true);
        input.set_value(&self.value);
        input.set_cursor(self.cursor);
        input.set_selection_anchor(self.selection_anchor);
        field.input = Some(input);
        let mut form = FormDialog::new(
            format!("explorer.name.{:?}", self.kind),
            &self.title,
            vec![field],
        );
        form.selected = selected;
        form.message = self.error.clone().unwrap_or_default();
        form.submit_label = Some(self.confirm_label.clone());
        form.cancel_label = Some(self.cancel_label.clone());
        form
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerOptionViewModel {
    pub id: String,
    pub label: String,
    pub value: String,
    pub enabled: bool,
    /// Whether the value differs from the application default.
    pub modified: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerOptionsViewModel {
    pub title: String,
    pub options: Vec<ExplorerOptionViewModel>,
    pub close_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerConflictChoice {
    KeepBoth,
    Replace,
    Skip,
    Cancel,
}

impl ExplorerConflictChoice {
    pub fn label(self) -> String {
        match self {
            Self::KeepBoth => i18n::tr!("ui-explorer-keep-both"),
            Self::Replace => i18n::tr!("ui-explorer-replace"),
            Self::Skip => i18n::tr!("ui-explorer-skip"),
            Self::Cancel => i18n::tr!("ui-explorer-cancel"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerConflictViewModel {
    pub title: String,
    pub source: String,
    pub destination: String,
    pub choices: Vec<ExplorerConflictChoice>,
    pub selected_choice: ExplorerConflictChoice,
    pub apply_to_remaining: bool,
    pub allow_apply_to_remaining: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerPropertyViewModel {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerPropertiesViewModel {
    pub title: String,
    pub properties: Vec<ExplorerPropertyViewModel>,
    pub close_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerOverlayViewModel {
    ContextMenu(ExplorerContextMenuViewModel),
    Name(ExplorerNameDialogViewModel),
    Archive(crate::components::FormDialog),
    Options(ExplorerOptionsViewModel),
    Conflict(ExplorerConflictViewModel),
    Properties(ExplorerPropertiesViewModel),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerSearchViewModel {
    pub query: String,
    pub cursor: usize,
    pub selection_anchor: Option<usize>,
    pub active: bool,
    pub match_count: Option<usize>,
}

impl ExplorerSearchViewModel {
    pub fn new(query: impl Into<String>, active: bool, match_count: Option<usize>) -> Self {
        let query = query.into();
        Self {
            cursor: query.chars().count(),
            selection_anchor: None,
            query,
            active,
            match_count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerSaveFocus {
    Filename,
    Save,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExplorerFocus {
    Toolbar(ExplorerToolbarAction),
    Breadcrumb(usize),
    Address,
    Search,
    Sidebar,
    #[default]
    Files,
    CancelOperation,
    SavePicker(ExplorerSaveFocus),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerSavePickerViewModel {
    pub input: crate::components::TextInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerViewModel {
    pub browse_title_id: Option<&'static str>,
    pub save_picker: Option<ExplorerSavePickerViewModel>,
    pub focus: ExplorerFocus,
    pub current_path: String,
    pub address_value: String,
    pub address_editing: bool,
    pub address_cursor: Option<usize>,
    pub address_selection_anchor: Option<usize>,
    pub is_trash: bool,
    pub entries: Vec<ExplorerEntryViewModel>,
    entry_offset: usize,
    entry_count: Option<usize>,
    pub selected_index: Option<usize>,
    pub search: Option<ExplorerSearchViewModel>,
    pub search_status: Option<String>,
    pub show_hidden: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    pub ascii_assets: Option<RuntimeAsciiAssets>,
    pub entry_presentations: Vec<ExplorerEntryPresentationViewModel>,
    pub toolbar: ExplorerToolbarViewModel,
    pub quick_locations: Vec<ExplorerQuickLocationViewModel>,
    pub quick_location_focus: Option<usize>,
    pub quick_location_viewport_offset: Option<usize>,
    pub breadcrumbs: Vec<ExplorerBreadcrumbViewModel>,
    pub sort_column: ExplorerSortColumn,
    pub sort_direction: ExplorerSortDirection,
    pub viewport_offset: usize,
    pub viewport_follows_focus: bool,
    pub show_sidebar: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub selected_count: usize,
    pub selection_mode: bool,
    pub listing_warning_count: usize,
    pub operation: Option<ExplorerOperationProgressViewModel>,
    pub overlay: Option<ExplorerOverlayViewModel>,
    /// Focus position in the active overlay, including its input and action controls.
    pub overlay_selection: usize,
}

impl ExplorerViewModel {
    pub fn new(
        current_path: impl Into<String>,
        entries: Vec<ExplorerEntryViewModel>,
        selected_index: Option<usize>,
    ) -> Self {
        Self::try_new(current_path, entries, selected_index)
            .expect("default ASCII Explorer assets must load")
    }

    pub fn try_new(
        current_path: impl Into<String>,
        entries: Vec<ExplorerEntryViewModel>,
        selected_index: Option<usize>,
    ) -> Result<Self, AssetError> {
        let ascii_assets = RuntimeAsciiAssets::load_default()?;
        Ok(Self::with_ascii_assets(
            current_path,
            entries,
            selected_index,
            ascii_assets,
        ))
    }

    pub fn with_ascii_assets(
        current_path: impl Into<String>,
        entries: Vec<ExplorerEntryViewModel>,
        selected_index: Option<usize>,
        ascii_assets: RuntimeAsciiAssets,
    ) -> Self {
        let selected_count = entries.iter().filter(|entry| entry.selected).count();
        let current_path = current_path.into();
        Self {
            browse_title_id: Some(i18n::ids::SHELL_EXPLORER),
            save_picker: None,
            focus: ExplorerFocus::default(),
            address_value: current_path.clone(),
            current_path,
            address_editing: false,
            address_cursor: None,
            address_selection_anchor: None,
            is_trash: false,
            entries,
            entry_offset: 0,
            entry_count: None,
            selected_index,
            search: None,
            search_status: None,
            show_hidden: false,
            message: None,
            error: None,
            ascii_assets: Some(ascii_assets),
            entry_presentations: Vec::new(),
            toolbar: ExplorerToolbarViewModel::standard(false, false),
            quick_locations: Vec::new(),
            quick_location_focus: None,
            quick_location_viewport_offset: None,
            breadcrumbs: Vec::new(),
            sort_column: ExplorerSortColumn::Name,
            sort_direction: ExplorerSortDirection::Ascending,
            viewport_offset: 0,
            viewport_follows_focus: true,
            show_sidebar: true,
            can_go_back: false,
            can_go_forward: false,
            selected_count,
            selection_mode: false,
            listing_warning_count: 0,
            operation: None,
            overlay: None,
            overlay_selection: 0,
        }
    }

    pub fn set_history_availability(&mut self, can_go_back: bool, can_go_forward: bool) {
        self.can_go_back = can_go_back;
        self.can_go_forward = can_go_forward;
        for button in &mut self.toolbar.buttons {
            match button.action {
                ExplorerToolbarAction::Back => button.enabled = can_go_back,
                ExplorerToolbarAction::Forward => button.enabled = can_go_forward,
                _ => {}
            }
        }
    }

    /// Supply the formatted rows starting at `offset` while retaining the full list size.
    pub fn set_entry_window(
        &mut self,
        offset: usize,
        count: usize,
        rows: impl IntoIterator<Item = (ExplorerEntryViewModel, ExplorerEntryPresentationViewModel)>,
    ) {
        (self.entries, self.entry_presentations) = rows.into_iter().unzip();
        self.entry_offset = offset;
        self.entry_count = (count != self.entries.len()).then_some(count);
    }

    pub fn entry_count(&self) -> usize {
        self.entry_count.unwrap_or(self.entries.len())
    }

    pub fn entry(&self, index: usize) -> Option<&ExplorerEntryViewModel> {
        self.entries.get(index.checked_sub(self.entry_offset)?)
    }

    pub fn entry_presentation(&self, index: usize) -> Option<&ExplorerEntryPresentationViewModel> {
        self.entry_presentations.get(index.checked_sub(self.entry_offset)?)
    }

    pub fn effective_selected_count(&self) -> usize {
        if self.selected_count > 0 {
            self.selected_count
        } else if !self.entry_presentations.is_empty() {
            self.entry_presentations
                .iter()
                .filter(|entry| entry.selected)
                .count()
        } else {
            self.entries.iter().filter(|entry| entry.selected).count()
        }
    }

    pub fn selected_entry(&self) -> Option<&ExplorerEntryViewModel> {
        self.entry(self.selected_index?)
    }
}
