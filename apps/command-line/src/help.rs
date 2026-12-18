use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-command-line-help-title"),
        vec![
            group(
                msg!("app-command-line-help-actions"),
                vec![
                    row("Ctrl+Q", msg!("app-command-line-help-close")),
                    row("Ctrl+C", msg!("app-command-line-help-interrupt")),
                    row("", msg!("app-command-line-help-terminal-native")),
                ],
            ),
            Section::TerminalOutput,
        ],
    )
}
