use tundra_sdk::help::{Help, Section, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-home-help-title"),
        vec![
            group(
                msg!("app-home-help-shortcuts"),
                vec![
                    row("← → ↑ ↓", msg!("app-home-help-move")),
                    row("Home / End", msg!("app-home-help-ends")),
                    row("Enter / Space", msg!("app-home-help-entries")),
                    row("Tab / Shift+Tab", msg!("app-home-help-focus")),
                    row("F2", msg!("app-home-help-edit")),
                    row("Esc / q", msg!("app-home-help-power")),
                ],
            ),
            group(
                msg!("app-home-help-editing"),
                vec![
                    row("Shift+← / Shift+→", msg!("app-home-help-reorder")),
                    row("F2", msg!("app-home-help-finish")),
                    row("Esc", msg!("app-home-help-edit-cancel")),
                ],
            ),
            Section::WindowList,
            Section::Reading,
        ],
    )
}
