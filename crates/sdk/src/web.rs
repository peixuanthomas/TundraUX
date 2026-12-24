//! Browser service data. A settings snapshot never contains page contents or profile paths.
mod rules;
pub use rules::{
    BrowserRules, DownloadOpen, DownloadPrompt, DownloadTracker, EngineOperation, EngineRules,
    ViewChange, ViewDocument,
};

use crate::{Template, Text};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

pub fn web_url(text: &str) -> Option<String> {
    let url = Url::parse(text.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

pub fn search_url(base: &str, text: &str) -> Option<String> {
    let mut url = Url::parse(base).ok()?;
    url.query_pairs_mut().append_pair("q", text);
    web_url(url.as_str())
}

pub const HISTORY_LIMIT: usize = 500;
pub const DOWNLOAD_LIMIT: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Library {
    pub bookmarks: Vec<Bookmark>,
    /// Latest visit first. Only the first 500 visits are kept.
    pub history: Vec<Bookmark>,
    /// Only published files are recorded, never temporary paths or signed source URLs.
    #[cfg_attr(feature = "serde", serde(default))]
    pub downloads: Vec<PathBuf>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub search_engine: Provider,
    #[cfg_attr(feature = "serde", serde(default))]
    pub restore_tabs: bool,
    /// Web addresses in tab order when the browser window closed.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub last_tabs: Vec<String>,
}

impl Library {
    pub fn limit_records(&mut self) {
        if !self.restore_tabs {
            self.last_tabs.clear();
        }
        self.history.truncate(HISTORY_LIMIT);
        self.downloads.retain(|path| path.is_absolute());
        self.downloads.truncate(DOWNLOAD_LIMIT);
    }
}

pub struct WebTemplate;

impl Template for WebTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Provider {
    #[default]
    Google,
    Bing,
    DuckDuckGo,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Google, Self::Bing, Self::DuckDuckGo];
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::DuckDuckGo => "DuckDuckGo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Request {
    SetSearchEngine(Provider),
    SetRestoreTabs(bool),
    ResetPreferences,
    ClearSites,
    DeleteData,
    Check,
    Install,
    Restart,
    Rollback,
    Uninstall,
    CancelJob,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Progress {
    #[default]
    Checking,
    Downloading {
        downloaded: u64,
        total: u64,
    },
    Extracting,
    Verifying,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Engine {
    pub installed: Option<String>,
    pub available: Option<String>,
    pub damaged: bool,
    pub can_reinstall: bool,
    pub can_rollback: bool,
    pub progress: Option<Progress>,
    pub busy: bool,
    pub running: bool,
}

impl Engine {
    pub fn permits(&self, request: Request) -> bool {
        use Request::*;
        match request {
            SetSearchEngine(_) | SetRestoreTabs(_) | ResetPreferences | DeleteData => true,
            ClearSites => self.running || !self.busy,
            CancelJob => self.progress.is_some(),
            _ if self.busy || self.progress.is_some() => false,
            Install => self.available.is_some() && (!self.damaged || self.can_reinstall),
            Check => true,
            Restart => self.installed.is_some(),
            Rollback => self.can_rollback,
            Uninstall => self.damaged || self.installed.is_some(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Status {
    pub provider: Provider,
    pub restore_tabs: bool,
    pub engine: Engine,
    pub error: Option<String>,
    pub error_reported: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: u64,
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub id: String,
    pub url: String,
    pub name: String,
    pub received: u64,
    pub total: Option<u64>,
    pub state: DownloadState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadState {
    InProgress,
    /// The owner must confirm the final location and deliver this private file.
    Finished(PathBuf),
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub info: Download,
    pub target: Option<PathBuf>,
    pub saved: Option<PathBuf>,
    pub failure: Option<String>,
    pub speed: u64,
    pub saving: bool,
}

impl Transfer {
    pub fn can_choose_path(&self) -> bool {
        self.saved.is_none()
            && self.target.is_none()
            && !self.saving
            && matches!(
                self.info.state,
                DownloadState::InProgress | DownloadState::Finished(_)
            )
    }
}

/// The Web template uses the application's own labels for its actions and prompts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    Star,
    Starred,
    Bookmarks,
    Downloads,
    History,
    Settings,
    Engine,
    Ready,
    NoText,
    ModeImage,
    ModeText,
    Reading,
    ExitReading,
    NoImage,
    Filter,
    Remove,
    ClearHistory,
    ClearHistoryPrompt,
    EngineIntro,
    Source,
    Install,
    Latest,
    UpdateReady,
    Invalid,
    Closed,
    Upload,
    Download,
    ShowFolder,
    DownloadConfirm,
    CopyAddress,
    SystemBrowser,
    ExternalFailed,
    FieldHint,
    PasteTarget,
}

pub type Labels = Arc<std::collections::HashMap<Label, Text>>;

pub struct Page<'a> {
    /// Returns one filename for a collision. The file service keeps the original directory.
    pub alternate_name: fn(&Path, u64) -> Option<std::ffi::OsString>,
    pub labels: &'static Labels,
    pub id: &'static str,
    pub tabs: &'a [Tab],
    pub active: u64,
    pub zoom: u16,
    pub library: &'a Arc<Library>,
    pub offer_install: bool,
    pub title: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Back,
    Forward,
    Reload,
    Stop,
    New,
    Close(u64),
    Switch(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Start,
    Check,
    Install,
    Restart,
    Rollback,
    Uninstall,
    CancelJob,
    ClearSites,
    DeleteData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Tabs {
        active: u64,
        tabs: Vec<Tab>,
    },
    Visit {
        tab: u64,
        document: u64,
        url: String,
        title: String,
    },
    Library(Arc<Library>),
    Restore {
        incoming: Vec<String>,
        limit: usize,
    },
    RememberTabs,
    OpenLinks {
        tab: u64,
        links: Vec<String>,
    },
    Refresh {
        loading: bool,
    },
    Address(String),
    SwitchReading {
        new_tab: bool,
        reading: bool,
    },
    SwitchMode {
        supported: bool,
        graphics: bool,
    },
    FirstRun {
        engine: Engine,
        can_install: bool,
    },
    Install,
    OpenBookmark(usize),
    OpenHistory(usize),
    BookmarkDraft {
        index: Option<usize>,
        page: Bookmark,
    },
    RemoveBookmark(usize),
    ClearHistory,
    Published(PathBuf),
    Navigate(Navigation),
    SaveBookmark {
        index: Option<usize>,
        entry: Bookmark,
    },
    Zoom {
        current: u16,
        increase: bool,
    },
    Change {
        request: Request,
        engine: Engine,
    },
    Upload {
        id: u64,
        multiple: bool,
        files: Vec<PathBuf>,
    },
    Download {
        id: String,
        files: Vec<PathBuf>,
    },
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Navigate(Navigation),
    Save,
    BookmarkDraft(Bookmark),
    InvalidAddress,
    NoImages,
    ShowGraphics(bool),
    ShowReading(bool),
    Go(String),
    NewTab(String),
    Open(Vec<String>),
    Zoom(u16),
    Manage(Job),
    ClearLiveSites,
    Upload {
        id: u64,
        files: Vec<PathBuf>,
    },
    Download {
        id: String,
        destination: Option<PathBuf>,
    },
}
