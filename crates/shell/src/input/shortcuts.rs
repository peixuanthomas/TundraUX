use crate::{
    KeyBinding, KeyInput, ShellCommand, ShellScreen, ShellShortcut, ShortcutConflict, ShortcutScope,
};

pub fn default_shell_shortcuts() -> Vec<ShellShortcut> {
    vec![
        ShellShortcut {
            scope: ShortcutScope::Global,
            binding: KeyBinding::from(&KeyInput::from_label("Ctrl+C")),
            command: ShellCommand::Shutdown,
        },
        ShellShortcut {
            scope: ShortcutScope::Global,
            binding: KeyBinding::from(&KeyInput::from_label("Tab")),
            command: ShellCommand::FocusNext,
        },
        ShellShortcut {
            scope: ShortcutScope::Global,
            binding: KeyBinding::from(&KeyInput::from_label("Shift+Tab")),
            command: ShellCommand::FocusPrevious,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::Home),
            binding: KeyBinding::from(&KeyInput::from_label("q")),
            command: ShellCommand::RequestExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::Home),
            binding: KeyBinding::from(&KeyInput::from_label("Esc")),
            command: ShellCommand::RequestExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("y")),
            command: ShellCommand::ConfirmExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("Y")),
            command: ShellCommand::ConfirmExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("Enter")),
            command: ShellCommand::ConfirmExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("r")),
            command: ShellCommand::Restart,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("R")),
            command: ShellCommand::Restart,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("n")),
            command: ShellCommand::CancelExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("N")),
            command: ShellCommand::CancelExit,
        },
        ShellShortcut {
            scope: ShortcutScope::Screen(ShellScreen::ExitConfirm),
            binding: KeyBinding::from(&KeyInput::from_label("Esc")),
            command: ShellCommand::CancelExit,
        },
    ]
}

pub fn detect_shortcut_conflicts(shortcuts: &[ShellShortcut]) -> Vec<ShortcutConflict> {
    let mut conflicts = Vec::new();

    for (index, first) in shortcuts.iter().enumerate() {
        for second in shortcuts.iter().skip(index + 1) {
            if first.scope == second.scope
                && first.binding == second.binding
                && first.command != second.command
            {
                conflicts.push(ShortcutConflict {
                    scope: first.scope.clone(),
                    binding: first.binding.clone(),
                    first: first.command.clone(),
                    second: second.command.clone(),
                });
            }
        }
    }

    conflicts
}

pub(crate) trait AppShortcut {
    fn shortcut(&self) -> Option<tundra_sdk::help::Key>;
}

impl AppShortcut for KeyInput {
    fn shortcut(&self) -> Option<tundra_sdk::help::Key> {
        use tundra_sdk::help::Key;
        use ui::Key::*;

        let m = self.modifiers;
        if !self.is_press_like() || m.super_key || m.hyper || m.meta {
            return None;
        }
        Some(match (m.is_control(), m.alt, m.shift, &self.key) {
            (true, false, false, F(n)) => Key::CtrlFunction(*n),
            (true, false, true, F(n)) => Key::CtrlShiftFunction(*n),
            (true, false, false, Enter) => Key::CtrlEnter,
            (false, false, false, Tab) => Key::Tab,
            (false, false, true, Tab) | (false, false, _, BackTab) => Key::BackTab,
            (false, false, false, PageUp) => Key::PageUp,
            (false, false, false, PageDown) => Key::PageDown,
            (false, false, false, Home) => Key::Home,
            (false, false, false, End) => Key::End,
            (true, false, false, Char(c)) => Key::Ctrl(c.to_ascii_lowercase()),
            (true, false, true, Char(c)) => Key::CtrlShift(c.to_ascii_lowercase()),
            (false, true, false, Char(c)) => Key::Alt(c.to_ascii_lowercase()),
            (false, true, false, Up) => Key::AltUp,
            (false, true, false, Left) => Key::AltLeft,
            (false, true, false, Right) => Key::AltRight,
            (false, false, true, Left) => Key::ShiftLeft,
            (false, false, true, Right) => Key::ShiftRight,
            (false, false, true, Enter) => Key::ShiftEnter,
            (false, false, true, F(n)) => Key::ShiftFunction(*n),
            (false, false, false, F(n)) => Key::function(*n),
            (false, false, false, Space | Char(' ')) => Key::Space,
            (false, false, _, Char(c)) if c.is_ascii_graphic() => Key::letter(*c),
            (false, false, false, Insert) => Key::Insert,
            (false, false, false, Delete) => Key::Delete,
            (false, false, false, Enter) => Key::Enter,
            (false, false, false, Escape) => Key::Escape,
            (false, false, false, Backspace) => Key::Backspace,
            (false, false, false, Left) => Key::Left,
            (false, false, false, Right) => Key::Right,
            (false, false, false, Up) => Key::Up,
            (false, false, false, Down) => Key::Down,
            _ => return None,
        })
    }
}
