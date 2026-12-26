#![doc = include_str!("README.md")]

mod help;
pub use help::help;

use tundra_sdk::grid::{
    Actions, Back, Catalog, Effect, Entry, Event, GridTemplate, Labels, Page, ShortcutLabels,
};
use tundra_sdk::{App, Close, Instance, Launch, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("locales/en-US/home.ftl"),
    chinese: include_str!("locales/zh-CN/home.ftl"),
};

pub const SHORTCUTS: tundra_sdk::grid::ShortcutDefaults = tundra_sdk::grid::ShortcutDefaults {
    initial: &["explorer", "launcher", "browser", "settings", "packages"],
    required: "launcher",
};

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
        self.shortcuts = SHORTCUTS.resolve(shortcuts);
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
                    remove: id != SHORTCUTS.required,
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
            Event::Select(id) => {
                if let Some(entry) = self.items.iter().find(|entry| entry.id == id) {
                    let notice = msg!("app-home-selected", name = entry.name.clone());
                    self.selected = Some(id);
                    return vec![Effect::Notice(notice.into())];
                }
            }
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
            Event::Pin { id, show }
                if show
                    || self
                        .page()
                        .item(&id)
                        .is_some_and(|item| item.actions.remove) =>
            {
                return tundra_sdk::grid::change_shortcut(&self.shortcuts, id, show)
                    .into_iter()
                    .collect();
            }
            Event::Move { id, target } => {
                if let Some(order) = self.page().moved(&id, &target) {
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
            shortcuts: &self.shortcuts,
            label_source: |page| {
                Labels::Shortcuts(ShortcutLabels {
                    summary: if page.organizing {
                        msg!("app-home-editing").render_current()
                    } else {
                        let fallback = msg!("app-home-unknown-user").render_current();
                        msg!(
                            "app-home-current-user",
                            user = page.account_name.unwrap_or(&fallback)
                        )
                        .render_current()
                    },
                    organize: if page.organizing {
                        msg!("app-home-edit-done").render_current()
                    } else {
                        msg!("app-home-edit").render_current()
                    },
                })
            },
            account_name: self
                .catalog
                .as_ref()
                .and_then(|catalog| catalog.account_name.as_deref()),
            view_mode: Default::default(),
            toolbar: vec![(tundra_sdk::grid::Action::Organize, !self.items.is_empty())],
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

#[cfg(test)]
mod tests;
