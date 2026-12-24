use super::KeyInput;
use tundra_sdk::management::ListCommand;

/// Converts terminal key reports to the shortcuts declared with the page.
pub trait AppShortcut {
    fn shortcut(&self) -> Option<tundra_sdk::help::Key>;

    fn list_command(&self) -> Option<ListCommand> {
        self.shortcut().and_then(ListCommand::from_key)
    }
}

impl AppShortcut for KeyInput {
    fn shortcut(&self) -> Option<tundra_sdk::help::Key> {
        use crate::Key::*;
        use tundra_sdk::help::Key;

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
