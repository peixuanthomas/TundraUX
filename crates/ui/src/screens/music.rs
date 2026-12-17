use crate::RenderContext;
use crate::player::PlayerController;
use i18n::msg;
use ratatui::{Frame, layout::Rect};
pub use tundra_sdk::media::Control as MusicControl;
use tundra_sdk::media::{Labels, Mode, Page, Player, Status};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MusicView {
    pub player: Player,
    pub controls: PlayerController,
}

impl MusicView {
    pub fn handle_event(
        &mut self,
        event: crate::InputEvent,
        area: Rect,
    ) -> Option<tundra_sdk::media::Event> {
        let page = Page {
            id: "music",
            player: &self.player,
            labels: labels(&self.player),
        };
        self.controls.handle_event(&page, event, area)
    }
}

pub fn music_layout(area: Rect, model: &MusicView) -> Vec<(MusicControl, Rect)> {
    crate::player::layout(area, &model.player, &model.controls)
}

pub fn render_music(frame: &mut Frame<'_>, area: Rect, model: &MusicView, context: &RenderContext) {
    let page = Page {
        id: "music",
        player: &model.player,
        labels: labels(&model.player),
    };
    model.controls.render(&page, frame, area, context);
}

fn labels(player: &Player) -> Labels {
    let state = &player.snapshot;
    let mode = match state.mode {
        Mode::Sequential => msg!("music-mode-sequential"),
        Mode::Shuffle => msg!("music-mode-shuffle"),
        Mode::One => msg!("music-mode-one"),
        Mode::All => msg!("music-mode-all"),
    };
    Labels {
        heading: if player.devices_open {
            msg!("music-devices")
        } else if state.scanning {
            msg!("music-scanning", count = state.queue.len() as u64)
        } else {
            msg!("music-queue", count = state.queue.len() as u64)
        }
        .into(),
        status: match state.status {
            Status::Playing => msg!("music-now-playing"),
            Status::Paused => msg!("music-paused"),
            Status::Stopped => msg!("music-stopped"),
        }
        .into(),
        empty: msg!("music-empty").into(),
        no_track: msg!("music-no-track").into(),
        default_device: msg!("music-default-device").into(),
        open: msg!("music-open").into(),
        folder: msg!("music-add-folder").into(),
        mode: msg!("music-mode", mode = mode).into(),
        output: msg!("music-devices").into(),
        refresh: msg!("music-refresh").into(),
        back: msg!("music-back").into(),
        move_up: msg!("music-move-up").into(),
        move_down: msg!("music-move-down").into(),
        remove: msg!("music-remove").into(),
        clear: if state.scanning && state.queue.is_empty() {
            msg!("music-cancel-scan")
        } else {
            msg!("music-clear")
        }
        .into(),
        previous: msg!("music-previous").into(),
        toggle: if state.status == Status::Playing {
            msg!("music-pause")
        } else {
            msg!("music-play")
        }
        .into(),
        next: msg!("music-next").into(),
        stop: msg!("music-stop").into(),
        volume: msg!("music-volume").into(),
        mute: if state.muted {
            msg!("music-unmute")
        } else {
            msg!("music-mute")
        }
        .into(),
        help: msg!("music-help").into(),
    }
}
