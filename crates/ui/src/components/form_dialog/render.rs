use ratatui::{Frame, style::Style, text::Line, widgets::Paragraph};

use super::{
    FormAction, FormControl, FormDialog, FormLayout, FormScrollTarget, form_choice_id,
    form_control_id, form_field_id, form_field_input_area, form_number_buttons,
    form_permission_cells, form_permission_id, layout::field_lines,
};
use crate::RenderContext;
use crate::components::{
    Button, ButtonEmphasis, DialogLayout, TextInput, clipped_line, text_area_with_scrollbar,
    wrapped_lines,
};

pub(super) fn render(
    form: &FormDialog,
    frame: &mut Frame<'_>,
    layout: &FormLayout,
    context: &RenderContext,
) {
    let mut context = context.clone();
    if let Some(buttons) = &mut context.buttons {
        buttons.block_button_hover(|point| {
            layout
                .scrollbars
                .iter()
                .any(|bar| layout.scrollbar_hit_test(bar, point))
        });
    }
    let context = &context;
    let theme = DialogLayout::body_theme(context);
    let _scope = crate::automation::scope(
        &format!("management.form.{}", form.identity),
        "dialog",
        &form.title,
        layout.form,
    );
    let title = form.title.clone();
    layout.dialog.render_frame(frame, &title, context);
    if let Some(choice) = &form.choice {
        let search = choice.areas(layout.dialog.body).0;
        choice
            .editing
            .input(form_control_id(form, "choice-search"), &choice.search)
            .with_placeholder(i18n::tr!("ui-workspace-search"))
            .render_borderless_frame(frame, search, &theme);
        if choice.values.is_empty() {
            frame.render_widget(
                ratatui::widgets::Paragraph::new(i18n::tr!("management-empty")),
                choice.areas(layout.dialog.body).1,
            );
        }
        let inset = layout.dialog.body.x - layout.form.x;
        let left = " ".repeat(usize::from(inset));
        let width = layout.dialog.body.width.saturating_sub(u16::from(
            layout
                .scrollbars
                .iter()
                .any(|bar| bar.target == FormScrollTarget::Choices),
        ));
        for (index, area) in &layout.choice_rows {
            let value = &choice.values[*index];
            let selected = *index == choice.selected;
            let text = clipped_line(value, choice.columns, width);
            let text = if selected && inset > 0 {
                format!("▌{}{text}", " ".repeat(usize::from(inset - 1)))
            } else {
                format!("{left}{text}")
            };
            let disabled = choice.is_disabled(*index);
            let mut button = Button::new(form_choice_id(form, *index), text)
                .with_bracketed_label(false)
                .with_capture_name(value)
                .with_capture_role("listitem")
                .with_capture_selected(selected)
                .with_background(if selected && !disabled {
                    context.theme.selected_row_background()
                } else {
                    context.theme.surface
                });
            button.set_disabled(disabled);
            button.set_focused(selected);
            button.render_borderless_frame(frame, *area, &theme);
        }
        Button::new(
            form_control_id(form, "choice.cancel"),
            i18n::tr!("management-form-close"),
        )
        .with_bracketed_label(false)
        .with_background(context.theme.surface)
        .render_borderless_frame(
            frame,
            layout.choice_cancel,
            &DialogLayout::close_theme(context),
        );
        for bar in &layout.scrollbars {
            if matches!(
                bar.target,
                FormScrollTarget::Choices | FormScrollTarget::ChoiceColumns
            ) {
                bar.render(frame, context);
            }
        }
        return;
    }
    let message = text_area_with_scrollbar(layout.message);
    let message_lines = wrapped_lines(&form.message, message.width);
    let offset = usize::from(form.message_scroll).min(
        message_lines
            .len()
            .saturating_sub(usize::from(message.height)),
    );
    frame.render_widget(
        Paragraph::new(
            message_lines
                .into_iter()
                .skip(offset)
                .map(Line::from)
                .collect::<Vec<_>>(),
        )
        .style(Style::default().fg(context.theme.muted)),
        message,
    );
    for (index, area) in &layout.fields {
        let field = &form.fields[*index];
        let lines = field_lines(field, area.width);
        let skip = layout
            .field_start
            .saturating_sub(layout.field_ranges[*index].0);
        if field.input.is_some() || field.is_text() {
            if let Some(buttons) = &theme.buttons {
                buttons.register_region(crate::components::ButtonRegion {
                    id: form_field_id(form, *index).into(),
                    area: *area,
                    disabled: field.disabled,
                });
            }
            let label_rows = lines.len().saturating_sub(1);
            frame.render_widget(
                Paragraph::new(
                    lines
                        .into_iter()
                        .take(label_rows)
                        .skip(skip)
                        .map(Line::from)
                        .collect::<Vec<_>>(),
                )
                .style(if form.selected == *index {
                    theme.title_style().fg(theme.accent_color)
                } else {
                    theme.body_style()
                }),
                *area,
            );
            if skip <= label_rows && label_rows - skip < usize::from(area.height) {
                let input_area = form_field_input_area(layout, *index, field);
                let mut input = field
                    .input
                    .clone()
                    .unwrap_or_else(|| {
                        let mut input = TextInput::new(form_field_id(form, *index))
                            .with_horizontal_scroll(true);
                        input.set_value(if field.secret {
                            "•".repeat(field.value.chars().count())
                        } else {
                            field.value.clone()
                        });
                        input
                    })
                    .with_capture_name(&field.label)
                    .with_sensitive(field.secret);
                input.id = form_field_id(form, *index).into();
                if field.secret {
                    let cursor = input.cursor();
                    let anchor = input.selection_anchor();
                    input.set_value("•".repeat(field.value.chars().count()));
                    input.set_cursor(cursor);
                    input.set_selection_anchor(anchor);
                }
                input.state.disabled = field.disabled;
                input.set_focused(form.selected == *index && !field.disabled);
                input.render_borderless_frame(frame, input_area, &theme);
                if matches!(field.control, FormControl::Number { .. }) {
                    for ((suffix, label), area) in [("decrease", "−"), ("increase", "+")]
                        .into_iter()
                        .zip(form_number_buttons(layout, *index, field))
                    {
                        let mut button = Button::new(
                            format!("{}.{}", form_field_id(form, *index), suffix),
                            label,
                        )
                        .with_background(context.theme.surface)
                        .with_bracketed_label(area.width >= 3);
                        button.set_disabled(field.disabled);
                        button.render_borderless_frame(frame, area, &theme);
                    }
                }
            }
            continue;
        }
        if field.control == FormControl::Permissions {
            frame.render_widget(
                Paragraph::new(
                    lines
                        .into_iter()
                        .skip(skip)
                        .map(Line::from)
                        .collect::<Vec<_>>(),
                )
                .style(theme.body_style()),
                *area,
            );
            for (cell, area) in form_permission_cells(field, *area, skip) {
                let value = match field.value.as_bytes().get(cell) {
                    Some(b'1') => "[x]",
                    Some(b'0') => "[ ]",
                    _ => "[-]",
                };
                let mut button = Button::new(form_permission_id(form, *index, cell), value)
                    .with_background(context.theme.surface)
                    .with_capture_role("checkbox")
                    .with_capture_selected(field.value.as_bytes().get(cell) == Some(&b'1'));
                button.set_disabled(field.disabled);
                button.bracketed_label = false;
                button.state.selected =
                    form.selected == *index && field.selected_cell == Some(cell);
                button.render_borderless_frame(frame, area, &theme);
            }
            continue;
        }
        let mut button = Button::new(
            form_field_id(form, *index),
            lines.into_iter().skip(skip).collect::<Vec<_>>().join("\n"),
        )
        .with_background(context.theme.surface)
        .with_current(form.selected == *index)
        .with_capture_name(&field.label)
        .with_sensitive(field.secret)
        .with_capture_role(match field.control {
            FormControl::Checkbox | FormControl::Toggle => "checkbox",
            _ if !field.choices.is_empty() => "combobox",
            _ => "textbox",
        });
        if matches!(field.control, FormControl::Checkbox | FormControl::Toggle) {
            button = button.with_capture_selected(field.value == "true");
        }
        button.bracketed_label = false;
        button.state.disabled = field.disabled;
        button.state.selected = form.selected == *index;
        button.state.focused = form.selected == *index;
        button.render_borderless_frame(frame, *area, &theme);
    }
    let actions = form.actions();
    let footer_theme = DialogLayout::footer_theme(context);
    let close_theme = DialogLayout::close_theme(context);
    for (index, area) in &layout.form_buttons {
        let action = &actions[*index];
        let is_close = action.action == FormAction::Cancel;
        let theme = if is_close {
            &close_theme
        } else {
            &footer_theme
        };
        let label_width = area.width.saturating_sub(u16::from(area.width > 4) * 2);
        let mut button = Button::new(
            form_control_id(form, &action.id),
            wrapped_lines(&action.label(), label_width).join("\n"),
        )
        .with_background(if is_close {
            theme.background
        } else {
            context.theme.control_background()
        })
        .with_label_alignment(ratatui::layout::HorizontalAlignment::Center)
        .with_bracketed_label(false);
        if action.action == FormAction::Submit {
            button = button.with_emphasis(ButtonEmphasis::Primary);
        }
        button.set_disabled(action.disabled);
        button.set_focused(form.selected == form.fields.len() + index);
        button.render_borderless_frame(frame, *area, theme);
    }
    crate::components::fill_button_gaps(
        frame.buffer_mut(),
        layout.form_buttons.iter().map(|(_, area)| *area),
    );
    for bar in &layout.scrollbars {
        if matches!(
            bar.target,
            FormScrollTarget::Message | FormScrollTarget::Fields
        ) {
            bar.render(frame, context);
        }
    }
}
