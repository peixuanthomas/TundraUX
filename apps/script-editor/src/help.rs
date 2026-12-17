use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-script-editor-help-title"),
        vec![
            group(
                msg!("app-script-editor-help-debug-actions"),
                vec![
                    row("Ctrl+F5", msg!("app-script-editor-help-run")),
                    row("F5", msg!("app-script-editor-help-debug")),
                    row("Shift+F5", msg!("app-script-editor-help-stop")),
                    row("F9", msg!("app-script-editor-help-breakpoint")),
                    row("F7", msg!("app-script-editor-help-step")),
                    row("F11 / Shift+F11", msg!("app-script-editor-help-functions")),
                    row("F8", msg!("app-script-editor-help-vim")),
                    row("F10", msg!("app-script-editor-help-menu")),
                ],
            ),
            group(
                msg!("app-script-editor-help-debug-panes"),
                vec![
                    row("F6 / Shift+F6", msg!("app-script-editor-help-panes")),
                    row("Tab / Shift+Tab", msg!("app-script-editor-help-controls")),
                    row("Enter", msg!("app-script-editor-help-expression")),
                    row("Ctrl+Enter", msg!("app-script-editor-help-evaluate")),
                ],
            ),
            Section::TerminalOutput,
            group(
                msg!("app-script-editor-help-margin"),
                vec![row("", msg!("app-script-editor-help-markers"))],
            ),
            Section::DocumentWindow,
            Section::Reading,
        ],
    )
}
