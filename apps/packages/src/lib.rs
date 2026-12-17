#![doc = include_str!("../README.md")]

mod configuration;
mod launcher;
pub use configuration::configuration;
mod records;

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: concat!(
        include_str!("../locales/en-US/catalog.ftl"),
        "\n",
        include_str!("../locales/en-US/packages.ftl")
    ),
    chinese: concat!(
        include_str!("../locales/zh-CN/catalog.ftl"),
        "\n",
        include_str!("../locales/zh-CN/packages.ftl")
    ),
};

use launcher::{LaunchTarget, Launcher};
use std::collections::{BTreeMap, BTreeSet};
use tundra_sdk::{
    App, Capability, Close, Command, Effect, Event, Launch, ListDetail, Notification, PackageList,
    PackageOperation, PackageScope, Record, RequestId, Role, Selection, ServiceResult, Shortcut,
    SystemRequest, Text, msg,
};

use PackageOperation::*;
use PackageScope::*;

const CATEGORIES: [(PackageScope, &str, &str, u8); 3] = [
    (Installed, "installed", "app-packages-installed", 7),
    (Updates, "updates", "app-packages-updates", 8),
    (Search, "search", "app-packages-search", 6),
];

const MAINTENANCE: [(PackageScope, &str, &str); 3] = [
    (Sources, "sources", "app-packages-sources"),
    (Conflicts, "conflicts", "app-packages-conflicts"),
    (Status, "status", "app-packages-status"),
];

type Operation = (PackageOperation, &'static str, &'static str, Option<char>);
const OPERATIONS: [Operation; 14] = [
    (Remove, "remove", "app-packages-remove", Some('x')),
    (Upgrade, "upgrade", "app-packages-upgrade", Some('u')),
    (
        UpgradeAll,
        "upgrade-all",
        "app-packages-upgrade-all",
        Some('a'),
    ),
    (Install, "install", "app-packages-install", Some('i')),
    (
        RefreshSources,
        "refresh-sources",
        "app-packages-refresh-sources",
        Some('e'),
    ),
    (
        CheckDatabase,
        "check-database",
        "app-packages-check-database",
        None,
    ),
    (
        ConfigurePending,
        "configure-pending",
        "app-packages-configure-pending",
        None,
    ),
    (
        RepairDependencies,
        "repair-dependencies",
        "app-packages-repair-dependencies",
        None,
    ),
    (AddSource, "add-source", "app-packages-add-source", None),
    (EditSource, "edit-source", "app-packages-edit-source", None),
    (
        EnableSource,
        "enable-source",
        "app-packages-enable-source",
        None,
    ),
    (
        DisableSource,
        "disable-source",
        "app-packages-disable-source",
        None,
    ),
    (
        RemoveSource,
        "remove-source",
        "app-packages-remove-source",
        None,
    ),
    (
        CompareConfig,
        "compare-config",
        "app-packages-compare-config",
        None,
    ),
];

pub fn create() -> Box<dyn App> {
    Box::new(Packages {
        scope: Installed,
        filter: String::new(),
        list: PackageList::default(),
        row_indices: BTreeMap::new(),
        selection: Selection::default(),
        revision: 0,
        request_id: 0,
        pending_list: None,
        ready_list: None,
        pending_details: None,
        pending_write: None,
        progress: None,
        query_error: None,
        launcher: Launcher::default(),
    })
}

struct Packages {
    scope: PackageScope,
    filter: String,
    list: PackageList,
    row_indices: BTreeMap<String, usize>,
    selection: Selection,
    revision: u64,
    request_id: RequestId,
    pending_list: Option<RequestId>,
    ready_list: Option<RequestId>,
    pending_details: Option<(RequestId, String)>,
    pending_write: Option<(RequestId, Vec<LaunchTarget>)>,
    progress: Option<Text>,
    query_error: Option<Text>,
    launcher: Launcher,
}

impl Packages {
    fn next_request(&mut self) -> RequestId {
        self.request_id += 1;
        self.request_id
    }

    fn query(&mut self) -> Vec<Effect> {
        let id = self.next_request();
        let mut effects = Vec::new();
        if let Some(previous) = self.pending_list.replace(id) {
            effects.push(Effect::Cancel(previous));
        }
        if let Some((previous, _)) = self.pending_details.take() {
            effects.push(Effect::Cancel(previous));
        }
        self.ready_list = None;
        self.query_error = None;
        effects.push(Effect::Request(
            id,
            SystemRequest::List {
                scope: self.scope,
                filter: self.filter.clone(),
            },
        ));
        effects
    }

    fn change_query(&mut self) -> Vec<Effect> {
        self.list = PackageList {
            maintenance: std::mem::take(&mut self.list.maintenance),
            ..Default::default()
        };
        self.row_indices.clear();
        self.selection = Selection::default();
        self.revision += 1;
        let mut effects = self.launcher.dismiss();
        effects.extend(self.query());
        effects
    }

    fn select(&mut self, mut selection: Selection) -> Vec<Effect> {
        if matches!(self.scope, Sources | Conflicts | Status) {
            selection.batch = None;
            selection.mode = false;
        }
        if selection
            .current
            .as_deref()
            .is_none_or(|id| !self.row_indices.contains_key(id))
        {
            selection.current = self.list.rows.first().map(|row| row.id.clone());
        }
        if selection.mode {
            selection.batch.get_or_insert_with(BTreeSet::new);
        }
        if let Some(batch) = &mut selection.batch {
            batch.retain(|id| self.row_indices.contains_key(id));
        }
        let cancel = self.selection.current != selection.current;
        self.selection = selection;
        if cancel && let Some((id, _)) = self.pending_details.take() {
            return vec![Effect::Cancel(id)];
        }
        Vec::new()
    }

    fn details(&mut self, target: String) -> Vec<Effect> {
        if self.ready_list.is_none()
            || !self.row_indices.contains_key(&target)
            || matches!(self.scope, Sources | Conflicts | Status)
        {
            return Vec::new();
        }
        if self
            .pending_details
            .as_ref()
            .is_some_and(|(_, pending)| pending == &target)
        {
            return Vec::new();
        }
        let id = self.next_request();
        let previous = self.pending_details.replace((id, target.clone()));
        let mut effects: Vec<_> = previous
            .into_iter()
            .map(|(id, _)| Effect::Cancel(id))
            .collect();
        effects.push(Effect::Request(
            id,
            SystemRequest::Details {
                scope: self.scope,
                target,
            },
        ));
        effects
    }

    fn selected(&self) -> Vec<&str> {
        if let Some(batch) = &self.selection.batch {
            batch.iter().map(String::as_str).collect()
        } else {
            self.selection.current.as_deref().into_iter().collect()
        }
    }

    fn row(&self, id: &str) -> Option<&Record> {
        self.row_indices
            .get(id)
            .map(|index| &self.list.rows[*index])
    }

    fn is_installed(&self, id: &str) -> bool {
        self.list
            .installed
            .binary_search_by(|installed| installed.as_str().cmp(id))
            .is_ok()
    }

    fn operations(&self) -> impl Iterator<Item = Operation> {
        let ordinary = matches!(self.scope, Installed | Updates | Search);
        OPERATIONS
            .into_iter()
            .filter(move |(operation, ..)| match operation {
                Install => self.scope == Search,
                Remove => matches!(self.scope, Installed | Search),
                Upgrade => ordinary,
                UpgradeAll => self.scope == Updates,
                RefreshSources | CheckDatabase | ConfigurePending | RepairDependencies
                | AddSource => {
                    let supported = match operation {
                        RefreshSources => ordinary,
                        AddSource => self.scope == Sources,
                        _ => self.scope == Status,
                    };
                    supported
                        && self
                            .list
                            .global
                            .iter()
                            .any(|capability| capability.operation == *operation)
                }
                CompareConfig => self.scope == Conflicts,
                _ => {
                    self.scope == Sources
                        && self
                            .selection
                            .current
                            .as_deref()
                            .is_some_and(|id| self.row_action(id, *operation).is_some())
                }
            })
    }

    fn row_action(&self, target: &str, operation: PackageOperation) -> Option<&Capability> {
        self.list
            .actions
            .get(target)?
            .iter()
            .find(|action| action.operation == operation)
    }

    fn command(&self, (operation, id, label, key): Operation, selected: &[&str]) -> Command {
        let capabilities: Vec<_> = if operation.global() {
            self.list
                .global
                .iter()
                .filter(|action| action.operation == operation)
                .collect()
        } else {
            selected
                .iter()
                .filter_map(|target| self.row_action(target, operation))
                .collect()
        };
        let mut command = Command::new(id, msg!(label));
        command.shortcut = key.map(Shortcut::Letter);
        command.role = match operation {
            Remove | RemoveSource => Role::Danger,
            Install | Upgrade | UpgradeAll => Role::Primary,
            _ => Role::Normal,
        };
        if let Some(action) = capabilities.first() {
            command.label = action.label.clone();
        }
        if capabilities.iter().any(|action| action.dangerous) {
            command.role = Role::Danger;
        }
        command.disabled = if self.pending_write.is_some() {
            Some(msg!("app-packages-operation-running").into())
        } else if self.ready_list.is_none() {
            Some(msg!("app-packages-list-required").into())
        } else if operation == UpgradeAll && self.list.rows.is_empty() {
            Some(msg!("app-packages-no-updates").into())
        } else if operation == UpgradeAll && (self.selection.mode || self.selection.batch.is_some())
        {
            Some(msg!("app-packages-finish-selection").into())
        } else if operation == UpgradeAll && !self.filter.is_empty() {
            Some(msg!("app-packages-clear-filter").into())
        } else if !operation.global() && selected.is_empty() {
            Some(msg!("app-packages-select-package").into())
        } else if selected.len() > 1
            && !operation.global()
            && (capabilities.len() != selected.len()
                || capabilities.iter().any(|action| !action.batch))
        {
            Some(msg!("app-packages-batch-unavailable").into())
        } else if capabilities.is_empty() {
            Some(msg!("app-packages-operation-unavailable").into())
        } else {
            capabilities
                .into_iter()
                .find_map(|action| action.disabled.clone())
        };
        command
    }

    fn execute(&mut self, id: &str) -> Vec<Effect> {
        let Some(operation) = self
            .operations()
            .find(|(_, candidate, _, _)| *candidate == id)
        else {
            return Vec::new();
        };
        let Some(list) = self.ready_list else {
            return Vec::new();
        };
        let selected = self.selected();
        if self.command(operation, &selected).disabled.is_some() {
            return Vec::new();
        }
        let operation = operation.0;
        let install_targets = if operation == Install && self.launcher.allowed {
            selected
                .iter()
                .filter_map(|target| self.row(target))
                .map(LaunchTarget::from_record)
                .collect()
        } else {
            Vec::new()
        };
        let targets = if operation.global() {
            Vec::new()
        } else {
            selected.into_iter().map(str::to_owned).collect()
        };
        let request = self.next_request();
        self.launcher.recent.clear();
        self.pending_write = Some((request, install_targets));
        self.progress = Some(msg!("app-packages-operation-pending").into());
        vec![Effect::Request(
            request,
            SystemRequest::Execute {
                list,
                operation,
                targets,
            },
        )]
    }

    fn result(&mut self, id: RequestId, result: ServiceResult) -> Vec<Effect> {
        if self.pending_list == Some(id) {
            self.pending_list = None;
            return match result {
                ServiceResult::List(mut list) => {
                    records::populate(self.scope, &mut list);
                    if self.list.columns != list.columns || self.list.rows != list.rows {
                        self.revision += 1;
                    }
                    self.row_indices = list
                        .rows
                        .iter()
                        .enumerate()
                        .map(|(index, row)| (row.id.clone(), index))
                        .collect();
                    list.installed.sort_unstable();
                    self.list = list;
                    self.ready_list = Some(id);
                    self.select(self.selection.clone())
                }
                ServiceResult::Failed(reason)
                | ServiceResult::Denied(reason)
                | ServiceResult::Unknown(reason) => {
                    self.query_error = Some(reason.clone());
                    vec![Effect::Notify(Notification::Error(reason))]
                }
                _ => Vec::new(),
            };
        }
        if self
            .pending_details
            .as_ref()
            .is_some_and(|(pending, _)| *pending == id)
        {
            let (_, target) = self
                .pending_details
                .take()
                .expect("matching details request");
            return match result {
                ServiceResult::Details(mut details) if details.id == target => {
                    records::record(&mut details, &self.list.backend);
                    if let Some(index) = self.row_indices.get(&target) {
                        self.list.rows[*index].summary = details.summary;
                        self.list.rows[*index].details = details.details;
                    }
                    Vec::new()
                }
                ServiceResult::Failed(reason)
                | ServiceResult::Denied(reason)
                | ServiceResult::Unknown(reason) => {
                    vec![Effect::Notify(Notification::Error(reason))]
                }
                _ => Vec::new(),
            };
        }
        if self
            .pending_write
            .as_ref()
            .is_some_and(|(pending, _)| *pending == id)
        {
            if let ServiceResult::Progress(message) = result {
                self.progress = Some(message);
                return Vec::new();
            }
            let (_, targets) = self
                .pending_write
                .take()
                .expect("matching operation request");
            self.progress = None;
            return match result {
                ServiceResult::ConfigurationOpened => Vec::new(),
                ServiceResult::Completed(message) => {
                    self.launcher.recent = targets;
                    let mut effects = self.query();
                    effects.push(Effect::Notify(Notification::Success(message)));
                    effects
                }
                ServiceResult::Unknown(reason) => {
                    let mut effects = self.query();
                    effects.push(Effect::Notify(Notification::Error(reason)));
                    effects
                }
                ServiceResult::Cancelled => {
                    vec![Effect::Notify(Notification::Status(
                        msg!("app-packages-operation-cancelled").into(),
                    ))]
                }
                ServiceResult::Failed(reason) | ServiceResult::Denied(reason) => {
                    vec![Effect::Notify(Notification::Error(reason))]
                }
                _ => Vec::new(),
            };
        }
        self.launcher_result(id, result)
    }
}

impl App for Packages {
    fn start(&mut self, launch: Launch) -> Vec<Effect> {
        self.launcher.allowed = launch.can_add_to_launcher;
        self.query()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Command(id) => {
                let scope = CATEGORIES
                    .iter()
                    .find(|(_, key, ..)| *key == id)
                    .map(|(scope, ..)| *scope)
                    .or_else(|| {
                        MAINTENANCE
                            .iter()
                            .find(|(scope, key, _)| {
                                *key == id && self.list.maintenance.contains(scope)
                            })
                            .map(|(scope, ..)| *scope)
                    });
                if let Some(scope) = scope {
                    if self.scope == scope {
                        return Vec::new();
                    }
                    if matches!(scope, Sources | Conflicts | Status)
                        || matches!(self.scope, Sources | Conflicts | Status)
                    {
                        self.filter.clear();
                    }
                    self.scope = scope;
                    return self.change_query();
                }
                match id.as_str() {
                    "refresh" => self.query(),
                    "add-to-launcher" => self.add_to_launcher(false),
                    "add-recent-to-launcher" => self.add_to_launcher(true),
                    _ => self.execute(&id),
                }
            }
            Event::Filter(filter) => {
                let filter = filter.trim();
                if filter.len() > 512 || filter.chars().any(char::is_control) {
                    return vec![Effect::Notify(Notification::Error(
                        msg!("app-packages-invalid-filter").into(),
                    ))];
                }
                if filter == self.filter {
                    return Vec::new();
                }
                self.filter = filter.to_owned();
                self.change_query()
            }
            Event::Selection(selection) => self.select(selection),
            Event::Details(target) => self.details(target),
            Event::Choice(choice) => self.choose_launcher_item(choice),
            Event::LanguageChanged => {
                self.launcher.language_changed();
                self.query()
            }
            Event::Result(id, result) => self.result(id, result),
        }
    }

    fn page(&self) -> ListDetail<'_> {
        let categories = CATEGORIES
            .iter()
            .map(|(_, id, label, key)| {
                let mut command = Command::new(*id, msg!(*label));
                command.shortcut = Some(Shortcut::Function(*key));
                command
            })
            .chain(
                MAINTENANCE
                    .iter()
                    .filter(|(scope, ..)| self.list.maintenance.contains(scope))
                    .map(|(scope, id, label)| {
                        let mut command = Command::new(*id, msg!(*label));
                        if matches!(
                            (self.scope, *scope),
                            (Installed, Conflicts) | (Updates, Status) | (Search, Sources)
                        ) {
                            command.shortcut = Some(Shortcut::Function(3));
                        }
                        command
                    }),
            )
            .collect();
        let active = CATEGORIES
            .iter()
            .map(|(scope, id, ..)| (scope, id))
            .chain(MAINTENANCE.iter().map(|(scope, id, ..)| (scope, id)))
            .find(|(scope, _)| **scope == self.scope)
            .map(|(_, id)| *id)
            .expect("package category");
        let selected = self.selected();
        let mut actions: Vec<_> = self
            .operations()
            .map(|operation| self.command(operation, &selected))
            .collect();
        actions.extend(self.launcher_actions(&selected));
        let mut refresh = Command::new("refresh", msg!("app-packages-refresh"));
        refresh.shortcut = Some(Shortcut::Function(5));
        let empty = msg!(if !self.filter.is_empty() {
            "app-packages-no-matches"
        } else {
            match self.scope {
                Installed => "app-packages-no-installed",
                Updates => "app-packages-no-updates",
                Search => "app-packages-search-prompt",
                Sources => "app-packages-no-sources",
                Conflicts => "app-packages-no-conflicts",
                Status => "app-packages-no-status",
            }
        });
        ListDetail {
            id: "packages",
            revision: self.revision,
            categories,
            active,
            columns: &self.list.columns,
            rows: &self.list.rows,
            selection: self.selection.clone(),
            multi: matches!(self.scope, Installed | Updates | Search),
            filter: &self.filter,
            focus_search: self.scope == Search,
            refresh: Some(refresh),
            actions,
            choice: self.launcher.choice.as_ref().map(|choice| &choice.menu),
            status: self
                .progress
                .clone()
                .or_else(|| self.launcher.status())
                .or_else(|| self.query_error.clone())
                .or_else(|| self.list.notices.first().cloned()),
            empty: Some(empty.into()),
            loading: self.pending_list.is_some(),
        }
    }

    fn request_close(&mut self) -> Close {
        if self.pending_write.is_some() {
            Close::Wait
        } else {
            Close::Allow
        }
    }
}

#[cfg(test)]
mod tests;
