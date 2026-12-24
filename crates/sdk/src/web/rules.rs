use super::{Download, Engine, Event, Job, Label, Library, Transfer};
use crate::Text;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct BrowserRules {
    pub new_download_tracker: fn() -> Box<dyn DownloadTracker>,
    pub saved_transfers: fn(&Library) -> Vec<Transfer>,
    pub open_download: fn(&Transfer) -> Option<DownloadOpen>,
    pub download_pending: fn(&Transfer) -> bool,
    pub engine: EngineRules,
    pub view_change:
        for<'a> fn(ViewDocument<'_>, ViewDocument<'a>, bool, Option<&str>) -> ViewChange<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadPrompt {
    Save(usize),
    Dismiss(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadOpen {
    Show(PathBuf),
    ChooseDestination,
}

/// Tracks transfer progress and prompt choices within one browser window.
pub trait DownloadTracker: Send {
    fn update(
        &mut self,
        transfers: &mut Vec<Transfer>,
        info: Download,
        now: Instant,
    ) -> Option<DownloadPrompt>;

    fn cancel(&mut self, transfers: &mut [Transfer], id: &str);
    fn cancel_all(&mut self, transfers: &mut [Transfer]);
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct EngineOperation {
    pub requested: Job,
    pub automatic: bool,
}

/// The host supplies installation state and executes the registered engine decisions.
pub struct EngineRules {
    pub next: fn(&mut Option<Job>, bool, bool, Option<Duration>) -> Option<EngineOperation>,
    pub startup: fn(EngineOperation) -> bool,
    pub handle_pending: fn(&mut EngineOperation, &mut Option<Job>, bool) -> bool,
    pub action: fn(EngineOperation, &Engine, bool) -> Result<Job, Text>,
    pub checked: fn(EngineOperation, &mut Option<Job>, bool),
    pub report_error: fn(EngineOperation, bool, bool) -> bool,
    pub version_notice: fn(Option<&str>, &str, bool) -> Option<Label>,
    pub error_message: fn(String) -> Text,
}

#[derive(Clone, Copy)]
pub struct ViewDocument<'a> {
    pub tab: u64,
    pub document: u64,
    pub url: &'a str,
    pub title: &'a str,
    pub loading: bool,
}

pub struct ViewChange<'a> {
    pub replaced: bool,
    pub address: Option<&'a str>,
    pub focus_address: bool,
    pub visit: Option<Event>,
}
