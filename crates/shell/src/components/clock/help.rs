use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-clock-help-title"),
        vec![
            group(
                msg!("app-clock-help-actions"),
                vec![
                    bind("new", &[Key::letter('n')], msg!("app-clock-help-new")),
                    bind(
                        "select",
                        &[Key::Up, Key::Down],
                        msg!("app-clock-help-select"),
                    ),
                    bind("manage", &[Key::letter('m')], msg!("app-clock-help-manage")),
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
                    bind(
                        "alarm",
                        &[Key::function(tundra_sdk::clock::ALARM_KEY)],
                        msg!("app-clock-help-alarm"),
                    ),
                    bind(
                        "countdown",
                        &[Key::function(tundra_sdk::clock::TIMER_KEY)],
                        msg!("app-clock-help-countdown"),
                    ),
                    row("Enter", msg!("app-clock-help-confirm")),
                    row("Esc", msg!("app-clock-help-cancel")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
