use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use tundra_sdk::{
    Text,
    wizard::{ActionKind, Event, FieldKind, Preview},
};

use super::layout::{content_rows, padded};
use super::{SetupLayout, SetupViewModel, setup_layout};
use crate::components::{Button, ButtonEmphasis, Scrollbar, Surface};
use crate::{BorderShape, ColorCapability, RenderContext, TundraTheme};

pub fn setup_render_context(model: &SetupViewModel, context: &RenderContext) -> RenderContext {
    let Some(appearance) = &model.page.appearance else {
        return context.clone();
    };
    let mut capabilities = context.capabilities;
    capabilities.color = if appearance.full_color {
        ColorCapability::TrueColor
    } else {
        ColorCapability::Ansi
    };
    let shape = if appearance.square {
        BorderShape::Square
    } else {
        BorderShape::Rounded
    };
    let theme = model
        .preview_theme
        .clone()
        .unwrap_or_else(|| TundraTheme::from_color_scheme(model.scheme()))
        .with_border_shape(shape);
    let mut preview = RenderContext::from_theme(&theme, context.motion, capabilities);
    preview.buttons = context.buttons.clone();
    preview.transitions = context.transitions;
    preview
}

pub fn render_setup_content(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let layout = setup_layout(area, model);
    render_setup_content_with_layout(frame, area, model, context, &layout);
}

pub fn render_setup_content_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
    layout: &SetupLayout,
) {
    let context = setup_render_context(model, context);
    let theme = context.compatibility_theme();
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, &context);
    let rail = layout.rail;
    Surface::new()
        .background(context.theme.raised)
        .render_frame(frame, layout.project(rail), &context);
    render_text(
        frame,
        layout.project(content_rows(padded(rail, 1), 1, 1)),
        model.page.title.render_current(),
        context
            .theme
            .filled_style(context.theme.raised)
            .add_modifier(Modifier::BOLD),
    );
    for (index, step) in model.page.steps.iter().enumerate() {
        let current = model.page.step == step.id;
        let background = if current {
            context.theme.selected_row_background()
        } else {
            context.theme.raised
        };
        let foreground = if current || step.complete {
            context.theme.accent
        } else {
            context.theme.muted
        };
        let mark = if step.complete && !current {
            "✓".into()
        } else {
            format!("{:02}", index + 1)
        };
        let caption = format!(" {mark:2} {}", step.label.render_current());
        let area = layout.project(layout.rail_step_row(index));
        if let Some(action) = step.review.as_ref().filter(|_| !current && step.complete) {
            let mut rail_theme = theme.clone();
            rail_theme.foreground = foreground;
            rail_theme.background = background;
            let mut button = Button::new(action.automation_id, caption)
                .with_label_alignment(HorizontalAlignment::Left)
                .with_bracketed_label(false)
                .with_background(background);
            button.set_disabled(!action.enabled);
            button.set_focused(model.interaction.focused == Some(action.id));
            button.render_inline_frame(frame, area, &rail_theme);
        } else {
            render_text(
                frame,
                area,
                caption,
                Style::new().fg(foreground).bg(background),
            );
        }
    }
    render_text(
        frame,
        layout.project(layout.heading),
        model.page.heading.render_current(),
        theme.title_style(),
    );

    for field in &layout.fields {
        let Some(data) = model.page.field(field.id) else {
            continue;
        };
        render_text(
            frame,
            field.label,
            data.label.render_current(),
            theme.muted_style(),
        );
        if let Some(note) = &data.note {
            render_text(
                frame,
                field.note,
                note.render_current(),
                theme.muted_style(),
            );
        }
        if let Some(scroll) = &field.scroll {
            scroll.render(frame, &context);
        }
    }
    for control in &layout.controls {
        let (text, current, focused, alignment, primary) = match &control.event {
            Event::Choose { field, value } => {
                let Some(field) = model.page.field(field) else {
                    continue;
                };
                let Some(choice) = field.choices.iter().find(|choice| &choice.value == value)
                else {
                    continue;
                };
                let selected = field.selected.as_ref() == Some(value);
                (
                    choice.label.render_current(),
                    selected,
                    selected && model.interaction.focused == Some(field.id),
                    if field.kind == FieldKind::List || field.kind == FieldKind::Summary {
                        HorizontalAlignment::Left
                    } else {
                        HorizontalAlignment::Center
                    },
                    false,
                )
            }
            Event::Invoke(id) => {
                let Some(action) = model.page.actions.iter().find(|action| action.id == *id) else {
                    continue;
                };
                (
                    action.label.render_current(),
                    false,
                    model.interaction.focused == Some(action.id),
                    HorizontalAlignment::Center,
                    action.kind == ActionKind::Primary,
                )
            }
            _ => continue,
        };
        let mut button = Button::new(control.automation_id.as_str(), text)
            .with_capture_selected(current)
            .with_current(current)
            .with_label_alignment(alignment);
        button.set_disabled(!control.enabled);
        button.set_focused(control.enabled && focused);
        if primary {
            button = button.with_emphasis(ButtonEmphasis::Primary);
        }
        button.render_inline_frame(frame, control.area, &theme);
    }
    if !matches!(model.page.preview, Preview::None) && !layout.preview.is_empty() {
        Surface::new()
            .background(context.theme.surface)
            .render_frame(frame, layout.project(layout.preview), &context);
        let preview = layout.preview_inner;
        match &model.page.preview {
            Preview::None => {}
            Preview::Text(text) => render_text(
                frame,
                layout.project(preview),
                text.render_current(),
                preview_style(&context),
            ),
            Preview::Clock {
                title,
                unavailable,
                zone,
                ..
            } => render_clock_preview(
                frame,
                layout,
                preview,
                title,
                unavailable,
                zone,
                &model.local_time,
                &context,
            ),
            Preview::Window { .. } => {
                render_window_preview(frame, layout, preview, model, &context)
            }
            Preview::Icons { .. } => {
                render_interaction_preview(frame, layout, preview, model, &context)
            }
        }
    }
    if let Some(track) = layout.viewport.scrollbar {
        Scrollbar::new(
            usize::from(layout.viewport.content.height),
            usize::from(layout.viewport.area.height),
            usize::from(layout.viewport.offset),
        )
        .render_frame(frame, track, &context);
    }
    if let Some(error) = model
        .error
        .clone()
        .or_else(|| model.page.error.as_ref().map(Text::render_current))
    {
        render_text(frame, layout.error, error, theme.error_style());
    } else if let Some(status) = &model.page.status {
        render_text(
            frame,
            layout.error,
            status.render_current(),
            theme.muted_style(),
        );
    } else if let Some(note) = &model.launch_note {
        render_text(frame, layout.error, note.clone(), theme.body_style());
    }
}

fn render_clock_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    title: &Text,
    unavailable: &Text,
    zone: &Text,
    time: &str,
    context: &RenderContext,
) {
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        title.render_current(),
        style,
    );
    let time = if time.is_empty() {
        unavailable.render_current()
    } else {
        time.to_owned()
    };
    let time_style = style.fg(context.theme.accent).add_modifier(Modifier::BOLD);
    render_text(
        frame,
        layout.project(content_rows(preview, 2, 1)),
        time,
        time_style,
    );
    render_text(
        frame,
        layout.project(content_rows(preview, 4, 1)),
        zone.render_current(),
        style,
    );
}

fn render_window_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let Preview::Window {
        title,
        caption,
        content,
        action,
        border,
        accent,
    } = &model.page.preview
    else {
        return;
    };
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        title.render_current(),
        style,
    );
    let window = content_rows(preview, 2, 4);
    if let Some(window) = layout
        .viewport
        .project(window)
        .filter(|rect| rect.width > 2 && rect.height > 2)
    {
        let sample = Surface::new()
            .bordered(true)
            .border_shape(context.compatibility_theme().border_shape)
            .background(context.theme.canvas)
            .titled(caption.render_current());
        sample.render_frame(frame, window, context);
        let inner = padded(sample.inner(window), 1);
        let theme = context.compatibility_theme();
        render_text(
            frame,
            content_rows(inner, 0, 1),
            content.render_current(),
            theme.body_style(),
        );
        let open = action.render_current();
        let width = (crate::components::terminal_width(&open) as u16 + 2).min(inner.width);
        let action = Rect::new(
            inner.x,
            inner.y + 1,
            width,
            inner.height.saturating_sub(1).min(1),
        );
        render_text(
            frame,
            action,
            format!(" {open}"),
            context.theme.filled_style(context.theme.accent),
        );
    }
    let swatches = layout.project(content_rows(preview, 7, 1));
    if !swatches.is_empty() {
        let colors = [
            context.theme.canvas,
            context.theme.text,
            context.theme.border,
            context.theme.accent,
        ];
        frame.render_widget(
            Paragraph::new(Line::from(
                colors
                    .into_iter()
                    .map(|color| Span::styled("    ", Style::new().bg(color)))
                    .collect::<Vec<_>>(),
            ))
            .style(style),
            swatches,
        );
    }
    let terminal_colors = context.capabilities.terminal_colors;
    let color_text = context.theme.filled_style(context.theme.surface);
    for (row, label, color) in [
        (8, border.render_current(), context.theme.border),
        (9, accent.render_current(), context.theme.accent),
    ] {
        render_text(
            frame,
            layout.project(content_rows(preview, row, 1)),
            format!("{label} {}", terminal_colors.color_code(color, true)),
            color_text,
        );
    }
}

pub fn setup_icon_preview_areas(area: Rect, model: &SetupViewModel) -> [(&'static str, Rect); 2] {
    let layout = setup_layout(area, model);
    setup_icon_preview_areas_with_layout(area, model, &layout)
}

pub fn setup_icon_preview_areas_with_layout(
    _area: Rect,
    model: &SetupViewModel,
    layout: &SetupLayout,
) -> [(&'static str, Rect); 2] {
    if let Preview::Icons { samples, .. } = &model.page.preview {
        std::array::from_fn(|index| (samples[index].0, layout.icon_previews[index].0))
    } else {
        [("", Rect::default()); 2]
    }
}

fn render_interaction_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let Preview::Icons {
        title,
        motion_title,
        motion_description,
        reduced_motion,
        samples,
        ..
    } = &model.page.preview
    else {
        return;
    };
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        title.render_current(),
        style,
    );
    for ((art, label), (id, name)) in layout.icon_previews.into_iter().zip(samples) {
        let name = name.render_current();
        if !art.is_empty()
            && let Some(icon) = model
                .icon_assets
                .as_ref()
                .and_then(|assets| assets.app_icon(id))
        {
            frame.render_widget(
                Paragraph::new(
                    icon.lines()
                        .iter()
                        .map(|text| Line::from(text.as_str()))
                        .collect::<Vec<_>>(),
                )
                .alignment(HorizontalAlignment::Center)
                .style(style),
                art,
            );
        }
        if !name.is_empty() {
            frame.render_widget(
                Paragraph::new(name.as_str())
                    .alignment(HorizontalAlignment::Center)
                    .style(style),
                label,
            );
        }
    }
    render_text(
        frame,
        layout.project(content_rows(preview, 7, 1)),
        motion_title.render_current(),
        style,
    );
    let area = layout.project(content_rows(preview, 8, 1));
    let initial = Span::styled("    ", Style::new().bg(context.theme.border));
    let final_state = Span::styled("    ", Style::new().bg(context.theme.accent));
    let mut states = vec![initial, Span::raw(" → ")];
    if !reduced_motion {
        states.extend([
            Span::styled("    ", Style::new().bg(context.theme.accent_soft)),
            Span::raw(" → "),
        ]);
    }
    states.push(final_state);
    frame.render_widget(Paragraph::new(Line::from(states)).style(style), area);
    render_text(
        frame,
        layout.project(content_rows(preview, 9, 2)),
        motion_description.render_current(),
        style,
    );
}

fn render_text(frame: &mut Frame<'_>, area: Rect, text: String, style: Style) {
    if !area.is_empty() {
        frame.render_widget(
            Paragraph::new(text).style(style).wrap(Wrap { trim: false }),
            area,
        );
    }
}

fn preview_style(context: &RenderContext) -> Style {
    Style::new()
        .fg(context.theme.muted)
        .bg(context.theme.surface)
}
