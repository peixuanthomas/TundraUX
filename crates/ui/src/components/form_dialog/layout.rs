use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use super::{FormAction, FormChoices, FormControl, FormDialog, FormField};
use crate::components::{
    DialogLayout, PageAction, PageActionBar, ScrollbarLayout, right_track, wrapped_lines,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormScrollTarget {
    Message,
    Fields,
    Choices,
    ChoiceColumns,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormLayout {
    pub form: Rect,
    pub(crate) dialog: DialogLayout,
    pub message: Rect,
    pub fields_area: Rect,
    pub fields: Vec<(usize, Rect)>,
    pub field_start: usize,
    pub field_ranges: Vec<(usize, usize)>,
    pub submit: Rect,
    pub cancel: Rect,
    pub form_buttons: Vec<(usize, Rect)>,
    pub choice_panel: Option<Rect>,
    pub choice_rows: Vec<(usize, Rect)>,
    pub choice_cancel: Rect,
    pub scrollbars: Vec<ScrollbarLayout<FormScrollTarget>>,
}

impl FormLayout {
    pub fn scrollbar_hit_test(
        &self,
        bar: &ScrollbarLayout<FormScrollTarget>,
        point: (u16, u16),
    ) -> bool {
        let position = point.into();
        bar.track.contains(position)
            || (bar.hit_test(point)
                && !self
                    .choice_rows
                    .iter()
                    .any(|(_, row)| row.contains(position))
                && !self.choice_cancel.contains(position))
    }
}

pub(super) fn layout(form_model: &FormDialog, form_area: Rect) -> FormLayout {
    let mut scrollbars = Vec::new();
    let buttons = form_model.actions();
    let cancel_index = buttons
        .iter()
        .position(|button| button.action == FormAction::Cancel);
    let close_label = if form_model.choice.is_some() {
        Some(i18n::tr!("management-form-close"))
    } else {
        cancel_index.map(|index| buttons[index].label())
    };
    let footer_indices = (0..buttons.len())
        .filter(|index| Some(*index) != cancel_index)
        .collect::<Vec<_>>();
    let footer = PageActionBar::new("").with_actions(
        footer_indices
            .iter()
            .map(|index| {
                let button = &buttons[*index];
                PageAction::new(button.id.as_str(), button.label()).disabled(button.disabled)
            })
            .collect(),
    );
    let form = form_model.choice.as_ref().map_or_else(
        || content_form(form_area, form_model, &footer, close_label.as_deref()),
        |choice| choice_form(form_area, form_model, choice),
    );
    let has_fields = !form_model.fields.is_empty();
    let body_minimum = if has_fields { 2 } else { 1 };
    let is_choice = form_model.choice.is_some();
    let footer_height = if is_choice {
        0
    } else {
        footer
            .height(DialogLayout::content_width(form.width))
            .min(form.height.saturating_sub(1 + body_minimum))
    };
    let dialog = DialogLayout::with_min_body(
        form,
        footer_height,
        close_label.as_deref(),
        form_model.choice.as_ref().map_or(
            body_minimum,
            |choice| {
                if choice.hide_search { 2 } else { 4 }
            },
        ),
    );
    let form_inner = dialog.body;
    let message_len = if form_model.message.is_empty() {
        0
    } else {
        wrapped_lines(&form_model.message, form_inner.width.saturating_sub(1)).len()
    };
    let available = form_inner.height;
    let columns = form_columns(form_model);
    let field_min = form_model
        .fields
        .get(
            form_model
                .selected
                .min(form_model.fields.len().saturating_sub(1)),
        )
        .map_or(0, |field| {
            field_lines(field, form_field_width(form_inner.width, columns))
                .len()
                .min(3) as u16
        });
    let message_height = if has_fields && message_len > 0 {
        (message_len.min(usize::from(
            available
                .saturating_sub(field_min + 1)
                .max(u16::from(available >= 2)),
        ))) as u16
    } else {
        (message_len.min(usize::from(available))) as u16
    };
    let message_gap = u16::from(
        has_fields
            && message_height > 0
            && available > message_height + field_min.min(available.saturating_sub(message_height)),
    );
    let message = Rect::new(form_inner.x, form_inner.y, form_inner.width, message_height);
    let fields_area = Rect::new(
        form_inner.x,
        message.bottom().saturating_add(message_gap),
        form_inner.width,
        available.saturating_sub(message_height + message_gap),
    );
    let field_width = form_field_width(fields_area.width, columns);
    let mut field_ranges = Vec::new();
    let mut field_length = 0;
    for row in form_model.fields.chunks(columns) {
        let heights = row
            .iter()
            .map(|field| field_lines(field, field_width).len())
            .collect::<Vec<_>>();
        let row_height = heights.iter().copied().max().unwrap_or(0);
        for height in heights {
            field_ranges.push((field_length, height));
        }
        field_length += row_height + 1;
    }
    field_length = field_length.saturating_sub(1);
    let mut selected_range = field_ranges
        .get(form_model.selected)
        .copied()
        .unwrap_or((0, 0));
    if let Some(field) = form_model.fields.get(form_model.selected)
        && field.control == FormControl::Permissions
    {
        selected_range = (
            selected_range.0 + 2 + field.selected_cell.unwrap_or(0) / 3,
            1,
        );
    }
    let field_start = form_model
        .field_scroll
        .unwrap_or_else(|| {
            selected_range
                .0
                .saturating_add(selected_range.1)
                .saturating_sub(usize::from(fields_area.height))
        })
        .min(field_length.saturating_sub(usize::from(fields_area.height)));
    let fields = field_ranges
        .iter()
        .enumerate()
        .filter_map(|(index, (start, length))| {
            let start_y = (*start).max(field_start);
            let end = (*start + *length).min(field_start + usize::from(fields_area.height));
            (end > start_y).then(|| {
                (
                    index,
                    Rect::new(
                        fields_area.x + (field_width + 1) * (index % columns) as u16,
                        fields_area.y + (start_y - field_start) as u16,
                        field_width,
                        (end - start_y) as u16,
                    ),
                )
            })
        })
        .collect();
    let mut form_buttons = Vec::new();
    if !is_choice {
        let selected = form_model
            .selected
            .checked_sub(form_model.fields.len())
            .and_then(|index| footer_indices.iter().position(|item| *item == index));
        form_buttons.extend(
            dialog
                .action_areas(&footer, selected)
                .into_iter()
                .map(|(index, area)| (footer_indices[index], area)),
        );
        if let Some(index) = cancel_index {
            form_buttons.push((index, dialog.close));
        }
        form_buttons.sort_unstable_by_key(|(index, _)| *index);
    }
    let submit = form_buttons
        .iter()
        .find(|(index, _)| buttons[*index].action == FormAction::Submit)
        .map_or(Rect::default(), |(_, area)| *area);
    let cancel = if cancel_index.is_some() {
        dialog.close
    } else {
        Rect::default()
    };
    if let Some(bar) = ScrollbarLayout::new(
        FormScrollTarget::Message,
        right_track(message),
        message_len,
        usize::from(message.height),
        usize::from(form_model.message_scroll),
        false,
    ) {
        scrollbars.push(bar);
    }
    if let Some(bar) = ScrollbarLayout::new(
        FormScrollTarget::Fields,
        right_track(fields_area),
        field_length,
        usize::from(fields_area.height),
        field_start,
        false,
    ) {
        scrollbars.push(bar);
    }
    let mut choice_panel = None;
    let mut choice_rows = Vec::new();
    let mut choice_cancel = Rect::default();
    if let Some(choice) = &form_model.choice {
        choice_panel = Some(form);
        let choice_inner = choice.areas(dialog.body).1;
        let content_width = choice_width(choice);
        let available = choice_inner.height;
        let mut vertical = choice.values.len() > usize::from(available);
        let mut horizontal =
            content_width > usize::from(choice_inner.width.saturating_sub(u16::from(vertical)));
        vertical |=
            choice.values.len() > usize::from(available.saturating_sub(u16::from(horizontal)));
        horizontal |=
            content_width > usize::from(choice_inner.width.saturating_sub(u16::from(vertical)));
        let row_height = available.saturating_sub(u16::from(horizontal));
        let rows = Rect::new(
            form.x,
            choice_inner.y,
            form.width.saturating_sub(u16::from(vertical)),
            row_height,
        );
        let count = usize::from(rows.height);
        let start = choice.scroll.min(choice.values.len().saturating_sub(count));
        choice_rows = (start..choice.values.len())
            .take(count)
            .enumerate()
            .map(|(offset, index)| {
                (
                    index,
                    Rect::new(rows.x, rows.y + offset as u16, rows.width, 1),
                )
            })
            .collect();
        choice_cancel = dialog.close;
        if let Some(bar) = ScrollbarLayout::new(
            FormScrollTarget::Choices,
            Rect::new(
                form.right().saturating_sub(1).max(form.x),
                rows.y,
                u16::from(vertical),
                rows.height,
            ),
            choice.values.len(),
            count,
            start,
            false,
        ) {
            scrollbars.push(bar);
        }
        if let Some(bar) = ScrollbarLayout::new(
            FormScrollTarget::ChoiceColumns,
            Rect::new(
                choice_inner.x,
                rows.bottom(),
                choice_inner.width.saturating_sub(u16::from(vertical)),
                u16::from(horizontal && available > 0),
            ),
            content_width,
            usize::from(choice_inner.width.saturating_sub(u16::from(vertical))),
            choice.columns,
            true,
        ) {
            scrollbars.push(bar);
        }
    }
    FormLayout {
        form,
        dialog,
        message,
        fields_area,
        fields,
        field_start,
        field_ranges,
        submit,
        cancel,
        form_buttons,
        choice_panel,
        choice_rows,
        choice_cancel,
        scrollbars,
    }
}

fn choice_width(choice: &FormChoices) -> usize {
    choice
        .values
        .iter()
        .map(|value| value.width())
        .max()
        .unwrap_or(0)
}
fn choice_form(main: Rect, form: &FormDialog, choice: &FormChoices) -> Rect {
    let content_width = choice_width(choice)
        .saturating_add(1)
        .max(form.title.width() + i18n::tr!("management-form-close").width() + 3);
    let width = content_width
        .saturating_add(6)
        .clamp(24, 88)
        .min(usize::from(
            main.width.saturating_sub(u16::from(main.width > 8) * 2),
        )) as u16;
    let horizontal = choice_width(choice) > usize::from(DialogLayout::content_width(width));
    let height = choice
        .values
        .len()
        .saturating_add(4 + usize::from(horizontal) + if choice.hide_search { 0 } else { 2 })
        .min(usize::from(
            main.height.saturating_sub(u16::from(main.height > 8) * 2),
        )) as u16;
    crate::centered_rect(main, width, height)
}
pub(super) fn field_lines(field: &FormField, width: u16) -> Vec<String> {
    if field.control == FormControl::Toggle {
        let value = format!(
            "[{}]",
            i18n::tr!(if field.value == "true" {
                "settings-on"
            } else {
                "settings-off"
            })
        );
        let gap = usize::from(width)
            .saturating_sub(field.label.width() + value.width())
            .max(1);
        return wrapped_lines(&format!("{}{}{value}", field.label, " ".repeat(gap)), width);
    }
    if field.control == FormControl::Permissions {
        return vec![
            field.label.clone(),
            permission_heading(width),
            i18n::tr!("permissions-owner"),
            i18n::tr!("permissions-group"),
            i18n::tr!("permissions-others"),
        ];
    }
    let mut lines = if field.label.is_empty() {
        vec![]
    } else {
        wrapped_lines(&field.label, width)
    };
    if field.input.is_some() || field.is_text() {
        lines.push(String::new());
        return lines;
    }
    let value = if field.control == FormControl::Checkbox {
        if field.value == "true" {
            "[x]".into()
        } else {
            "[ ]".into()
        }
    } else if field.secret {
        super::masked_value(&field.value)
    } else {
        field.value.clone()
    };
    lines.extend(wrapped_lines(&value, width));
    lines
}

fn permission_heading(width: u16) -> String {
    let (label, cell) = permission_column_widths(width);
    let mut text = " ".repeat(label as usize);
    for title in [
        i18n::tr!("permissions-read"),
        i18n::tr!("permissions-write"),
        i18n::tr!("permissions-execute"),
    ] {
        let title = crate::components::truncate_to_terminal_width(&title, cell as usize);
        let title_width = title.width() as u16;
        let leading = cell / 2 - title_width / 2;
        text.push_str(&" ".repeat(usize::from(leading)));
        text.push_str(&title);
        text.push_str(&" ".repeat(usize::from(cell - leading - title_width)));
    }
    text
}
fn permission_column_widths(width: u16) -> (u16, u16) {
    let label = [
        i18n::tr!("permissions-owner"),
        i18n::tr!("permissions-group"),
        i18n::tr!("permissions-others"),
    ]
    .iter()
    .map(|s| s.width() as u16 + 1)
    .max()
    .unwrap_or(1)
    .min(width.saturating_sub(9));
    (label, width.saturating_sub(label) / 3)
}
pub fn form_permission_cells(field: &FormField, area: Rect, skip: usize) -> Vec<(usize, Rect)> {
    if field.control != FormControl::Permissions {
        return Vec::new();
    }
    let (label, width) = permission_column_widths(area.width);
    (0..9)
        .filter_map(|index| {
            let row = 2 + index / 3;
            if row < skip || row - skip >= area.height as usize || width < 3 {
                return None;
            }
            Some((
                index,
                Rect::new(
                    area.x + label + index as u16 % 3 * width,
                    area.y + (row - skip) as u16,
                    width,
                    1,
                ),
            ))
        })
        .collect()
}
fn form_columns(form: &FormDialog) -> usize {
    form.columns.max(1).min(form.fields.len().max(1))
}
fn form_field_width(width: u16, columns: usize) -> u16 {
    width.saturating_sub(columns as u16) / columns as u16
}
fn content_form(main: Rect, form: &FormDialog, bar: &PageActionBar, close: Option<&str>) -> Rect {
    let max_width = main.width.saturating_sub(u16::from(main.width > 40) * 2);
    let longest = form
        .message
        .lines()
        .map(UnicodeWidthStr::width)
        .chain(form.fields.iter().map(|field| {
            if field.control == FormControl::Toggle {
                // Keep the switch beside its label, including the scrollbar cell.
                field.label.width()
                    + i18n::tr!("settings-on")
                        .width()
                        .max(i18n::tr!("settings-off").width())
                    + 4
            } else if field.secret {
                field
                    .label
                    .width()
                    .max(super::masked_value(&field.value).width())
            } else {
                field.label.width().max(field.value.width())
            }
        }))
        .max()
        .unwrap_or(0);
    let columns = form_columns(form);
    let longest = longest.saturating_mul(columns).saturating_add(columns - 1);
    let actions = bar
        .actions
        .iter()
        .map(|button| button.label.width() + 3)
        .sum();
    let width = longest
        .max(form.title.width() + close.map_or(0, |label| label.width() + 3))
        .max(actions)
        .saturating_add(7)
        .clamp(32, 88)
        .min(usize::from(max_width)) as u16;
    let content_width = DialogLayout::content_width(width);
    let message = if form.message.is_empty() {
        0
    } else {
        wrapped_lines(&form.message, content_width.saturating_sub(1)).len()
    };
    let field_width = form_field_width(content_width, columns);
    let fields = form
        .fields
        .chunks(columns)
        .map(|row| {
            row.iter()
                .map(|field| field_lines(field, field_width).len())
                .max()
                .unwrap_or(0)
        })
        .sum::<usize>()
        + form.fields.len().div_ceil(columns).saturating_sub(1);
    let footer = bar.height(content_width);
    let height = (message
        + fields
        + usize::from(message > 0 && fields > 0)
        + usize::from(footer)
        + if footer > 0 { 6 } else { 4 })
    .min(usize::from(
        main.height.saturating_sub(u16::from(main.height > 16) * 2),
    )) as u16;
    crate::centered_rect(main, width, height)
}
pub fn form_field_input_area(layout: &FormLayout, index: usize, field: &FormField) -> Rect {
    let Some((_, area)) = layout.fields.iter().find(|(i, _)| *i == index) else {
        return Rect::default();
    };
    let label_rows = field_lines(field, area.width).len().saturating_sub(1);
    let skip = layout
        .field_start
        .saturating_sub(layout.field_ranges[index].0);
    if skip <= label_rows && label_rows - skip < usize::from(area.height) {
        let input = Rect::new(area.x, area.y + (label_rows - skip) as u16, area.width, 1);
        if matches!(field.control, FormControl::Number { .. }) {
            Rect::new(
                input
                    .x
                    .saturating_add(if input.width < 10 { 2 } else { 4 })
                    .min(input.right()),
                input.y,
                input
                    .width
                    .saturating_sub(if input.width < 10 { 4 } else { 8 }),
                1,
            )
        } else {
            input
        }
    } else {
        Rect::default()
    }
}

pub fn form_number_buttons(layout: &FormLayout, index: usize, field: &FormField) -> [Rect; 2] {
    let Some((_, area)) = layout.fields.iter().find(|(field, _)| *field == index) else {
        return [Rect::default(); 2];
    };
    let input = form_field_input_area(layout, index, field);
    if input.is_empty() {
        return [Rect::default(); 2];
    }
    let width = if area.width < 10 { 1 } else { 3 };
    [
        Rect::new(area.x, input.y, width.min(area.width), 1),
        Rect::new(
            area.right().saturating_sub(width).max(area.x),
            input.y,
            width.min(area.width),
            1,
        ),
    ]
}
