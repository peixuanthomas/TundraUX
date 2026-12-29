#![doc = include_str!("README.md")]

mod help;
pub use help::help;

pub(crate) mod archive;
mod browser;
pub use browser::{Rules, rules};
pub(crate) use browser::{association_suffixes, default_handler, effective_handler};

mod commands;
pub(crate) mod locations;
mod options;
pub(crate) mod properties;

use std::sync::Arc;
use tundra_sdk::files::{
    Action, Binding, Effect, Entry, Event, FileTemplate, Listing, Page, Purpose,
};
use tundra_sdk::{App, ApplicationResources, Close, Instance, Launch, Text, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("locales/en-US/catalog.ftl"),
    chinese: include_str!("locales/zh-CN/catalog.ftl"),
};

pub(crate) const FILE_TYPES: tundra_sdk::files::FileTypes = tundra_sdk::files::FileTypes {
    audio: audio_runtime::is_audio_path,
    html: browser_runtime::is_html_path,
    pdf: document_engine::is_pdf_path,
    log: document_engine::is_log_document_path,
    read_only: document_engine::is_read_only_preview_path,
    named_document: document_engine::has_named_file_association,
};

pub fn explorer_rules() -> &'static dyn tundra_sdk::files::BrowserRules {
    static RULES: Rules = rules(FILE_TYPES);
    &RULES
}

pub fn create() -> Instance<FileTemplate> {
    Instance::new(Explorer::default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Explorer {
    listing: Listing,
    records: Arc<[Entry]>,
}

impl Explorer {
    fn is_picker(&self) -> bool {
        !matches!(self.listing.purpose, Purpose::Browse | Purpose::Diagnostics)
    }

    fn actions(&self) -> &'static [Action] {
        use Action::*;
        match self.listing.purpose {
            Purpose::Files { multiple: true } => &[SelectionMode, Open, Back, Forward, Up],
            Purpose::Files { multiple: false } | Purpose::Folder | Purpose::Edit => {
                &[Open, Back, Forward, Up]
            }
            Purpose::Save => &[Open, Back, Forward, Up, New],
            _ if self.listing.trash => &Action::TRASH,
            _ => &Action::REGULAR,
        }
    }

    fn enabled(&self, action: Action) -> bool {
        use Action::*;
        let state = &self.listing;
        match action {
            Back => state.back,
            Forward => state.forward,
            Up => !state.trash && state.parent,
            Open => {
                !state.trash
                    && match state.purpose {
                        Purpose::Folder => true,
                        Purpose::Files { multiple: true } => state.selected > 0,
                        Purpose::Browse if state.selected > 1 => state.can_open_selection,
                        _ => state.selected == 1,
                    }
            }
            New => !state.busy && !state.trash,
            Cut | Copy | Delete => !state.busy && state.selected > 0,
            Paste => !state.busy && state.clipboard,
            Undo => !state.busy && state.undo,
            Rename => !state.busy && !state.trash && state.selected == 1,
            Restore => !state.busy && state.trash && state.selected == 1,
            DumpTrash => !state.busy && state.trash && !state.empty,
            _ => true,
        }
    }

    fn label(&self, action: Action) -> Text {
        use Action::*;
        msg!(match action {
            SelectionMode if self.listing.selection_mode => "app-explorer-action-select-done",
            SelectionMode => "app-explorer-action-select",
            Open => match self.listing.purpose {
                Purpose::Folder => "app-explorer-use-folder",
                Purpose::Files { .. } => "app-explorer-use-files",
                _ => "app-explorer-action-open-selected",
            },
            Menu => "app-explorer-action-actions-menu",
            Back => "app-explorer-action-back",
            Forward => "app-explorer-action-forward",
            Up => "app-explorer-action-up",
            Refresh => "app-explorer-action-refresh",
            Subfolders => "app-explorer-action-subfolders",
            New => "app-explorer-action-new",
            Cut => "app-explorer-action-cut",
            Copy => "app-explorer-action-copy",
            Paste => "app-explorer-action-paste",
            Rename => "app-explorer-action-rename",
            Undo => "app-explorer-action-undo",
            Delete => "app-explorer-action-delete",
            Restore => "app-explorer-action-restore",
            DumpTrash => "app-explorer-action-dump-trash",
            Sort => "app-explorer-action-sort",
            Options => "app-explorer-action-options",
        })
        .into()
    }
}

impl App<FileTemplate> for Explorer {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        let purpose = self.listing.purpose;
        let effect = match event {
            Event::Listing(listing) => {
                self.listing = listing;
                return Vec::new();
            }
            Event::Records {
                root,
                mut entries,
                show_extensions,
                searching,
            } => {
                for entry in &mut entries {
                    if !show_extensions
                        && entry.size.is_some()
                        && let Some(stem) = entry
                            .path
                            .file_stem()
                            .and_then(std::ffi::OsStr::to_str)
                            .filter(|stem| !stem.is_empty())
                    {
                        entry.name = stem.to_owned();
                    }
                    if searching
                        && self.listing.subfolders
                        && let Some(parent) = entry
                            .path
                            .strip_prefix(&root)
                            .ok()
                            .and_then(std::path::Path::parent)
                    {
                        entry.name = parent.join(&entry.name).display().to_string();
                    }
                }
                self.records = entries.into();
                return Vec::new();
            }
            Event::Submit(input) => return self.submit(input).into_iter().collect(),
            Event::Toggle(id) => {
                let Some(setting) = self.options().and_then(|options| {
                    options
                        .preferences
                        .into_iter()
                        .find(|setting| setting.id == id && setting.enabled)
                }) else {
                    return Vec::new();
                };
                Effect::Toggle(setting.field)
            }
            Event::Menu(id) => return self.menu_action(&id).into_iter().collect(),
            Event::Activate(action) => {
                if !self.actions().contains(&action) || !self.enabled(action) {
                    return Vec::new();
                }
                self.activate(action)
            }
            Event::OpenSelection {
                directory,
                in_editor,
            } => match purpose {
                Purpose::Files { .. } if !directory => Effect::ConfirmPicker,
                Purpose::Folder if !directory => return Vec::new(),
                Purpose::Save if !directory => Effect::SelectFilename,
                Purpose::Edit => Effect::Edit,
                _ if in_editor => Effect::Edit,
                _ => Effect::Open,
            },
            Event::Choose { current, selected } if !self.listing.trash => match purpose {
                Purpose::Folder => Effect::ReturnPaths(vec![current]),
                Purpose::Files { multiple }
                    if !selected.is_empty() && (multiple || selected.len() == 1) =>
                {
                    Effect::ReturnPaths(selected)
                }
                Purpose::Files { .. } => {
                    Effect::InvalidSelection(msg!("app-explorer-invalid-files").into())
                }
                _ => return Vec::new(),
            },
            Event::Choose { .. } => return Vec::new(),
        };
        vec![effect]
    }

    fn page(&self) -> Page {
        Page {
            id: "explorer",
            records: self.records.clone(),
            menu: self.menu(),
            options: self.options(),
            form: self.form(),
            input_prompt: self.input_prompt(),
            trash_available: !self.is_picker(),
            commands: self
                .actions()
                .iter()
                .map(|&action| Binding {
                    action,
                    enabled: self.enabled(action),
                    disabled_reason: (action == Action::Paste
                        && !self.listing.busy
                        && !self.listing.clipboard)
                        .then(|| msg!("app-explorer-clipboard-empty").into()),
                    active: match action {
                        Action::SelectionMode => self.listing.selection_mode,
                        Action::Subfolders => self.listing.subfolders,
                        _ => false,
                    },
                    label: self.label(action),
                })
                .collect(),
        }
    }

    fn request_close(&mut self) -> Close {
        if self.listing.busy {
            Close::Wait
        } else {
            Close::Allow
        }
    }
}

#[cfg(test)]
mod tests;

pub const PREFERENCES: tundra_sdk::settings::Preferences = {
    use tundra_sdk::settings::{Application, Field, Preferences};
    Preferences {
        owner: Application::FileExplorer,
        name: "app-explorer-name",
        fields: &[
            Field::ShowHidden,
            Field::ShowSystem,
            Field::ShowExtensions,
            Field::FoldersFirst,
            Field::ShowSidebar,
            Field::ReopenLastDirectory,
            Field::CaseSensitiveSort,
            Field::SizeFormat,
            Field::DateZone,
            Field::SortField,
            Field::SortDirection,
            Field::ConfirmDelete,
            Field::ConfirmNameConflicts,
        ],
    }
};
