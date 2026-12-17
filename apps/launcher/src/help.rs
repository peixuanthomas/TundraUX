use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-launcher-help-title"),
        vec![
            group(
                msg!("app-launcher-help-search"),
                vec![
                    row("Ctrl/Cmd+F", msg!("app-launcher-help-focus")),
                    row("Tab / Shift+Tab", msg!("app-launcher-help-search-results")),
                    row("↓", msg!("app-launcher-help-down")),
                    row("Enter", msg!("app-launcher-help-open")),
                    row("Esc", msg!("app-launcher-help-back")),
                ],
            ),
            group(
                msg!("app-launcher-help-results"),
                vec![
                    row("← → ↑ ↓", msg!("app-launcher-help-move")),
                    row("PgUp / PgDn", msg!("app-launcher-help-page")),
                    row("V", msg!("app-launcher-help-view")),
                    row("F4", msg!("app-launcher-help-settings")),
                    row("Ins", msg!("app-launcher-help-add")),
                    row("Del", msg!("app-launcher-help-remove")),
                    row("R / F5", msg!("app-launcher-help-refresh")),
                    row("F2", msg!("app-launcher-help-organize")),
                    row("Shift+← / Shift+→", msg!("app-launcher-help-reorder")),
                ],
            ),
            Section::Reading,
        ],
    )
}
