//! Focus, gestures and layout for the SDK player template.
mod input;
mod layout;
mod render;

use crate::components::FormDialog;
pub use layout::{capacity, layout};
use ratatui::layout::Rect;
use tundra_sdk::media::{Control, Page, Player};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlayerController {
    pub focus: Control,
    pub offset: usize,
    pub device_offset: usize,
    pub pressed: Option<Control>,
    pub preview_percent: Option<u8>,
    hover: Option<Control>,
    pointer: Option<(u16, u16)>,
    pointer_focus: bool,
    unfocused: bool,
    scroll_anchor: u16,
    devices_open: bool,
    revision: u64,
    cursor: usize,
    area: Rect,
    help: Option<Box<FormDialog>>,
}

impl PlayerController {
    pub fn modal(&self) -> bool {
        self.help.is_some()
    }

    pub fn can_go_back(&self) -> bool {
        self.modal() || self.devices_open || self.pressed.is_some()
    }

    pub fn keyboard_focus_visible(&self) -> bool {
        !self.unfocused && !self.pointer_focus
    }

    pub fn pointer_position(&self) -> Option<(u16, u16)> {
        self.pointer
            .filter(|_| self.pointer_focus && !self.unfocused)
    }

    pub fn cancel_pointer(&mut self) {
        self.hover = None;
        self.pressed = None;
        self.preview_percent = None;
        if let Some(form) = &mut self.help {
            form.interaction.cancel_pointer();
        }
    }

    pub fn sync(&mut self, player: &Player, area: Rect) {
        let switched = self.devices_open != player.devices_open;
        let changed = switched || self.revision != player.revision || self.area != area;
        if changed || self.pressed.is_some_and(|control| !player.enabled(control)) {
            self.cancel_pointer();
        }
        if switched {
            self.focus = if player.devices_open {
                player.row(player.cursor())
            } else {
                Control::Output
            };
        }
        if player.list_len() > 0 && matches!(self.focus, Control::Track(_) | Control::Device(_)) {
            self.focus = player.row(player.cursor());
        } else if !player.enabled(self.focus) {
            self.focus = Control::Open;
        }
        if changed || self.cursor != player.cursor() {
            self.ensure_visible(player, area);
        }
        self.devices_open = player.devices_open;
        self.revision = player.revision;
        self.cursor = player.cursor();
        self.area = area;
    }

    pub fn refresh_help(&mut self, page: &Page<'_>) {
        if let Some(form) = &mut self.help {
            form.title = i18n::tr!("sdk-ui-help");
            form.message = page.labels.help.render_current();
            form.cancel_label = Some(i18n::tr!("sdk-ui-close"));
        }
    }

    fn list_offset(&self, player: &Player, area: Rect) -> usize {
        let offset = if player.devices_open {
            self.device_offset
        } else {
            self.offset
        };
        offset.min(player.list_len().saturating_sub(capacity(area)))
    }

    fn scroll(&mut self, player: &Player, area: Rect, offset: usize) {
        let offset = offset.min(player.list_len().saturating_sub(capacity(area)));
        if player.devices_open {
            self.device_offset = offset;
        } else {
            self.offset = offset;
        }
    }

    fn ensure_visible(&mut self, player: &Player, area: Rect) {
        let index = player.cursor();
        let first = (index + 1).saturating_sub(capacity(area).max(1));
        self.scroll(
            player,
            area,
            self.list_offset(player, area).clamp(first, index),
        );
    }
}
