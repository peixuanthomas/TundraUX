use crate::{Text, msg};
use std::path::{Path, PathBuf};

use super::PickMode;
use crate::settings::ExplorerConfig;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExplorerQuickLocationKind {
    #[default]
    Directory,
    Volume,
    Trash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerQuickLocation {
    pub id: String,
    pub label: Text,
    pub path: PathBuf,
    pub icon_key: String,
    pub kind: ExplorerQuickLocationKind,
    pub enabled: bool,
}

impl ExplorerQuickLocation {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<Text>,
        path: impl Into<PathBuf>,
        icon_key: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            path: path.into(),
            icon_key: icon_key.into(),
            kind: ExplorerQuickLocationKind::Directory,
            enabled: true,
        }
    }

    pub fn volume(id: impl Into<String>, label: impl Into<Text>, path: impl Into<PathBuf>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            path: path.into(),
            icon_key: "drive".to_string(),
            kind: ExplorerQuickLocationKind::Volume,
            enabled: true,
        }
    }

    pub fn trash() -> Self {
        Self {
            id: "trash".to_string(),
            label: msg!("file-operation-quick-trash").into(),
            path: PathBuf::new(),
            icon_key: "trash".to_string(),
            kind: ExplorerQuickLocationKind::Trash,
            enabled: true,
        }
    }

    pub const fn is_trash(&self) -> bool {
        matches!(self.kind, ExplorerQuickLocationKind::Trash)
    }

    pub fn localized_label(&self) -> Text {
        // Explicit caller translations and raw volume names retain their identity.
        if matches!(self.label, Text::Message(_)) || self.kind == ExplorerQuickLocationKind::Volume
        {
            return self.label.clone();
        }
        match self.id.as_str() {
            "desktop" => msg!("file-operation-quick-desktop").into(),
            "documents" => msg!("file-operation-quick-documents").into(),
            "downloads" => msg!("file-operation-quick-downloads").into(),
            "pictures" => msg!("file-operation-quick-pictures").into(),
            "music" => msg!("file-operation-quick-music").into(),
            "videos" => msg!("file-operation-quick-videos").into(),
            "trash" => msg!("file-operation-quick-trash").into(),
            _ => self.label.clone(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Folders<'a> {
    pub desktop: &'a Path,
    pub documents: &'a Path,
    pub downloads: &'a Path,
    pub pictures: &'a Path,
    pub music: &'a Path,
    pub videos: &'a Path,
}

pub type Volumes = Vec<(PathBuf, Option<String>)>;

pub struct LocationRules {
    pub document_hint: fn(save: bool) -> Text,
    pub save_unavailable: fn() -> Text,
    pub save_filename: fn(&str) -> Result<&str, Text>,
    pub reopen: fn(
        bool,
        &ExplorerConfig,
        &mut dyn FnMut() -> Option<PathBuf>,
        &dyn Fn(&Path) -> bool,
    ) -> Option<PathBuf>,
    pub start: fn(Folders<'_>, Option<&Path>, &dyn Fn(&Path) -> bool) -> (PathBuf, bool),
    pub picker: for<'a> fn(Folders<'a>, &PickMode) -> Option<&'a Path>,
    pub shortcuts: fn(
        Option<Folders<'_>>,
        Option<Volumes>,
        &[ExplorerQuickLocation],
        &dyn Fn(&Path) -> bool,
    ) -> Vec<ExplorerQuickLocation>,
}
