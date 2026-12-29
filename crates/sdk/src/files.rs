//! File browser actions and native picker results.
pub mod archive;
mod browser;
pub use browser::*;
mod locations;
pub mod properties;
pub use locations::*;

use crate::{Command, Template, Text};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PickMode {
    Editor(Option<String>),
    Files { multiple: bool, accept: String },
    Folder,
    Download(String),
}

/// A new file or directory name must identify one child of the selected directory.
pub fn valid_child_name(name: &str) -> bool {
    use std::path::{Component, Path};

    let trimmed = name.trim();
    !matches!(trimmed, "" | "." | "..")
        && !trimmed.contains(['/', '\\'])
        && matches!(Path::new(name).components().next(), Some(Component::Normal(component)) if component == name)
}

/// Binary units shared by file listings and system metrics. Each view chooses the precision.
pub fn binary_size(bytes: u64) -> (f64, &'static str) {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    (value, UNITS[unit])
}

pub fn format_bytes(bytes: u64) -> String {
    let (value, unit) = binary_size(bytes);
    if bytes < 1024 {
        format!("{bytes} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

pub struct FileTemplate;

impl Template for FileTemplate {
    type Page<'a> = Page;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Purpose {
    #[default]
    Browse,
    Diagnostics,
    Edit,
    Save,
    Files {
        multiple: bool,
    },
    Folder,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Listing {
    pub purpose: Purpose,
    pub trash: bool,
    pub back: bool,
    pub forward: bool,
    pub parent: bool,
    pub busy: bool,
    pub empty: bool,
    pub selected: usize,
    pub can_open_selection: bool,
    pub clipboard: bool,
    pub undo: bool,
    pub selection_mode: bool,
    pub subfolders: bool,
    pub restore_original: bool,
    pub input: Input,
    pub menu: Option<MenuRequest>,
    pub settings: Option<Settings>,
}

/// Values are paired with the platform default, so an app can flag changed options.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    pub writable: bool,
    pub hidden: (bool, bool),
    pub system: (bool, bool),
    pub extensions: (bool, bool),
    pub folders_first: (bool, bool),
    pub case_sensitive: (bool, bool),
    pub binary_sizes: (bool, bool),
    pub configured_zone: (bool, bool),
    pub confirm_delete: (bool, bool),
    pub confirm_conflicts: (bool, bool),
    pub sidebar: (bool, bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preference {
    pub id: &'static str,
    pub field: crate::settings::Field,
    pub label: Text,
    pub value: Text,
    pub enabled: bool,
    pub modified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub title: Text,
    pub preferences: Vec<Preference>,
    pub close: Text,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Input {
    #[default]
    Browse,
    Address,
    Search,
    NewFolder,
    NewTextFile,
    Rename,
    RestoreDestination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    NewFolder,
    NewTextFile,
    Rename,
    RestoreDestination,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub kind: FormKind,
    pub title: Text,
    pub prompt: Text,
    pub submit: Text,
    pub cancel: Text,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuRequest {
    pub more: bool,
    pub archive: bool,
    pub can_add_launcher: bool,
    pub can_open_terminal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub title: Text,
    pub items: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub kind: Text,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub attributes: Vec<String>,
    pub icon: String,
    pub directory: bool,
    pub selected: bool,
    pub cut: bool,
    pub metadata_warning: Option<String>,
    pub original: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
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

impl Action {
    pub const fn id(self) -> &'static str {
        match self {
            Self::SelectionMode => "selection-mode",
            Self::Open => "open",
            Self::Menu => "menu",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Up => "up",
            Self::Refresh => "refresh",
            Self::Subfolders => "subfolders",
            Self::New => "new-folder",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::Rename => "rename",
            Self::Undo => "undo",
            Self::Delete => "delete",
            Self::Restore => "restore",
            Self::DumpTrash => "dump-trash",
            Self::Sort => "sort",
            Self::Options => "options",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }

    pub const fn role(self) -> crate::Role {
        match self {
            Self::Delete | Self::DumpTrash => crate::Role::Danger,
            _ => crate::Role::Normal,
        }
    }

    pub const fn keys(self) -> &'static [crate::help::Key] {
        use crate::help::Key;
        match self {
            Self::SelectionMode | Self::Subfolders | Self::DumpTrash => &[],
            Self::Open => &[Key::Enter],
            Self::Menu => &[Key::ShiftFunction(10)],
            Self::Back => &[Key::Left, Key::AltLeft],
            Self::Forward => &[Key::Right, Key::AltRight],
            Self::Up => &[Key::Backspace, Key::AltUp],
            Self::Refresh => const { &[Key::function(5)] },
            Self::New => const { &[Key::letter('n'), Key::letter('f')] },
            Self::Cut => const { &[Key::Primary('x'), Key::letter('x')] },
            Self::Copy => const { &[Key::Primary('c'), Key::letter('c')] },
            Self::Paste => const { &[Key::Primary('v'), Key::letter('v')] },
            Self::Rename => const { &[Key::function(2), Key::letter('r')] },
            Self::Undo => &[Key::Primary('z')],
            Self::Delete => const { &[Key::Delete, Key::letter('d')] },
            Self::Restore => const { &[Key::letter('r')] },
            Self::Sort => const { &[Key::function(6)] },
            Self::Options => const { &[Key::letter('o')] },
        }
    }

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub action: Action,
    pub enabled: bool,
    pub disabled_reason: Option<Text>,
    pub active: bool,
    pub label: Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: &'static str,
    pub commands: Vec<Binding>,
    pub records: Arc<[Entry]>,
    pub menu: Option<Menu>,
    pub options: Option<Options>,
    pub form: Option<Form>,
    pub input_prompt: Text,
    pub trash_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Listing(Listing),
    /// Only the requested range needs names and metadata prepared.
    Records {
        root: PathBuf,
        entries: Vec<Entry>,
        show_extensions: bool,
        searching: bool,
    },
    Submit(String),
    Menu(String),
    Toggle(String),
    Activate(Action),
    OpenSelection {
        directory: bool,
        in_editor: bool,
    },
    Choose {
        current: PathBuf,
        selected: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Perform(Action),
    Toggle(crate::settings::Field),
    Begin(Input),
    Navigate(PathBuf),
    Web(String),
    Search(String),
    CreateFolder(String),
    CreateText(String),
    Rename(String),
    RestoreTo(PathBuf),
    Restore,
    Terminal,
    Properties,
    Compress,
    Extract,
    AddLauncher,
    SelectAll,
    ClearSelection,
    InvertSelection,
    Open,
    Edit,
    SelectFilename,
    ConfirmPicker,
    ReturnPaths(Vec<PathBuf>),
    InvalidSelection(Text),
}
