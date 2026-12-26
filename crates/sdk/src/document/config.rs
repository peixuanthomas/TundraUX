//! Private configuration documents exchanged with the system configuration service.
use crate::{
    Text,
    management::{ManagementField as Field, Values},
};
use std::path::PathBuf;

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
