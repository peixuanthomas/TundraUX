use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-explorer-help-title"),
        vec![
            group(
                msg!("app-explorer-help-files"),
                vec![
                    row("↑ / ↓", msg!("app-explorer-help-rows")),
                    row("Enter", msg!("app-explorer-help-open")),
                    row("← / →", msg!("app-explorer-help-history")),
                    row("Backspace / Alt+↑", msg!("app-explorer-help-parent")),
                    row("Ctrl/Cmd+L", msg!("app-explorer-help-address")),
                    row("S / Ctrl/Cmd+F", msg!("app-explorer-help-search")),
                    row("Tab / Shift+Tab", msg!("app-explorer-help-focus")),
                    row("Esc", msg!("app-explorer-help-escape")),
                    row("F5", msg!("app-explorer-help-refresh")),
                    row("F6", msg!("app-explorer-help-sort")),
                    row("O", msg!("app-explorer-help-options")),
                ],
            ),
            group(
                msg!("app-explorer-help-change"),
                vec![
                    row("N / F", msg!("app-explorer-help-new")),
                    row("T", msg!("app-explorer-help-new-file")),
                    row("F2 / R", msg!("app-explorer-help-rename")),
                    row("Del / D", msg!("app-explorer-help-delete")),
                    row("C / Ctrl/Cmd+C", msg!("app-explorer-help-copy")),
                    row("X / Ctrl/Cmd+X", msg!("app-explorer-help-cut")),
                    row("V / Ctrl/Cmd+V", msg!("app-explorer-help-paste")),
                    row("Ctrl/Cmd+Z", msg!("app-explorer-help-undo")),
                    row("Shift+F10", msg!("app-explorer-help-menu")),
                    row("R", msg!("app-explorer-help-trash-restore")),
                ],
            ),
            group(
                msg!("app-explorer-help-selection"),
                vec![
                    row(
                        "Space / Shift+Enter",
                        msg!("app-explorer-help-selection-toggle"),
                    ),
                    row("Enter", msg!("app-explorer-help-select-mode")),
                    row("Shift+↑ / Shift+↓", msg!("app-explorer-help-extend")),
                    row("Ctrl/Cmd+A", msg!("app-explorer-help-select-all")),
                    row("Ctrl/Cmd+I", msg!("app-explorer-help-invert")),
                    row("Ctrl/Cmd+Shift+A", msg!("app-explorer-help-clear")),
                ],
            ),
            group(
                msg!("app-explorer-help-picker"),
                vec![
                    row("F10", msg!("app-explorer-help-save")),
                    row("Esc", msg!("app-explorer-help-picker-back")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
