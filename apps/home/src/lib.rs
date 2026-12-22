#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::grid::{Actions, Back, Catalog, Effect, Entry, Event, GridTemplate, Page};
use tundra_sdk::{App, Close, Instance, Launch, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/home.ftl"),
    chinese: include_str!("../locales/zh-CN/home.ftl"),
};

pub fn default_shortcuts() -> Vec<String> {
    ["explorer", "launcher", "browser", "settings", "packages"]
        .map(str::to_owned)
        .into()
}

pub fn create() -> Instance<GridTemplate> {
    let mut home = Home::default();
    home.restore(Vec::new(), None);
    Instance::new(home)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Home {
    shortcuts: Vec<String>,
    order: Vec<String>,
    catalog: Option<Catalog>,
    items: Vec<Entry>,
    selected: Option<String>,
    organizing: bool,
}

impl Home {
    fn restore(&mut self, order: Vec<String>, shortcuts: Option<Vec<String>>) {
        self.shortcuts = tundra_sdk::grid::shortcuts(shortcuts.unwrap_or_else(default_shortcuts));
        self.order = order;
        self.project();
    }

    fn project(&mut self) {
        self.items = self
            .shortcuts
            .iter()
            .filter_map(|id| {
                let mut item = if let Some(catalog) = &self.catalog {
                    catalog
                        .entries
                        .iter()
                        .find(|entry| entry.id == *id)?
                        .clone()
                } else {
                    Entry {
                        id: id.clone(),
                        ..Default::default()
                    }
                };
                item.actions = Actions {
                    open: !self.organizing,
                    remove: id != "launcher",
                    move_item: self.organizing,
                    ..Default::default()
                };
                Some(item)
            })
            .collect();
        self.items.sort_by_key(|entry| {
            self.order
                .iter()
                .position(|key| key == &entry.id)
                .unwrap_or(usize::MAX)
        });
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.items.iter().any(|entry| entry.id == *id))
        {
            self.selected = None;
        }
        self.organizing &= !self.items.is_empty();
    }
}

impl App<GridTemplate> for Home {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Preferences { order, shortcuts } => self.restore(order, shortcuts),
            Event::Catalog(catalog) => {
                self.selected = catalog.selected.clone().or_else(|| self.selected.take());
                self.catalog = Some(catalog);
                self.project();
            }
            Event::OrderSaved(order) => {
                self.order = order;
                self.project();
            }
            Event::ShortcutsSaved(shortcuts) => self.restore(self.order.clone(), Some(shortcuts)),
            Event::Organize(value) => {
                self.organizing = value;
                self.project();
            }
            Event::Back if self.organizing => {
                self.organizing = false;
                self.project();
            }
            Event::Back => return vec![Effect::PowerMenu],
            Event::Select(id) if self.page().item(&id).is_some() => self.selected = Some(id),
            Event::Open {
                id,
                new_session: false,
            } if self
                .page()
                .item(&id)
                .is_some_and(|entry| entry.actions.open) =>
            {
                self.selected = Some(id.clone());
                return vec![Effect::Open {
                    id,
                    new_session: false,
                }];
            }
            Event::Pin { id, show } => {
                return tundra_sdk::grid::change_shortcut(&self.shortcuts, id, show)
                    .into_iter()
                    .collect();
            }
            Event::Move { id, destination } => {
                if let Some(order) = self.page().moved(&id, destination) {
                    return vec![Effect::SaveOrder(order)];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "home",
            title: msg!("app-home-name").into(),
            items: &self.items,
            toolbar: Vec::new(),
            form: None,
            back: if self.organizing {
                Back::FinishOrganizing
            } else {
                Back::PowerMenu
            },
            can_manage: true,
            selected: self
                .selected
                .as_deref()
                .or_else(|| self.items.first().map(|item| item.id.as_str())),
            query: "",
            organizing: self.organizing,
            reorderable: self.organizing && self.items.len() > 1,
            remove: msg!("app-home-remove").into(),
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}
