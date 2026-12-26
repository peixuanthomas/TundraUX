use tundra_sdk::help::{Help, Key, Section, bind, group};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-setup-help-title"),
        vec![
            group(
                msg!("app-setup-help-steps"),
                vec![
                    bind(
                        "submit",
                        &[Key::function(10), Key::CtrlEnter],
                        msg!("app-setup-help-submit"),
                    ),
                    bind("enter", &[Key::Enter], msg!("app-setup-help-enter")),
                    bind(
                        "back",
                        &[Key::AltLeft, Key::Escape],
                        msg!("app-setup-help-back"),
                    ),
                    bind(
                        "defaults",
                        &[Key::function(9)],
                        msg!("app-setup-help-defaults"),
                    ),
                ],
            ),
            group(
                msg!("app-setup-help-options"),
                vec![
                    bind(
                        "focus",
                        &[Key::Tab, Key::BackTab],
                        msg!("app-setup-help-focus"),
                    ),
                    bind(
                        "choice",
                        &[Key::Left, Key::Right],
                        msg!("app-setup-help-choice"),
                    ),
                    bind("list", &[Key::Up, Key::Down], msg!("app-setup-help-list")),
                    bind(
                        "page",
                        &[Key::PageUp, Key::PageDown],
                        msg!("app-setup-help-page"),
                    ),
                    bind("ends", &[Key::Home, Key::End], msg!("app-setup-help-ends")),
                    bind("activate", &[Key::Space], msg!("app-setup-help-activate")),
                ],
            ),
            Section::Reading,
        ],
    )
}
