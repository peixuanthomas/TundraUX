//! Choice and validation contracts for document commands.
use super::text::{LineEnding, TextEncoding};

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
