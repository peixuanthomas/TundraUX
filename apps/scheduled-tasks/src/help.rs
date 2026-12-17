use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-scheduled-tasks-help-title"),
        vec![
            group(
                msg!("app-scheduled-tasks-help-actions"),
                vec![
                    row("", msg!("app-scheduled-tasks-help-batch-actions")),
                    row("", msg!("app-scheduled-tasks-help-pause-notice")),
                    row("", msg!("app-scheduled-tasks-help-cron-results-notice")),
                ],
            ),
            Section::ListSelection,
            Section::ManagementList,
            Section::Workspace,
            Section::Reading,
        ],
    )
}
