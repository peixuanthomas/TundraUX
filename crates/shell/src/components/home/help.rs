use tundra_sdk::help::{Help, Key, Section, bind, group, row};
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
                    bind(
                        "open",
                        &[Key::Enter, Key::Space],
                        msg!("app-home-help-entries"),
                    )
                    .role(tundra_sdk::Role::Primary),
                    row("Tab / Shift+Tab", msg!("app-home-help-focus")),
                    bind("organize", &[Key::function(2)], msg!("app-home-help-edit")),
                    bind(
                        "power",
                        &[Key::Escape, Key::letter('q')],
                        msg!("app-home-help-power"),
                    ),
                ],
            ),
            group(
                msg!("app-home-help-editing"),
                vec![
                    bind(
                        "reorder",
                        &[Key::ShiftLeft, Key::ShiftRight],
                        msg!("app-home-help-reorder"),
                    ),
                    bind(
                        "organize",
                        &[Key::function(2)],
                        msg!("app-home-help-finish"),
                    ),
                    row("Esc", msg!("app-home-help-edit-cancel")),
                ],
            ),
            Section::WindowList,
            Section::Reading,
        ],
    )
}
