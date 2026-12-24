//! Localized search options and UTF-8 byte ranges shared by document applications.
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Labels {
    pub match_case: &'static str,
    pub whole_word: &'static str,
    pub regex: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOptions {
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
}
impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            regex: false,
            case_sensitive: true,
            whole_word: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub range: Range<usize>,
    pub original: String,
    pub replacement: String,
}

pub struct ReplacementPreview<'a> {
    pub summary: crate::Text,
    pub edits: &'a [Replacement],
    pub notice: Option<crate::Text>,
}

#[derive(Debug, Clone)]
pub struct PreviewTarget {
    pub selection: Option<Range<usize>>,
    pub cursor: usize,
    pub backwards: bool,
}
