use tundra_sdk::help::{Help, Section, group, row, shortcuts};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-processes-help-title"),
        vec![
            group(
                msg!("app-processes-help-actions"),
                vec![
                    row(
                        shortcuts(super::ACTIONS, &["stop", "cont"]),
                        msg!("app-processes-help-batch-state"),
                    ),
                    row(
                        shortcuts(super::ACTIONS, &["term", "kill"]),
                        msg!("app-processes-help-batch-stop"),
                    ),
                    row(
                        shortcuts(super::ACTIONS, &["nice"]),
                        msg!("app-processes-help-batch-priority"),
                    ),
                ],
            ),
            Section::ListSelection,
            Section::ManagementList,
            Section::Workspace,
            Section::Reading,
        ],
    )
}
