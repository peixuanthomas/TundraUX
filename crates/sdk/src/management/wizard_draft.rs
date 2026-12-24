use super::Wizard;
use crate::{Instance, Template};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

pub struct WizardDraftTemplate;
pub type WizardDraft = Instance<WizardDraftTemplate>;

impl Template for WizardDraftTemplate {
    type Page<'a> = DraftPage<'a>;
    type Event = DraftEvent;
    type Effect = DraftEffect;
}

pub struct DraftPage<'a> {
    pub step: &'a Wizard,
    pub reviewed: Option<&'a str>,
    pub deadline: Option<Instant>,
    pub submit_disabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftPathKind {
    Directory,
    File,
}

/// The host supplies edits, checked paths and preview results to the same draft.
pub enum DraftEvent {
    Field {
        id: String,
        value: String,
        choices: Vec<String>,
    },
    Step(Wizard),
    Submit(BTreeMap<PathBuf, DraftPathKind>),
    Tick(Instant),
    PreviewStarted(u64),
    PreviewInterrupted,
    PreviewUnavailable,
    PreviewResult(u64, Result<String, String>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum DraftEffect {
    Wait,
    Apply,
    Redisplay(Option<&'static str>),
    Next,
    PreviewChanged,
    StartPreview,
    PreviewMessage(String),
}
