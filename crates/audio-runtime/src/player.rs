use super::{
    AudioError, Command, Mode, Snapshot, Status,
    decode::Source,
    is_audio_path,
    output::{Outputs, Stream},
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use watchdog::ThreadCancellation;

pub(super) fn run(
    input: &mpsc::Receiver<Command>,
    cancel: &ThreadCancellation,
    mut publish: impl FnMut(&Snapshot),
) {
    let mut player = Player::default();
    let mut last_progress = Instant::now();
    while !cancel.is_cancelled() {
        let command = if player.state.status == Status::Playing {
            match input.recv_timeout(Duration::from_millis(40)) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(command) = input.recv() else {
                break;
            };
            Some(command)
        };
        if cancel.is_cancelled() {
            break;
        }
        let changed = command.is_some();
        if let Some(command) = command {
            player.state.error = None;
            if let Err(error) = player.apply(command, cancel) {
                player.failure(error);
            }
        }
        if player.state.status == Status::Playing
            && let Err(error) = player.pump()
        {
            player.failure(error);
        }
        if changed
            || player.state.status != Status::Playing
            || last_progress.elapsed() >= Duration::from_millis(200)
        {
            publish(&player.state);
            last_progress = Instant::now();
        }
    }
}

#[derive(Default)]
struct Player {
    state: Snapshot,
    stream: Option<Stream>,
    outputs: Outputs,
}

impl Player {
    fn apply(&mut self, command: Command, cancel: &ThreadCancellation) -> Result<(), AudioError> {
        match command {
            Command::Open(paths) => self.add(paths, true)?,
            Command::AddFolder(folder) => {
                let paths = folder_contents(&folder, cancel)?;
                if !cancel.is_cancelled() {
                    self.add(paths, self.state.queue.is_empty())?;
                }
            }
            Command::Play(index) => self.play(index)?,
            Command::Toggle => match self.state.status {
                Status::Playing => {
                    if let Some(stream) = &mut self.stream {
                        stream.pause();
                    }
                    self.state.status = Status::Paused;
                }
                Status::Paused => self.resume()?,
                Status::Stopped => self.play(self.state.current.unwrap_or(0))?,
            },
            Command::Stop => self.stop(),
            Command::Previous => self.step(false, false)?,
            Command::Next => self.step(true, false)?,
            Command::Seek(mut position) => {
                if let Some(stream) = &mut self.stream {
                    if let Some(duration) = self.state.duration
                        && position >= duration
                    {
                        if self.state.status == Status::Playing {
                            return self.step(true, true);
                        }
                        position = duration.saturating_sub(Duration::from_millis(1));
                    }
                    stream.seek(position)?;
                    self.state.position = position;
                    if self.state.status == Status::Playing {
                        self.resume()?;
                    }
                }
            }
            Command::Volume(volume) => {
                self.state.volume = volume.min(100);
                self.state.muted = false;
                if let Some(stream) = &self.stream {
                    stream.set_volume(&self.state)?;
                }
            }
            Command::Mute => {
                self.state.muted = !self.state.muted;
                if let Some(stream) = &self.stream {
                    stream.set_volume(&self.state)?;
                }
            }
            Command::SetMode(mode) => self.state.mode = mode,
            Command::RefreshDevices => self.outputs.refresh(&mut self.state)?,
            Command::SetDevice(device) => self.set_device(device)?,
            Command::Remove(index) if index < self.state.queue.len() => {
                let removed = self.state.current == Some(index);
                let playing = self.state.status == Status::Playing;
                self.state.remove(index);
                if removed {
                    self.stop();
                    self.clear_details();
                    if playing && let Some(next) = self.state.current {
                        self.play(next)?;
                    }
                }
            }
            Command::Remove(_) => {}
            Command::Move { from, to } => self.state.move_track(from, to),
            Command::Clear => {
                self.stop();
                self.clear_details();
                self.state.queue = Arc::default();
                self.state.current = None;
            }
        }
        Ok(())
    }

    fn failure(&mut self, error: AudioError) {
        match error {
            AudioError::ReadFolder | AudioError::EmptyFolder => {}
            AudioError::DeviceLost | AudioError::NoDevice if self.stream.is_some() => {
                self.stream.as_mut().unwrap().pause();
                self.state.status = Status::Paused;
            }
            _ => self.stop(),
        }
        self.state.error = Some(error);
    }

    fn clear_details(&mut self) {
        self.state.duration = None;
        self.state.title.clear();
        self.state.artist.clear();
        self.state.album.clear();
    }

    fn add(&mut self, paths: Vec<PathBuf>, play: bool) -> Result<(), AudioError> {
        if !paths.is_empty() {
            let start = self.state.queue.len();
            Arc::make_mut(&mut self.state.queue).extend(paths);
            if play {
                self.play(start)?;
            }
        }
        Ok(())
    }

    fn play(&mut self, index: usize) -> Result<(), AudioError> {
        let Some(path) = self.state.queue.get(index).cloned() else {
            return Ok(());
        };
        self.stop();
        self.clear_details();
        self.state.current = Some(index);
        self.state.title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let source = Source::open(&path, &mut self.state)?;
        self.stream = Some(Stream::new(source)?);
        self.resume()
    }

    fn resume(&mut self) -> Result<(), AudioError> {
        if let Some(stream) = &mut self.stream {
            stream.play(&mut self.outputs, &self.state)?;
            self.state.status = Status::Playing;
        }
        Ok(())
    }

    fn set_device(&mut self, device: Option<usize>) -> Result<(), AudioError> {
        // A refresh can remove a row before its click arrives from the UI.
        if device.is_some_and(|index| index >= self.state.devices.len()) {
            return Err(AudioError::NoDevice);
        }
        self.state.device = device;
        if self.state.status == Status::Playing {
            self.resume()?;
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.stream = None;
        self.state.status = Status::Stopped;
        self.state.position = Duration::ZERO;
    }

    fn pump(&mut self) -> Result<(), AudioError> {
        if let Some(stream) = &mut self.stream
            && stream.pump(&mut self.state)?
        {
            self.step(true, true)?;
        }
        Ok(())
    }

    fn step(&mut self, forward: bool, ended: bool) -> Result<(), AudioError> {
        if let Some(index) = self.state.adjacent(forward, ended) {
            self.play(index)?;
        } else {
            self.stop();
        }
        Ok(())
    }
}

impl Snapshot {
    fn adjacent(&self, forward: bool, ended: bool) -> Option<usize> {
        let len = self.queue.len();
        let current = self.current?;
        match self.mode {
            Mode::One if ended => Some(current),
            Mode::Shuffle if len > 1 => Some((current + fastrand::usize(1..len)) % len),
            Mode::Sequential if ended && current + 1 == len => None,
            _ if forward => Some((current + 1) % len),
            _ => Some((current + len - 1) % len),
        }
    }

    fn remove(&mut self, index: usize) {
        let queue = Arc::make_mut(&mut self.queue);
        queue.remove(index);
        self.current = self.current.and_then(|current| {
            let new = if index < current {
                current - 1
            } else {
                current
            };
            queue.len().checked_sub(1).map(|last| new.min(last))
        });
    }

    fn move_track(&mut self, from: usize, to: usize) {
        if from == to || from >= self.queue.len() || to >= self.queue.len() {
            return;
        }
        let queue = Arc::make_mut(&mut self.queue);
        let entry = queue.remove(from);
        queue.insert(to, entry);
        self.current = self.current.map(|current| {
            if current == from {
                to
            } else if from < current && current <= to {
                current - 1
            } else if to <= current && current < from {
                current + 1
            } else {
                current
            }
        });
    }
}

fn folder_contents(folder: &Path, cancel: &ThreadCancellation) -> Result<Vec<PathBuf>, AudioError> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(folder).map_err(|_| AudioError::ReadFolder)?;
    for entry in entries {
        if cancel.is_cancelled() {
            break;
        }
        let entry = entry.map_err(|_| AudioError::ReadFolder)?;
        if is_audio_path(&entry.path()) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            files.push(entry.path());
        }
    }
    if files.is_empty() {
        return Err(AudioError::EmptyFolder);
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue() -> Snapshot {
        Snapshot {
            queue: Arc::new(vec!["a".into(), "b".into(), "c".into()]),
            current: Some(1),
            ..Default::default()
        }
    }

    #[test]
    fn edits_follow_current_track_and_do_not_change_previous_snapshots() {
        let mut state = queue();
        let previous = state.clone();
        state.move_track(2, 0);
        assert_eq!(state.current, Some(2));
        state.move_track(2, 1);
        assert_eq!(state.current, Some(1));
        state.remove(0);
        assert_eq!(state.current, Some(0));
        assert_eq!(state.queue[0], Path::new("b"));
        state.remove(0);
        state.remove(0);
        assert_eq!(state.current, None);
        assert_eq!(previous, queue());
    }

    #[test]
    fn stale_device_selection_leaves_the_previous_output_available() {
        let mut player = Player::default();
        player.state.devices.push("Speaker".into());
        player.set_device(Some(0)).unwrap();
        assert_eq!(player.set_device(Some(1)), Err(AudioError::NoDevice));
        assert_eq!(player.state.device, Some(0));
        player.set_device(None).unwrap();
        assert_eq!(player.state.device, None);
    }

    #[test]
    fn repeat_and_shuffle_distinguish_track_end_from_skip() {
        let mut state = queue();
        assert_eq!(state.adjacent(false, false), Some(0));
        state.current = Some(2);
        assert_eq!(state.adjacent(true, true), None);
        assert_eq!(state.adjacent(true, false), Some(0));
        state.mode = Mode::All;
        assert_eq!(state.adjacent(true, true), Some(0));
        state.mode = Mode::One;
        assert_eq!(state.adjacent(true, true), Some(2));
        assert_eq!(state.adjacent(false, false), Some(1));
        state.mode = Mode::Shuffle;
        assert!(matches!(state.adjacent(true, true), Some(0 | 1)));
    }
}
