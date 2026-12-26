use super::layout::regions;
use super::{PlayerController, capacity, layout};
use crate::RenderContext;
use crate::components::{
    Button, ButtonEmphasis, ComponentState, Scrollbar, Surface, fill_button_gaps,
    truncate_to_terminal_width,
};
use crate::components::{seek_position, timeline};
use ratatui::{
    Frame,
    layout::{HorizontalAlignment, Rect},
    style::Style,
    widgets::{Paragraph, Wrap},
};
use tundra_sdk::media::{Control, Page, Player};

impl PlayerController {
    pub fn render(
        &self,
        page: &Page<'_>,
        frame: &mut Frame<'_>,
        area: Rect,
        context: &RenderContext,
    ) {
        if let Some(form) = &self.help {
            crate::automation::with_blocked_controls(|| {
                self.render_page(page, frame, area, context)
            });
            crate::dim_modal_backdrop(frame.buffer_mut(), area, context);
            form.render_frame(frame, area, context);
        } else {
            self.render_page(page, frame, area, context);
        }
    }

    fn render_page(
        &self,
        page: &Page<'_>,
        frame: &mut Frame<'_>,
        area: Rect,
        context: &RenderContext,
    ) {
        let model = page.player;
        let labels = &page.labels;
        use Control::*;
        Surface::new()
            .background(context.theme.canvas)
            .render_frame(frame, area, context);
        let theme = context.compatibility_theme();
        let state = &model.snapshot;
        let regions = regions(area);
        let [status, track, artist, _, _, _, output] = regions.playback_rows();
        let title = if !state.title.is_empty() {
            state.title.clone()
        } else if let Some(index) = state.current {
            filename(model, index)
        } else {
            labels.no_track.render_current()
        };
        let by = [state.artist.as_str(), state.album.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut text = |rect: Rect, value: String, style: Style| {
            frame.render_widget(
                Paragraph::new(truncate_to_terminal_width(&value, rect.width as usize))
                    .style(style),
                rect,
            );
        };
        text(
            regions.heading,
            labels.heading.render_current(),
            theme.title_style(),
        );
        text(
            status,
            labels.status.render_current(),
            theme.body_style().fg(context.theme.accent),
        );
        text(track, title, theme.title_style());
        text(artist, by, theme.muted_style());
        let device = state
            .device
            .and_then(|index| state.devices.get(index).cloned())
            .unwrap_or_else(|| labels.default_device.render_current());
        text(
            output,
            format!("{} · {device}", labels.output.render_current()),
            theme.muted_style(),
        );
        if model.list_len() == 0 && !state.scanning {
            let queue = regions.queue;
            frame.render_widget(
                Paragraph::new(labels.empty.render_current())
                    .wrap(Wrap { trim: true })
                    .style(theme.muted_style()),
                queue.inner(ratatui::layout::Margin::new(
                    0,
                    u16::from(queue.height >= 4),
                )),
            );
        }

        let controls = layout(area, model, self);
        for &(control, rect) in &controls {
            let component = ComponentState::default()
                .focused(self.focus == control && self.keyboard_focus_visible())
                .hovered(self.hover == Some(control))
                .active(self.pressed == Some(control))
                .disabled(!model.enabled(control));
            if control == Scroll {
                Scrollbar::new(
                    model.list_len(),
                    capacity(area),
                    self.list_offset(model, area),
                )
                .render_frame(frame, rect, context);
            } else if matches!(control, Seek | Volume) {
                self.render_slider(page, frame, rect, context, control, component);
            } else {
                let (id, label) = action_label(control, page);
                let mut button = Button::new(id, label);
                button.state = component;
                if let Track(index) | Device(index) = control {
                    button = button
                        .with_label_alignment(HorizontalAlignment::Left)
                        .with_capture_role("listitem")
                        .with_current(index == model.cursor())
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

    fn render_slider(
        &self,
        page: &Page<'_>,
        frame: &mut Frame<'_>,
        rect: Rect,
        context: &RenderContext,
        control: Control,
        component: ComponentState,
    ) {
        let state = &page.player.snapshot;
        let (id, label, ratio) = if control == Control::Seek {
            let position = match (self.pressed, self.pointer, state.duration) {
                (Some(Control::Seek), Some((x, _)), Some(duration)) => {
                    seek_position(rect, x, duration)
                }
                _ => state.position,
            };
            let (label, ratio) = timeline(position, state.duration);
            ("seek", label, ratio)
        } else {
            let level = self.preview_percent.unwrap_or(state.volume);
            (
                "volume",
                format!("{}  {level}%", page.labels.volume.render_current()),
                f64::from(level) / 100.0,
            )
        };
        let id = format!("{}.{id}", page.id);
        crate::components::render_media_slider(frame, rect, context, component, &id, label, ratio);
    }
}

fn filename(model: &Player, index: usize) -> String {
    model.snapshot.queue[index]
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn action_label(control: Control, page: &Page<'_>) -> (String, String) {
    use Control::*;
    let model = page.player;
    let labels = &page.labels;
    let state = &model.snapshot;
    let (id, label) = match control {
        Open => ("open", labels.open.render_current()),
        Folder => ("folder", labels.folder.render_current()),
        Mode => ("mode", labels.mode.render_current()),
        Output => ("output", labels.output.render_current()),
        Track(index) => {
            let marker = if state.current == Some(index) {
                ">"
            } else {
                " "
            };
            return (
                format!("{}.track.{index}", page.id),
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
                labels.default_device.render_current()
            } else {
                state.devices[index - 1].clone()
            };
            return (
                format!("{}.device.{index}", page.id),
                format!("{marker} {name}"),
            );
        }
        Refresh => ("refresh", labels.refresh.render_current()),
        Back => ("back", labels.back.render_current()),
        MoveUp => ("up", labels.move_up.render_current()),
        MoveDown => ("down", labels.move_down.render_current()),
        Remove => ("remove", labels.remove.render_current()),
        Clear => ("clear", labels.clear.render_current()),
        Previous => ("previous", labels.previous.render_current()),
        Toggle => ("toggle", labels.toggle.render_current()),
        Next => ("next", labels.next.render_current()),
        Stop => ("stop", labels.stop.render_current()),
        Mute => ("mute", labels.mute.render_current()),
        Seek | Volume | Scroll => unreachable!(),
    };
    (format!("{}.{id}", page.id), label)
}
