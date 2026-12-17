use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-setup-help-title"),
        vec![
            group(
                msg!("app-setup-help-steps"),
                vec![
                    row("F10 / Ctrl+Enter", msg!("app-setup-help-submit")),
                    row("Enter", msg!("app-setup-help-enter")),
                    row("Alt+← / Esc", msg!("app-setup-help-back")),
                    row("F9", msg!("app-setup-help-defaults")),
                ],
            ),
            group(
                msg!("app-setup-help-options"),
                vec![
                    row("Tab / Shift+Tab", msg!("app-setup-help-focus")),
                    row("← / →", msg!("app-setup-help-choice")),
                    row("↑ / ↓", msg!("app-setup-help-list")),
                    row("PgUp / PgDn", msg!("app-setup-help-page")),
                    row("Home / End", msg!("app-setup-help-ends")),
                    row("Space", msg!("app-setup-help-activate")),
                ],
            ),
            Section::Reading,
        ],
    )
}
