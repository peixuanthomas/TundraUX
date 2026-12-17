#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::grid::{
    Action, Actions, Back, Catalog, Edit, Effect, Entry, Event, Form, FormKind, GridTemplate, Page,
    Status, Terminal,
};
use tundra_sdk::{App, Close, Instance, Launch, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/launcher.ftl"),
    chinese: include_str!("../locales/zh-CN/launcher.ftl"),
};

pub fn create() -> Instance<GridTemplate> {
    Instance::new(Launcher {
        shortcuts: tundra_sdk::grid::shortcuts(None),
        ..Default::default()
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Launcher {
    catalog: Catalog,
    items: Vec<Entry>,
    organizing: bool,
    shortcuts: Vec<String>,
}

impl Launcher {
    fn project(&mut self, prefer_exact: bool) {
        let query = self.catalog.query.trim().to_lowercase();
        let mut exact = None;
        self.items.clear();
        for entry in &self.catalog.entries {
            if !query.is_empty() {
                let name = entry.name.to_lowercase();
                if !name.contains(&query)
                    && !entry.description.to_lowercase().contains(&query)
                    && (entry.builtin || !entry.category.to_lowercase().contains(&query))
                {
                    continue;
                }
                if prefer_exact && name == query && exact.is_none() {
                    exact = Some(entry.id.clone());
                }
            }
            let manage = self.catalog.can_manage;
            let editable = manage && !entry.builtin;
            let mut entry = entry.clone();
            entry.actions = Actions {
                open: !self.organizing
                    && matches!(
                        entry.status,
                        Status::Ready | Status::Changed | Status::NeedsApproval
                    ),
                duplicate: entry.builtin
                    || self.catalog.can_execute && entry.wait_for_enter.is_some(),
                remove: editable,
                configure: editable && entry.terminal,
                move_item: manage && self.catalog.query.is_empty(),
                pin: !self
                    .shortcuts
                    .contains(&tundra_sdk::grid::shortcut_key(&entry.id)),
            };
            self.items.push(entry);
        }
        self.catalog.selected = if prefer_exact && !query.is_empty() {
            exact
        } else {
            self.catalog
                .selected
                .take()
                .filter(|id| self.items.iter().any(|entry| entry.id == *id))
        }
        .or_else(|| self.items.first().map(|entry| entry.id.clone()));
    }

    fn entry(&self, id: &str) -> Option<&Entry> {
        self.items.iter().find(|entry| entry.id == id)
    }

    fn form(&self) -> Option<Form> {
        match self.catalog.form? {
            FormKind::Command => Some(Form {
                title: msg!("app-launcher-add").into(),
                help: msg!("app-launcher-custom-help").into(),
                fields: vec![
                    ("name", msg!("app-launcher-custom-name").into()),
                    ("command", msg!("app-launcher-custom-command").into()),
                    ("exit", msg!("app-launcher-keep-screen").into()),
                ],
            }),
            FormKind::RunSettings { embedded } => {
                let mut fields = vec![("mode", msg!("app-launcher-run-terminal").into())];
                if embedded {
                    fields.extend([
                        ("arguments", msg!("app-launcher-run-arguments").into()),
                        ("directory", msg!("app-launcher-run-directory").into()),
                    ]);
                }
                Some(Form {
                    title: msg!("app-launcher-run-settings-title").into(),
                    help: msg!("app-launcher-run-help").into(),
                    fields,
                })
            }
        }
    }

    fn back(&self) -> Back {
        if self.organizing {
            Back::FinishOrganizing
        } else if !self.catalog.query.is_empty() {
            Back::ClearQuery
        } else {
            Back::Return
        }
    }

    fn toolbar(&self) -> Vec<(Action, bool)> {
        use Action::*;
        let actions = self
            .catalog
            .selected
            .as_deref()
            .and_then(|id| self.entry(id))
            .map(|item| item.actions)
            .unwrap_or_default();
        let mut toolbar = if self.organizing {
            vec![
                (Refresh, true),
                (Add, self.catalog.can_execute),
                (Remove, actions.remove),
            ]
        } else {
            vec![
                (Open, actions.open),
                (Refresh, true),
                (ToggleView, true),
                (RunSettings, actions.configure),
            ]
        };
        if self.catalog.can_manage {
            toolbar.push((Organize, true));
        }
        toolbar
    }
}

impl App<GridTemplate> for Launcher {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Preferences { shortcuts, .. } => {
                self.shortcuts = tundra_sdk::grid::shortcuts(shortcuts);
                self.project(false);
            }
            Event::ShortcutsSaved(shortcuts) => {
                self.shortcuts = shortcuts;
                self.project(false);
            }
            Event::Catalog(mut catalog) => {
                if !catalog.sorted {
                    catalog.entries.sort_by_key(|entry| {
                        catalog
                            .order
                            .iter()
                            .position(|id| id == &entry.id)
                            .unwrap_or(usize::MAX)
                    });
                }
                self.organizing &= catalog.can_manage;
                self.catalog = catalog;
                self.project(false);
            }
            Event::Select(id) if self.entry(&id).is_some() => self.catalog.selected = Some(id),
            Event::Locate {
                path,
                case_insensitive,
            } => {
                if let Some(entry) = self.catalog.entries.iter().find(|item| {
                    item.location.as_ref().is_some_and(|target| {
                        target == &path
                            || (case_insensitive
                                && target
                                    .to_str()
                                    .zip(path.to_str())
                                    .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)))
                    })
                }) {
                    self.catalog.selected = Some(entry.id.clone());
                    self.catalog.query.clear();
                    self.project(false);
                } else {
                    return vec![Effect::Invalid(msg!("app-launcher-not-approved").into())];
                }
            }
            Event::Prefill { name, command }
                if self.catalog.can_manage && self.catalog.can_execute =>
            {
                return vec![Effect::Form { name, command }];
            }
            Event::RunSettings {
                id,
                embedded,
                arguments,
                directory,
            } => {
                if let Some(item) = self.entry(&id).filter(|item| item.actions.configure) {
                    let settings = if embedded {
                        let Some(arguments) = arguments else {
                            return vec![Effect::Invalid(
                                msg!("app-launcher-invalid-arguments").into(),
                            )];
                        };
                        Some(Terminal {
                            arguments,
                            working_directory: (!directory.is_empty()).then_some(directory),
                            wait_for_enter: item.wait_for_enter.unwrap_or(false),
                        })
                    } else {
                        None
                    };
                    return vec![Effect::SetTerminal { id, settings }];
                }
            }
            Event::Filter(query) => {
                self.catalog.query = query;
                self.project(true);
            }
            Event::Back => {
                match self.back() {
                    Back::FinishOrganizing => self.organizing = false,
                    Back::ClearQuery => self.catalog.query.clear(),
                    Back::Return => return vec![Effect::Return],
                    Back::PowerMenu => unreachable!(),
                }
                self.project(false);
            }
            Event::Organize(value) => {
                self.organizing = value && self.catalog.can_manage;
                self.project(false);
            }
            Event::Open { id, new_session } if !self.organizing => {
                if self.entry(&id).is_some_and(|entry| {
                    entry.actions.open && (!new_session || entry.actions.duplicate)
                }) {
                    self.catalog.selected = Some(id.clone());
                    return vec![Effect::Open { id, new_session }];
                }
            }
            Event::Pin { id, show: true }
                if self.entry(&id).is_some_and(|entry| entry.actions.pin) =>
            {
                return tundra_sdk::grid::change_shortcut(
                    &self.shortcuts,
                    tundra_sdk::grid::shortcut_key(&id),
                    true,
                )
                .into_iter()
                .collect();
            }
            Event::Move { id, destination } => {
                if let Some(order) = self.page().moved(&id, destination) {
                    return vec![Effect::SaveOrder(order)];
                }
            }
            Event::Add {
                name,
                command,
                wait_for_enter,
            } if self.catalog.can_manage && self.catalog.can_execute => {
                if name.trim().is_empty() || command.trim().is_empty() {
                    return vec![Effect::Invalid(
                        msg!("app-launcher-command-required").into(),
                    )];
                }
                return vec![Effect::Add {
                    name,
                    command,
                    wait_for_enter,
                }];
            }
            Event::Edit { id, mut change }
                if self.catalog.can_manage && self.entry(&id).is_some_and(|item| !item.builtin) =>
            {
                match &mut change {
                    Edit::Command(_) if !self.catalog.can_execute => return Vec::new(),
                    Edit::WaitForEnter(_)
                        if !self.catalog.can_execute
                            || self
                                .entry(&id)
                                .is_none_or(|entry| entry.wait_for_enter.is_none()) =>
                    {
                        return Vec::new();
                    }
                    Edit::Name(value) | Edit::Command(value) if value.trim().is_empty() => {
                        return vec![Effect::Invalid(
                            msg!("app-launcher-command-required").into(),
                        )];
                    }
                    Edit::IconPath(value) => {
                        let path = value.trim();
                        *value = path
                            .strip_prefix('"')
                            .and_then(|v| v.strip_suffix('"'))
                            .unwrap_or(path)
                            .to_owned();
                    }
                    Edit::Icon(value) if value.trim().is_empty() => value.clear(),
                    _ => {}
                }
                return vec![Effect::Edit { id, change }];
            }
            Event::Remove(id) if self.catalog.can_manage => {
                if let Some(entry) = self.entry(&id).filter(|item| item.actions.remove) {
                    return vec![Effect::ConfirmRemove {
                        id,
                        name: entry.name.clone(),
                    }];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "launcher",
            title: msg!("app-launcher-name").into(),
            items: &self.items,
            toolbar: self.toolbar(),
            form: self.form(),
            back: self.back(),
            can_manage: self.catalog.can_manage,
            selected: self.catalog.selected.as_deref(),
            query: &self.catalog.query,
            organizing: self.organizing,
            reorderable: self.organizing && self.catalog.query.is_empty() && !self.catalog.sorted,
            remove: msg!("app-launcher-remove").into(),
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}
