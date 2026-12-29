use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-settings-help-title"),
        vec![
            group(
                msg!("app-settings-help-browse"),
                vec![
                    bind(
                        "adjust",
                        &[Key::Up, Key::Down],
                        msg!("app-settings-help-adjust"),
                    ),
                    row("→ / Enter", msg!("app-settings-help-enter")),
                    row("Tab / Shift+Tab", msg!("app-settings-help-focus")),
                    bind("open", &[Key::Enter], msg!("app-settings-help-open"))
                        .role(tundra_sdk::Role::Primary),
                    row("← / →", msg!("app-settings-help-apps")),
                ],
            ),
            group(
                msg!("app-settings-help-default-apps"),
                vec![
                    row("Enter", msg!("app-settings-help-search-suffix")),
                    row(
                        "Space / Shift+Enter",
                        msg!("app-settings-help-select-suffix"),
                    ),
                    row("Tab / Shift+Tab", msg!("app-settings-help-edit-suffix")),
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
                    bind(
                        "update-refresh",
                        &[Key::function(5)],
                        msg!("app-settings-help-update-refresh"),
                    ),
                    row("↑ / ↓", msg!("app-settings-help-update-tree")),
                    row("Enter", msg!("app-settings-help-update-confirm")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
