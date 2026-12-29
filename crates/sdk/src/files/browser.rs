//! Native file facts and window-local state shared by the file service and its browser.
use crate::associations::FileHandler;
use crate::settings::{ExplorerConfig, ExplorerSortField};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerLocation {
    Directory(PathBuf),
    Trash,
}

impl ExplorerLocation {
    pub fn directory(path: impl Into<PathBuf>) -> Self {
        Self::Directory(path.into())
    }

    pub const fn is_trash(&self) -> bool {
        matches!(self, Self::Trash)
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Directory(path) => Some(path),
            Self::Trash => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerEntryKind {
    Directory,
    File,
    Other,
}

impl ExplorerEntryKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Directory => "dir",
            Self::File => "file",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerTransferMode {
    Copy,
    Move,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerConflict {
    pub source: PathBuf,
    pub target: PathBuf,
    pub remaining: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictQueue {
    pub remaining: VecDeque<(PathBuf, PathBuf)>,
    pub resolutions: BTreeMap<PathBuf, ExplorerConflictAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictStep {
    Prompt(ExplorerConflict),
    Ready,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerConflictAction {
    KeepBoth,
    Replace,
    Skip,
    Cancel,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerOpenTarget {
    Music,
    Video,
    Html,
    SystemDefault,
    Editor,
    Launcher,
    Archive,
    Command(String),
}

impl From<FileHandler> for ExplorerOpenTarget {
    fn from(handler: FileHandler) -> Self {
        match handler {
            FileHandler::Editor => Self::Editor,
            FileHandler::Html => Self::Html,
            FileHandler::Music => Self::Music,
            FileHandler::Video => Self::Video,
            FileHandler::Archive => Self::Archive,
            FileHandler::SystemDefault => Self::SystemDefault,
            FileHandler::Command(command) => Self::Command(command),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenIntent {
    Default,
    Editor,
    Extract,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSelection {
    Replace(PathBuf),
    Toggle(PathBuf),
    Range {
        paths: BTreeSet<PathBuf>,
        additive: bool,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerCommand {
    OpenSelected,
    OpenSelectedInEditor,
    ExtractSelected,
    OpenParent,
    OpenBack,
    OpenForward,
    Navigate(PathBuf),
    NavigateTrash,
    Select(FileSelection),
    ToggleSelectionMode {
        current: Option<PathBuf>,
    },
    CancelSelectionMode,
    SelectAll,
    InvertSelection,
    ClearSelection,
    Search(String),
    ToggleSubfolders,
    ToggleHidden,
    ToggleSystem,
    ToggleExtensions,
    ToggleFoldersFirst,
    ToggleCaseSensitiveSort,
    ToggleSidebar,
    SetSort(ExplorerSortField),
    ToggleSizeFormat,
    ToggleDateZone,
    ToggleDeleteConfirmation,
    ToggleConflictConfirmation,
    NewFolder(String),
    NewTextFile(String),
    Rename(String),
    ConfirmDelete,
    DeleteToTrash,
    DumpTrash,
    ConfirmDumpTrash,
    RestoreSelected,
    RestoreSelectedToDirectory(PathBuf),
    ResolveRestoreConflict(ExplorerConflictAction),
    Copy,
    Cut,
    Paste,
    Undo,
    TransferSelection {
        sources: Vec<PathBuf>,
        destination: PathBuf,
        mode: ExplorerTransferMode,
    },
    ResolveConflict {
        action: ExplorerConflictAction,
        apply_to_all: bool,
    },
    CancelOperation,
    Refresh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserState {
    pub config: ExplorerConfig,
    pub current_path: PathBuf,
    pub current_location: ExplorerLocation,
    pub back_history: Vec<ExplorerLocation>,
    pub forward_history: Vec<ExplorerLocation>,
    pub query: String,
    pub include_subfolders: bool,
    pub implicit_selection: Option<PathBuf>,
    pub selected_paths: BTreeSet<PathBuf>,
    pub selection_mode: bool,
    pub selection_cleared: bool,
}

impl std::ops::Deref for BrowserState {
    type Target = ExplorerConfig;
    fn deref(&self) -> &Self::Target {
        &self.config
    }
}
impl std::ops::DerefMut for BrowserState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.config
    }
}

/// A borrowed view keeps a key press independent of the number of files in a directory.
#[derive(Clone, Copy)]
pub struct Directory<'a> {
    pub len: usize,
    pub get: &'a dyn Fn(usize) -> FileRow<'a>,
}
#[derive(Debug, Clone, Copy)]
pub struct FileRow<'a> {
    pub path: &'a Path,
    pub name: &'a str,
    pub kind: ExplorerEntryKind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub type_label: &'a str,
    pub hidden: bool,
    pub system: bool,
    pub policy: OpenPolicy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPolicy {
    System,
    Blocked,
    Script,
    Launcher,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenDecision {
    RestoreFirst,
    Blocked,
    Navigate,
    Open(ExplorerOpenTarget),
}

/// The host supplies the actual recognizers used by installed readers.
#[derive(Debug, Clone, Copy)]
pub struct FileTypes {
    pub audio: fn(&Path) -> bool,
    pub html: fn(&Path) -> bool,
    pub pdf: fn(&Path) -> bool,
    pub log: fn(&Path) -> bool,
    pub read_only: fn(&Path) -> bool,
    pub named_document: fn(&Path) -> bool,
}
#[derive(Debug, Clone, Copy)]
pub struct Associations<'a> {
    pub extensions: &'a [String],
    pub defaults: bool,
    pub overrides: &'a BTreeMap<String, FileHandler>,
}
#[derive(Debug, Clone, Copy)]
pub struct OpenFile<'a> {
    pub row: FileRow<'a>,
    pub associations: Associations<'a>,
    pub intent: OpenIntent,
    pub archive: bool,
    pub trash: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selected<'a> {
    Empty,
    Implicit(&'a Path),
    Explicit(&'a BTreeSet<PathBuf>),
}
impl Selected<'_> {
    pub fn count(self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Implicit(_) => 1,
            Self::Explicit(paths) => paths.len(),
        }
    }
    pub fn contains(self, path: &Path) -> bool {
        match self {
            Self::Empty => false,
            Self::Implicit(selected) => selected == path,
            Self::Explicit(paths) => paths.contains(path),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Refresh,
    New,
    Back,
    Forward,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFilter {
    pub query: String,
    pub show_hidden: bool,
    pub show_system: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMatch {
    Skip,
    Traverse,
    Include,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserEffect {
    None,
    Project {
        restart_search: bool,
        persist: bool,
    },
    Persist,
    Navigate(ExplorerLocation, Navigation),
    NoParent,
    NoBack,
    NoForward,
    Transfer {
        sources: Vec<PathBuf>,
        mode: ExplorerTransferMode,
        destination: PathBuf,
    },
    Open(OpenIntent),
    Refresh,
    NewFolder(String),
    NewTextFile(String),
    Rename(String),
    ConfirmDelete,
    Delete {
        confirm: bool,
    },
    DumpTrash,
    ConfirmDumpTrash,
    Restore(Option<PathBuf>),
    ResolveRestoreConflict(ExplorerConflictAction),
    Copy,
    Cut,
    Paste,
    Undo,
    ResolveConflict {
        action: ExplorerConflictAction,
        apply_to_all: bool,
    },
    CancelOperation,
    FilesystemRequired,
    NothingSelected,
}

#[derive(Debug, Clone, Copy)]
pub enum DropSite<'a> {
    Item {
        path: &'a Path,
        kind: ExplorerEntryKind,
    },
    Location {
        path: &'a Path,
        enabled: bool,
        trash: bool,
    },
    Ancestor(&'a Path),
    Background,
}

/// One registered implementation drives directory views and native pickers.
pub trait BrowserRules: std::fmt::Debug + Send + Sync {
    fn start(&self, path: PathBuf, config: ExplorerConfig) -> BrowserState;
    fn update(
        &self,
        state: &mut BrowserState,
        entries: Directory<'_>,
        command: ExplorerCommand,
    ) -> BrowserEffect;
    fn arrived(&self, state: &mut BrowserState, location: ExplorerLocation, navigation: Navigation);
    fn drop_destination(&self, state: &BrowserState, site: DropSite<'_>) -> Option<PathBuf>;
    fn deletion(&self, state: &BrowserState) -> BrowserEffect;
    fn begin_conflicts(
        &self,
        state: &BrowserState,
        targets: Vec<(PathBuf, PathBuf)>,
    ) -> Option<(ExplorerConflict, ConflictQueue)>;
    fn resolve_conflict(
        &self,
        queue: &mut ConflictQueue,
        action: ExplorerConflictAction,
        apply_to_all: bool,
    ) -> ConflictStep;
    fn selected<'a>(&self, state: &'a BrowserState) -> Selected<'a>;
    fn project(
        &self,
        state: &mut BrowserState,
        entries: Directory<'_>,
        reveal: Option<&Path>,
        picker: Option<&dyn Fn(&Path) -> bool>,
    ) -> Vec<usize>;
    fn recursive_query(&self, state: &BrowserState) -> Option<SearchFilter>;
    fn search_match(
        &self,
        filter: &SearchFilter,
        name: &str,
        hidden: bool,
        system: bool,
    ) -> SearchMatch;
    fn editor_document(&self, path: &Path, associations: Associations<'_>) -> bool;
    fn route(&self, file: OpenFile<'_>) -> OpenDecision;
    /// A batch is valid only when every selected file uses the same multi-file opener.
    fn batch_target(
        &self,
        state: &BrowserState,
        entries: Directory<'_>,
        associations: Associations<'_>,
    ) -> Option<ExplorerOpenTarget>;
}

impl PartialEq for dyn BrowserRules {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Eq for dyn BrowserRules {}
