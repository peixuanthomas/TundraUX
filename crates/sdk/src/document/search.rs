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

use crate::management::ManagementField;

pub enum Status {
    Searching,
    Matches { current: usize, count: usize },
    NoMatch,
    PreviewLimit,
}

pub struct Rules {
    pub status: fn(Status) -> crate::Text,
    pub initial_query: fn(Option<String>) -> Option<String>,
    pub fields: fn(bool, &str, &[ManagementField]) -> Vec<ManagementField>,
    pub help: fn() -> String,
    pub read: fn(&[ManagementField]) -> Query,
    pub option: fn(&str, &str) -> Option<&'static str>,
    pub inline_target: fn(bool, Option<Range<usize>>, usize) -> Option<PreviewTarget>,
    pub background_preview: fn(usize) -> bool,
    pub preview: fn(&[Replacement]) -> Result<ReplacementPreview<'_>, crate::Text>,
}

pub struct Query {
    pub text: String,
    pub options: SearchOptions,
    pub backwards: bool,
    pub replacement: String,
    pub current: bool,
}

impl Query {
    pub fn target(&self, selection: Option<Range<usize>>, cursor: usize) -> Option<PreviewTarget> {
        self.current.then_some(PreviewTarget {
            selection,
            cursor,
            backwards: self.backwards,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview<T> {
    generation: u64,
    pub revision: u64,
    pub data: T,
}

impl<T> Preview<T> {
    pub fn new(generation: u64, revision: u64, data: T) -> Self {
        Self {
            generation,
            revision,
            data,
        }
    }

    pub fn current(&self, generation: u64, revision: Option<u64>) -> bool {
        self.generation == generation && revision == Some(self.revision)
    }
}
