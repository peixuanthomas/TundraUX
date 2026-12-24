//! Choice and validation contracts for document commands.
use super::{
    commands::EditorMenuAction,
    text::{LineEnding, TextEncoding},
};
use crate::{Text, management::ManagementField};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub language: Option<&'static str>,
    pub tabs: bool,
    pub width: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            language: None,
            tabs: false,
            width: 4,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    GoTo { line: usize, column: usize },
    File(u64),
    Ending(LineEnding),
    Encoding(TextEncoding, bool),
    Options,
}

pub struct Context<'a> {
    pub options: &'a Options,
    pub position: &'a dyn Fn() -> Option<(usize, usize)>,
    pub files: &'a dyn Fn() -> Vec<u64>,
    pub ending: &'a dyn Fn() -> String,
    pub encoding: &'a str,
}

pub trait Dialog: Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> String;
    fn message(&self) -> String;
    fn dismiss_only(&self) -> bool;
    fn is_file_list(&self) -> bool;
    fn submit_label(&self) -> String;
    fn is_choice(&self) -> bool;
    fn value_label(&self, value: &str) -> String;
    fn fields(&self, context: Context<'_>) -> Vec<ManagementField>;
    fn submit(&self, options: &mut Options, value: &str) -> Result<Option<Change>, Text>;
}

pub struct Rules {
    pub from_id: fn(&str) -> Option<&'static dyn Dialog>,
    pub open: fn(EditorMenuAction, bool) -> Option<&'static dyn Dialog>,
    pub language_path: fn(&Options) -> Option<&'static str>,
    pub language_label: fn(&Options, Option<&str>) -> String,
    pub indent_label: fn(&Options) -> String,
    pub line_ending_label: fn(LineEnding, bool) -> String,
}
