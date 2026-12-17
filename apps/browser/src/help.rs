use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-browser-help-title"),
        vec![
            group(
                msg!("app-browser-help-actions"),
                vec![row("", msg!("app-browser-help-commands"))],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
