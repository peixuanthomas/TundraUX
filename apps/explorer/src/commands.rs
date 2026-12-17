use super::*;
use tundra_sdk::files::{Form, FormKind, Input, Menu};
use tundra_sdk::{Command, Role};

impl Explorer {
    pub(super) fn activate(&self, action: Action) -> Effect {
        match action {
            Action::New => Effect::Begin(Input::NewFolder),
            Action::Rename => Effect::Begin(Input::Rename),
            Action::Restore if self.listing.restore_original => Effect::Restore,
            Action::Restore => Effect::Begin(Input::RestoreDestination),
            _ => Effect::Perform(action),
        }
    }

    pub(super) fn input_prompt(&self) -> Text {
        msg!(match self.listing.input {
            Input::Browse => "app-explorer-name",
            Input::Address => "app-explorer-absolute-path",
            Input::Search => "app-explorer-search",
            Input::NewFolder => "app-explorer-new-folder-name",
            Input::NewTextFile => "app-explorer-new-text-file-name",
            Input::Rename => "app-explorer-rename-to",
            Input::RestoreDestination => "app-explorer-restore-destination-directory",
        })
        .into()
    }

    pub(super) fn form(&self) -> Option<Form> {
        let (kind, title, prompt, submit) = match self.listing.input {
            Input::NewFolder => (
                FormKind::NewFolder,
                "app-explorer-new-folder",
                "app-explorer-folder-name",
                "app-explorer-create",
            ),
            Input::NewTextFile => (
                FormKind::NewTextFile,
                "app-explorer-new-text-file",
                "app-explorer-file-name",
                "app-explorer-create",
            ),
            Input::Rename => (
                FormKind::Rename,
                "app-explorer-action-rename",
                "app-explorer-new-name",
                "app-explorer-action-rename",
            ),
            Input::RestoreDestination => (
                FormKind::RestoreDestination,
                "app-explorer-restore-item",
                "app-explorer-absolute-destination-directory",
                "app-explorer-action-restore",
            ),
            _ => return None,
        };
        Some(Form {
            kind,
            title: msg!(title).into(),
            prompt: msg!(prompt).into(),
            submit: msg!(submit).into(),
            cancel: msg!("app-explorer-cancel").into(),
        })
    }

    pub(super) fn submit(&self, value: String) -> Option<Effect> {
        let trimmed = || value.trim().to_owned();
        Some(match self.listing.input {
            Input::Browse => return None,
            Input::Address => match (self.listing.purpose, tundra_sdk::web::web_url(&value)) {
                (Purpose::Browse, Some(url)) => Effect::Web(url),
                _ => Effect::Navigate(value.into()),
            },
            Input::Search => Effect::Search(trimmed()),
            Input::NewFolder if self.enabled(Action::New) => Effect::CreateFolder(trimmed()),
            Input::NewTextFile if self.enabled(Action::New) => Effect::CreateText(trimmed()),
            Input::Rename if self.enabled(Action::Rename) => Effect::Rename(trimmed()),
            Input::RestoreDestination if self.enabled(Action::Restore) => {
                Effect::RestoreTo(value.into())
            }
            _ => return None,
        })
    }

    pub(super) fn menu(&self) -> Option<Menu> {
        let state = &self.listing;
        let facts = state.menu?;
        let selected = state.selected > 0;
        let mut items = Vec::new();
        let mut item = |id: &str, label: &'static str, enabled: bool| {
            let mut command = Command::new(id, msg!(label));
            if !enabled {
                command.disabled = Some(msg!("app-explorer-unavailable").into());
            }
            if matches!(id, "dump-trash" | "delete") {
                command.role = Role::Danger;
            }
            items.push(command);
        };
        if state.trash {
            if selected {
                item(
                    "restore",
                    "app-explorer-action-restore",
                    self.enabled(Action::Restore),
                );
                item("properties", "app-explorer-properties", true);
            } else {
                item("refresh", "app-explorer-action-refresh", true);
                item(
                    "dump-trash",
                    "app-explorer-action-dump-trash",
                    self.enabled(Action::DumpTrash),
                );
            }
        } else if selected {
            item(
                "open",
                "app-explorer-action-open-selected",
                self.enabled(Action::Open),
            );
            if facts.can_add_launcher {
                item("add-to-launcher", "app-explorer-add-to-launcher", true);
            }
            item("cut", "app-explorer-action-cut", self.enabled(Action::Cut));
            item(
                "copy",
                "app-explorer-action-copy",
                self.enabled(Action::Copy),
            );
            item(
                "rename",
                "app-explorer-action-rename",
                self.enabled(Action::Rename),
            );
            item(
                "delete",
                "app-explorer-action-delete",
                self.enabled(Action::Delete),
            );
            item("properties", "app-explorer-properties", true);
            if facts.archive {
                item("extract", "app-explorer-extract", !state.busy);
            }
            item("compress", "app-explorer-compress", !state.busy);
            item(
                "paste",
                "app-explorer-action-paste",
                self.enabled(Action::Paste),
            );
        } else {
            item(
                "new-folder",
                "app-explorer-new-folder",
                self.enabled(Action::New),
            );
            item(
                "new-text",
                "app-explorer-new-text-file",
                self.enabled(Action::New),
            );
            item(
                "paste",
                "app-explorer-action-paste",
                self.enabled(Action::Paste),
            );
            item(
                "open-terminal",
                "app-explorer-open-terminal",
                facts.can_open_terminal,
            );
            item("refresh", "app-explorer-action-refresh", true);
        }
        if selected {
            item("undo", "app-explorer-undo-move", self.enabled(Action::Undo));
        }
        item("sort", "app-explorer-action-sort", true);
        item("options", "app-explorer-advanced-options", true);
        if !selected {
            item("undo", "app-explorer-undo-move", self.enabled(Action::Undo));
            if facts.more {
                item("properties", "app-explorer-properties", false);
            }
        }
        item("select-all", "app-explorer-select-all", !state.empty);
        item(
            "invert-selection",
            "app-explorer-invert-selection",
            !state.empty,
        );
        item("clear-selection", "app-explorer-clear-selection", selected);
        if facts.more {
            items.sort_by_key(|item| match item.id.as_str() {
                "sort" => 0,
                "properties" => 1,
                "options" => 2,
                _ => 3,
            });
        }
        let title = msg!(if facts.more {
            "app-explorer-action-actions-menu"
        } else if selected {
            "app-explorer-selection"
        } else {
            "app-explorer-name"
        })
        .into();
        Some(Menu { title, items })
    }

    pub(super) fn menu_action(&self, id: &str) -> Option<Effect> {
        if !self
            .menu()?
            .items
            .iter()
            .any(|item| item.id == id && item.disabled.is_none())
        {
            return None;
        }
        let action = match id {
            "open" | "extract" => Action::Open,
            "compress" => return Some(Effect::Compress),
            "add-to-launcher" => return Some(Effect::AddLauncher),
            "cut" => Action::Cut,
            "copy" => Action::Copy,
            "rename" => Action::Rename,
            "undo" => Action::Undo,
            "delete" => Action::Delete,
            "restore" => Action::Restore,
            "dump-trash" => Action::DumpTrash,
            "properties" => return Some(Effect::Properties),
            "new-folder" => Action::New,
            "new-text" => return Some(Effect::Begin(Input::NewTextFile)),
            "open-terminal" => return Some(Effect::Terminal),
            "paste" => Action::Paste,
            "select-all" => return Some(Effect::SelectAll),
            "invert-selection" => return Some(Effect::InvertSelection),
            "clear-selection" => return Some(Effect::ClearSelection),
            "refresh" => Action::Refresh,
            "sort" => Action::Sort,
            "options" => Action::Options,
            _ => return None,
        };
        Some(self.activate(action))
    }
}
