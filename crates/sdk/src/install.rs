//! Shared installation progress, browser recovery options and version history.
use std::sync::Arc;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateRelation {
    Identical,
    Behind { remote_ahead: u64 },
    Ahead { local_ahead: u64 },
    Diverged { remote_ahead: u64, local_ahead: u64 },
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateCommit {
    pub sha: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub release: Option<ReleaseUpdate>,
    pub default_branch: String,
    pub head_sha: String,
    pub relation: UpdateRelation,
    pub commits: Vec<UpdateCommit>,
    pub git_tree: Option<Result<Arc<[UpdateGitRow]>, String>>,
}

impl UpdateCheckResult {
    pub fn git_rows(&self) -> &[UpdateGitRow] {
        self.git_tree
            .as_ref()
            .and_then(|tree| tree.as_ref().ok())
            .map_or(&[], Arc::as_ref)
    }

    pub fn for_selected_build(&self, sha: &str) -> Option<Self> {
        if sha != self.head_sha
            && (self.release.is_some()
                || !self
                    .git_rows()
                    .iter()
                    .any(|row| row.commit.as_ref().is_some_and(|commit| commit.sha == sha)))
        {
            return None;
        }
        let mut target = self.clone();
        target.head_sha = sha.to_owned();
        Some(target)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseUpdate {
    pub version: String,
    pub archive_name: String,
    pub archive_url: String,
    pub checksum_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePhase {
    Checking,
    Downloading,
    CheckingToolchain,
    Compiling,
    Staging,
    PreparingReplacement,
    WaitingForRestart,
    Cancelling,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateProgress {
    pub phase: UpdatePhase,
    pub message: String,
    pub detail: UpdateProgressDetail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateProgressDetail {
    Status,
    Download {
        received: u64,
        total: Option<u64>,
        finished: bool,
    },
    Compilation {
        completed: u64,
        total: Option<u64>,
        finished: bool,
    },
    Output,
}
