//! Shared document actions for menus, keyboard input, toolbar buttons and help.
use super::{
    Snapshot,
    text::{EditorMode, EditorToolbarAction, EditorToolbarState},
};
use crate::{
    Role, Text,
    help::{Key, Row, bind},
    msg,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorConfigAction {
    Menu,
    Open,
    Preview,
    Check,
    Properties,
    History,
    Reload,
    Logs,
}

impl EditorConfigAction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Menu => "app-editor-config-menu",
            Self::Open => "app-editor-config-open",
            Self::Preview => "app-editor-config-preview",
            Self::Check => "app-editor-config-check",
            Self::Properties => "app-editor-config-properties",
            Self::History => "app-editor-config-history",
            Self::Reload => "app-editor-config-reload",
            Self::Logs => "app-editor-config-logs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMenuAction {
    ScriptWorkspace,
    ScriptSettings,
    ToggleVim,
    ToggleMarkdownReading,
    VimHelp,
    SaveAs,
    Close,
    Exit,
    Cut,
    Copy,
    Paste,
    SelectAll,
    FindNext,
    FindPrevious,
    GoToLine,
    GoToFile,
    FocusStatus,
    Preferences,
    About,
    Language,
    LineEnding,
    Encoding,
    Indentation,
    ZoomOut,
    ZoomIn,
    Replace,
    ToggleWrap,
    FormatJson,
    Toolbar(EditorToolbarAction),
    Mode(EditorMode),
    Config(EditorConfigAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentCommand {
    pub target: EditorMenuAction,
    pub id: &'static str,
    pub label: &'static str,
    pub role: Role,
    pub keys: &'static [Key],
}

impl DocumentCommand {
    pub fn help(&self, description: impl Into<Text>) -> Row {
        bind(self.id, self.keys, description).role(self.role)
    }
}

pub const COMMANDS: &[DocumentCommand] = {
    use EditorMenuAction::*;
    use EditorToolbarAction::{Find, New, Open, Redo, Save, Undo};
    use Key::{Alt, CtrlShift, Primary, PrimaryShift};
    &[
        DocumentCommand {
            target: Toolbar(New),
            id: "editor.new",
            label: "ui-editor-new",
            role: Role::Normal,
            keys: &[Primary('n')],
        },
        DocumentCommand {
            target: Toolbar(Open),
            id: "editor.open",
            label: "ui-editor-open",
            role: Role::Normal,
            keys: &[Primary('o')],
        },
        DocumentCommand {
            target: Toolbar(Save),
            id: "editor.save",
            label: "ui-editor-save",
            role: Role::Primary,
            keys: &[Primary('s')],
        },
        DocumentCommand {
            target: SaveAs,
            id: "editor.save-as",
            label: "ui-editor-save-as",
            role: Role::Normal,
            keys: &[PrimaryShift('s')],
        },
        DocumentCommand {
            target: Close,
            id: "editor.close",
            label: "ui-editor-close",
            role: Role::Normal,
            keys: &[Primary('w')],
        },
        DocumentCommand {
            target: Exit,
            id: "editor.exit",
            label: "ui-editor-exit",
            role: Role::Danger,
            keys: &[Primary('q')],
        },
        DocumentCommand {
            target: Toolbar(Undo),
            id: "editor.undo",
            label: "ui-editor-undo",
            role: Role::Normal,
            keys: &[Primary('z')],
        },
        DocumentCommand {
            target: Toolbar(Redo),
            id: "editor.redo",
            label: "ui-editor-redo",
            role: Role::Normal,
            keys: &[Primary('y'), PrimaryShift('z')],
        },
        DocumentCommand {
            target: Cut,
            id: "editor.cut",
            label: "ui-editor-cut",
            role: Role::Normal,
            keys: &[Primary('x')],
        },
        DocumentCommand {
            target: Copy,
            id: "editor.copy",
            label: "ui-editor-copy",
            role: Role::Normal,
            keys: &[Primary('c')],
        },
        DocumentCommand {
            target: Paste,
            id: "editor.paste",
            label: "ui-editor-paste",
            role: Role::Normal,
            keys: &[Primary('v')],
        },
        DocumentCommand {
            target: SelectAll,
            id: "editor.select-all",
            label: "ui-editor-select-all",
            role: Role::Normal,
            keys: &[Primary('a')],
        },
        DocumentCommand {
            target: Toolbar(Find),
            id: "editor.find",
            label: "ui-editor-find",
            role: Role::Normal,
            keys: &[Primary('f')],
        },
        DocumentCommand {
            target: FindNext,
            id: "editor.find-next",
            label: "ui-editor-search-next",
            role: Role::Normal,
            keys: &[Key::function(3)],
        },
        DocumentCommand {
            target: FindPrevious,
            id: "editor.find-previous",
            label: "ui-editor-search-previous",
            role: Role::Normal,
            keys: &[Key::ShiftFunction(3)],
        },
        DocumentCommand {
            target: Replace,
            id: "editor.replace",
            label: "ui-editor-replace",
            role: Role::Normal,
            keys: &[Primary('r'), Primary('h')],
        },
        DocumentCommand {
            target: GoToLine,
            id: "editor.go-to-line",
            label: "ui-editor-go-to-line",
            role: Role::Normal,
            keys: &[Primary('g')],
        },
        DocumentCommand {
            target: GoToFile,
            id: "editor.go-to-file",
            label: "ui-editor-go-to-file",
            role: Role::Normal,
            keys: &[Primary('p')],
        },
        DocumentCommand {
            target: ToggleWrap,
            id: "editor.wrap",
            label: "ui-editor-wrap",
            role: Role::Normal,
            keys: &[Alt('z')],
        },
        DocumentCommand {
            target: FormatJson,
            id: "editor.format-json",
            label: "ui-editor-format-json",
            role: Role::Normal,
            keys: &[CtrlShift('j')],
        },
        #[cfg(target_os = "linux")]
        DocumentCommand {
            target: Config(EditorConfigAction::Menu),
            id: "editor.config-menu",
            label: EditorConfigAction::Menu.label(),
            role: Role::Normal,
            keys: &[Key::CtrlFunction(10)],
        },
        DocumentCommand {
            target: ToggleVim,
            id: "editor.vim-toggle",
            label: "ui-editor-vim-toggle",
            role: Role::Normal,
            keys: &[Key::function(8)],
        },
    ]
};

pub fn from_key(key: Key) -> Option<EditorMenuAction> {
    COMMANDS
        .iter()
        .find(|item| item.keys.contains(&key))
        .map(|item| item.target)
}

/// Shifted letters also arrive for uppercase keyboard layouts. Ctrl+Shift+X
/// belongs to the host and must not fall back to Cut.
pub fn primary_action(character: char, shift: bool) -> Option<EditorMenuAction> {
    let letter = character.to_ascii_lowercase();
    if shift {
        if let Some(action) = from_key(Key::PrimaryShift(letter)) {
            return Some(action);
        }
        if from_key(Key::Primary(letter)) == Some(EditorMenuAction::Cut) {
            return None;
        }
    }
    from_key(Key::Primary(letter))
}

pub fn shortcut(action: EditorMenuAction) -> Option<String> {
    action.command()?.keys.first().map(|key| key.label())
}

pub fn editing_help(descriptions: &[(EditorMenuAction, &'static str)]) -> Vec<Row> {
    COMMANDS
        .iter()
        .filter(|item| {
            !matches!(
                item.target,
                EditorMenuAction::Exit | EditorMenuAction::ToggleVim
            )
        })
        .map(|item| {
            let label = descriptions
                .iter()
                .find(|(target, _)| *target == item.target)
                .map_or(item.label, |(_, description)| *description);
            item.help(msg!(label))
        })
        .collect()
}

impl EditorMenuAction {
    pub fn command(self) -> Option<&'static DocumentCommand> {
        COMMANDS.iter().find(|item| item.target == self)
    }

    pub fn shortcut_label(self) -> Option<String> {
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        shortcut(self).map(|keys| keys.replace("Ctrl/Cmd", modifier))
    }

    pub fn enabled(
        self,
        toolbar: &EditorToolbarState,
        read_only: bool,
        reading: bool,
        mode: EditorMode,
    ) -> bool {
        let editable = !read_only && !reading;
        match self {
            Self::Toolbar(EditorToolbarAction::Find) if reading => false,
            Self::Toolbar(action) => toolbar.is_enabled(
                action,
                read_only || (reading && action != EditorToolbarAction::Save),
                mode,
            ),
            Self::ToggleWrap => mode == EditorMode::Source && !reading,
            Self::GoToLine => !reading,
            Self::Replace | Self::LineEnding | Self::Encoding => editable,
            Self::FormatJson => editable && mode == EditorMode::Source,
            Self::Cut => toolbar.can_cut && editable,
            Self::Copy => toolbar.can_copy,
            Self::Paste => toolbar.can_paste && editable,
            Self::SaveAs => !read_only,
            _ => true,
        }
    }
}

impl Snapshot {
    pub fn allows(&self, action: EditorMenuAction) -> bool {
        let read_only = match action {
            EditorMenuAction::Toolbar(EditorToolbarAction::Save) | EditorMenuAction::SaveAs => {
                self.save_blocked
            }
            _ => self.read_only,
        };
        action.enabled(
            &self.actions(),
            read_only || self.saving,
            self.reading,
            self.mode,
        )
    }
}
