#![doc = include_str!("../README.md")]

use tundra_sdk::media::{
    AudioError, Command, Control, Effect, Event, Labels, Mode, Page, Picker, Player,
    PlayerTemplate, Snapshot, Status,
};
use tundra_sdk::{App, Close, Launch, Notification, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: concat!(
        include_str!("../locales/en-US/catalog.ftl"),
        "\n",
        include_str!("../locales/en-US/music.ftl")
    ),
    chinese: concat!(
        include_str!("../locales/zh-CN/catalog.ftl"),
        "\n",
        include_str!("../locales/zh-CN/music.ftl")
    ),
};

pub fn create() -> tundra_sdk::Instance<PlayerTemplate> {
    tundra_sdk::Instance::new(Music::default())
}

#[derive(Default, Clone, PartialEq, Eq)]
struct Music {
    player: Player,
    request: RequestId,
}

impl Music {
    fn playback(&mut self, state: Snapshot) -> Vec<Effect> {
        let changed = self.player.snapshot.error != state.error;
        let error = state.error;
        self.player.replace(state);
        if !changed {
            return Vec::new();
        }
        vec![match error {
            Some(error) => Effect::Notify(Notification::Error(error_message(error))),
            None => Effect::ResolveError,
        }]
    }

    fn activate(&mut self, control: Control) -> Vec<Effect> {
        use Control::*;
        let player = &mut self.player;
        if !player.enabled(control) {
            return Vec::new();
        }
        let command = match control {
            Open | Folder => {
                let picker = if control == Folder {
                    Picker::Folder
                } else {
                    Picker::Files {
                        multiple: true,
                        accept: ".mp3,.wav,.flac,.ogg,.m4a,.aac".into(),
                    }
                };
                self.request += 1;
                player.picker = Some(picker.clone());
                return vec![Effect::Pick(self.request, picker)];
            }
            Output if !player.devices_open => {
                player.devices_open = true;
                player.selected_device = player.snapshot.device.map_or(0, |i| i + 1);
                Command::RefreshDevices
            }
            Output | Back => {
                player.devices_open = false;
                return Vec::new();
            }
            Device(index) => {
                player.devices_open = false;
                Command::SetDevice(index.checked_sub(1))
            }
            Refresh => Command::RefreshDevices,
            Track(index) => {
                player.selected = index;
                Command::Play(index)
            }
            MoveUp | MoveDown => {
                let from = player.selected;
                let to = if control == MoveUp {
                    from - 1
                } else {
                    from + 1
                };
                player.selected = to;
                Command::Move { from, to }
            }
            Remove => Command::Remove(player.selected),
            Clear => Command::Clear,
            Previous => Command::Previous,
            Toggle => Command::Toggle,
            Next => Command::Next,
            Stop => Command::Stop,
            Mode => Command::SetMode(player.snapshot.mode.next()),
            Mute => Command::Mute,
            Scroll | Seek | Volume => return Vec::new(),
        };
        vec![Effect::Playback(command)]
    }
}

impl App<PlayerTemplate> for Music {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Notify(Notification::Status(
            msg!("app-music-name").into(),
        ))]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Playback(state) => return self.playback(state),
            Event::Activate(control) => return self.activate(control),
            Event::Select(index) if index < self.player.list_len() => {
                if self.player.devices_open {
                    self.player.selected_device = index;
                } else {
                    self.player.selected = index;
                }
            }
            Event::Volume(volume) => {
                return vec![Effect::Playback(Command::Volume(volume.min(100)))];
            }
            Event::Seek(position) if self.player.enabled(Control::Seek) => {
                let duration = self.player.snapshot.duration.unwrap();
                return vec![Effect::Playback(Command::Seek(position.min(duration)))];
            }
            Event::Open(paths) if !paths.is_empty() => {
                return vec![Effect::Playback(Command::Open(paths))];
            }
            Event::Picked(id, paths) if id == self.request => match self.player.picker.take() {
                Some(Picker::Files { .. }) if !paths.is_empty() => {
                    return vec![Effect::Playback(Command::Open(paths))];
                }
                Some(Picker::Folder) if paths.len() == 1 => {
                    return vec![Effect::Playback(Command::AddFolder(
                        paths.into_iter().next().unwrap(),
                    ))];
                }
                _ => {}
            },
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "music",
            player: &self.player,
            labels: labels(&self.player),
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

fn error_message(error: AudioError) -> Text {
    match error {
        AudioError::ReadFile => msg!("app-music-error-read"),
        AudioError::ReadFolder => msg!("app-music-error-folder"),
        AudioError::EmptyFolder => msg!("app-music-error-empty"),
        AudioError::Decode => msg!("app-music-error-decode"),
        AudioError::Seek => msg!("app-music-error-seek"),
        AudioError::NoDevice => msg!("app-music-error-no-device"),
        AudioError::DeviceLost => msg!("app-music-error-lost"),
        AudioError::Worker => msg!("app-music-error-worker"),
    }
    .into()
}

fn labels(player: &Player) -> Labels {
    let state = &player.snapshot;
    let mode = match state.mode {
        Mode::Sequential => msg!("app-music-mode-sequential"),
        Mode::Shuffle => msg!("app-music-mode-shuffle"),
        Mode::One => msg!("app-music-mode-one"),
        Mode::All => msg!("app-music-mode-all"),
    };
    Labels {
        heading: if player.devices_open {
            msg!("app-music-devices")
        } else if state.scanning {
            msg!("app-music-scanning", count = state.queue.len() as u64)
        } else {
            msg!("app-music-queue", count = state.queue.len() as u64)
        }
        .into(),
        status: match state.status {
            Status::Playing => msg!("app-music-now-playing"),
            Status::Paused => msg!("app-music-paused"),
            Status::Stopped => msg!("app-music-stopped"),
        }
        .into(),
        empty: msg!("app-music-empty").into(),
        no_track: msg!("app-music-no-track").into(),
        default_device: msg!("app-music-default-device").into(),
        open: msg!("app-music-open").into(),
        folder: msg!("app-music-add-folder").into(),
        mode: msg!("app-music-mode", mode = mode).into(),
        output: msg!("app-music-devices").into(),
        refresh: msg!("app-music-refresh").into(),
        back: msg!("app-music-back").into(),
        move_up: msg!("app-music-move-up").into(),
        move_down: msg!("app-music-move-down").into(),
        remove: msg!("app-music-remove").into(),
        clear: if state.scanning && state.queue.is_empty() {
            msg!("app-music-cancel-scan")
        } else {
            msg!("app-music-clear")
        }
        .into(),
        previous: msg!("app-music-previous").into(),
        toggle: if state.status == Status::Playing {
            msg!("app-music-pause")
        } else {
            msg!("app-music-play")
        }
        .into(),
        next: msg!("app-music-next").into(),
        stop: msg!("app-music-stop").into(),
        volume: msg!("app-music-volume").into(),
        mute: if state.muted {
            msg!("app-music-unmute")
        } else {
            msg!("app-music-mute")
        }
        .into(),
        help: msg!("app-music-help").into(),
    }
}
