use super::{PlayerController, capacity, layout};
use crate::components::{
    FormDialog, FormEvent, ScrollbarLayout, ScrollbarOrientation, seek_position, slider_ratio,
};
use crate::{
    InputEvent, InputPhase, Key, KeyEvent, MediaKey, MouseButton, MouseEvent, MouseKind,
    ScrollDirection,
};
use ratatui::layout::Rect;
use std::time::Duration;
use tundra_sdk::media::{Control, Event, Page, Player, Status};

impl PlayerController {
    pub fn handle_event(
        &mut self,
        page: &Page<'_>,
        event: InputEvent,
        area: Rect,
    ) -> Option<Event> {
        let player = page.player;
        self.sync(player, area);
        match &event {
            InputEvent::FocusLost | InputEvent::FocusGained | InputEvent::Resize { .. } => {
                self.cancel_pointer();
                self.unfocused = matches!(event, InputEvent::FocusLost);
                return None;
            }
            InputEvent::Key(key) => {
                if key.phase == InputPhase::Release {
                    return None;
                }
                let cancel = key.key == Key::Escape && self.pressed.is_some();
                self.cancel_pointer();
                self.pointer_focus = false;
                if cancel {
                    return None;
                }
                if key.key == Key::F(1) && key.is_unmodified_action_key() {
                    if key.phase == InputPhase::Press && self.help.take().is_none() {
                        let mut form = FormDialog::new(format!("{}.help", page.id), "", Vec::new());
                        form.dismiss_only = true;
                        self.help = Some(Box::new(form));
                        self.refresh_help(page);
                    }
                    return None;
                }
            }
            InputEvent::Mouse(mouse) => {
                let moved = self.pointer.replace(mouse.coordinates()) != Some(mouse.coordinates());
                if mouse.kind == MouseKind::Moved && !moved {
                    return None;
                }
                self.pointer_focus = true;
            }
            _ => return None,
        }
        if let Some(form) = &mut self.help {
            if matches!(form.handle_event(event, area), FormEvent::Action(_)) {
                self.help = None;
            }
            return None;
        }
        match event {
            InputEvent::Key(key) if !key.has_non_shift_modifier() => {
                self.keyboard(player, area, key)
            }
            InputEvent::Mouse(mouse) => self.pointer_event(player, area, mouse),
            _ => None,
        }
    }

    fn keyboard(&mut self, player: &Player, area: Rect, key: KeyEvent) -> Option<Event> {
        use Control::*;
        let selected = player.cursor();
        let page = capacity(area);
        let state = &player.snapshot;
        let change_volume = |increase: bool| {
            Some(Event::Volume(
                state
                    .volume
                    .saturating_add_signed(if increase { 5 } else { -5 })
                    .min(100),
            ))
        };
        let action = match key.key {
            Key::Escape if player.devices_open => Back,
            Key::Escape => {
                self.focus = Open;
                return None;
            }
            Key::Tab | Key::BackTab => {
                let reverse = key.key == Key::BackTab || key.modifiers.shift;
                let mut order = Vec::new();
                for (control, _) in layout(area, player, self) {
                    if !player.enabled(control) || control == Scroll {
                        continue;
                    }
                    let target = match control {
                        Track(_) | Device(_) => player.row(selected),
                        other => other,
                    };
                    if order.last() != Some(&target) {
                        order.push(target);
                    }
                }
                if let Some(i) = order.iter().position(|c| *c == self.focus) {
                    let step = if reverse { order.len() - 1 } else { 1 };
                    self.focus = order[(i + step) % order.len()];
                } else if let Some(first) = order.first() {
                    self.focus = *first;
                }
                if matches!(self.focus, Track(_) | Device(_)) {
                    self.ensure_visible(player, area);
                }
                return None;
            }
            Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                let last = player.list_len().checked_sub(1)?;
                let index = match key.key {
                    Key::Up => selected.saturating_sub(1),
                    Key::Down => selected + 1,
                    Key::PageUp => selected.saturating_sub(page),
                    Key::PageDown => selected + page,
                    Key::Home => 0,
                    _ => last,
                }
                .min(last);
                self.focus = player.row(index);
                if index == selected {
                    self.ensure_visible(player, area);
                }
                return Some(Event::Select(index));
            }
            Key::Left | Key::Right if self.focus == Volume => {
                return change_volume(key.key == Key::Right);
            }
            Key::Left | Key::Right | Key::Media(MediaKey::Rewind | MediaKey::FastForward)
                if player.enabled(Seek) =>
            {
                let step = Duration::from_secs(5);
                let position = if matches!(key.key, Key::Left | Key::Media(MediaKey::Rewind)) {
                    state.position.saturating_sub(step)
                } else {
                    (state.position + step).min(state.duration?)
                };
                return Some(Event::Seek(position));
            }
            Key::Char('+' | '=') | Key::Media(MediaKey::RaiseVolume) => return change_volume(true),
            Key::Char('-') | Key::Media(MediaKey::LowerVolume) => return change_volume(false),
            _ if key.phase != InputPhase::Press => return None,
            Key::Char('o' | 'O') => Open,
            Key::Char('m' | 'M') | Key::Media(MediaKey::MuteVolume) => Mute,
            Key::Char(' ') | Key::Space | Key::Media(MediaKey::PlayPause) => Toggle,
            Key::Media(MediaKey::Play) if state.status != Status::Playing => Toggle,
            Key::Media(MediaKey::Pause) if state.status == Status::Playing => Toggle,
            Key::Media(MediaKey::Stop) => Stop,
            Key::Media(MediaKey::TrackPrevious) => Previous,
            Key::Media(MediaKey::TrackNext) => Next,
            Key::Delete if !player.devices_open => Remove,
            Key::Enter => self.focus,
            _ => return None,
        };
        player.enabled(action).then_some(Event::Activate(action))
    }

    fn pointer_event(&mut self, player: &Player, area: Rect, mouse: MouseEvent) -> Option<Event> {
        use Control::*;
        let point = mouse.coordinates();
        let hit = layout(area, player, self)
            .into_iter()
            .find(|(control, rect)| {
                player.enabled(*control)
                    && if *control == Scroll {
                        ScrollbarOrientation::VerticalRight.hit_test(*rect, point)
                    } else {
                        rect.contains(point.into())
                    }
            });
        let target = hit.map(|(control, _)| control);
        match mouse.kind {
            MouseKind::Moved => {
                if self.pressed.is_some() && self.pressed != target {
                    self.cancel_pointer();
                }
                self.hover = target;
            }
            MouseKind::Scroll(direction) => {
                self.cancel_pointer();
                let delta = match direction {
                    ScrollDirection::Up => -3,
                    ScrollDirection::Down => 3,
                    _ => return None,
                };
                if target == Some(Volume) {
                    return Some(Event::Volume(
                        player
                            .snapshot
                            .volume
                            .saturating_add_signed(-delta)
                            .min(100),
                    ));
                }
                self.scroll(
                    player,
                    area,
                    self.list_offset(player, area)
                        .saturating_add_signed(delta.into()),
                );
            }
            MouseKind::Down(MouseButton::Left)
            | MouseKind::Click(MouseButton::Left)
            | MouseKind::Drag(MouseButton::Left)
            | MouseKind::Up(MouseButton::Left) => {
                let down = matches!(mouse.kind, MouseKind::Down(_) | MouseKind::Click(_));
                let up = matches!(mouse.kind, MouseKind::Up(_) | MouseKind::Click(_));
                if down {
                    self.cancel_pointer();
                    self.pressed = target;
                }
                if target.is_none() || self.pressed != target {
                    self.cancel_pointer();
                    return None;
                }
                let (control, rect) = hit?;
                self.hover = target;
                if control == Scroll {
                    let bar = ScrollbarLayout::new(
                        (),
                        rect,
                        player.list_len(),
                        capacity(area),
                        self.list_offset(player, area),
                        false,
                    )?;
                    if down {
                        self.scroll_anchor = bar.grab_at(point);
                    }
                    self.scroll(player, area, bar.offset_at(point, self.scroll_anchor));
                } else if control == Volume {
                    self.preview_percent =
                        Some((100.0 * slider_ratio(rect, point.0)).round() as u8);
                }
                if up {
                    let volume = self.preview_percent;
                    self.cancel_pointer();
                    if control != Scroll {
                        self.focus = control;
                    }
                    return match control {
                        Scroll => None,
                        Volume => Some(Event::Volume(volume?)),
                        Seek => Some(Event::Seek(seek_position(
                            rect,
                            point.0,
                            player.snapshot.duration?,
                        ))),
                        _ => Some(Event::Activate(control)),
                    };
                }
            }
            _ => self.cancel_pointer(),
        }
        None
    }
}
