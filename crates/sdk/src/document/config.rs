//! Private configuration documents exchanged with the system configuration service.
use super::commands::EditorConfigAction as Action;
use crate::{
    Text,
    management::{ManagementField as Field, Values},
};
use std::path::{Path, PathBuf};

/// A proposed configuration, never an instruction to write it without review.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConfigDraft {
    /// Source used to build a draft. The editor compares this before applying it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub expected_content: Option<String>,
    pub path: PathBuf,
    pub content: String,
    pub validator: String,
    pub service: Option<String>,
    pub scope: String,
}

/// Delivered over the private operation connection, never rendered as a log.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConfigDocument {
    pub path: PathBuf,
    pub content: String,
    pub version: String,
    pub existed: bool,
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
    pub validator: String,
    pub check: ConfigCheck,
    pub backup_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ConfigCheck {
    #[default]
    NotChecked,
    Passed,
    Unavailable(String),
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub path: Option<PathBuf>,
    pub document: Option<ConfigDocument>,
    pub draft: Option<ConfigDraft>,
    pub properties: Values,
    pub service: Option<String>,
    pub scope: String,
    pub compare_path: Option<String>,
    pub restore_id: Option<String>,
    pub restore_text: Option<String>,
    pub restore_removes: bool,
    pub checked_content: Option<String>,
    pub check: ConfigCheck,
}

pub enum Effect {
    Form(&'static str, String, Vec<Field>),
    Request(&'static str, Values),
    Open(PathBuf),
    Logs(String, String),
    Replace(String),
    Preview,
    Status(Text),
}

/// Review decisions and labels supplied by the application. The platform owns the actual write.
pub struct Rules {
    pub open: fn(PathBuf) -> State,
    pub from_draft: fn(ConfigDraft) -> State,
    pub save_as: fn(PathBuf, String) -> State,
    pub from_fields: fn(Values) -> Option<State>,
    pub check_document_change: fn(&State) -> Result<(), Text>,
    pub save_action: fn(&State, &Path) -> Option<Action>,
    pub check_open: fn(&State, bool) -> Result<(), Text>,
    pub title: fn(&str) -> String,
    pub submit_label: fn(&str) -> String,
    pub activate: fn(&State, Action) -> Option<Effect>,
    pub failure: fn(&mut State, bool, String) -> Effect,
    pub history: fn(&State, Vec<String>) -> Effect,
    pub preview: fn(&mut State, &str) -> Option<Effect>,
    pub save_disabled: fn(&State, &[Field]) -> bool,
    pub submit: fn(&mut State, &str, Vec<Field>, &mut dyn FnMut() -> String) -> Option<Effect>,
    pub request_values: fn(&mut State, &str, Values, &mut dyn FnMut() -> String) -> Values,
    pub finish: fn(
        &mut State,
        &str,
        ConfigDocument,
        &mut dyn FnMut() -> String,
        &mut dyn FnMut() -> bool,
    ) -> Vec<Effect>,
}
