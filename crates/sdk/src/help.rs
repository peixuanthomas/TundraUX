//! Keyboard help is supplied by the App. Hosts expand common interaction groups
//! and choose platform-specific key names when presenting the help.
use crate::{Text, management::Action};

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
