use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-system-status-help-title"),
        vec![
            group(
                msg!("app-system-status-help-dashboard"),
                vec![
                    row("← → ↑ ↓", msg!("app-system-status-help-select")),
                    row("Enter / Space", msg!("app-system-status-help-open")),
                    row("E", msg!("app-system-status-help-edit")),
                    row("R / F5", msg!("app-system-status-help-refresh")),
                    row("H", msg!("app-system-status-help-diagnostics")),
                ],
            ),
            group(
                msg!("app-system-status-help-editing"),
                vec![
                    row(
                        msg!("app-system-status-help-key-shift-arrows"),
                        msg!("app-system-status-help-move"),
                    ),
                    row("A", msg!("app-system-status-help-add")),
                    row("S", msg!("app-system-status-help-cycle")),
                    row("F4", msg!("app-system-status-help-size")),
                    row("Del / Backspace", msg!("app-system-status-help-remove")),
                    row("Ctrl+S", msg!("app-system-status-help-save")),
                    row("Esc", msg!("app-system-status-help-cancel")),
                ],
            ),
            group(
                msg!("app-system-status-help-detail"),
                vec![
                    row("↑ / ↓", msg!("app-system-status-help-rows")),
                    row("C / M", msg!("app-system-status-help-processes")),
                    row("Esc", msg!("app-system-status-help-return")),
                    row("F / A", msg!("app-system-status-help-diagnostic-repair")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
