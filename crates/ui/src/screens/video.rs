use crate::components::{
    Button, ButtonEmphasis, ComponentState, Surface, fill_button_gaps, render_media_slider,
    terminal_width, truncate_to_terminal_width,
};
use crate::terminal_safe_text;
use crate::{RenderContext, TerminalImageCache, TerminalImageFragment};
use VideoAction::*;
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use std::time::Duration;
use tundra_sdk::document::video::Playback;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoAction {
    Open,
    Previous,
    Next,
    Seek,
    Volume,
    Mute,
    Slower,
    Faster,
    Back,
    Forward,
    Toggle,
    Canvas,
}

impl VideoAction {
    pub const CONTROLS: [Self; 11] = [
        Open, Previous, Next, Seek, Volume, Mute, Slower, Faster, Back, Forward, Toggle,
    ];

    fn id(self) -> &'static str {
        match self {
            Open => "editor.video.open",
            Previous => "video.previous",
            Next => "video.next",
            Canvas => "editor.video.canvas",
            Seek => "editor.video.seek",
            Volume => "editor.video.volume",
            Mute => "editor.video.mute",
            Slower => "editor.video.slower",
            Faster => "editor.video.faster",
            Back => "editor.video.back",
            Forward => "editor.video.forward",
            Toggle => "editor.video.toggle",
        }
    }

    fn label(self, video: Option<&VideoViewModel>) -> String {
        match self {
            Open => i18n::tr!("ui-editor-pdf-open"),
            Previous => i18n::tr!("music-previous"),
            Next => i18n::tr!("music-next"),
            Mute if video.is_some_and(|v| !v.playback.muted) => i18n::tr!("music-mute"),
            Mute => i18n::tr!("music-unmute"),
            Slower => i18n::tr!("ui-editor-video-slower"),
            Faster => i18n::tr!("ui-editor-video-faster"),
            Back => i18n::tr!("ui-editor-video-back"),
            Forward => i18n::tr!("ui-editor-video-forward"),
            Toggle | Canvas => match video {
                Some(v) if v.playback.failed => i18n::tr!("ui-editor-video-retry"),
                Some(v) if v.playback.playing => i18n::tr!("music-pause"),
                Some(v) if v.playback.position < v.playback.duration => i18n::tr!("music-play"),
                _ => i18n::tr!("ui-editor-video-replay"),
            },
            Volume | Seek => unreachable!(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoViewModel {
    pub preview_id: u64,
    pub previous: bool,
    pub next: bool,
    pub image: Option<(u64, video_runtime::Frame)>,
    pub playback: Playback,
    pub focus: VideoAction,
    pub hover: Option<VideoAction>,
    pub pressed: Option<VideoAction>,
    pub pointer: Option<(u16, u16)>,
    pub pointer_focus: bool,
    pub seek_preview: Option<Duration>,
    pub volume_preview: Option<u8>,
}

impl VideoViewModel {
    pub fn new(preview_id: u64, duration: Duration, audio: bool) -> Self {
        Self {
            preview_id,
            previous: false,
            next: false,
            playback: Playback::new(duration, audio),
            image: None,
            focus: Toggle,
            hover: None,
            pressed: None,
            pointer: None,
            pointer_focus: false,
            seek_preview: None,
            volume_preview: None,
        }
    }

    pub fn enabled(&self, action: VideoAction) -> bool {
        match action {
            Previous => self.previous,
            Next => self.next,
            Mute | Volume => self.playback.audio,
            Slower => self.playback.speed_percent > Playback::MIN_SPEED,
            Faster => self.playback.speed_percent < Playback::MAX_SPEED,
            Back => !self.playback.position.is_zero(),
            Forward => self.playback.position < self.playback.duration,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoLayout {
    pub header: Rect,
    pub canvas: Rect,
    pub status_bar: Rect,
    pub title: Rect,
    pub controls: Vec<(VideoAction, Rect)>,
}

impl VideoLayout {
    pub fn hit(&self, point: (u16, u16)) -> Option<(VideoAction, Rect)> {
        self.controls
            .iter()
            .copied()
            .find(|(_, r)| r.contains(point.into()))
    }
}

fn to_u16(value: usize) -> u16 {
    value.try_into().unwrap_or(u16::MAX)
}

pub fn layout(area: Rect) -> VideoLayout {
    let header = Rect::new(area.x, area.y, area.width, area.height.min(1));
    let open_width = to_u16(terminal_width(&Open.label(None)) + 2).min(area.width);
    let open = Rect::new(area.right() - open_width, area.y, open_width, header.height);
    let mut x = open.x;
    let mut before = |action: VideoAction| {
        let right = x.saturating_sub(1).max(area.x);
        x = right
            .saturating_sub(to_u16(terminal_width(&action.label(None)) + 2))
            .max(area.x);
        Rect::new(x, area.y, right - x, header.height)
    };
    let next = before(Next);
    let previous = before(Previous);
    let title = Rect {
        width: previous.x.saturating_sub(area.x + 1),
        ..header
    };
    let actions = &VideoAction::CONTROLS[4..];
    // Reserve the longest play/mute labels so changing state never moves a target.
    let widths = actions
        .iter()
        .map(|action| match action {
            Volume => 20,
            _ => to_u16(terminal_width(&action.label(None)) + 2),
        })
        .collect::<Vec<_>>();
    let available = Rect {
        height: area.height.saturating_sub(2),
        ..area
    };
    let mut positions = crate::right_aligned_actions(available, &widths);
    let rows = positions
        .iter()
        .map(|r| r.bottom() - area.y)
        .max()
        .unwrap_or(0);
    for rect in &mut positions {
        rect.y += area.height - rows;
    }
    let seek = Rect::new(
        area.x,
        (area.bottom() - rows)
            .saturating_sub(1)
            .max(header.bottom()),
        area.width,
        u16::from(area.height >= 2),
    );
    let canvas = Rect::new(
        area.x,
        header.bottom(),
        area.width,
        seek.y - header.bottom(),
    );
    let footer = Rect::new(area.x, seek.y, area.width, area.bottom() - seek.y);
    let controls = [open, previous, next, seek].into_iter().chain(positions);
    VideoLayout {
        header,
        canvas,
        status_bar: footer,
        title,
        controls: VideoAction::CONTROLS
            .into_iter()
            .zip(controls)
            .chain([(Canvas, canvas)])
            .filter(|(_, r)| !r.is_empty())
            .collect(),
    }
}

fn clock(position: Duration) -> String {
    let seconds = position.as_secs();
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn picture_area(canvas: Rect, [w, h]: [u32; 2], cell: [u16; 2]) -> Rect {
    let ratio =
        f64::from(w) * f64::from(cell[1].max(1)) / (f64::from(h) * f64::from(cell[0].max(1)));
    let width = canvas
        .width
        .min(((f64::from(canvas.height) * ratio).round() as u16).max(1));
    let height = canvas
        .height
        .min(((f64::from(canvas.width) / ratio).round() as u16).max(1));
    Rect::new(
        canvas.x + (canvas.width - width) / 2,
        canvas.y + (canvas.height - height) / 2,
        width,
        height,
    )
}

pub enum Page<'a> {
    Playback(&'a VideoViewModel),
    Idle {
        message: String,
        open: ComponentState,
    },
}

pub fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    video: Page<'_>,
    cell_size: [u16; 2],
    context: &RenderContext,
    images: &mut TerminalImageCache,
) {
    let layout = layout(area);
    let theme = context.compatibility_theme();
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, context);
    Surface::new().render_frame(frame, layout.header, context);
    Surface::new().render_frame(frame, layout.status_bar, context);
    let title = terminal_safe_text(title);
    frame.render_widget(
        Paragraph::new(truncate_to_terminal_width(
            &title,
            usize::from(layout.title.width),
        ))
        .style(theme.title_style()),
        layout.title,
    );
    let v = match video {
        Page::Playback(v) => v,
        Page::Idle { message, open } => {
            if let Some((_, rect)) = layout.controls.iter().find(|(action, _)| *action == Open) {
                let mut button = Button::new(Open.id(), Open.label(None));
                button.state = open;
                button.render_borderless_frame(frame, *rect, &theme);
            }
            let mut line = layout.canvas;
            line.y += line.height / 2;
            line.height -= line.height / 2;
            frame.render_widget(
                Paragraph::new(message)
                    .centered()
                    .style(theme.body_style())
                    .wrap(ratatui::widgets::Wrap { trim: true }),
                line,
            );
            return;
        }
    };
    for &(action, rect) in &layout.controls {
        let state = ComponentState::default()
            .focused(v.focus == action && !v.pointer_focus)
            .hovered(v.hover == Some(action))
            .active(v.pressed == Some(action))
            .disabled(!v.enabled(action));
        match action {
            Canvas => crate::automation::control(
                action.id(),
                "image",
                &action.label(Some(v)),
                rect,
                state,
                &["click"],
            ),
            Seek => {
                let at = v.seek_preview.unwrap_or(v.playback.position);
                let label = format!(
                    "{} / {}   {}×",
                    clock(at),
                    clock(v.playback.duration),
                    f64::from(v.playback.speed_percent) / 100.
                );
                render_media_slider(
                    frame,
                    rect,
                    context,
                    state,
                    action.id(),
                    label,
                    at.as_secs_f64() / v.playback.duration.as_secs_f64(),
                );
            }
            Volume => {
                let volume = v.volume_preview.unwrap_or(v.playback.volume);
                let label = if !v.playback.audio {
                    i18n::tr!("ui-editor-video-silent")
                } else if v
                    .image
                    .as_ref()
                    .is_some_and(|(_, image)| image.audio_unavailable)
                {
                    i18n::tr!("ui-editor-video-no-output")
                } else {
                    format!("{}  {volume}%", i18n::tr!("music-volume"))
                };
                render_media_slider(
                    frame,
                    rect,
                    context,
                    state,
                    action.id(),
                    label,
                    f64::from(volume) / 100.,
                );
            }
            _ => {
                let mut button = Button::new(action.id(), action.label(Some(v)));
                button.state = state;
                if action == Toggle {
                    button = button.with_emphasis(ButtonEmphasis::Primary);
                }
                button.render_borderless_frame(frame, rect, &theme);
            }
        }
    }
    fill_button_gaps(
        frame.buffer_mut(),
        layout
            .controls
            .iter()
            .filter(|(a, _)| !matches!(a, Canvas | Seek | Open | Previous | Next))
            .map(|(_, r)| *r),
    );
    let canvas = layout.canvas;
    if let Some((id, image)) = &v.image {
        let area = picture_area(canvas, image.size, cell_size);
        if let Some(jpeg) = &image.jpeg {
            images.capture_media(frame, area, jpeg, context);
            return;
        }
        let [width, height] = image.size;
        let fragment = TerminalImageFragment {
            image_id: *id,
            width,
            height,
            rgba: image.rgba.clone(),
            source: [0, 0, width, height],
            padding: [0; 4],
            cell_size: cell_size,
            area: Rect::new(0, 0, area.width, area.height),
            z_index: 0,
        };
        images.render_media_frame(frame, area, &fragment, v.preview_id, context, None);
    } else {
        images.clear();
        if v.playback.failed {
            return;
        }
        let label = i18n::tr!("ui-editor-video-loading");
        let mut line = canvas;
        line.y += canvas.height / 2;
        line.height -= canvas.height / 2;
        frame.render_widget(
            Paragraph::new(label)
                .centered()
                .style(theme.body_style())
                .wrap(ratatui::widgets::Wrap { trim: true }),
            line,
        );
    }
}
