//! Local music queues and supervised playback.
mod decode;
mod output;
pub use output::PcmOutput;
mod player;
#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use watchdog::{AppWatchdog, ManagedThreadHandle, TaskId, TaskSpec};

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

pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["mp3", "wav", "flac", "ogg", "m4a", "aac"]
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

pub struct Player {
    commands: mpsc::Sender<Command>,
    latest: Arc<Mutex<Option<Snapshot>>>,
    worker: ManagedThreadHandle<()>,
    reported_failure: bool,
}

impl Player {
    /// Starts an idle worker. A device is opened only once a track is played.
    pub fn start(watchdog: &AppWatchdog) -> io::Result<Self> {
        let (commands, input) = mpsc::channel();
        let wake = commands.clone();
        let latest = Arc::new(Mutex::new(None));
        let updates = latest.clone();
        let tasks = watchdog.task_group("music");
        let worker = tasks
            .clone()
            .spawn_thread_with_cancellation(
                TaskSpec::one_shot(TaskId::new("playback").unwrap()),
                move |cancel| {
                    let wake = wake.clone();
                    cancel.on_cancel(move || {
                        let _ = wake.send(Command::Stop);
                    });
                    player::run(&input, &cancel, &tasks, |state| {
                        // Minimized windows only need the newest progress, not a backlog.
                        *updates.lock().unwrap() = Some(state.clone());
                        platform::task_events::notify();
                    });
                },
            )
            .map_err(io::Error::other)?;
        Ok(Self {
            commands,
            latest,
            worker,
            reported_failure: false,
        })
    }

    pub fn send(&self, command: Command) -> io::Result<()> {
        self.commands.send(command).map_err(io::Error::other)
    }

    pub fn poll(&mut self) -> Option<Snapshot> {
        let latest = self.latest.lock().unwrap().take();
        if self.worker.is_finished() && !self.reported_failure {
            self.reported_failure = true;
            return Some(Snapshot {
                error: Some(AudioError::Worker),
                ..Snapshot::default()
            });
        }
        latest
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.worker.cancel();
    }
}
