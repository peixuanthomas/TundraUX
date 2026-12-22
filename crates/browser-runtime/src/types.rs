use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

pub const MAX_TABS: usize = 24;

/// Fit a viewport to the capture limit while keeping the terminal's aspect ratio.
pub fn viewport_size(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let scale = (1920.0 / f64::from(width))
        .min(1200.0 / f64::from(height))
        .min(1.0);
    let scale_axis = |pixels| (f64::from(pixels) * scale).round().max(1.) as u32;
    (scale_axis(width), scale_axis(height))
}

/// The active TundraUX language tag and IANA time zone, independent of the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub language: String,
    pub timezone: String,
}

impl Region {
    pub fn new(language: &str, timezone: &str) -> Self {
        Self {
            language: language.into(),
            timezone: timezone.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Text,
    Graphics,
    Reading {
        images: bool,
    },
}

/// Commands use opaque tab and element IDs supplied by this browser instance.
#[derive(Clone, PartialEq, Eq)]
pub enum Command {
    /// Apply to existing and future tabs without reloading open pages.
    SetRegion(Region),
    Navigate(String),
    Back,
    Forward,
    Reload,
    Stop,
    NewTab(String),
    SwitchTab(u64),
    CloseTab(u64),
    /// Physical pixel dimensions. Zero or invisible suspends page sampling.
    Viewport {
        width: u32,
        height: u32,
        mode: ViewMode,
        visible: bool,
        jpeg_height: Option<u16>,
    },
    /// Page zoom in percent.
    Zoom(u16),
    /// Activate a link, button or form field. Text fields keep real DOM focus.
    Activate(u64),
    /// Set a text field, textarea or select value by ID, sending input and change.
    SetValue {
        id: u64,
        value: String,
    },
    /// Text-mode commands are tied to the specific field the user activated.
    Input {
        id: u64,
        text: String,
    },
    InputKey {
        id: u64,
        key: String,
        modifiers: u8,
    },
    InputCopy(u64),
    /// Graphics mode delegates focus to the page.
    Text(String),
    /// DOM key name or character. CDP modifier mask: Alt=1 Ctrl=2 Meta=4 Shift=8.
    Key {
        key: String,
        modifiers: u8,
    },
    /// Coordinates in frame pixels. The frame ID rejects stale targets.
    Pointer {
        frame: u64,
        x: u32,
        y: u32,
        action: Pointer,
    },
    /// Release an interrupted press outside the viewport without activating the target.
    CancelPointer,
    Find {
        text: String,
        backwards: bool,
    },
    Copy,
    Upload {
        id: u64,
        paths: Vec<PathBuf>,
    },
    Dialog {
        id: u64,
        accept: bool,
        text: String,
    },
    AcceptDownload(String),
    CancelDownload(String),
    ClearSiteData,
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Command")
            .field(&std::mem::discriminant(self))
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Press,
    /// Second press of a double click. A regular release still follows.
    DoublePress,
    Drag,
    Release,
    Move,
    Wheel {
        dx: i32,
        dy: i32,
    },
}

pub use tundra_sdk::web::Tab;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub tab: u64,
    /// Changes on document replacement, stays stable for fragments and history.pushState.
    pub document: u64,
    pub title: String,
    pub url: String,
    pub loading: bool,
    pub focused: Option<u64>,
    /// Unicode scalar index in the focused control.
    pub caret: Option<usize>,
    pub items: Vec<Item>,
    /// Reading mode reuses the same decoded pixels for repeated image sources.
    pub images: std::collections::HashMap<String, Frame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    pub text: String,
    /// Password controls carry only a run of asterisks.
    pub value: String,
    pub url: String,
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Heading,
    Image,
    Link,
    Button,
    Input,
    Password,
    Textarea,
    Checkbox(bool),
    Radio(bool),
    /// (label, value) pairs for a single selection.
    Select(Vec<(String, String)>),
    File,
}

impl Kind {
    pub fn readable(&self) -> bool {
        matches!(self, Self::Text | Self::Heading | Self::Image | Self::Link)
    }
}

impl Item {
    pub fn interactive(&self) -> bool {
        !self.disabled && !matches!(self.kind, Kind::Text | Kind::Heading | Kind::Image)
    }
}

#[derive(Clone)]
pub struct Frame {
    pub id: u64,
    pub tab: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    /// Original capture instead of expanded pixels for inline JPEG terminals.
    pub jpeg: Option<Arc<[u8]>>,
}

impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.tab == other.tab
            && self.width == other.width
            && self.height == other.height
            && Arc::ptr_eq(&self.rgba, &other.rgba)
            && self.jpeg == other.jpeg
    }
}

impl Eq for Frame {}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("id", &self.id)
            .field("tab", &self.tab)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub id: u64,
    /// Security origin of the requesting document, including its non-default port.
    pub origin: String,
    pub multiple: bool,
    pub accept: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub id: u64,
    pub tab: u64,
    pub origin: String,
    /// One of alert, confirm, prompt, beforeunload.
    pub kind: String,
    pub message: String,
    pub default: String,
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

#[derive(Clone, Debug)]
pub enum Event {
    Tabs {
        active: u64,
        tabs: Vec<Tab>,
    },
    Page(Page),
    Frame(Frame),
    Upload(Upload),
    Download(Download),
    Dialog(Dialog),
    Copied(String),
    Found(bool),
    SiteDataCleared,
    /// A machine-readable Chromium/OS error code, never raw protocol traffic.
    Error(String),
    Closed,
}
