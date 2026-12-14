use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Clear, Paragraph};

use super::{ShellFrameLayout, centered_rect, usize_to_u16};
use crate::RenderContext;
use crate::components::{Button, ButtonEmphasis, ButtonRegion, Surface, terminal_width};

pub fn first_run_guide_close(main: Rect) -> ButtonRegion {
    let width = usize_to_u16(terminal_width(&i18n::tr!("shell-close")) + 6).min(main.width);
    let row = Rect::new(main.x, main.y + 4, main.width, 1).intersection(main);
    ButtonRegion {
        id: "first-run-guide.close".into(),
        area: centered_rect(row, width, row.height),
        disabled: false,
    }
}

pub fn render_first_run_guide(
    frame: &mut Frame<'_>,
    layout: &ShellFrameLayout,
    context: &RenderContext,
) {
    let area = Rect {
        height: layout.main.height.min(6),
        ..layout.main
    };
    frame.render_widget(Clear, area);
    Surface::new().render_frame(frame, area, context);
    let arrow = Style::default()
        .fg(context.theme.accent)
        .add_modifier(Modifier::BOLD);
    let hints = [
        (Some(layout.title), i18n::tr!("ui-shell-guide-power")),
        (
            layout.status_message,
            i18n::tr!("ui-shell-guide-notifications"),
        ),
        (layout.time_button, i18n::tr!("ui-shell-guide-clock")),
    ];
    let mut available = area.inner(Margin::new(3, 0));
    for (target, label) in hints {
        let Some(target) = target else { continue };
        let x = target.x + target.width / 2;
        frame.render_widget(
            Paragraph::new("↑\n│").style(arrow),
            Rect::new(x, area.y, 1, 2),
        );
        let width = usize_to_u16(terminal_width(&label));
        let caption = Rect::new(x.saturating_sub(width / 2), area.y + 2, width, 1).clamp(available);
        frame.render_widget(
            Paragraph::new(label).style(Style::default().fg(context.theme.text)),
            caption,
        );
        let next = caption.right().saturating_add(3);
        available.width = available.right().saturating_sub(next);
        available.x = next;
    }
    let close = first_run_guide_close(layout.main);
    let mut button =
        Button::new(close.id, i18n::tr!("shell-close")).with_emphasis(ButtonEmphasis::Primary);
    button.set_focused(true);
    button.render_borderless_frame(frame, close.area, &context.compatibility_theme());
}
