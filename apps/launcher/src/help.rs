use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-launcher-help-title"),
        vec![
            group(
                msg!("app-launcher-help-search"),
                vec![
                    bind(
                        "focus",
                        &[Key::Primary('f')],
                        msg!("app-launcher-help-focus"),
                    ),
                    row("Tab / Shift+Tab", msg!("app-launcher-help-search-results")),
                    row("↓", msg!("app-launcher-help-down")),
                    bind("open", &[Key::Enter], msg!("app-launcher-help-open"))
                        .role(tundra_sdk::Role::Primary),
                    row("Esc", msg!("app-launcher-help-back")),
                ],
            ),
            group(
                msg!("app-launcher-help-results"),
                vec![
                    row("← → ↑ ↓", msg!("app-launcher-help-move")),
                    row("PgUp / PgDn", msg!("app-launcher-help-page")),
                    bind("view", &[Key::letter('v')], msg!("app-launcher-help-view")),
                    bind(
                        "settings",
                        &[Key::function(4)],
                        msg!("app-launcher-help-settings"),
                    ),
                    bind("add", &[Key::Insert], msg!("app-launcher-help-add")),
                    bind("remove", &[Key::Delete], msg!("app-launcher-help-remove"))
                        .role(tundra_sdk::Role::Danger),
                    bind(
                        "refresh",
                        &[Key::letter('r'), Key::function(5)],
                        msg!("app-launcher-help-refresh"),
                    ),
                    bind(
                        "organize",
                        &[Key::function(2)],
                        msg!("app-launcher-help-organize"),
                    ),
                    bind(
                        "reorder",
                        &[Key::ShiftLeft, Key::ShiftRight],
                        msg!("app-launcher-help-reorder"),
                    ),
                ],
            ),
            Section::Reading,
        ],
    )
}
