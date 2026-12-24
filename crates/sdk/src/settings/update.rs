//! Source and release update state and application decisions.
use super::LinuxUpdateMode;
use crate::{
    Text,
    install::{UpdateCheckResult, UpdatePhase, UpdateProgress, UpdateRelation},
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

pub struct UpdateRules {
    pub new_state: fn(LinuxUpdateMode) -> State,
    pub select_build: fn(&mut State, String) -> bool,
    pub selected_build: fn(&State) -> Option<&str>,
    pub busy: fn(&State) -> bool,
    pub next_mode: fn(LinuxUpdateMode) -> LinuxUpdateMode,
    pub begin_check: fn(&mut State, bool, bool) -> bool,
    pub checked: fn(&mut State, UpdateCheckResult),
    pub request_install: fn(&mut State, bool, bool, bool, bool) -> Result<bool, Text>,
    pub cancel_confirmation: fn(&mut State),
    pub take_confirmed: fn(&mut State, bool) -> Result<Option<UpdateCheckResult>, Text>,
    pub downloading: fn(&mut State),
    pub cancelling: fn(&mut State),
    pub cancelled: fn(&mut State),
    pub prepared: fn(&mut State),
    pub restarting: fn(&mut State),
    pub failed: fn(&mut State, Text),
    pub apply_progress: fn(&mut State, UpdateProgress) -> bool,
    pub update_relation_label: fn(&UpdateRelation) -> Text,
}
