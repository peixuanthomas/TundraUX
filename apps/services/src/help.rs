use tundra_sdk::help::{Help, Section, group, row, shortcuts};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-services-help-title"),
        vec![
            group(
                msg!("app-services-help-actions"),
                vec![
                    row(
                        shortcuts(super::ACTIONS, &["start", "stop", "restart"]),
                        msg!("app-services-help-batch-state"),
                    ),
                    row(
                        shortcuts(super::ACTIONS, &["enable", "disable"]),
                        msg!("app-services-help-batch-startup"),
                    ),
                    row(
                        shortcuts(super::ACTIONS, &["view_logs"]),
                        msg!("app-services-help-logs"),
                    ),
                    row("", msg!("app-services-help-batch-more")),
                ],
            ),
            Section::ListSelection,
            Section::ManagementList,
            Section::Workspace,
            Section::Reading,
        ],
    )
}
