//! Data and commands for system administration lists. Native targets stay with the service.
mod wizard_draft;
pub use wizard_draft::{
    DraftEffect, DraftEvent, DraftPage, DraftPathKind, WizardDraft, WizardDraftTemplate,
};

use crate::help::Key;
use crate::{
    App, Close, Command, Instance, Launch, ListDetail, Record, Role, Selection, Shortcut, Template,
    Text,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

/// Field/action IDs stay stable; labels may use the caller's language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FieldControl {
    #[default]
    Text,
    Checkbox,
    Permissions,
    SearchableChoice,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ManagementField {
    pub id: String,
    pub label: String,
    pub value: String,
    pub secret: bool,
    pub required: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub choices: Vec<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub control: FieldControl,
}

pub struct ManagementTemplate;
pub type Application = Instance<ManagementTemplate>;

impl Template for ManagementTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

/// A service publishes only presentation data and opaque row IDs. Native arguments, secret
/// values and authorization handles remain inside the service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Records {
    pub columns: Vec<String>,
    pub rows: Vec<Record>,
    pub details: Vec<(String, String)>,
    pub actions: std::collections::BTreeMap<String, Vec<Command>>,
    pub global: Vec<Command>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub records: Option<Arc<Records>>,
    pub selection: Selection,
    pub anchor: Option<String>,
    pub filter: String,
    pub scope: String,
    pub expert_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Wizard(WizardEvent),
    Scope(String),
    Filter(String),
    /// Values use stable option IDs. Invalid calendar input is reported separately.
    ApplyFilter {
        action: String,
        values: Values,
        invalid_date: bool,
    },
    ToggleExpert,
    ToggleSelection,
    Select {
        id: String,
        previous: Option<String>,
        toggle: bool,
    },
    Range {
        id: String,
        anchor: String,
        records: Vec<String>,
        additive: bool,
    },
    Context(String),
    Focus(Option<String>),
    Loaded {
        records: Arc<Records>,
        fallback: usize,
    },
    Output {
        offset: u64,
        end: u64,
        total: u64,
    },
    CloseOutput,
    /// The host has checked the current capability and collected any required inputs.
    Submit(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Refresh,
    Execute,
    Unavailable,
    ChangeView(Option<String>),
    InspectScope(String),
    Dependencies,
    PrepareDraft,
    EditConfiguration,
    LocateFile,
    OpenDirectory,
    OpenService,
    OpenLogs,
    SortScan,
    ReadOutput(u64),
    ReturnToTask,
    CancelTask,
    PreviewTaskCleanup,
    CleanTask,
    UpdateQuery(QueryChange),
    ResumeQuery,
    InvalidFilter(Text),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordKey {
    #[default]
    Id,
    /// A refreshed numeric ID may refer to a new resource.
    Identity,
    Field(&'static str),
}

/// Shortcuts supplied by the list template, shared by keyboard input and help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListCommand {
    Details,
    Search,
    Refresh,
    Expert,
    Recover,
    CancelOperation,
    CurrentTask,
    ClearInput,
    ApplySearch,
    SortColumn,
    ReverseSort,
    PreviousPage,
    NextPage,
}

impl ListCommand {
    pub fn shortcuts(self) -> &'static [Key] {
        use Key::Simple;
        use Shortcut::{Function, Letter};
        match self {
            Self::Details => &[Simple(Function(4))],
            Self::Search => &[Simple(Letter('/')), Simple(Letter('s'))],
            Self::Refresh => &[Simple(Letter('r')), Simple(Function(5))],
            Self::Expert => &[Simple(Function(3))],
            Self::Recover => &[Simple(Function(9))],
            Self::CancelOperation => &[Simple(Function(10))],
            Self::CurrentTask => &[Key::Ctrl('t')],
            Self::ClearInput => &[Key::Ctrl('u')],
            Self::ApplySearch => &[Key::CtrlEnter],
            Self::SortColumn => &[Key::CtrlFunction(6)],
            Self::ReverseSort => &[Key::CtrlShiftFunction(6)],
            Self::PreviousPage => &[Key::AltLeft],
            Self::NextPage => &[Key::AltRight],
        }
    }

    pub fn from_key(key: Key) -> Option<Self> {
        [
            Self::Details,
            Self::Search,
            Self::Refresh,
            Self::Expert,
            Self::Recover,
            Self::CancelOperation,
            Self::CurrentTask,
            Self::ClearInput,
            Self::ApplySearch,
            Self::SortColumn,
            Self::ReverseSort,
            Self::PreviousPage,
            Self::NextPage,
        ]
        .into_iter()
        .find(|command| command.shortcuts().contains(&key))
    }

    pub fn keys(self) -> String {
        self.shortcuts()
            .iter()
            .copied()
            .map(Key::label)
            .collect::<Vec<_>>()
            .join(if self == Self::Search { ", " } else { " / " })
    }

    fn action(id: &str) -> Option<Self> {
        Some(match id {
            "query_details" => Self::Details,
            "query_refresh" => Self::Refresh,
            "expert_mode" => Self::Expert,
            "recover" => Self::Recover,
            "cancel_operation" => Self::CancelOperation,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: Option<char>,
    pub batch: bool,
    pub view: bool,
    pub view_options: &'static [&'static str],
    pub local: bool,
    pub service_label: bool,
    pub confirmation: Option<&'static str>,
    pub configuration: Option<ConfigurationRoute>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigurationRoute {
    pub scope: &'static str,
    pub requires_target: bool,
}

impl Action {
    pub const fn new(id: &'static str, label: &'static str) -> Self {
        Self {
            id,
            label,
            shortcut: None,
            batch: false,
            view: false,
            view_options: &[],
            local: false,
            service_label: false,
            confirmation: None,
            configuration: None,
        }
    }

    pub const fn key(mut self, key: char) -> Self {
        self.shortcut = Some(key);
        self
    }

    pub const fn view(mut self) -> Self {
        self.view = true;
        self
    }

    /// An App can restrict which form values become options for the next list query.
    pub const fn change_view(mut self, options: &'static [&'static str]) -> Self {
        self.view = true;
        self.view_options = options;
        self
    }

    /// Preserve a label that distinguishes two targets of the same action.
    pub const fn service_label(mut self) -> Self {
        self.service_label = true;
        self
    }

    pub const fn local(mut self) -> Self {
        self.local = true;
        self
    }

    pub const fn confirm(mut self, message: &'static str) -> Self {
        self.confirmation = Some(message);
        self
    }

    pub const fn configuration(mut self, scope: &'static str, requires_target: bool) -> Self {
        self.configuration = Some(ConfigurationRoute {
            scope,
            requires_target,
        });
        self
    }

    pub const fn batch(mut self) -> Self {
        self.batch = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Available<'a> {
    pub id: &'a str,
    pub primary: bool,
    pub enabled: bool,
}

pub type Values = BTreeMap<String, String>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryChange {
    pub scope: Option<&'static str>,
    pub remove: &'static [&'static str],
    pub set: Values,
    /// Continuation token copied from the service action, never from editable text.
    pub continuation: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterInput {
    Choice(&'static str),
    StartOfDay,
    EndOfDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterForm {
    pub action: &'static str,
    /// Field ID, service query option and initial value or local calendar boundary.
    pub fields: &'static [(&'static str, &'static str, FilterInput)],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DetailsMode {
    #[default]
    Service,
    MergeRow,
    Inline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WizardDefaults {
    pub action: &'static str,
    /// Native list attributes and their destination choice fields.
    pub lists: &'static [Label],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WizardEvent {
    Begin {
        action: String,
        native: Option<(String, Record)>,
        values: Values,
        choices: BTreeMap<String, Vec<String>>,
        today: [String; 3],
    },
    Next(Values),
    Back(Values),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Control {
    #[default]
    Text,
    Choice,
    Check,
    File {
        directory: &'static str,
        invalid: &'static str,
        unrepresentable: &'static str,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    pub id: String,
    pub label: &'static str,
    pub control: Control,
    pub required: bool,
    pub value: String,
    pub choices: Vec<String>,
}

/// The host supplies the calendar and file picker. The app decides what to ask and what to review.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wizard {
    pub action: String,
    pub stage: &'static str,
    pub title: &'static str,
    pub help: Option<&'static str>,
    pub submit: &'static str,
    pub working: &'static str,
    pub back: Option<&'static str>,
    pub preview: bool,
    pub review: bool,
    pub fields: Vec<Field>,
    pub values: Values,
    pub choices: BTreeMap<String, Vec<String>>,
    pub today: [String; 3],
}

impl Wizard {
    pub fn get(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskHistory {
    pub output_action: &'static str,
    pub output_limit: usize,
    pub output_range: &'static str,
    pub cleanup_confirmation: &'static str,
    pub size_label: &'static str,
    pub page_closed: &'static str,
    pub aliases: &'static [(&'static str, Option<&'static str>)],
}

impl TaskHistory {
    pub fn source(self, origin: &str) -> Option<&str> {
        self.aliases
            .iter()
            .find(|(id, _)| *id == origin)
            .map_or(Some(origin), |(_, id)| *id)
    }
}

/// The history page plans refreshes without access to native rows or files.
#[derive(Clone, Copy)]
pub struct HistoryRules {
    pub total_size: fn(&[u64]) -> String,
    pub refresh: fn(bool, &[&str], &[&str], &[Option<&str>]) -> HistoryRefresh,
}

pub struct HistoryRefresh {
    pub read_local: bool,
    pub cached: Option<CachedHistory>,
}

pub struct CachedHistory {
    pub usage: Vec<usize>,
    pub rows: Vec<usize>,
    pub notice: Option<Text>,
}

pub type Label = (&'static str, &'static str);
pub type OptionLabel = (&'static str, &'static str, &'static str, &'static str);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColumnKind {
    Name,
    Identifier,
    Percentage,
    ByteSize,
}

/// A template binds these IDs to the current service snapshot. Only advertised actions run.
pub struct Page<'a> {
    pub id: &'static str,
    pub title: Option<Text>,
    pub state: &'a State,
    pub actions: &'static [Action],
    pub fields: &'static [Label],
    pub columns: &'static [Label],
    pub column_kinds: &'static [(&'static str, ColumnKind)],
    pub options: &'static [OptionLabel],
    pub detail_values: &'static [Label],
    pub primary: &'static [&'static str],
    pub details: &'static [&'static str],
    pub disabled: Vec<(&'static str, Text)>,
    pub record_key: RecordKey,
    pub target_label: Option<fn(&str, &[String]) -> Text>,
    pub refresh_interval: Option<Duration>,
    pub query_on_selection: bool,
    pub paged_sort: bool,
    pub query_defaults: &'static [Label],
    pub filter_form: Option<FilterForm>,
    pub details_mode: DetailsMode,
    pub task_history: Option<TaskHistory>,
    pub history_rules: Option<HistoryRules>,
    pub menu_only: bool,
    pub output_visible: bool,
    pub empty: Option<Text>,
    pub wizard: &'static [&'static str],
    pub wizard_defaults: Option<WizardDefaults>,
    pub wizard_draft: Option<fn(Wizard) -> WizardDraft>,
    pub step: Option<&'a Wizard>,
    pub advanced_form: Option<&'static str>,
    pub preferred_pair: Option<(&'static str, &'static str)>,
    pub enabled_pair: Option<(&'static str, &'static str)>,
}

impl<'a> Page<'a> {
    pub fn new(id: &'static str, title: impl Into<Text>, state: &'a State) -> Self {
        Self {
            id,
            title: Some(title.into()),
            state,
            actions: &[],
            fields: &[],
            columns: &[],
            column_kinds: &[],
            options: &[],
            detail_values: &[],
            primary: &[],
            details: &[],
            disabled: Vec::new(),
            record_key: RecordKey::Id,
            target_label: None,
            refresh_interval: None,
            query_on_selection: false,
            paged_sort: false,
            query_defaults: &[],
            filter_form: None,
            details_mode: DetailsMode::Service,
            task_history: None,
            history_rules: None,
            menu_only: false,
            output_visible: false,
            empty: None,
            wizard: &[],
            wizard_defaults: None,
            wizard_draft: None,
            step: None,
            advanced_form: None,
            preferred_pair: None,
            enabled_pair: None,
        }
    }

    pub fn option(&self, action: &str, field: &str, value: &str) -> Option<&'static str> {
        self.options
            .iter()
            .find_map(|&(a, f, v, key)| ((a, f, v) == (action, field, value)).then_some(key))
    }

    pub fn action(&self, id: &str) -> Option<&'static Action> {
        self.actions.iter().find(|action| action.id == id)
    }

    pub fn configuration_scope(&self, action: &str, has_target: bool) -> Option<&'static str> {
        let route = self.action(action)?.configuration?;
        (route.requires_target == has_target).then_some(route.scope)
    }

    pub fn shortcut(&self, id: &str) -> Option<Shortcut> {
        self.action(id)
            .and_then(|action| action.shortcut)
            .map(Shortcut::Letter)
            .or_else(|| match ListCommand::action(id)?.shortcuts().first()? {
                Key::Simple(key) => Some(*key),
                _ => None,
            })
    }

    pub fn matches_shortcut(&self, id: &str, key: Shortcut) -> bool {
        if let Some(command) = ListCommand::action(id) {
            return command.shortcuts().contains(&Key::Simple(key));
        }
        self.shortcut(id) == Some(key)
    }

    pub fn label_key(&self, id: &str) -> Option<&'static str> {
        self.action(id)
            .filter(|action| !action.service_label)
            .map(|action| action.label)
    }

    pub fn accepts(&self, id: &str) -> bool {
        self.actions.is_empty() || id == "recover" || self.action(id).is_some()
    }

    /// Returns the primary commands, respecting the current service and selection.
    pub fn primary_indices(&self, available: &[Available<'_>]) -> Vec<usize> {
        let mut indices = self
            .primary
            .iter()
            .filter_map(|id| available.iter().position(|action| action.id == *id))
            .collect::<Vec<_>>();
        if indices.is_empty() && self.details.is_empty() && !self.menu_only {
            indices.extend(
                available
                    .iter()
                    .enumerate()
                    .filter_map(|(index, action)| action.primary.then_some(index)),
            );
        }
        if let Some((a, b)) = self.preferred_pair
            && self
                .state
                .selection
                .batch
                .as_ref()
                .is_none_or(|batch| batch.len() <= 1)
            && indices
                .iter()
                .any(|&i| [a, b].contains(&available[i].id) && available[i].primary)
        {
            indices.retain(|&i| ![a, b].contains(&available[i].id) || available[i].primary);
        }
        if let Some((a, b)) = self.enabled_pair
            && let Some(&toggle) = indices
                .iter()
                .find(|&&i| [a, b].contains(&available[i].id) && available[i].enabled)
        {
            indices.retain(|&i| ![a, b].contains(&available[i].id) || i == toggle);
        }
        indices
    }

    pub fn view_action(&self, id: &str) -> bool {
        self.action(id).is_some_and(|action| action.view)
    }

    pub fn view_options(&self, id: &str) -> &'static [&'static str] {
        self.action(id).map_or(&[], |action| action.view_options)
    }

    pub fn view_request(&self, event: &Event) -> Option<Effect> {
        if self.unavailable(event) {
            return Some(Effect::Unavailable);
        }
        match event {
            Event::Submit(id) if !self.view_options(id).is_empty() => {
                Some(Effect::ChangeView(None))
            }
            _ => None,
        }
    }

    /// The same commands and records can be consumed by any list renderer.
    pub fn list(&self) -> ListDetail<'_> {
        let state = self.state;
        let mut list = ListDetail {
            id: self.id,
            active: &state.scope,
            filter: &state.filter,
            selection: state.selection.clone(),
            empty: self.empty.clone(),
            multi: self.multi(),
            ..ListDetail::default()
        };
        let Some(records) = state.records.as_deref() else {
            return list;
        };
        list.columns = &records.columns;
        list.rows = &records.rows;
        let selected = &state.selection;
        let targets = match selected.batch.as_ref() {
            Some(batch) => batch.iter().collect::<Vec<_>>(),
            None => selected.current.iter().collect(),
        };
        for target in &targets {
            for command in records.actions.get(*target).into_iter().flatten() {
                if targets.len() > 1 && !self.action(&command.id).is_some_and(|a| a.batch) {
                    continue;
                }
                if targets.len() > 1 && list.actions.iter().any(|action| action.id == command.id) {
                    continue;
                }
                let mut command = command.clone();
                if targets.len() > 1 {
                    for target in &targets {
                        let candidate = records
                            .actions
                            .get(*target)
                            .and_then(|items| items.iter().find(|item| item.id == command.id));
                        if let Some(candidate) = candidate {
                            if candidate.role == Role::Danger {
                                command.role = Role::Danger;
                            }
                            if candidate.disabled.is_some() {
                                command.disabled = candidate.disabled.clone();
                            }
                        } else {
                            command.disabled =
                                Some(crate::msg!("management-selection-unavailable").into());
                        }
                    }
                }
                list.actions.push(command);
            }
        }
        list.actions.extend(records.global.iter().cloned());
        list.actions.retain(|command| self.accepts(&command.id));
        for action in self.actions.iter().filter(|a| a.local) {
            if !list.actions.iter().any(|item| item.id == action.id) {
                list.actions
                    .push(Command::new(action.id, crate::msg!(action.label)));
            }
        }
        for command in &mut list.actions {
            if let Some(key) = self.label_key(&command.id) {
                command.label = crate::msg!(key).into();
            }
            command.shortcut = self.shortcut(&command.id);
            if let Some((_, reason)) = self.disabled.iter().find(|(id, _)| *id == command.id) {
                command.disabled = Some(reason.clone());
            }
        }
        let available = list
            .actions
            .iter()
            .map(|command| Available {
                id: &command.id,
                primary: command.role == Role::Primary,
                enabled: command.disabled.is_none(),
            })
            .collect::<Vec<_>>();
        let primary = self.primary_indices(&available);
        for (i, action) in list.actions.iter_mut().enumerate() {
            if action.role != Role::Danger {
                action.role = if primary.contains(&i) {
                    Role::Primary
                } else {
                    Role::Normal
                };
            }
        }
        list
    }

    /// A refreshed result can revoke a capability while a form is open.
    pub fn unavailable(&self, event: &Event) -> bool {
        let id = match event {
            Event::Submit(id) => id,
            Event::ApplyFilter { action, .. } => {
                if self.filter_form.is_none_or(|form| form.action != action) {
                    return true;
                }
                action
            }
            _ => return false,
        };
        if self.disabled.iter().any(|(item, _)| *item == id) {
            return true;
        }
        if id == "cancel_operation"
            || !self.view_options(id).is_empty()
            || self
                .task_history
                .is_some_and(|history| history.cleanup_confirmation == id)
            || self.state.records.is_none()
            || self.action(id).is_some_and(|action| action.local)
        {
            return false;
        }
        !self
            .list()
            .actions
            .iter()
            .any(|command| command.id == *id && command.disabled.is_none())
    }

    pub fn multi(&self) -> bool {
        self.actions.iter().any(|action| action.batch)
    }
}

impl State {
    pub fn update(&mut self, event: Event) -> Vec<Effect> {
        let selection = &mut self.selection;
        match event {
            Event::Scope(scope) => {
                self.scope = scope;
                self.anchor = None;
                *selection = Selection::default();
            }
            Event::Filter(filter) => {
                self.filter = filter;
                self.anchor = None;
                selection.batch = selection.mode.then(BTreeSet::new);
            }
            Event::ToggleExpert => self.expert_open = !self.expert_open,
            Event::ToggleSelection => {
                self.anchor = None;
                selection.mode = !selection.mode;
                selection.batch = selection.mode.then(BTreeSet::new);
            }
            Event::Select {
                id,
                previous,
                toggle,
            } => {
                self.anchor = Some(id.clone());
                selection.choose(id, previous, toggle);
            }
            Event::Range {
                id,
                anchor,
                records,
                additive,
            } => {
                self.anchor = Some(anchor);
                selection.choose_range(id, records, additive);
            }
            Event::Context(id) => {
                if !selection
                    .batch
                    .as_ref()
                    .map_or(selection.current.as_ref() == Some(&id), |s| s.contains(&id))
                {
                    selection.batch = selection.mode.then(|| BTreeSet::from([id.clone()]));
                    self.anchor = Some(id.clone());
                }
                selection.current = Some(id);
            }
            Event::Focus(id) => selection.current = id,
            Event::Loaded { records, fallback } => {
                if !selection
                    .current
                    .as_ref()
                    .is_some_and(|selected| records.rows.iter().any(|row| row.id == *selected))
                {
                    let index = fallback.min(records.rows.len().saturating_sub(1));
                    selection.current = records.rows.get(index).map(|row| row.id.clone());
                }
                if let Some(batch) = &mut selection.batch {
                    *batch = records
                        .rows
                        .iter()
                        .filter(|row| batch.contains(&row.id))
                        .map(|row| row.id.clone())
                        .collect();
                }
                if self
                    .anchor
                    .as_ref()
                    .is_some_and(|anchor| !records.rows.iter().any(|row| row.id == *anchor))
                {
                    self.anchor = None;
                }
                self.records = Some(records);
            }
            Event::Submit(_) => return vec![Effect::Execute],
            Event::ApplyFilter { .. } => return vec![Effect::Unavailable],
            Event::Wizard(_) | Event::Output { .. } | Event::CloseOutput => {}
        }
        Vec::new()
    }
}

// Internal forms such as file permissions have no independent catalog entry.
impl Default for Application {
    fn default() -> Self {
        Self::new(State::default())
    }
}

impl App<ManagementTemplate> for State {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }
    fn update(&mut self, event: Event) -> Vec<Effect> {
        State::update(self, event)
    }
    fn page(&self) -> Page<'_> {
        Page {
            title: None,
            ..Page::new("", "", self)
        }
    }
    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}
