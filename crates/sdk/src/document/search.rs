//! Search controls and UTF-8 byte ranges shared by the editor and the document engine.
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSearchControl {
    Query,
    Replacement,
    MatchCase,
    WholeWord,
    Regex,
    Previous,
    Next,
    Replace,
    ReplaceAll,
    Close,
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
