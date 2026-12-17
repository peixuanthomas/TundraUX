use super::*;
use crate::components::{
    Button, ButtonEmphasis, ComponentState, Surface, fill_button_gaps, render_media_slider,
    terminal_width, truncate_to_terminal_width,
};
use crate::{EditorImagePicker, RenderContext, TerminalImageCache, TerminalImageFragment};
use EditorVideoAction::*;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorVideoAction {
    Open,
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

impl EditorVideoAction {
    pub const CONTROLS: [Self; 9] = [
        Open, Seek, Volume, Mute, Slower, Faster, Back, Forward, Toggle,
    ];

    fn id(self) -> &'static str {
        match self {
            Open => "editor.video.open",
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

    fn label(self, video: Option<&EditorVideoViewModel>) -> String {
        match self {
            Open => i18n::tr!("ui-editor-pdf-open"),
            Mute if video.is_some_and(|v| !v.muted) => i18n::tr!("music-mute"),
            Mute => i18n::tr!("music-unmute"),
            Slower => i18n::tr!("ui-editor-video-slower"),
            Faster => i18n::tr!("ui-editor-video-faster"),
            Back => i18n::tr!("ui-editor-video-back"),
            Forward => i18n::tr!("ui-editor-video-forward"),
            Toggle | Canvas => match video {
                Some(v) if v.failed => i18n::tr!("ui-editor-video-retry"),
                Some(v) if v.playing => i18n::tr!("music-pause"),
                Some(v) if v.position < v.duration => i18n::tr!("music-play"),
                _ => i18n::tr!("ui-editor-video-replay"),
            },
            Volume | Seek => unreachable!(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorVideoViewModel {
    pub preview_id: u64,
    pub image: Option<(u64, video_runtime::Frame)>,
    pub position: Duration,
    pub duration: Duration,
    pub playing: bool,
    pub speed_percent: u16,
    pub audio: bool,
    pub volume: u8,
    pub muted: bool,
    pub failed: bool,
    pub focus: EditorVideoAction,
    pub hover: Option<EditorVideoAction>,
    pub pressed: Option<EditorVideoAction>,
    pub pointer: Option<(u16, u16)>,
    pub pointer_focus: bool,
    pub seek_preview: Option<Duration>,
    pub volume_preview: Option<u8>,
}

impl EditorVideoViewModel {
    pub fn new(preview_id: u64, duration: Duration, audio: bool) -> Self {
        Self {
            preview_id,
            duration,
            audio,
            image: None,
            position: Duration::ZERO,
            playing: true,
            speed_percent: 100,
            volume: 75,
            muted: false,
            failed: false,
            focus: Toggle,
            hover: None,
            pressed: None,
            pointer: None,
            pointer_focus: false,
            seek_preview: None,
            volume_preview: None,
        }
    }

    pub fn enabled(&self, action: EditorVideoAction) -> bool {
        match action {
            Mute | Volume => self.audio,
            Slower => self.speed_percent > 50,
            Faster => self.speed_percent < 200,
            Back => !self.position.is_zero(),
            Forward => self.position < self.duration,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorVideoLayout {
    pub title: Rect,
    pub controls: Vec<(EditorVideoAction, Rect)>,
}

impl EditorVideoLayout {
    pub fn hit(&self, point: (u16, u16)) -> Option<(EditorVideoAction, Rect)> {
        self.controls
            .iter()
            .copied()
            .find(|(_, r)| r.contains(point.into()))
    }
}

pub fn editor_video_canvas(area: Rect) -> Rect {
    layout(area).canvas
}

pub(super) fn layout(area: Rect) -> EditorLayout {
    let header = Rect::new(area.x, area.y, area.width, area.height.min(1));
    let open_width = layout::to_u16(terminal_width(&Open.label(None)) + 2).min(area.width);
    let open = Rect::new(area.right() - open_width, area.y, open_width, header.height);
    let title = Rect {
        width: area.width.saturating_sub(open_width + 1),
        ..header
    };
    let actions = &EditorVideoAction::CONTROLS[2..];
    // Reserve the longest play/mute labels so changing state never moves a target.
    let widths = actions
        .iter()
        .map(|action| match action {
            Volume => 20,
            _ => layout::to_u16(terminal_width(&action.label(None)) + 2),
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
    let controls = [open, seek].into_iter().chain(positions);
    EditorLayout {
        area,
        menu_bar: header,
        canvas_panel: canvas,
        canvas,
        status_bar: footer,
        video: Some(EditorVideoLayout {
            title,
            controls: EditorVideoAction::CONTROLS
                .into_iter()
                .zip(controls)
                .chain([(Canvas, canvas)])
                .filter(|(_, r)| !r.is_empty())
                .collect(),
        }),
        ..Default::default()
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

pub(super) fn render(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    context: &RenderContext,
    images: &mut TerminalImageCache,
    picker: Option<&EditorImagePicker>,
) -> bool {
    let (Some(v), Some(geometry)) = (&model.video, &layout.video) else {
        return false;
    };
    let theme = context.compatibility_theme();
    Surface::new().render_frame(frame, layout.menu_bar, context);
    Surface::new().render_frame(frame, layout.status_bar, context);
    let title = i18n::tr!(
        "ui-editor-read-only-title",
        title = terminal_safe_text(&model.file_name).into_owned()
    );
    frame.render_widget(
        Paragraph::new(truncate_to_terminal_width(
            &title,
            usize::from(geometry.title.width),
        ))
        .style(theme.title_style()),
        geometry.title,
    );
    for &(action, rect) in &geometry.controls {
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
                let at = v.seek_preview.unwrap_or(v.position);
                let label = format!(
                    "{} / {}   {}×",
                    clock(at),
                    clock(v.duration),
                    f64::from(v.speed_percent) / 100.
                );
                render_media_slider(
                    frame,
                    rect,
                    context,
                    state,
                    action.id(),
                    label,
                    at.as_secs_f64() / v.duration.as_secs_f64(),
                );
            }
            Volume => {
                let volume = v.volume_preview.unwrap_or(v.volume);
                let label = if !v.audio {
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
        geometry
            .controls
            .iter()
            .filter(|(a, _)| !matches!(a, Canvas | Seek | Open))
            .map(|(_, r)| *r),
    );
    let canvas = layout.canvas;
    if let Some((id, image)) = &v.image {
        let area = picture_area(canvas, image.size, model.image_cell_size);
        if let Some(jpeg) = &image.jpeg {
            images.capture_media(frame, area, jpeg, context);
            return true;
        }
        let [width, height] = image.size;
        let fragment = TerminalImageFragment {
            image_id: *id,
            width,
            height,
            rgba: image.rgba.clone(),
            source: [0, 0, width, height],
            padding: [0; 4],
            cell_size: model.image_cell_size,
            area: Rect::new(0, 0, area.width, area.height),
            z_index: 0,
        };
        images.render_media_frame(frame, area, &fragment, v.preview_id, context, picker);
    } else {
        images.clear();
        if v.failed {
            return true;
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
    true
}
