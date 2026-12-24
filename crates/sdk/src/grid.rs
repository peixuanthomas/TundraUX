//! Stable entry IDs and requests shared by icon grids and their list view.
use crate::{Template, Text, help::Key, msg};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LauncherViewMode {
    #[default]
    LargeIcons,
    Details,
}

impl LauncherViewMode {
    pub fn from_preference(value: Option<&str>) -> Self {
        if value == Some("details") {
            Self::Details
        } else {
            Self::LargeIcons
        }
    }

    pub fn preference(self) -> &'static str {
        match self {
            Self::LargeIcons => "large_icons",
            Self::Details => "details",
        }
    }
}

pub const LAUNCHER_ICON_WIDTH: usize = 5;
pub const LAUNCHER_ICON_HEIGHT: usize = 2;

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
    pub kind: TargetKind,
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
    pub can_run_scripts: bool,
    pub sort: Option<Sort>,
    pub form: Option<FormKind>,
    pub view_mode: LauncherViewMode,
    pub account_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub column: usize,
    pub descending: bool,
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

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    NativeBinary,
    Installer,
    Script,
    Shortcut,
    ApplicationBundle,
    Command,
    #[default]
    Unknown,
}

/// The service looks up and checks the target before asking how to open it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchTarget {
    pub kind: TargetKind,
    pub confirmed: bool,
    pub embedded: bool,
    pub separate_shell: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchPlan {
    Unavailable,
    Confirm,
    System,
    Embedded,
    Command { separate_shell: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub command: String,
    pub icon: String,
    pub wait_for_enter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit<C = String> {
    Name(String),
    Command(C),
    Icon(String),
    IconPath(String),
    WaitForEnter(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub neighbor: String,
    pub after: bool,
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
    Context(Option<String>),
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
        target: Placement,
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
    ToggleView,
    ResolveLaunch(LaunchTarget),
    LaunchDenied,
    LaunchPrompt {
        path: std::path::PathBuf,
        kind: Option<TargetKind>,
        new_session: bool,
    },
    RemovePrompt(String),
    Additions(Vec<Option<String>>),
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
    Menu(Menu),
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
        change: Edit<Command>,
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
    Notice(Text),
    ViewMode(LauncherViewMode),
    LaunchPlan(LaunchPlan),
    Prompt(Prompt),
    Return,
    PowerMenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub title: Text,
    pub message: Text,
    pub action: Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub toolbar: Vec<(Action, bool)>,
    pub editable: bool,
    pub command_enabled: bool,
    pub new_session: bool,
    pub move_item: Option<bool>,
    pub add_to_home: Option<bool>,
    pub wait_for_enter: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub wait_for_enter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Labels {
    Shortcuts(ShortcutLabels),
    Catalog(CatalogLabels),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutLabels {
    pub summary: String,
    pub organize: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogLabels {
    pub actions: Vec<(Action, ActionLabel)>,
    pub search: String,
    pub no_matches: String,
    pub empty: String,
    pub empty_action: String,
    pub view_mode: String,
    pub count: String,
    pub columns: [String; 4],
    pub status: [String; 6],
    pub edit: EntryLabels,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionLabel {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryLabels {
    pub add_to_home: String,
    pub name: String,
    pub command: String,
    pub icon: String,
    pub ico: String,
    pub ico_path: String,
    pub keep_screen: String,
    pub command_help: String,
    pub icon_help: String,
    pub ico_help: String,
}

pub struct Page<'a> {
    pub id: &'static str,
    pub title: Text,
    pub items: &'a [Entry],
    pub shortcuts: &'a [String],
    pub label_source: fn(&Page<'_>) -> Labels,
    pub account_name: Option<&'a str>,
    pub view_mode: LauncherViewMode,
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
    pub fn labels(&self) -> Labels {
        (self.label_source)(self)
    }

    pub fn item(&self, id: &str) -> Option<&Entry> {
        self.items.iter().find(|entry| entry.id == id)
    }

    pub fn selected_index(&self) -> Option<usize> {
        let selected = self.selected?;
        self.items.iter().position(|item| item.id == selected)
    }

    pub fn moved(&self, id: &str, target: &Placement) -> Option<Vec<String>> {
        if !self.reorderable {
            return None;
        }
        let source = self.items.iter().position(|entry| entry.id == id)?;
        let neighbor = self
            .items
            .iter()
            .position(|entry| entry.id == target.neighbor)?;
        let boundary = neighbor + usize::from(target.after);
        let destination = boundary - usize::from(source < boundary);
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

/// The owning grid declares initial IDs and the shortcut that must remain available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutDefaults {
    pub initial: &'static [&'static str],
    pub required: &'static str,
}

impl ShortcutDefaults {
    pub fn resolve(self, saved: Option<Vec<String>>) -> Vec<String> {
        let mut keys =
            saved.unwrap_or_else(|| self.initial.iter().map(|&id| id.to_owned()).collect());
        if !keys.iter().any(|key| key == self.required) {
            keys.push(self.required.into());
        }
        shortcuts(keys)
    }
}

pub fn shortcuts(mut keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.retain(|key| seen.insert(key.clone()));
    keys
}

pub fn change_shortcut(current: &[String], key: String, show: bool) -> Option<Effect> {
    if current.contains(&key) == show {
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

/// Compare counts, percentages and sizes by value, other cells alphabetically.
/// Do not extract digits from names or version strings and mistake them for sizes.
pub fn compare_table_cells(left: &str, right: &str) -> Ordering {
    match (cell_number(left), cell_number(right)) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.to_lowercase().cmp(&right.to_lowercase()),
    }
}

fn cell_number(value: &str) -> Option<f64> {
    let value = value.trim().trim_end_matches("/s");
    let value = value.split_once(" / ").map_or(value, |(used, _)| used);
    let end = value
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-' | '+'))
        .unwrap_or(value.len());
    let number = value[..end].parse::<f64>().ok()?;
    let multiplier = match value[end..].trim().to_ascii_lowercase().as_str() {
        "" | "%" | "b" | "bytes" | "°c" | "c" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1024.0_f64.powi(2),
        "gib" => 1024.0_f64.powi(3),
        "tib" => 1024.0_f64.powi(4),
        "ms" => 0.001,
        "s" => 1.0,
        "min" => 60.0,
        "h" => 3600.0,
        _ => return None,
    };
    (number.is_finite()).then_some(number * multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_grid_restores_only_its_own_required_shortcut() {
        let defaults = ShortcutDefaults {
            initial: &["projects", "tools"],
            required: "tools",
        };
        assert_eq!(defaults.resolve(None), ["projects", "tools"]);
        assert_eq!(
            defaults.resolve(Some(vec!["notes".into(), "notes".into()])),
            ["notes", "tools"]
        );
        assert_eq!(defaults.resolve(Some(Vec::new())), ["tools"]);
    }
}
