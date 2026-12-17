use tundra_sdk::files::Action;
use tundra_sdk::help::{Help, Key, Row, Section, bind, group, row};
use tundra_sdk::{Text, msg};

fn command(action: Action, description: impl Into<Text>) -> Row {
    bind(action.id(), action.keys(), description).role(action.role())
}

pub fn help() -> Help {
    use Action::*;
    Help::new(
        msg!("app-explorer-help-title"),
        vec![
            group(
                msg!("app-explorer-help-files"),
                vec![
                    row("↑ / ↓", msg!("app-explorer-help-rows")),
                    command(Open, msg!("app-explorer-help-open")),
                    command(Back, msg!("app-explorer-action-back")),
                    command(Forward, msg!("app-explorer-action-forward")),
                    command(Up, msg!("app-explorer-help-parent")),
                    bind(
                        "address",
                        &[Key::Primary('l')],
                        msg!("app-explorer-help-address"),
                    ),
                    bind(
                        "search",
                        &[Key::letter('s'), Key::Primary('f'), Key::letter('/')],
                        msg!("app-explorer-help-search"),
                    ),
                    row("Tab / Shift+Tab", msg!("app-explorer-help-focus")),
                    row("Esc", msg!("app-explorer-help-escape")),
                    command(Refresh, msg!("app-explorer-help-refresh")),
                    command(Sort, msg!("app-explorer-help-sort")),
                    command(Options, msg!("app-explorer-help-options")),
                    bind(
                        "hidden",
                        &[Key::letter('h')],
                        msg!("app-explorer-show-hidden-files"),
                    ),
                ],
            ),
            group(
                msg!("app-explorer-help-change"),
                vec![
                    command(New, msg!("app-explorer-help-new")),
                    bind(
                        "new-text",
                        &[Key::letter('t')],
                        msg!("app-explorer-help-new-file"),
                    ),
                    command(Rename, msg!("app-explorer-help-rename")),
                    command(Delete, msg!("app-explorer-help-delete")),
                    command(Copy, msg!("app-explorer-help-copy")),
                    command(Cut, msg!("app-explorer-help-cut")),
                    command(Paste, msg!("app-explorer-help-paste")),
                    command(Undo, msg!("app-explorer-help-undo")),
                    command(Menu, msg!("app-explorer-help-menu")),
                    command(Restore, msg!("app-explorer-help-trash-restore")),
                    bind(
                        "add-to-launcher",
                        &[Key::letter('a')],
                        msg!("app-explorer-add-to-launcher"),
                    ),
                ],
            ),
            group(
                msg!("app-explorer-help-selection"),
                vec![
                    bind(
                        "toggle",
                        &[Key::Space, Key::PrimarySpace, Key::ShiftEnter],
                        msg!("app-explorer-help-selection-toggle"),
                    ),
                    row(Key::Enter.label(), msg!("app-explorer-help-select-mode")),
                    row("Shift+↑ / Shift+↓", msg!("app-explorer-help-extend")),
                    bind(
                        "select-all",
                        &[Key::Primary('a')],
                        msg!("app-explorer-help-select-all"),
                    ),
                    bind(
                        "invert-selection",
                        &[Key::Primary('i')],
                        msg!("app-explorer-help-invert"),
                    ),
                    bind(
                        "clear-selection",
                        &[Key::PrimaryShift('a')],
                        msg!("app-explorer-help-clear"),
                    ),
                ],
            ),
            group(
                msg!("app-explorer-help-picker"),
                vec![
                    bind(
                        "confirm-picker",
                        &[Key::function(10)],
                        msg!("app-explorer-help-save"),
                    ),
                    row("Esc", msg!("app-explorer-help-picker-back")),
                ],
            ),
            Section::Workspace,
            Section::Reading,
        ],
    )
}
