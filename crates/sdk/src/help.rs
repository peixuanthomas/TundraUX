//! Keyboard help is supplied by the App. Hosts expand common interaction groups
//! and choose platform-specific key names when presenting the help.
use crate::{Role, Shortcut, Text, management::Action};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Simple(Shortcut),
    Ctrl(char),
    CtrlShift(char),
    Primary(char),
    PrimaryShift(char),
    PrimarySpace,
    Alt(char),
    ShiftFunction(u8),
    CtrlFunction(u8),
    CtrlShiftFunction(u8),
    Insert,
    Delete,
    Enter,
    ShiftEnter,
    CtrlEnter,
    Tab,
    BackTab,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Space,
    Escape,
    Left,
    Right,
    Up,
    Down,
    AltUp,
    AltLeft,
    AltRight,
    ShiftLeft,
    ShiftRight,
}

impl Key {
    pub const fn letter(key: char) -> Self {
        Self::Simple(Shortcut::Letter(key.to_ascii_lowercase()))
    }

    pub const fn function(number: u8) -> Self {
        Self::Simple(Shortcut::Function(number))
    }

    pub fn label(self) -> String {
        match self {
            Self::Simple(Shortcut::Letter(key)) => key.to_ascii_uppercase().to_string(),
            Self::Simple(Shortcut::Function(n)) => format!("F{n}"),
            Self::ShiftFunction(n) => format!("Shift+F{n}"),
            Self::CtrlFunction(n) => format!("Ctrl+F{n}"),
            Self::CtrlShiftFunction(n) => format!("Ctrl+Shift+F{n}"),
            Self::Ctrl(key) => format!("Ctrl+{}", key.to_ascii_uppercase()),
            Self::CtrlShift(key) => format!("Ctrl+Shift+{}", key.to_ascii_uppercase()),
            Self::Primary(key) => format!("Ctrl/Cmd+{}", key.to_ascii_uppercase()),
            Self::PrimaryShift(key) => format!("Ctrl/Cmd+Shift+{}", key.to_ascii_uppercase()),
            Self::Alt(key) => format!("Alt+{}", key.to_ascii_uppercase()),
            Self::PrimarySpace => "Ctrl/Cmd+Space".into(),
            Self::Insert => "Ins".into(),
            Self::Delete => "Del".into(),
            Self::Enter => "Enter".into(),
            Self::ShiftEnter => "Shift+Enter".into(),
            Self::CtrlEnter => "Ctrl+Enter".into(),
            Self::Tab => "Tab".into(),
            Self::BackTab => "Shift+Tab".into(),
            Self::Home => "Home".into(),
            Self::End => "End".into(),
            Self::PageUp => "PgUp".into(),
            Self::PageDown => "PgDn".into(),
            Self::Backspace => "Backspace".into(),
            Self::Space => "Space".into(),
            Self::Escape => "Esc".into(),
            Self::Left => "←".into(),
            Self::Right => "→".into(),
            Self::Up => "↑".into(),
            Self::Down => "↓".into(),
            Self::AltUp => "Alt+↑".into(),
            Self::AltLeft => "Alt+←".into(),
            Self::AltRight => "Alt+→".into(),
            Self::ShiftLeft => "Shift+←".into(),
            Self::ShiftRight => "Shift+→".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub id: &'static str,
    pub keys: Vec<Key>,
    pub role: Role,
}

pub fn bind(id: &'static str, keys: &[Key], description: impl Into<Text>) -> Row {
    Row {
        keys: keys
            .iter()
            .map(|key| key.label())
            .collect::<Vec<_>>()
            .join(" / ")
            .into(),
        description: description.into(),
        binding: Some(Binding {
            id,
            keys: keys.to_vec(),
            role: Role::Normal,
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    pub title: Text,
    pub sections: Vec<Section>,
}

impl Help {
    pub fn new(title: impl Into<Text>, sections: Vec<Section>) -> Self {
        Self {
            title: title.into(),
            sections,
        }
    }

    pub fn bindings(&self) -> Vec<Binding> {
        self.sections
            .iter()
            .filter_map(|section| {
                if let Section::Group { rows, .. } = section {
                    Some(rows)
                } else {
                    None
                }
            })
            .flatten()
            .filter_map(|row| row.binding.clone())
            .collect()
    }

    pub fn management(title: impl Into<Text>) -> Self {
        Self::new(
            title,
            vec![
                Section::ManagementList,
                Section::Workspace,
                Section::Reading,
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Section {
    Group { title: Text, rows: Vec<Row> },
    ListSelection,
    ManagementList,
    TerminalOutput,
    DocumentWindow,
    WindowList,
    Workspace,
    Reading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub keys: Text,
    pub description: Text,
    pub binding: Option<Binding>,
}

impl Row {
    pub fn role(mut self, role: Role) -> Self {
        if let Some(binding) = &mut self.binding {
            binding.role = role;
        }
        self
    }
}

pub fn group(title: impl Into<Text>, rows: Vec<Row>) -> Section {
    Section::Group {
        title: title.into(),
        rows,
    }
}

pub fn row(keys: impl Into<Text>, description: impl Into<Text>) -> Row {
    Row {
        keys: keys.into(),
        description: description.into(),
        binding: None,
    }
}

/// Grouped shortcuts must follow the same declarations as the commands.
pub fn shortcuts(actions: &[Action], ids: &[&str]) -> String {
    ids.iter()
        .filter_map(|id| actions.iter().find(|action| action.id == *id)?.shortcut)
        .map(|key| key.to_ascii_uppercase().to_string())
        .collect::<Vec<_>>()
        .join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_keep_aliases_roles_and_ignore_unbound_instructions() {
        let page = Help::new(
            "help",
            vec![
                group(
                    "list",
                    vec![
                        bind("refresh", &[Key::letter('R'), Key::function(5)], "update")
                            .role(Role::Primary),
                        row("", "hint"),
                    ],
                ),
                Section::Reading,
            ],
        );
        let bindings = page.bindings();
        assert_eq!(
            bindings,
            vec![Binding {
                id: "refresh",
                keys: vec![Key::letter('r'), Key::function(5)],
                role: Role::Primary
            }]
        );
        let Section::Group { rows, .. } = &page.sections[0] else {
            panic!()
        };
        assert_eq!(rows[0].keys.render_current(), "R / F5");
        assert!(rows[1].binding.is_none());
    }
}
