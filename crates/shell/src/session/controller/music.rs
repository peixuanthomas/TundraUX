use crate::session::*;
use audio_runtime::{AudioError, Command, Snapshot};
use tundra_sdk::media::Event;
use ui::music::{MusicControl as Control, MusicView};

impl ShellSession {
    pub(in crate::session) fn cancel_music_pointer(&mut self) {
        self.pages.music.view.controls.cancel_pointer();
    }

    pub(in crate::session) fn handle_music_input(&mut self, event: InputEvent) {
        let (width, height) = self.terminal_size;
        let ui::ShellLayout::Full { main, .. } =
            self.shell_layout_for(Rect::new(0, 0, width, height))
        else {
            self.cancel_music_pointer();
            return;
        };
        match input(&mut self.pages.music.view, main, event) {
            Some(Action::Pick(folder)) => self.pick_music(folder),
            Some(Action::Playback(command)) => self.pages.music.commands.push_back(command),
            None => {}
        }
    }

    pub(in crate::session) fn update_music(&mut self, snapshot: Snapshot) {
        let (width, height) = self.terminal_size;
        let area = match self.shell_layout_for(Rect::new(0, 0, width, height)) {
            ui::ShellLayout::Full { main, .. } => main,
            _ => Rect::default(),
        };
        if snapshot.error != self.pages.music.view.player.snapshot.error {
            if let Some(error) = snapshot.error {
                self.notify_page_alert_with_key(
                    "music.playback",
                    error_message(error),
                    ui::NotificationTone::Error,
                );
            } else {
                self.resolve_page_alert("music.playback");
            }
        }
        apply_snapshot(&mut self.pages.music.view, area, snapshot);
    }
}

fn error_message(error: AudioError) -> i18n::LocalizedMessage {
    match error {
        AudioError::ReadFile => i18n::msg!("music-error-read"),
        AudioError::ReadFolder => i18n::msg!("music-error-folder"),
        AudioError::EmptyFolder => i18n::msg!("music-error-empty"),
        AudioError::Decode => i18n::msg!("music-error-decode"),
        AudioError::Seek => i18n::msg!("music-error-seek"),
        AudioError::NoDevice => i18n::msg!("music-error-no-device"),
        AudioError::DeviceLost => i18n::msg!("music-error-lost"),
        AudioError::Worker => i18n::msg!("music-error-worker"),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Pick(bool),
    Playback(Command),
}

fn apply_snapshot(view: &mut MusicView, area: Rect, state: Snapshot) {
    let player = &mut view.player;
    player.replace(state);
    view.controls.sync(player, area);
}

fn input(view: &mut MusicView, area: Rect, event: InputEvent) -> Option<Action> {
    match view.handle_event(event, area)? {
        Event::Activate(control) => activate(view, area, control),
        Event::Volume(level) => Some(Action::Playback(Command::Volume(level))),
        Event::Seek(position) => Some(Action::Playback(Command::Seek(position))),
        Event::Select(index) => {
            if view.player.devices_open {
                view.player.selected_device = index;
            } else {
                view.player.selected = index;
            }
            view.controls.sync(&view.player, area);
            None
        }
        _ => None,
    }
}

fn activate(view: &mut MusicView, area: Rect, control: Control) -> Option<Action> {
    use Control::*;
    let player = &mut view.player;
    if !player.enabled(control) {
        return None;
    }
    let command = match control {
        Open | Folder => return Some(Action::Pick(control == Folder)),
        Mode => Command::SetMode(player.snapshot.mode.next()),
        Output if !player.devices_open => {
            player.devices_open = true;
            player.selected_device = player.snapshot.device.map_or(0, |i| i + 1);
            Command::RefreshDevices
        }
        Output | Back | Device(_) => {
            player.devices_open = false;
            view.controls.sync(player, area);
            if let Device(index) = control {
                Command::SetDevice(index.checked_sub(1))
            } else {
                return None;
            }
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
        Mute => Command::Mute,
        Scroll | Seek | Volume => return None,
    };
    view.controls.sync(player, area);
    Some(Action::Playback(command))
}

#[cfg(test)]
#[path = "../../../tests/unit/session/controller/music.rs"]
mod tests;
