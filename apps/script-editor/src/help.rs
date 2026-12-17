use tundra_sdk::document::commands::{
    EditorMenuAction::{FindNext, FindPrevious, ToggleVim},
    editing_help,
};
use tundra_sdk::document::script::{BREAKPOINT_KEY, ScriptAction as Action};
use tundra_sdk::help::{Help, Section, bind, group, row};
use tundra_sdk::msg;

pub fn help() -> Help {
    Help::new(
        msg!("app-script-editor-help-title"),
        vec![
            group(
                msg!("app-script-editor-help-debug-actions"),
                vec![
                    bind(
                        "script.run",
                        &[Action::Run.shortcut().unwrap()],
                        msg!("app-script-editor-help-run"),
                    ),
                    bind(
                        "script.debug",
                        &[Action::Debug.shortcut().unwrap()],
                        msg!("app-script-editor-help-debug"),
                    ),
                    bind(
                        "script.stop",
                        &[Action::Stop.shortcut().unwrap()],
                        msg!("app-script-editor-help-stop"),
                    ),
                    bind(
                        "script.breakpoint",
                        &[BREAKPOINT_KEY],
                        msg!("app-script-editor-help-breakpoint"),
                    ),
                    bind(
                        "script.step",
                        &[Action::Next.shortcut().unwrap()],
                        msg!("app-script-editor-help-step"),
                    ),
                    bind(
                        "script.functions",
                        &[
                            Action::Step.shortcut().unwrap(),
                            Action::Finish.shortcut().unwrap(),
                        ],
                        msg!("app-script-editor-help-functions"),
                    ),
                    ToggleVim
                        .command()
                        .unwrap()
                        .help(msg!("app-script-editor-help-vim")),
                    row("F10", msg!("app-script-editor-help-menu")),
                ],
            ),
            group(
                msg!("app-script-editor-help-debug-panes"),
                vec![
                    row("F6 / Shift+F6", msg!("app-script-editor-help-panes")),
                    row("Tab / Shift+Tab", msg!("app-script-editor-help-controls")),
                    bind(
                        "script.expression",
                        &[Action::Examine.shortcut().unwrap()],
                        msg!("app-script-editor-help-expression"),
                    ),
                    bind(
                        "script.evaluate",
                        &[Action::Evaluate.shortcut().unwrap()],
                        msg!("app-script-editor-help-evaluate"),
                    ),
                ],
            ),
            group(
                msg!("app-script-editor-help-edit"),
                editing_help(&[
                    (FindNext, "app-script-editor-help-find-next"),
                    (FindPrevious, "app-script-editor-help-find-previous"),
                ]),
            ),
            Section::TerminalOutput,
            group(
                msg!("app-script-editor-help-margin"),
                vec![row("", msg!("app-script-editor-help-markers"))],
            ),
            Section::DocumentWindow,
            Section::Reading,
        ],
    )
}
