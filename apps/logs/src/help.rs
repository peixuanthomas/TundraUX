use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-logs-help-title"),
        vec![
            group(
                msg!("app-logs-help-list"),
                vec![
                    row("↑ / ↓", msg!("app-logs-help-select")),
                    row("Enter / O", msg!("app-logs-help-open")),
                    row("P", msg!("app-logs-help-follow")),
                    row("← / →", msg!("app-logs-help-source")),
                    row("R / F5", msg!("app-logs-help-refresh")),
                    row("G", msg!("app-logs-help-folder")),
                    row("F10", msg!("app-logs-help-more")),
                ],
            ),
            group(
                msg!("app-logs-help-filters"),
                vec![
                    row("F", msg!("app-logs-help-filter")),
                    row("L", msg!("app-logs-help-level")),
                    row("M", msg!("app-logs-help-module")),
                    row("T", msg!("app-logs-help-time")),
                    row("C", msg!("app-logs-help-clear")),
                    row("F3", msg!("app-logs-help-expert")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
