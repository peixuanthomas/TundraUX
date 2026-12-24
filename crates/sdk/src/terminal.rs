//! Application policy for one child terminal. The host owns the process and screen.
use crate::{Template, Text};
use std::{path::Path, time::Duration};

/// A restart with no arguments reuses the current options. An explicit empty list resets them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum SessionLifecycle {
    Shutdown,
    Reboot(Option<Vec<String>>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum LifecycleCommand {
    Help(String),
    Request(SessionLifecycle, Duration),
}

#[derive(Debug)]
pub struct LifecycleParseError {
    pub index: usize,
    pub reason: String,
    pub help: String,
}

pub type RestartArguments = Result<Vec<String>, (usize, String)>;

/// Embedded prompt commands. Native restart options are checked by the host adapter.
pub struct LifecycleRules {
    pub commands: &'static [&'static str],
    pub completions: fn(&str, &[&str]) -> Vec<String>,
    pub overview: fn() -> String,
    pub delayed: fn(&SessionLifecycle, Duration) -> String,
    pub parse: fn(
        &[String],
        Option<&Path>,
        &mut dyn FnMut(&[String]) -> RestartArguments,
    ) -> Option<Result<LifecycleCommand, LifecycleParseError>>,
}

pub struct TerminalTemplate;

impl Template for TerminalTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Running,
    Exited(i32),
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Program {
        title: String,
        wait_for_enter: Option<bool>,
    },
    Exited {
        code: u32,
        success: bool,
    },
    Failed,
    Confirm,
    Return,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Restart,
    Return,
}

pub struct Page<'a> {
    pub id: &'static str,
    pub program: Option<&'a str>,
    pub status: Status,
    pub primary: Option<Effect>,
    pub can_return: bool,
    pub message: Option<Text>,
    pub close: Option<&'a ClosePrompt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosePrompt {
    pub title: Text,
    pub message: Text,
    pub cancel: Text,
    pub confirm: Text,
}
