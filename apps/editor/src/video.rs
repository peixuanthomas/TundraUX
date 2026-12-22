use std::time::Duration;
use tundra_sdk::document::video::Playback;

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

pub fn update(state: &mut Playback, command: Command) -> Effect {
    use Command::*;
    match command {
        Play if state.playing => return Effect::None,
        Pause if !state.playing => return Effect::None,
        Toggle | Play | Pause => {
            if state.position == state.duration {
                state.position = Duration::ZERO;
            }
            state.failed = false;
            state.playing = !state.playing;
        }
        Slower | Faster => {
            let step = if command == Slower { -25 } else { 25 };
            let speed = state
                .speed_percent
                .saturating_add_signed(step)
                .clamp(Playback::MIN_SPEED, Playback::MAX_SPEED);
            let changed = speed != state.speed_percent;
            state.speed_percent = speed;
            if !state.playing || !changed {
                return Effect::None;
            }
        }
        Mute if state.audio => {
            state.muted = !state.muted;
            return Effect::Volume(state.output_volume());
        }
        Mute => return Effect::None,
        Louder => return adjust_volume(state, state.volume.saturating_add(5)),
        Quieter => return adjust_volume(state, state.volume.saturating_sub(5)),
        Volume(volume) => return adjust_volume(state, volume),
        Finished => {
            if state.playing {
                state.position = state.duration;
            }
            state.playing = false;
            return Effect::None;
        }
        Failed => {
            state.failed = true;
            state.playing = false;
            return Effect::None;
        }
        Back => seek(state, state.position.saturating_sub(Duration::from_secs(5))),
        Forward => seek(state, state.position.saturating_add(Duration::from_secs(5))),
        Rewind => seek(
            state,
            state.position.saturating_sub(Duration::from_secs(10)),
        ),
        Advance => seek(
            state,
            state.position.saturating_add(Duration::from_secs(10)),
        ),
        Start => seek(state, Duration::ZERO),
        End => seek(state, state.duration),
        Stop => {
            state.playing = false;
            seek(state, Duration::ZERO);
        }
        Seek(position) => seek(state, position),
    }
    Effect::Restart
}

fn seek(state: &mut Playback, position: Duration) {
    state.position = position.min(state.duration);
    state.failed = false;
    if state.position == state.duration {
        state.playing = false;
    }
}

fn adjust_volume(state: &mut Playback, volume: u8) -> Effect {
    if !state.audio {
        return Effect::None;
    }
    state.volume = volume.min(100);
    state.muted = false;
    Effect::Volume(state.volume)
}

#[cfg(test)]
mod tests {
    use super::{Command::*, *};

    #[test]
    fn skips_replay_and_end_events_respect_the_current_playing_state() {
        let mut state = Playback::new(Duration::from_secs(12), true);
        assert_eq!(update(&mut state, Play), Effect::None);
        assert_eq!(update(&mut state, Forward), Effect::Restart);
        assert_eq!(state.position, Duration::from_secs(5));
        update(&mut state, Advance);
        assert_eq!(state.position, state.duration);
        assert!(!state.playing);
        update(&mut state, Toggle);
        assert_eq!(state.position, Duration::ZERO);
        assert!(state.playing);
        update(&mut state, Pause);
        update(&mut state, Seek(Duration::from_secs(9)));
        update(&mut state, Finished);
        assert_eq!(state.position, Duration::from_secs(9));
        update(&mut state, Failed);
        update(&mut state, Rewind);
        assert_eq!(state.position, Duration::ZERO);
        assert!(!state.failed);
        update(&mut state, Play);
        update(&mut state, Finished);
        assert_eq!(state.position, state.duration);
        assert!(!state.playing);
        update(&mut state, Stop);
        assert_eq!(state.position, Duration::ZERO);
    }

    #[test]
    fn changing_speed_only_restarts_active_playback_and_volume_does_not_restart_it() {
        let mut state = Playback::new(Duration::from_secs(60), true);
        assert_eq!(update(&mut state, Slower), Effect::Restart);
        assert_eq!(state.speed_percent, 75);
        update(&mut state, Pause);
        for _ in 0..6 {
            assert_eq!(update(&mut state, Faster), Effect::None);
        }
        assert_eq!(state.speed_percent, 200);
        assert_eq!(update(&mut state, Mute), Effect::Volume(0));
        assert_eq!(update(&mut state, Louder), Effect::Volume(80));
        assert!(!state.muted);
        assert_eq!(update(&mut state, Volume(120)), Effect::Volume(100));
        let mut silent = Playback::new(state.duration, false);
        assert_eq!(update(&mut silent, Mute), Effect::None);
        assert_eq!(update(&mut silent, Quieter), Effect::None);
        assert!(!silent.muted);
    }
}
