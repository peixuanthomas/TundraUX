//! File access decisions and native save results for document workspaces.
use crate::{Text, files::FileTypes};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Editable,
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reload {
    Log { path: PathBuf },
    DiagnosticsReport { path: PathBuf },
}

impl Reload {
    pub fn path(&self) -> &Path {
        match self {
            Self::Log { path } | Self::DiagnosticsReport { path } => path,
        }
    }
}

pub enum Target {
    Configuration,
    Document(Open),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Open {
    pub access: Access,
    pub reload: Option<Reload>,
    pub diagnostics: bool,
}

#[derive(Debug)]
pub enum SaveError {
    ExternalModification,
    Write(String),
}

pub struct Rules {
    pub file: fn(&Path, FileTypes, bool) -> Target,
    pub diagnostics: fn(Reload) -> Open,
    pub check_replacement: fn(&Open, bool, bool, bool) -> Result<(), Text>,
    pub reason: fn(&SaveError) -> Text,
    pub save_error: fn(&SaveError, &Path, bool) -> Text,
    pub saved: fn(&Path) -> Text,
    pub opened: fn(&Path, bool) -> Text,
    pub reloaded: fn(&Path) -> Text,
}
