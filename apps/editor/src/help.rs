use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-editor-help-title"),
        vec![
            group(
                msg!("app-editor-help-text"),
                vec![
                    row("Ctrl/Cmd+O", msg!("app-editor-help-open-preview")),
                    row("Ctrl/Cmd+S", msg!("app-editor-help-save")),
                    row("Ctrl/Cmd+F", msg!("app-editor-help-find")),
                    row("Tab / Shift+Tab", msg!("app-editor-help-indent")),
                    row("Shift+F10", msg!("app-editor-help-menu")),
                    row("F6", msg!("app-editor-help-focus")),
                    row("F8", msg!("app-editor-help-vim")),
                    row("F1", msg!("app-editor-help-vim-help")),
                ],
            ),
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
                    row("Ctrl+S", msg!("app-editor-help-number-save-all")),
                    row("Esc", msg!("app-editor-help-settings-cancel")),
                ],
            ),
            Section::DocumentWindow,
            Section::Reading,
        ],
    )
}
