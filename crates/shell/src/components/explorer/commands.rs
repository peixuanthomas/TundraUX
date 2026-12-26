use super::*;
use tundra_sdk::Command;
use tundra_sdk::files::{Form, FormKind, Input, Menu};

impl Explorer {
    pub(super) fn activate(&self, action: Action) -> Effect {
        match action {
            Action::Open
                if matches!(
                    self.listing.purpose,
                    Purpose::Folder | Purpose::Files { .. }
                ) =>
            {
                Effect::ConfirmPicker
            }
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
        if self.is_picker()
            && !matches!(self.listing.input, Input::Address | Input::Search)
            && !(self.listing.input == Input::NewFolder && self.listing.purpose == Purpose::Save)
        {
            return None;
        }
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
        let item = |mut command: Command, enabled: bool| {
            if !enabled {
                command.disabled = Some(msg!("app-explorer-unavailable").into());
            }
            command
        };
        let action = |action: Action| {
            let label = match action {
                Action::New => msg!("app-explorer-new-folder").into(),
                Action::Undo => msg!("app-explorer-undo-move").into(),
                Action::Options => msg!("app-explorer-advanced-options").into(),
                _ => self.label(action),
            };
            let mut command = Command::new(action.id(), label);
            command.role = action.role();
            item(command, self.enabled(action))
        };
        let properties = || {
            item(
                Command::new("properties", msg!("app-explorer-properties")),
                selected,
            )
        };
        let mut items = Vec::new();
        if state.trash {
            if selected {
                items.extend([action(Action::Restore), properties()]);
            } else {
                items.extend([action(Action::Refresh), action(Action::DumpTrash)]);
            }
        } else if selected {
            items.push(action(Action::Open));
            if facts.can_add_launcher {
                items.push(Command::new(
                    "add-to-launcher",
                    msg!("app-explorer-add-to-launcher"),
                ));
            }
            items.extend([Action::Cut, Action::Copy, Action::Rename, Action::Delete].map(action));
            items.push(properties());
            if facts.archive {
                items.push(item(
                    Command::new("extract", msg!("app-explorer-extract")),
                    !state.busy,
                ));
            }
            items.push(item(
                Command::new("compress", msg!("app-explorer-compress")),
                !state.busy,
            ));
            items.push(action(Action::Paste));
        } else {
            items.push(action(Action::New));
            items.push(item(
                Command::new("new-text", msg!("app-explorer-new-text-file")),
                self.enabled(Action::New),
            ));
            items.push(action(Action::Paste));
            items.push(item(
                Command::new("open-terminal", msg!("app-explorer-open-terminal")),
                facts.can_open_terminal,
            ));
            items.push(action(Action::Refresh));
        }
        if selected {
            items.push(action(Action::Undo));
        }
        items.extend([action(Action::Sort), action(Action::Options)]);
        if !selected {
            items.push(action(Action::Undo));
            if facts.more {
                items.push(properties());
            }
        }
        items.extend([
            item(
                Command::new("select-all", msg!("app-explorer-select-all")),
                !state.empty,
            ),
            item(
                Command::new("invert-selection", msg!("app-explorer-invert-selection")),
                !state.empty,
            ),
            item(
                Command::new("clear-selection", msg!("app-explorer-clear-selection")),
                selected,
            ),
        ]);
        if self.is_picker() {
            items.retain(|item| match item.id.as_str() {
                "open" | "properties" | "refresh" | "sort" => true,
                "new-folder" => state.purpose == Purpose::Save,
                "select-all" | "invert-selection" | "clear-selection" => {
                    matches!(state.purpose, Purpose::Files { multiple: true })
                }
                _ => false,
            });
        }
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
        Some(match id {
            "extract" => self.activate(Action::Open),
            "compress" => Effect::Compress,
            "add-to-launcher" => Effect::AddLauncher,
            "properties" => Effect::Properties,
            "new-text" => Effect::Begin(Input::NewTextFile),
            "open-terminal" => Effect::Terminal,
            "select-all" => Effect::SelectAll,
            "invert-selection" => Effect::InvertSelection,
            "clear-selection" => Effect::ClearSelection,
            _ => self.activate(Action::from_id(id)?),
        })
    }
}
