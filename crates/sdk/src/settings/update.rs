//! Source and release update state and application decisions.
use super::LinuxUpdateMode;
use crate::{
    Text,
    install::{UpdateCheckResult, UpdatePhase},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meter {
    pub percent: Option<u16>,
    pub label: Text,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub download: Option<Meter>,
    pub compilation: Option<Meter>,
    pub output: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub mode: LinuxUpdateMode,
    pub activity: Option<Activity>,
    pub check_result: Option<UpdateCheckResult>,
    pub selected_sha: Option<String>,
    pub phase: Option<UpdatePhase>,
    pub status: Text,
    pub error: Option<Text>,
    pub confirmed_sha: Option<String>,
    pub busy: bool,
}
