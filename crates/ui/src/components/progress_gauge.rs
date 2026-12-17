use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};
use std::time::Duration;
use unicode_width::UnicodeWidthStr;

use crate::ThemeTokens;

/// Paints progress with cell backgrounds for a uniform height around the label.
pub struct ProgressGauge<'a> {
    label: Span<'a>,
    ratio: f64,
    fill: Color,
    track: Color,
    theme: &'a ThemeTokens,
}

impl<'a> ProgressGauge<'a> {
    pub fn new(
        label: impl Into<Span<'a>>,
        ratio: f64,
        fill: Color,
        track: Color,
        theme: &'a ThemeTokens,
    ) -> Self {
        Self {
            label: label.into(),
            ratio: ratio.clamp(0.0, 1.0),
            fill,
            track,
            theme,
        }
    }
}

impl Widget for ProgressGauge<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        crate::automation::control(
            "",
            "progressbar",
            &self.label.content,
            area,
            Default::default(),
            &[],
        );
        let end = area.x + (f64::from(area.width) * self.ratio).round() as u16;
        for position in area.intersection(buffer.area).positions() {
            let background = if position.x < end {
                self.fill
            } else {
                self.track
            };
            buffer[position].set_symbol(" ").set_bg(background);
        }

        let width = usize::from(area.width).min(self.label.width()) as u16;
        let label_area = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + area.height / 2,
            width,
            1,
        );
        let mut column = label_area.x;
        let spans = self
            .label
            .styled_graphemes(Style::default())
            .map(|grapheme| {
                // Style an entire grapheme from its starting cell, including a
                // wide glyph spanning the fill boundary, to avoid split text.
                let background = if column < end { self.fill } else { self.track };
                column = column.saturating_add(grapheme.symbol.width() as u16);
                Span::styled(
                    grapheme.symbol,
                    grapheme.style.patch(self.theme.filled_style(background)),
                )
            })
            .collect::<Vec<_>>();
        Paragraph::new(Line::from(spans)).render(label_area, buffer);
    }
}

pub(crate) fn render_media_slider(
    frame: &mut ratatui::Frame<'_>,
    rect: Rect,
    context: &crate::RenderContext,
    component: super::ComponentState,
    id: &str,
    label: String,
    ratio: f64,
) {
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

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn timeline(position: Duration, duration: Option<Duration>) -> (String, f64) {
    let total = duration.map(clock).unwrap_or_else(|| "--:--".into());
    let ratio = position.as_secs_f64() / duration.unwrap_or_default().as_secs_f64().max(0.001);
    (format!("{} / {total}", clock(position)), ratio)
}

pub(crate) fn slider_ratio(track: Rect, column: u16) -> f64 {
    f64::from(column.saturating_sub(track.x)) / f64::from(track.width.saturating_sub(1).max(1))
}

pub(crate) fn seek_position(track: Rect, column: u16, duration: Duration) -> Duration {
    duration.mul_f64(slider_ratio(track, column))
}
