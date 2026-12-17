use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-settings-help-title"),
        vec![
            group(
                msg!("app-settings-help-browse"),
                vec![
                    row("↑ / ↓", msg!("app-settings-help-adjust")),
                    row("→ / Enter", msg!("app-settings-help-enter")),
                    row("Tab / Shift+Tab", msg!("app-settings-help-focus")),
                    row("Enter", msg!("app-settings-help-open")),
                    row("← / →", msg!("app-settings-help-apps")),
                ],
            ),
            group(
                msg!("app-settings-help-number-title"),
                vec![
                    row("0–9", msg!("app-settings-help-number")),
                    row("← / →", msg!("app-settings-help-cursor")),
                    row("+ / = / -", msg!("app-settings-help-step")),
                    row("Enter", msg!("app-settings-help-number-save")),
                ],
            ),
            group(
                msg!("app-settings-help-update"),
                vec![
                    row("F5", msg!("app-settings-help-update-refresh")),
                    row("↑ / ↓", msg!("app-settings-help-update-tree")),
                    row("Enter", msg!("app-settings-help-update-confirm")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
