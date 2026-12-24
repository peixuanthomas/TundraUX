//! File attributes and localized property rows.
use std::path::Path;

use super::ExplorerEntryKind;
use crate::{Text, settings::ExplorerSizeFormat};

#[derive(Default)]
pub struct Attributes {
    pub readonly: bool,
    pub hidden: bool,
    pub system: bool,
    pub archive: bool,
    pub symlink: bool,
    pub junction: bool,
    pub reparse: bool,
    pub shortcut: bool,
}

pub struct Item<'a> {
    pub name: &'a str,
    pub path: &'a Path,
    pub kind: ExplorerEntryKind,
    pub type_label: Text,
    pub size: u64,
    pub modified: Option<String>,
    pub attributes: Vec<String>,
    pub original: Option<&'a Path>,
    pub policy: Option<&'a str>,
}

pub struct Dialog {
    pub title: Text,
    pub rows: Vec<(Text, Text)>,
    pub close: Text,
}

pub struct PropertyRules {
    pub size_label: fn(u64, ExplorerSizeFormat) -> String,
    pub labels: fn(&Attributes) -> Vec<String>,
    pub dialog: fn(Option<Item<'_>>, usize, bool, ExplorerSizeFormat) -> Dialog,
}
