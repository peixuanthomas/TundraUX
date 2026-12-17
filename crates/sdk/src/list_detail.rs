use crate::Text;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub current: Option<String>,
    /// An empty batch is different from the current row in single selection.
    pub batch: Option<BTreeSet<String>>,
    pub mode: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub cells: Vec<String>,
    pub summary: String,
    pub details: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Function(u8),
    Letter(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Normal,
    Primary,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: Text,
    pub shortcut: Option<Shortcut>,
    pub role: Role,
    pub disabled: Option<Text>,
    /// Offer this action on the successful task result as well as on the page.
    pub completion_action: bool,
}

impl Command {
    pub fn new(id: impl Into<String>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            role: Role::Normal,
            disabled: None,
            completion_action: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub title: Text,
    pub items: Vec<(String, String)>,
}

#[derive(Default)]
pub struct ListDetail<'a> {
    pub id: &'static str,
    pub revision: u64,
    pub categories: Vec<Command>,
    pub active: &'a str,
    pub columns: &'a [String],
    pub rows: &'a [Record],
    pub selection: Selection,
    pub multi: bool,
    pub filter: &'a str,
    pub focus_search: bool,
    pub refresh: Option<Command>,
    pub actions: Vec<Command>,
    pub choice: Option<&'a Choice>,
    pub status: Option<Text>,
    pub empty: Option<Text>,
    pub loading: bool,
}
