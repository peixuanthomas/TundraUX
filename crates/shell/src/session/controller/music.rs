use crate::session::*;
use audio_runtime::{AudioError, Command, Snapshot, Status};
use ui::music::{MusicControl as Control, MusicView, music_capacity, music_layout};
use ui::{MediaKey, MouseEventKind};

impl ShellSession {
    pub(in crate::session) fn cancel_music_pointer(&mut self) {
        cancel_input(&mut self.pages.music.view);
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
        if snapshot.error != self.pages.music.view.snapshot.error {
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
    let changed = state.current != view.snapshot.current;
    let edited = !std::sync::Arc::ptr_eq(&view.snapshot.queue, &state.queue);
    let outputs_changed =
        view.snapshot.device != state.device || view.snapshot.devices != state.devices;
    if changed
        && (!edited || state.queue.len() > view.snapshot.queue.len())
        && let Some(current) = state.current
    {
        view.selected = current;
    }
    view.selected = view.selected.min(state.queue.len().saturating_sub(1));
    if outputs_changed {
        view.selected_device = state.device.map_or(0, |index| index + 1);
    }
    if outputs_changed || edited {
        cancel_input(view);
    }
    view.snapshot = state;
    if view.list_len() > 0 && matches!(view.focus, Control::Track(_) | Control::Device(_)) {
        view.focus = view.row(cursor(view));
    } else if !view.enabled(view.focus) {
        view.focus = Control::Open;
    }
    if changed || edited || (outputs_changed && view.devices_open) {
        ensure_visible(view, area);
    }
}

fn cancel_input(view: &mut MusicView) {
    view.hover = None;
    view.pressed = None;
    view.preview_percent = None;
}

fn cursor(view: &MusicView) -> usize {
    if view.devices_open {
        view.selected_device
    } else {
        view.selected
    }
}

fn scroll(view: &mut MusicView, area: Rect, offset: usize) {
    let offset = offset.min(view.list_len().saturating_sub(music_capacity(area)));
    if view.devices_open {
        view.device_offset = offset;
    } else {
        view.offset = offset;
    }
}

fn ensure_visible(view: &mut MusicView, area: Rect) {
    let index = cursor(view);
    let first = (index + 1).saturating_sub(music_capacity(area).max(1));
    scroll(view, area, view.list_offset(area).clamp(first, index));
}

fn select(view: &mut MusicView, area: Rect, index: usize) {
    if view.list_len() == 0 {
        return;
    }
    let index = index.min(view.list_len() - 1);
    if view.devices_open {
        view.selected_device = index;
    } else {
        view.selected = index;
    }
    view.focus = view.row(index);
    ensure_visible(view, area);
}

fn input(view: &mut MusicView, area: Rect, event: InputEvent) -> Option<Action> {
    match event {
        InputEvent::FocusLost | InputEvent::Resize { .. } => {
            cancel_input(view);
            view.pointer_focus = true;
            ensure_visible(view, area);
            None
        }
        InputEvent::Key(key)
            if key.phase != InputPhase::Release && !key.has_non_shift_modifier() =>
        {
            cancel_input(view);
            view.pointer_focus = false;
            keyboard(view, area, key)
        }
        InputEvent::Mouse(mouse) => pointer(view, area, mouse),
        _ => None,
    }
}

fn keyboard(view: &mut MusicView, area: Rect, key: KeyInput) -> Option<Action> {
    use Control::*;
    let selected = cursor(view);
    let pressed = key.phase == InputPhase::Press;
    let page = music_capacity(area);
    let change_volume = |increase: bool| {
        let volume = view
            .snapshot
            .volume
            .saturating_add_signed(if increase { 5 } else { -5 });
        Some(Action::Playback(Command::Volume(volume.min(100))))
    };
    match key.key {
        InputKey::Escape => {
            view.focus = if view.devices_open { Output } else { Open };
            view.devices_open = false;
        }
        InputKey::Tab | InputKey::BackTab => {
            let reverse = key.key == InputKey::BackTab || key.modifiers.shift;
            let mut order = Vec::new();
            for (control, _) in music_layout(area, view) {
                if !view.enabled(control) || control == Scroll {
                    continue;
                }
                if matches!(control, Track(_) | Device(_)) {
                    let row = view.row(selected);
                    if order.last() != Some(&row) {
                        order.push(row);
                    }
                } else {
                    order.push(control);
                }
            }
            if let Some(i) = order.iter().position(|c| *c == view.focus) {
                let step = if reverse { order.len() - 1 } else { 1 };
                view.focus = order[(i + step) % order.len()];
            } else {
                view.focus = Open;
            }
            if matches!(view.focus, Track(_) | Device(_)) {
                ensure_visible(view, area);
            }
        }
        InputKey::Up => select(view, area, selected.saturating_sub(1)),
        InputKey::Down => select(view, area, selected + 1),
        InputKey::PageUp => select(view, area, selected.saturating_sub(page)),
        InputKey::PageDown => select(view, area, selected + page),
        InputKey::Home => select(view, area, 0),
        InputKey::End => select(view, area, usize::MAX),
        InputKey::Left | InputKey::Right if view.focus == Volume => {
            return change_volume(key.key == InputKey::Right);
        }
        InputKey::Left
        | InputKey::Right
        | InputKey::Media(MediaKey::Rewind | MediaKey::FastForward)
            if view.enabled(Seek) =>
        {
            let step = Duration::from_secs(5);
            let value = if matches!(key.key, InputKey::Left | InputKey::Media(MediaKey::Rewind)) {
                view.snapshot.position.saturating_sub(step)
            } else {
                view.snapshot.position + step
            };
            return Some(Action::Playback(Command::Seek(value)));
        }
        InputKey::Char('+' | '=') | InputKey::Media(MediaKey::RaiseVolume) => {
            return change_volume(true);
        }
        InputKey::Char('-') | InputKey::Media(MediaKey::LowerVolume) => {
            return change_volume(false);
        }
        _ if !pressed => {}
        InputKey::Char('o' | 'O') => return activate(view, area, Open),
        InputKey::Char('m' | 'M') | InputKey::Media(MediaKey::MuteVolume) => {
            return activate(view, area, Mute);
        }
        InputKey::Char(' ') | InputKey::Space | InputKey::Media(MediaKey::PlayPause) => {
            return activate(view, area, Toggle);
        }
        InputKey::Media(MediaKey::Play) if view.snapshot.status != Status::Playing => {
            return activate(view, area, Toggle);
        }
        InputKey::Media(MediaKey::Pause) if view.snapshot.status == Status::Playing => {
            return activate(view, area, Toggle);
        }
        InputKey::Media(MediaKey::Stop) => return activate(view, area, Stop),
        InputKey::Media(MediaKey::TrackPrevious) => return activate(view, area, Previous),
        InputKey::Media(MediaKey::TrackNext) => return activate(view, area, Next),
        InputKey::Delete if !view.devices_open => return activate(view, area, Remove),
        InputKey::Enter => return activate(view, area, view.focus),
        _ => {}
    }
    None
}

fn activate(view: &mut MusicView, area: Rect, control: Control) -> Option<Action> {
    use Control::*;
    if !view.enabled(control) {
        return None;
    }
    let command = match control {
        Open | Folder => return Some(Action::Pick(control == Folder)),
        Mode => Command::SetMode(view.snapshot.mode.next()),
        Output if !view.devices_open => {
            view.devices_open = true;
            select(
                view,
                area,
                view.snapshot.device.map_or(0, |index| index + 1),
            );
            Command::RefreshDevices
        }
        Output | Back | Device(_) => {
            view.devices_open = false;
            view.focus = Output;
            if let Device(index) = control {
                Command::SetDevice(index.checked_sub(1))
            } else {
                return None;
            }
        }
        Refresh => Command::RefreshDevices,
        Track(index) => {
            select(view, area, index);
            Command::Play(index)
        }
        MoveUp | MoveDown => {
            let from = view.selected;
            let to = if control == MoveUp {
                from - 1
            } else {
                from + 1
            };
            view.selected = to;
            ensure_visible(view, area);
            Command::Move { from, to }
        }
        Remove => Command::Remove(view.selected),
        Clear => Command::Clear,
        Previous => Command::Previous,
        Toggle => Command::Toggle,
        Next => Command::Next,
        Stop => Command::Stop,
        Mute => Command::Mute,
        Scroll | Seek | Volume => return None,
    };
    Some(Action::Playback(command))
}

fn pointer(view: &mut MusicView, area: Rect, mouse: MouseInput) -> Option<Action> {
    use Control::*;
    let position = (mouse.column(), mouse.row());
    if mouse.kind == MouseEventKind::Moved && view.pointer == Some(position) {
        return None;
    }
    view.pointer = Some(position);
    view.pointer_focus = true;
    let controls = music_layout(area, view);
    let hit = controls
        .iter()
        .find(|(control, rect)| view.enabled(*control) && rect_contains(*rect, position))
        .copied();
    let target = hit.map(|(control, _)| control);
    match mouse.kind {
        MouseEventKind::Moved => view.hover = target,
        MouseEventKind::Scroll(direction) => {
            cancel_input(view);
            if let ScrollDirection::Up | ScrollDirection::Down = direction {
                let delta = if direction == ScrollDirection::Up {
                    -3
                } else {
                    3
                };
                if target == Some(Volume) {
                    return Some(Action::Playback(Command::Volume(
                        view.snapshot.volume.saturating_add_signed(-delta).min(100),
                    )));
                }
                scroll(
                    view,
                    area,
                    view.list_offset(area).saturating_add_signed(delta.into()),
                );
            }
        }
        MouseEventKind::Down(PointerButton::Left)
        | MouseEventKind::Click(PointerButton::Left)
        | MouseEventKind::Drag(PointerButton::Left)
        | MouseEventKind::Up(PointerButton::Left) => {
            let down = matches!(
                mouse.kind,
                MouseEventKind::Down(_) | MouseEventKind::Click(_)
            );
            let up = matches!(mouse.kind, MouseEventKind::Up(_) | MouseEventKind::Click(_));
            if down {
                cancel_input(view);
                view.pressed = target;
            }
            if target.is_none() || view.pressed != target {
                cancel_input(view);
                return None;
            }
            let (control, rect) = hit?;
            view.hover = target;
            if control == Scroll {
                let capacity = music_capacity(area);
                let len = view.list_len();
                let bar = ui::components::Scrollbar::new(len, capacity, view.list_offset(area));
                let (top, size) = bar.thumb_range(rect);
                let y = position.1 - rect.y;
                if down {
                    view.scroll_anchor = if (top..top + size).contains(&y) {
                        y - top
                    } else {
                        size / 2
                    };
                }
                let range = usize::from(rect.height.saturating_sub(size)).max(1);
                let value = usize::from(y.saturating_sub(view.scroll_anchor));
                scroll(
                    view,
                    area,
                    (value * len.saturating_sub(capacity) + range / 2) / range,
                );
            } else if matches!(control, Volume | Seek) {
                let ratio =
                    f64::from(position.0 - rect.x) / f64::from(rect.width.saturating_sub(1).max(1));
                let percent = (100.0 * ratio).round() as u8;
                view.preview_percent = Some(percent);
                if up {
                    cancel_input(view);
                    view.focus = control;
                    let command = if control == Volume {
                        Command::Volume(percent)
                    } else {
                        Command::Seek(view.snapshot.duration?.mul_f64(ratio))
                    };
                    return Some(Action::Playback(command));
                }
            }
            if up {
                cancel_input(view);
                if control != Scroll {
                    view.focus = control;
                }
                return activate(view, area, control);
            }
        }
        _ => cancel_input(view),
    }
    None
}

#[cfg(test)]
#[path = "../../../tests/unit/session/controller/music.rs"]
mod tests;
