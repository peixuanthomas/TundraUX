//! Playback state shared by a document preview and its controls.
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playback {
    pub position: Duration,
    pub duration: Duration,
    pub playing: bool,
    pub speed_percent: u16,
    pub audio: bool,
    pub volume: u8,
    pub muted: bool,
    pub failed: bool,
}

impl Playback {
    pub const MIN_SPEED: u16 = 50;
    pub const MAX_SPEED: u16 = 200;

    pub fn new(duration: Duration, audio: bool) -> Self {
        Self {
            duration,
            audio,
            position: Duration::ZERO,
            playing: true,
            speed_percent: 100,
            volume: 75,
            muted: false,
            failed: false,
        }
    }

    pub fn output_volume(&self) -> u8 {
        if self.muted { 0 } else { self.volume }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Toggle,
    Play,
    Pause,
    Stop,
    Back,
    Forward,
    Rewind,
    Advance,
    Start,
    End,
    Seek(Duration),
    Slower,
    Faster,
    Mute,
    Louder,
    Quieter,
    Volume(u8),
    Finished,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Restart,
    Volume(u8),
    None,
}

pub type Policy = fn(&mut Playback, Command) -> Effect;
