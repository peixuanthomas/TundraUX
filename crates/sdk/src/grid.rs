//! Stable entry IDs and requests shared by icon grids and their list view.
use crate::{Template, Text, help::Key, msg};

pub struct GridTemplate;

impl Template for GridTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Ready,
    Checking,
    Changed,
    Missing,
    NeedsApproval,
    Unsupported,
}

impl Status {
    pub fn localized_label(self) -> Text {
        match self {
            Self::Ready => msg!("launcher-service-ready"),
            Self::Checking => msg!("launcher-service-checking"),
            Self::Changed => msg!("launcher-service-changed"),
            Self::Missing => msg!("launcher-service-missing"),
            Self::NeedsApproval => msg!("launcher-service-needs-approval"),
            Self::Unsupported => msg!("launcher-service-unsupported"),
        }
        .into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Add,
    Remove,
    Refresh,
    ToggleView,
    Organize,
    RunSettings,
}

impl Action {
    pub fn keys(self) -> &'static [Key] {
        match self {
            Self::Open => &[Key::Enter],
            Self::Add => &[Key::Insert],
            Self::Remove => &[Key::Delete],
            Self::Refresh => const { &[Key::letter('r'), Key::function(5)] },
            Self::ToggleView => const { &[Key::letter('v')] },
            Self::Organize => const { &[Key::function(2)] },
            Self::RunSettings => const { &[Key::function(4)] },
        }
    }

    pub fn shortcut(self) -> String {
        self.keys()
            .iter()
            .map(|key| key.label())
            .collect::<Vec<_>>()
            .join("/")
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub location: Option<std::path::PathBuf>,
    pub category: String,
    pub builtin: bool,
    pub status: Status,
    pub custom_icon: Option<String>,
    pub icon_path: Option<String>,
    pub terminal: bool,
    pub wait_for_enter: Option<bool>,
    pub actions: Actions,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Actions {
    pub open: bool,
    pub duplicate: bool,
    pub remove: bool,
    pub configure: bool,
    pub move_item: bool,
    pub pin: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub order: Vec<String>,
    pub query: String,
    pub selected: Option<String>,
    pub can_manage: bool,
    pub can_execute: bool,
    pub sorted: bool,
    pub form: Option<FormKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    Command,
    RunSettings { embedded: bool },
}

pub struct Form {
    pub title: Text,
    pub help: Text,
    pub fields: Vec<(&'static str, Text)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    FinishOrganizing,
    ClearQuery,
    Return,
    PowerMenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Name(String),
    Command(String),
    Icon(String),
    IconPath(String),
    WaitForEnter(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Preferences {
        order: Vec<String>,
        shortcuts: Option<Vec<String>>,
    },
    Catalog(Catalog),
    OrderSaved(Vec<String>),
    ShortcutsSaved(Vec<String>),
    Select(String),
    Locate {
        path: std::path::PathBuf,
        case_insensitive: bool,
    },
    Prefill {
        name: String,
        command: String,
    },
    RunSettings {
        id: String,
        embedded: bool,
        arguments: Option<Vec<String>>,
        directory: String,
    },
    Filter(String),
    Organize(bool),
    Open {
        id: String,
        new_session: bool,
    },
    Pin {
        id: String,
        show: bool,
    },
    Move {
        id: String,
        destination: usize,
    },
    Edit {
        id: String,
        change: Edit,
    },
    Add {
        name: String,
        command: String,
        wait_for_enter: bool,
    },
    Remove(String),
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Open {
        id: String,
        new_session: bool,
    },
    SaveOrder(Vec<String>),
    SaveShortcuts(Vec<String>),
    Form {
        name: String,
        command: String,
    },
    SetTerminal {
        id: String,
        settings: Option<Terminal>,
    },
    Edit {
        id: String,
        change: Edit,
    },
    Add {
        name: String,
        command: String,
        wait_for_enter: bool,
    },
    ConfirmRemove {
        id: String,
        name: String,
    },
    Invalid(Text),
    Return,
    PowerMenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub wait_for_enter: bool,
}

pub struct Page<'a> {
    pub id: &'static str,
    pub title: Text,
    pub items: &'a [Entry],
    pub toolbar: Vec<(Action, bool)>,
    pub form: Option<Form>,
    pub back: Back,
    pub can_manage: bool,
    pub selected: Option<&'a str>,
    pub query: &'a str,
    pub organizing: bool,
    pub reorderable: bool,
    pub remove: Text,
}

impl Page<'_> {
    pub fn item(&self, id: &str) -> Option<&Entry> {
        self.items.iter().find(|entry| entry.id == id)
    }

    pub fn moved(&self, id: &str, destination: usize) -> Option<Vec<String>> {
        if !self.reorderable || destination >= self.items.len() {
            return None;
        }
        let source = self.items.iter().position(|entry| entry.id == id)?;
        if source == destination {
            return None;
        }
        let mut ids: Vec<_> = self.items.iter().map(|entry| entry.id.clone()).collect();
        let moved = ids.remove(source);
        ids.insert(destination, moved);
        Some(ids)
    }
}

/// Shortcut IDs are shared between the desktop, the launcher and stored user preferences.
pub fn shortcut_key(id: &str) -> String {
    match id.strip_prefix("builtin.") {
        Some("system-status") => "system_status".into(),
        Some(key) => key.into(),
        None => format!("launcher.{id}"),
    }
}

pub fn shortcuts(saved: Option<Vec<String>>) -> Vec<String> {
    let mut keys = saved.unwrap_or_else(|| {
        ["explorer", "launcher", "browser", "settings", "packages"]
            .map(str::to_owned)
            .into()
    });
    if !keys.iter().any(|key| key == "launcher") {
        keys.push("launcher".into());
    }
    let mut seen = std::collections::HashSet::new();
    keys.retain(|key| seen.insert(key.clone()));
    keys
}

pub fn change_shortcut(current: &[String], key: String, show: bool) -> Option<Effect> {
    if key == "launcher" || current.contains(&key) == show {
        return None;
    }
    let mut next = current.to_vec();
    if show {
        next.push(key);
    } else {
        next.retain(|existing| existing != &key);
    }
    Some(Effect::SaveShortcuts(next))
}
