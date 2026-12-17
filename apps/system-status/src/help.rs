use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-system-status-help-title"),
        vec![
            group(
                msg!("app-system-status-help-dashboard"),
                vec![
                    row("← → ↑ ↓", msg!("app-system-status-help-select")),
                    bind(
                        "open",
                        &[Key::Enter, Key::Space],
                        msg!("app-system-status-help-open"),
                    )
                    .role(tundra_sdk::Role::Primary),
                    bind(
                        "edit",
                        &[Key::letter('e')],
                        msg!("app-system-status-help-edit"),
                    ),
                    bind(
                        "refresh",
                        &[Key::letter('r'), Key::function(5)],
                        msg!("app-system-status-help-refresh"),
                    ),
                    bind(
                        "diagnostics",
                        &[Key::letter('h')],
                        msg!("app-system-status-help-diagnostics"),
                    ),
                ],
            ),
            group(
                msg!("app-system-status-help-editing"),
                vec![
                    row(
                        msg!("app-system-status-help-key-shift-arrows"),
                        msg!("app-system-status-help-move"),
                    ),
                    bind(
                        "add",
                        &[Key::letter('a')],
                        msg!("app-system-status-help-add"),
                    ),
                    bind(
                        "cycle",
                        &[Key::letter('s')],
                        msg!("app-system-status-help-cycle"),
                    ),
                    bind(
                        "size",
                        &[Key::function(4)],
                        msg!("app-system-status-help-size"),
                    ),
                    bind(
                        "remove",
                        &[Key::Delete, Key::Backspace],
                        msg!("app-system-status-help-remove"),
                    )
                    .role(tundra_sdk::Role::Danger),
                    bind(
                        "save",
                        &[Key::Ctrl('s')],
                        msg!("app-system-status-help-save"),
                    ),
                    bind(
                        "cancel",
                        &[Key::Escape],
                        msg!("app-system-status-help-cancel"),
                    ),
                ],
            ),
            group(
                msg!("app-system-status-help-detail"),
                vec![
                    row("↑ / ↓", msg!("app-system-status-help-rows")),
                    bind(
                        "processes",
                        &[Key::letter('c'), Key::letter('m')],
                        msg!("app-system-status-help-processes"),
                    ),
                    row("Esc", msg!("app-system-status-help-return")),
                    row("F / A", msg!("app-system-status-help-diagnostic-repair")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
