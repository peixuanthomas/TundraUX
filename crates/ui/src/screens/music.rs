use crate::RenderContext;
use crate::components::{
    Button, ButtonEmphasis, ComponentState, ProgressGauge, Scrollbar, Surface, fill_button_gaps,
    truncate_to_terminal_width,
};
use audio_runtime::{AudioError, Snapshot, Status};
use ratatui::{
    Frame,
    layout::{HorizontalAlignment, Rect},
    style::Style,
    widgets::Paragraph,
};
use std::time::Duration;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MusicControl {
    #[default]
    Open,
    Folder,
    Mode,
    Output,
    Track(usize),
    Device(usize),
    Scroll,
    MoveUp,
    MoveDown,
    Remove,
    Clear,
    Refresh,
    Back,
    Seek,
    Previous,
    Toggle,
    Next,
    Stop,
    Volume,
    Mute,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MusicView {
    pub snapshot: Snapshot,
    pub focus: MusicControl,
    pub selected: usize,
    pub offset: usize,
    pub devices_open: bool,
    pub selected_device: usize,
    pub device_offset: usize,
    pub hover: Option<MusicControl>,
    pub pressed: Option<MusicControl>,
    pub pointer: Option<(u16, u16)>,
    pub preview_percent: Option<u8>,
    pub scroll_anchor: u16,
    pub pointer_focus: bool,
}

impl MusicView {
    pub fn list_len(&self) -> usize {
        if self.devices_open {
            self.snapshot.devices.len() + 1
        } else {
            self.snapshot.queue.len()
        }
    }

    pub fn row(&self, index: usize) -> MusicControl {
        if self.devices_open {
            MusicControl::Device(index)
        } else {
            MusicControl::Track(index)
        }
    }

    pub fn list_offset(&self, area: Rect) -> usize {
        let offset = if self.devices_open {
            self.device_offset
        } else {
            self.offset
        };
        offset.min(self.list_len().saturating_sub(music_capacity(area)))
    }

    pub fn enabled(&self, control: MusicControl) -> bool {
        use MusicControl::*;
        let len = self.snapshot.queue.len();
        match control {
            Track(index) => index < len && !self.devices_open,
            Device(index) => index <= self.snapshot.devices.len() && self.devices_open,
            MoveUp => self.selected > 0 && self.selected < len,
            MoveDown => self.selected + 1 < len,
            Clear => len != 0 || self.snapshot.scanning,
            Remove | Toggle | Previous | Next => len != 0,
            Stop => self.snapshot.status != Status::Stopped,
            Seek => self.snapshot.status != Status::Stopped && self.snapshot.duration.is_some(),
            _ => true,
        }
    }
}

pub fn music_capacity(area: Rect) -> usize {
    usize::from(area.height.saturating_sub(9))
}

fn columns(area: Rect) -> (Rect, Rect) {
    let inner = area.inner(ratatui::layout::Margin::new(2, 0));
    let w = inner.width.saturating_sub(4) / 2;
    (
        Rect::new(inner.x, inner.y, w, inner.height),
        Rect::new(inner.right() - w, inner.y, w, inner.height),
    )
}

fn line(area: Rect, y: u16) -> Rect {
    Rect::new(area.x, area.y.saturating_add(y), area.width, 1).intersection(area)
}

pub fn music_layout(area: Rect, model: &MusicView) -> Vec<(MusicControl, Rect)> {
    use MusicControl::*;
    let (left, right) = columns(area);
    let mut controls = Vec::new();
    let toolbar = Rect::new(
        left.x,
        left.y,
        right.right().saturating_sub(left.x),
        left.height,
    );
    buttons(
        &mut controls,
        line(toolbar, 1),
        &[Open, Folder, Mode, Output],
    );
    let visible = music_capacity(area);
    let offset = model.list_offset(area);
    let scroll = model.list_len() > visible;
    for (row, index) in (offset..model.list_len()).take(visible).enumerate() {
        let mut rect = line(left, 4 + row as u16);
        if scroll {
            rect.width = rect.width.saturating_sub(2);
        }
        controls.push((model.row(index), rect));
    }
    if scroll {
        controls.push((
            Scroll,
            Rect::new(
                left.right().saturating_sub(1),
                left.y + 4,
                1,
                visible as u16,
            ),
        ));
    }
    let bottom = line(left, left.height.saturating_sub(4));
    if model.devices_open {
        buttons(&mut controls, bottom, &[Refresh, Back]);
    } else {
        buttons(&mut controls, bottom, &[MoveUp, MoveDown, Remove, Clear]);
    }
    let start = right.height.saturating_sub(16) / 2;
    controls.push((Seek, line(right, start + 8)));
    buttons(
        &mut controls,
        line(right, start + 10),
        &[Previous, Toggle, Next, Stop],
    );
    let mut volume = line(right, start + 12);
    let mute_width = volume.width.min(11);
    volume.width = volume.width.saturating_sub(mute_width + 2);
    controls.push((Volume, volume));
    controls.push((
        Mute,
        Rect::new(
            right.right() - mute_width,
            volume.y,
            mute_width,
            volume.height,
        ),
    ));
    controls.retain(|(_, rect)| !rect.is_empty());
    controls
}

fn buttons(controls: &mut Vec<(MusicControl, Rect)>, row: Rect, items: &[MusicControl]) {
    let n = items.len() as u16;
    let gap = 2;
    let width = row.width.saturating_sub((n - 1) * gap);
    for (index, item) in items.iter().enumerate() {
        let i = index as u16;
        let start = u32::from(width) * u32::from(i) / u32::from(n);
        let end = u32::from(width) * u32::from(i + 1) / u32::from(n);
        let x = row.x.saturating_add(start as u16 + i * gap);
        controls.push((*item, Rect::new(x, row.y, (end - start) as u16, row.height)));
    }
}

pub fn render_music(frame: &mut Frame<'_>, area: Rect, model: &MusicView, context: &RenderContext) {
    use MusicControl::*;
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, context);
    let theme = context.compatibility_theme();
    let state = &model.snapshot;
    let (left, right) = columns(area);
    let start = right.height.saturating_sub(16) / 2;
    let header = if model.devices_open {
        i18n::tr!("music-devices")
    } else if state.scanning {
        i18n::tr!("music-scanning", count = state.queue.len() as u64)
    } else {
        i18n::tr!("music-queue", count = state.queue.len() as u64)
    };
    let status = match state.status {
        Status::Playing => i18n::tr!("music-now-playing"),
        Status::Paused => i18n::tr!("music-paused"),
        Status::Stopped => i18n::tr!("music-stopped"),
    };
    let title = if !state.title.is_empty() {
        state.title.clone()
    } else if let Some(index) = state.current {
        filename(model, index)
    } else {
        i18n::tr!("music-no-track")
    };
    let by = [state.artist.as_str(), state.album.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let mut text = |rect: Rect, value: String, style: Style| {
        frame.render_widget(
            Paragraph::new(truncate_to_terminal_width(&value, rect.width as usize)).style(style),
            rect,
        );
    };
    text(line(left, 3), header, theme.title_style());
    if model.list_len() == 0 && !state.scanning {
        text(line(left, 5), i18n::tr!("music-empty"), theme.muted_style());
    }
    text(
        line(right, start + 3),
        status,
        theme.body_style().fg(context.theme.accent),
    );
    text(line(right, start + 5), title, theme.title_style());
    text(line(right, start + 6), by, theme.muted_style());
    if let Some(error) = state.error {
        let row = line(area, area.height.saturating_sub(2));
        text(
            row,
            error_message(error),
            theme.body_style().fg(context.theme.danger),
        );
    } else {
        let device = state
            .device
            .and_then(|index| state.devices.get(index).cloned())
            .unwrap_or_else(|| i18n::tr!("music-default-device"));
        text(
            line(right, area.height.saturating_sub(2)),
            format!("{} · {device}", i18n::tr!("music-devices")),
            theme.muted_style(),
        );
    }

    let controls = music_layout(area, model);
    for &(control, rect) in &controls {
        let component = ComponentState::default()
            .focused(model.focus == control && !model.pointer_focus)
            .hovered(model.hover == Some(control))
            .active(model.pressed == Some(control))
            .disabled(!model.enabled(control));
        if control == Scroll {
            Scrollbar::new(
                model.list_len(),
                music_capacity(area),
                model.list_offset(area),
            )
            .render_frame(frame, rect, context);
        } else if matches!(control, Seek | Volume) {
            render_slider(frame, rect, model, context, control, component);
        } else {
            let (id, label) = action_label(control, model);
            let mut button = Button::new(id, label);
            button.state = component;
            if let Track(index) | Device(index) = control {
                let selected = if model.devices_open {
                    model.selected_device
                } else {
                    model.selected
                };
                button = button
                    .with_label_alignment(HorizontalAlignment::Left)
                    .with_capture_role("listitem")
                    .with_current(index == selected)
                    .with_background(context.theme.surface);
            } else if matches!(control, Clear | Remove) {
                button = button.with_emphasis(ButtonEmphasis::Danger);
            } else if control == Toggle {
                button = button.with_emphasis(ButtonEmphasis::Primary);
            }
            button.render_borderless_frame(frame, rect, &theme);
        }
    }
    fill_button_gaps(
        frame.buffer_mut(),
        controls
            .iter()
            .filter(|(control, _)| !matches!(control, Track(_) | Device(_) | Scroll))
            .map(|(_, rect)| *rect),
    );
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn render_slider(
    frame: &mut Frame<'_>,
    rect: Rect,
    model: &MusicView,
    context: &RenderContext,
    control: MusicControl,
    component: ComponentState,
) {
    let state = &model.snapshot;
    let preview = model
        .preview_percent
        .filter(|_| model.pressed == Some(control));
    let (id, label, ratio) = if control == MusicControl::Seek {
        let duration = state.duration.unwrap_or_default();
        let position = preview.map_or(state.position, |percent| {
            duration.mul_f64(f64::from(percent) / 100.0)
        });
        let total = state.duration.map(clock).unwrap_or_else(|| "--:--".into());
        (
            "music.seek",
            format!("{} / {total}", clock(position)),
            position.as_secs_f64() / duration.as_secs_f64().max(0.001),
        )
    } else {
        let level = preview.unwrap_or(state.volume);
        (
            "music.volume",
            format!("{}  {level}%", i18n::tr!("music-volume")),
            f64::from(level) / 100.0,
        )
    };
    crate::automation::control(id, "slider", &label, rect, component, &["click", "drag"]);
    let theme = context.compatibility_theme();
    if component.disabled {
        frame.render_widget(
            Paragraph::new(label)
                .centered()
                .style(theme.disabled_style()),
            rect,
        );
        return;
    }
    let fill = if component.active {
        theme.button_pressed_color()
    } else {
        context.theme.accent
    };
    let track = if component.focused || component.hovered {
        context.theme.accent_soft
    } else {
        context.theme.raised
    };
    frame.render_widget(
        ProgressGauge::new(label, ratio, fill, track, &context.theme),
        rect,
    );
}

fn filename(model: &MusicView, index: usize) -> String {
    model.snapshot.queue[index]
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn action_label(control: MusicControl, model: &MusicView) -> (String, String) {
    use MusicControl::*;
    let state = &model.snapshot;
    let (id, label) = match control {
        Open => ("open", i18n::tr!("music-open")),
        Folder => ("folder", i18n::tr!("music-add-folder")),
        Mode => {
            let mode = match state.mode {
                audio_runtime::Mode::Sequential => i18n::tr!("music-mode-sequential"),
                audio_runtime::Mode::Shuffle => i18n::tr!("music-mode-shuffle"),
                audio_runtime::Mode::One => i18n::tr!("music-mode-one"),
                audio_runtime::Mode::All => i18n::tr!("music-mode-all"),
            };
            ("mode", i18n::tr!("music-mode", mode = mode))
        }
        Output => ("output", i18n::tr!("music-devices")),
        Track(index) => {
            let marker = if state.current == Some(index) {
                ">"
            } else {
                " "
            };
            return (
                format!("music.track.{index}"),
                format!("{marker} {:02}  {}", index + 1, filename(model, index)),
            );
        }
        Device(index) => {
            let marker = if state.device == index.checked_sub(1) {
                ">"
            } else {
                " "
            };
            let name = if index == 0 {
                i18n::tr!("music-default-device")
            } else {
                state.devices[index - 1].clone()
            };
            return (format!("music.device.{index}"), format!("{marker} {name}"));
        }
        Refresh => ("refresh", i18n::tr!("music-refresh")),
        Back => ("back", i18n::tr!("music-back")),
        MoveUp => ("up", i18n::tr!("music-move-up")),
        MoveDown => ("down", i18n::tr!("music-move-down")),
        Remove => ("remove", i18n::tr!("music-remove")),
        Clear if state.scanning && state.queue.is_empty() => {
            ("clear", i18n::tr!("music-cancel-scan"))
        }
        Clear => ("clear", i18n::tr!("music-clear")),
        Previous => ("previous", i18n::tr!("music-previous")),
        Toggle if state.status == Status::Playing => ("toggle", i18n::tr!("music-pause")),
        Toggle => ("toggle", i18n::tr!("music-play")),
        Next => ("next", i18n::tr!("music-next")),
        Stop => ("stop", i18n::tr!("music-stop")),
        Mute if state.muted => ("mute", i18n::tr!("music-unmute")),
        Mute => ("mute", i18n::tr!("music-mute")),
        Seek | Volume | Scroll => unreachable!(),
    };
    (format!("music.{id}"), label)
}

fn error_message(error: AudioError) -> String {
    match error {
        AudioError::ReadFile => i18n::tr!("music-error-read"),
        AudioError::ReadFolder => i18n::tr!("music-error-folder"),
        AudioError::EmptyFolder => i18n::tr!("music-error-empty"),
        AudioError::Decode => i18n::tr!("music-error-decode"),
        AudioError::Seek => i18n::tr!("music-error-seek"),
        AudioError::NoDevice => i18n::tr!("music-error-no-device"),
        AudioError::DeviceLost => i18n::tr!("music-error-lost"),
        AudioError::Worker => i18n::tr!("music-error-worker"),
    }
}
