//! Player template and playback service contract.
use crate::{Notification, RequestId, Template, Text};
use std::{path::PathBuf, sync::Arc, time::Duration};

pub struct PlayerTemplate;

impl Template for PlayerTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    #[default]
    Stopped,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Sequential,
    Shuffle,
    One,
    All,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Self::Sequential => Self::Shuffle,
            Self::Shuffle => Self::One,
            Self::One => Self::All,
            Self::All => Self::Sequential,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    ReadFile,
    ReadFolder,
    EmptyFolder,
    Decode,
    Seek,
    NoDevice,
    DeviceLost,
    Worker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub queue: Arc<Vec<PathBuf>>,
    pub scanning: bool,
    pub current: Option<usize>,
    pub status: Status,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub volume: u8,
    pub muted: bool,
    pub mode: Mode,
    pub devices: Vec<String>,
    pub device: Option<usize>,
    pub error: Option<AudioError>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            queue: Arc::default(),
            scanning: false,
            current: None,
            status: Status::Stopped,
            position: Duration::ZERO,
            duration: None,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            volume: 75,
            muted: false,
            mode: Mode::Sequential,
            devices: Vec::new(),
            device: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Append files in selection order and play the first newly added file.
    Open(Vec<PathBuf>),
    AddFolder(PathBuf),
    Play(usize),
    Toggle,
    Stop,
    Previous,
    Next,
    Seek(Duration),
    Volume(u8),
    Mute,
    SetMode(Mode),
    RefreshDevices,
    /// None follows the system default.
    SetDevice(Option<usize>),
    Remove(usize),
    Move {
        from: usize,
        to: usize,
    },
    Clear,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    #[default]
    Open,
    Folder,
    Mode,
    Output,
    Track(usize),
    Device(usize),
    Scroll,
    MoveUp,
    MoveDown,
    Remove,
    Clear,
    Refresh,
    Back,
    Seek,
    Previous,
    Toggle,
    Next,
    Stop,
    Volume,
    Mute,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Player {
    pub snapshot: Snapshot,
    pub selected: usize,
    pub selected_device: usize,
    pub devices_open: bool,
    pub picker: Option<Picker>,
    pub revision: u64,
}

impl Player {
    pub fn cursor(&self) -> usize {
        if self.devices_open {
            self.selected_device
        } else {
            self.selected
        }
    }

    pub fn list_len(&self) -> usize {
        if self.devices_open {
            self.snapshot.devices.len() + 1
        } else {
            self.snapshot.queue.len()
        }
    }

    pub fn row(&self, index: usize) -> Control {
        if self.devices_open {
            Control::Device(index)
        } else {
            Control::Track(index)
        }
    }

    pub fn enabled(&self, control: Control) -> bool {
        use Control::*;
        let len = self.snapshot.queue.len();
        match control {
            Open | Folder => self.picker.is_none(),
            Refresh | Back => self.devices_open,
            Track(index) => index < len && !self.devices_open,
            Device(index) => index <= self.snapshot.devices.len() && self.devices_open,
            MoveUp | MoveDown | Clear | Remove if self.devices_open => false,
            MoveUp => self.selected > 0 && self.selected < len,
            MoveDown => self.selected + 1 < len,
            Clear => len != 0 || self.snapshot.scanning,
            Remove | Toggle | Previous | Next => len != 0,
            Stop => self.snapshot.status != Status::Stopped,
            Seek => {
                self.snapshot.status != Status::Stopped
                    && self.snapshot.duration.is_some_and(|d| !d.is_zero())
            }
            _ => true,
        }
    }

    /// Invalidate row gestures when their targets change, never on a clock tick.
    pub fn replace(&mut self, state: Snapshot) {
        let outputs_changed =
            self.snapshot.device != state.device || self.snapshot.devices != state.devices;
        if outputs_changed {
            self.selected_device = state.device.map_or(0, |index| index + 1);
        }
        let edited = !Arc::ptr_eq(&self.snapshot.queue, &state.queue);
        let changed = self.snapshot.current != state.current;
        if outputs_changed || edited || changed {
            self.revision += 1;
        }
        // Keep the moved row selected even if the playing track changed index.
        if changed
            && (!edited || state.queue.len() > self.snapshot.queue.len())
            && let Some(current) = state.current
        {
            self.selected = current;
        }
        self.selected = self.selected.min(state.queue.len().saturating_sub(1));
        self.snapshot = state;
    }
}

pub struct Page<'a> {
    pub id: &'static str,
    pub player: &'a Player,
    pub labels: Labels,
}

pub struct Labels {
    pub heading: Text,
    pub status: Text,
    pub empty: Text,
    pub no_track: Text,
    pub default_device: Text,
    pub open: Text,
    pub folder: Text,
    pub mode: Text,
    pub output: Text,
    pub refresh: Text,
    pub back: Text,
    pub move_up: Text,
    pub move_down: Text,
    pub remove: Text,
    pub clear: Text,
    pub previous: Text,
    pub toggle: Text,
    pub next: Text,
    pub stop: Text,
    pub volume: Text,
    pub mute: Text,
    pub help: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    Files,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Select(usize),
    Activate(Control),
    Seek(Duration),
    Volume(u8),
    Playback(Snapshot),
    Open(Vec<PathBuf>),
    Picked(RequestId, Vec<PathBuf>),
    LanguageChanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Pick(RequestId, Picker),
    Playback(Command),
    Notify(Notification),
    ResolveError,
}
