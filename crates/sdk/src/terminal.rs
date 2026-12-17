//! Application policy for one child terminal. The host owns the process and screen.
use crate::{Template, Text};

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
