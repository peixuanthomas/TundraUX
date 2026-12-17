//! Local music queues and supervised playback.
mod decode;
mod output;
pub use output::PcmOutput;
mod player;
#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use watchdog::{AppWatchdog, ManagedThreadHandle, TaskId, TaskSpec};

pub use tundra_sdk::media::{AudioError, Command, Mode, Snapshot, Status};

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
