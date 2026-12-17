//! Shared installation progress, browser recovery options and version history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Phase {
    #[default]
    Checking,
    Downloading,
    Extracting,
    Verifying,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Progress {
    pub phase: Phase,
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Recovery {
    pub can_reinstall: bool,
    pub can_rollback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Release {
    pub version: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateGitCommit {
    pub sha: String,
    pub branches: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateGitRow {
    pub graph: String,
    pub commit: Option<UpdateGitCommit>,
}
