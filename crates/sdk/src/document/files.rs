//! File access decisions and native save results for document workspaces.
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
