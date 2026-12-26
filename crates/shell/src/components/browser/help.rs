use tundra_sdk::help::{Help, Key, Section, bind, group, row};
use tundra_sdk::msg;

pub(crate) fn page_command(id: &str) -> bool {
    matches!(id, "refresh" | "back" | "forward")
}

pub(crate) fn page_help() -> Help {
    let mut help = help();
    help.title = msg!("app-browser-page").into();
    for section in &mut help.sections {
        if let Section::Group { rows, .. } = section {
            rows.retain(|row| row.binding.as_ref().is_some_and(|b| page_command(b.id)));
        }
    }
    help
}

pub fn help() -> Help {
    Help::new(
        msg!("app-browser-help-title"),
        vec![
            group(
                msg!("app-browser-help-actions"),
                vec![
                    bind(
                        "address",
                        &[Key::Ctrl('l')],
                        msg!("app-browser-help-address"),
                    ),
                    bind("new-tab", &[Key::Ctrl('t')], msg!("app-browser-help-tab")),
                    bind("find", &[Key::Ctrl('f')], msg!("app-browser-help-find")),
                    bind(
                        "refresh",
                        &[Key::Ctrl('r'), Key::function(5)],
                        msg!("app-browser-help-refresh"),
                    ),
                    bind("bookmark", &[Key::Ctrl('d')], msg!("app-browser-star")),
                    bind(
                        "downloads",
                        &[Key::Ctrl('j')],
                        msg!("app-browser-downloads"),
                    ),
                    bind(
                        "zoom-in",
                        &[Key::Ctrl('+'), Key::Ctrl('=')],
                        msg!("app-browser-help-zoom-in"),
                    ),
                    bind(
                        "zoom-out",
                        &[Key::Ctrl('-')],
                        msg!("app-browser-help-zoom-out"),
                    ),
                    bind("back", &[Key::AltLeft], msg!("app-browser-help-back")),
                    bind(
                        "forward",
                        &[Key::AltRight],
                        msg!("app-browser-help-forward"),
                    ),
                    row("", msg!("app-browser-help-commands")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
