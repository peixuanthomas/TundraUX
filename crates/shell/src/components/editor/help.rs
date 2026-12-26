use tundra_sdk::document::{
    commands::{
        EditorMenuAction::{FindNext, FindPrevious, ToggleVim, Toolbar},
        editing_help,
    },
    text::EditorToolbarAction::{Find, Open, Save},
};
use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    let mut editing = editing_help(&[
        (Toolbar(Open), "app-editor-help-open-preview"),
        (Toolbar(Save), "app-editor-help-save"),
        (Toolbar(Find), "app-editor-help-find"),
        (FindNext, "app-editor-help-find-next"),
        (FindPrevious, "app-editor-help-find-previous"),
    ]);
    editing.extend([
        row("Tab / Shift+Tab", msg!("app-editor-help-indent")),
        row("Shift+F10", msg!("app-editor-help-menu")),
        row("F6", msg!("app-editor-help-focus")),
        ToggleVim
            .command()
            .unwrap()
            .help(msg!("app-editor-help-vim")),
        row("F1", msg!("app-editor-help-vim-help")),
    ]);
    Help::new(
        msg!("app-editor-help-title"),
        vec![
            group(msg!("app-editor-help-text"), editing),
            group(
                msg!("app-editor-help-preview"),
                vec![
                    row("R", msg!("app-editor-help-reload")),
                    row("PgUp / PgDn", msg!("app-editor-help-scroll-picture")),
                    row("Home / End", msg!("app-editor-help-preview-ends")),
                    row("+ / = / -", msg!("app-editor-help-zoom-picture")),
                    row("← → ↑ ↓", msg!("app-editor-help-pan-preview")),
                ],
            ),
            group(
                msg!("app-editor-help-settings"),
                vec![
                    row("Tab / Shift+Tab", msg!("app-editor-help-controls")),
                    row(
                        super::cursor::SAVE.label(),
                        msg!("app-editor-help-number-save-all"),
                    ),
                    row(
                        super::cursor::CANCEL.label(),
                        msg!("app-editor-help-settings-cancel"),
                    ),
                ],
            ),
            Section::DocumentWindow,
            Section::Reading,
        ],
    )
}
