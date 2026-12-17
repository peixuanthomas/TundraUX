use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-logs-help-title"),
        vec![
            group(
                msg!("app-logs-help-list"),
                vec![
                    row("↑ / ↓", msg!("app-logs-help-select")),
                    bind(
                        "open",
                        &[Key::Enter, Key::letter('o')],
                        msg!("app-logs-help-open"),
                    )
                    .role(tundra_sdk::Role::Primary),
                    bind("follow", &[Key::letter('p')], msg!("app-logs-help-follow")),
                    bind(
                        "source",
                        &[Key::Left, Key::Right],
                        msg!("app-logs-help-source"),
                    ),
                    bind(
                        "refresh",
                        &[Key::letter('r'), Key::function(5)],
                        msg!("app-logs-help-refresh"),
                    ),
                    bind("folder", &[Key::letter('g')], msg!("app-logs-help-folder")),
                    bind(
                        "incident",
                        &[Key::letter('i')],
                        msg!("app-logs-help-incident"),
                    ),
                    bind("events", &[Key::letter('e')], msg!("app-logs-help-events")),
                    bind("more", &[Key::function(10)], msg!("app-logs-help-more")),
                ],
            ),
            group(
                msg!("app-logs-help-filters"),
                vec![
                    bind("filter", &[Key::letter('f')], msg!("app-logs-help-filter")),
                    bind("level", &[Key::letter('l')], msg!("app-logs-help-level")),
                    bind("module", &[Key::letter('m')], msg!("app-logs-help-module")),
                    bind("time", &[Key::letter('t')], msg!("app-logs-help-time")),
                    bind("clear", &[Key::letter('c')], msg!("app-logs-help-clear")),
                    bind("expert", &[Key::function(3)], msg!("app-logs-help-expert")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
