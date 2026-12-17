use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-clock-help-title"),
        vec![
            group(
                msg!("app-clock-help-actions"),
                vec![
                    row("N", msg!("app-clock-help-new")),
                    row("↑ / ↓", msg!("app-clock-help-select")),
                    row("M", msg!("app-clock-help-manage")),
                    row("", msg!("app-clock-help-guest")),
                ],
            ),
            group(
                msg!("app-clock-help-form"),
                vec![
                    row("Tab / Shift+Tab", msg!("app-clock-help-fields")),
                    row("0–9", msg!("app-clock-help-input")),
                    row("← / →", msg!("app-clock-help-cursor")),
                    row("+ / -", msg!("app-clock-help-step")),
                    row("F3", msg!("app-clock-help-alarm")),
                    row("F4", msg!("app-clock-help-countdown")),
                    row("Enter", msg!("app-clock-help-confirm")),
                    row("Esc", msg!("app-clock-help-cancel")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
