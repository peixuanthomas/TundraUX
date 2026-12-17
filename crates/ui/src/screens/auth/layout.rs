use ratatui::layout::Rect;

use super::{AuthViewport, SetupColorMode, SetupField, SetupStep, SetupViewModel, auth_viewport};
use crate::components::terminal_width;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupLayout {
    pub viewport: AuthViewport,
    pub timezone_scrollbar: Option<Rect>,
    pub timezone_start: usize,
    pub timezone_visible_rows: usize,
    pub theme_scrollbar: Option<Rect>,
    pub theme_start: usize,
    pub theme_visible_rows: usize,
    pub(super) rail: Rect,
    pub(super) heading: Rect,
    pub(super) preview: Rect,
    pub(super) preview_inner: Rect,
    pub(super) icon_previews: [(Rect, Rect); 2],
    pub(super) error: Rect,
    pub(super) content: Rect,
    pub(super) icon_reason: Rect,
    labels: [Rect; SetupField::COUNT],
    raw_fields: [Rect; SetupField::COUNT],
    fields: [Rect; SetupField::COUNT],
    options: [Vec<Rect>; SetupField::COUNT],
}

impl SetupLayout {
    pub(super) fn rail_step_row(&self, step: SetupStep) -> Rect {
        let rail = self.rail;
        let margin = u16::from(rail.width >= 2);
        let inner = Rect::new(
            rail.x + margin,
            rail.y,
            rail.width - margin * 2,
            rail.height,
        );
        content_rows(inner, 3 + step.index() as u16 * 2, 1)
    }

    pub fn field(&self, field: SetupField) -> Rect {
        self.fields[field as usize]
    }

    pub fn unclipped_field(&self, field: SetupField) -> Rect {
        self.raw_fields[field as usize]
    }

    pub fn options(&self, field: SetupField) -> &[Rect] {
        &self.options[field as usize]
    }

    pub fn unclipped_language_row(&self, index: usize) -> Rect {
        if index >= self.options(SetupField::Language).len() {
            return Rect::default();
        }
        let rows = self.unclipped_field(SetupField::Language);
        let row = if rows.height > 1 { index as u16 } else { 0 };
        content_rows(rows, row, 1)
    }

    pub(super) fn label(&self, field: SetupField) -> Rect {
        self.labels[field as usize]
    }

    pub(super) fn project(&self, rect: Rect) -> Rect {
        if rect.is_empty() {
            return Rect::default();
        }
        let offset = self.viewport.offset;
        let visible = rect.intersection(Rect::new(
            0,
            offset,
            self.viewport.content.width,
            self.viewport.area.height,
        ));
        self.viewport.project(visible).unwrap_or_default()
    }

    fn set_group(&mut self, field: SetupField, label: Rect, group: Rect, options: Vec<Rect>) {
        self.labels[field as usize] = self.project(label);
        self.raw_fields[field as usize] = group;
        self.fields[field as usize] = self.project(group);
        self.options[field as usize] = options
            .into_iter()
            .map(|area| self.viewport.project(area).unwrap_or_default())
            .collect();
    }

    fn set_choices(&mut self, field: SetupField, button_row: u16, count: usize) {
        let row = content_rows(self.content, button_row, 1);
        let label = content_rows(self.content, button_row - 1, 1);
        let mut remainder = row;
        let buttons = (0..count)
            .map(|index| {
                let slots = (count - index) as u16;
                let width = remainder.width.saturating_sub(slots - 1) / slots;
                let area = Rect::new(remainder.x, remainder.y, width, remainder.height);
                let offset = (width + 1).min(remainder.width);
                remainder.x += offset;
                remainder.width -= offset;
                area
            })
            .collect();
        self.set_group(field, label, row, buttons);
    }

    fn set_action(&mut self, field: SetupField, area: Rect) {
        self.fields[field as usize] = area;
        self.options[field as usize].push(area);
    }

    fn set_list(
        &mut self,
        field: SetupField,
        label: Rect,
        list: Rect,
        count: usize,
        offset: usize,
    ) -> (usize, usize, Option<Rect>) {
        let visible_rows = usize::from(list.height);
        let start = offset.min(count.saturating_sub(visible_rows));
        let scrolling = count > visible_rows && visible_rows > 0 && list.width > 1;
        let rows = Rect::new(
            list.x,
            list.y,
            list.width.saturating_sub(u16::from(scrolling)),
            list.height,
        );
        let options = (0..visible_rows.min(count))
            .map(|index| content_rows(rows, index as u16, 1))
            .collect();
        self.set_group(field, label, rows, options);
        let track = scrolling
            .then(|| self.project(Rect::new(rows.right(), rows.y, 1, rows.height)))
            .filter(|area| !area.is_empty());
        (start, visible_rows, track)
    }
}

pub fn setup_layout(area: Rect, model: &SetupViewModel) -> SetupLayout {
    let side = if area.width >= 88 { 6 } else { 2 };
    let width = area.width.saturating_sub(side).min(118);
    let inset = u16::from(area.height >= 16);
    let workspace = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + inset,
        width,
        area.height.saturating_sub(inset * 2),
    );
    let status_height = if model.error.is_some() || model.saving {
        if workspace.height >= 8 { 2 } else { 1 }
    } else {
        model.launch_note.as_ref().map_or(0, |note| {
            if workspace.height >= 8 && terminal_width(note) > usize::from(workspace.width) {
                2
            } else {
                1
            }
        })
    };
    let actions = content_rows(workspace, workspace.height.saturating_sub(1), 1);
    let body_height = workspace.height.saturating_sub(1 + status_height);
    let status = content_rows(workspace, body_height, status_height);
    let body = content_rows(
        workspace,
        0,
        body_height.saturating_sub(u16::from(body_height >= 14)),
    );
    let compact = body.height <= 10;
    let mut language_height = 1;
    if model.step == SetupStep::LanguageTime && !model.field_locked(SetupField::Language) {
        let [_, _, controls_width, _] = setup_columns(body.width.saturating_sub(1));
        let count = model.languages.len().max(1);
        let button_width = usize::from(controls_width).saturating_sub(count - 1) / count;
        if model
            .languages
            .iter()
            .any(|language| terminal_width(&language.label) + 2 > button_width)
        {
            language_height = u16::try_from(count).unwrap_or(u16::MAX).min(u16::MAX - 13);
        }
    }
    let minimum: u16 = match model.step {
        SetupStep::LanguageTime if !model.system_timezone => 13,
        _ if compact => 8,
        SetupStep::IconsMotion => 13,
        _ => 11,
    };
    let viewport = auth_viewport(body, minimum + language_height - 1, model.scroll_offset);
    let canvas = viewport.content;
    let [rail_width, column_x, controls_width, preview_width] = setup_columns(canvas.width);
    let preview = Rect::new(
        canvas.width - preview_width,
        2,
        preview_width,
        canvas.height.saturating_sub(2).min(12),
    );
    let preview_inner = padded(preview, 2);
    let mut layout = SetupLayout {
        viewport,
        timezone_scrollbar: None,
        timezone_start: 0,
        timezone_visible_rows: 0,
        theme_scrollbar: None,
        theme_start: 0,
        theme_visible_rows: 0,
        rail: Rect::new(0, 0, rail_width, canvas.height.min(13)),
        heading: Rect::new(column_x, 0, canvas.width - column_x, 1),
        preview,
        preview_inner,
        icon_previews: [0, 1].map(|column| {
            let width = preview_inner.width / 2;
            let tile = Rect::new(
                preview_inner.x + column * width,
                preview_inner.y,
                width,
                preview_inner.height,
            );
            (
                viewport
                    .project(content_rows(tile, 1, 4))
                    .unwrap_or_default(),
                viewport
                    .project(content_rows(tile, 5, 1))
                    .unwrap_or_default(),
            )
        }),
        error: status,
        content: Rect::new(column_x, 0, controls_width, canvas.height),
        icon_reason: Rect::default(),
        labels: [Rect::default(); SetupField::COUNT],
        raw_fields: [Rect::default(); SetupField::COUNT],
        fields: [Rect::default(); SetupField::COUNT],
        options: std::array::from_fn(|_| Vec::new()),
    };
    for step in SetupStep::ALL {
        if let Some(field) = step.review_field() {
            let row = layout.rail_step_row(step);
            layout.set_group(field, Rect::default(), row, vec![row]);
        }
    }
    match model.step {
        SetupStep::LanguageTime => {
            let language_row = if compact { 2 } else { 3 };
            if model.field_locked(SetupField::Language) {
                let label = content_rows(layout.content, language_row - 1, 1);
                let row = content_rows(layout.content, language_row, 1);
                let mut options = vec![Rect::default(); model.languages.len()];
                if let Some(selected) = options.get_mut(model.selected_language_index) {
                    *selected = row;
                }
                layout.set_group(SetupField::Language, label, row, options);
            } else if language_height == 1 {
                layout.set_choices(SetupField::Language, language_row, model.languages.len());
            } else {
                let label = content_rows(layout.content, language_row - 1, 1);
                let rows = content_rows(layout.content, language_row, language_height);
                let options = (0..rows.height)
                    .map(|index| content_rows(rows, index, 1))
                    .collect();
                layout.set_group(SetupField::Language, label, rows, options);
            }
            let timezone_row = language_row + language_height + 1;
            let label = content_rows(layout.content, timezone_row, 1);
            let list = content_rows(layout.content, timezone_row + 1, 9);
            if model.system_timezone {
                layout.set_group(
                    SetupField::Timezone,
                    label,
                    content_rows(list, 0, 1),
                    Vec::new(),
                );
            } else if model.field_locked(SetupField::Timezone) {
                let row = content_rows(list, 0, 1);
                layout.timezone_start = model.selected_timezone_index;
                layout.timezone_visible_rows = 1;
                let options = model.selected_timezone().map(|_| row).into_iter().collect();
                layout.set_group(SetupField::Timezone, label, row, options);
            } else {
                (
                    layout.timezone_start,
                    layout.timezone_visible_rows,
                    layout.timezone_scrollbar,
                ) = layout.set_list(
                    SetupField::Timezone,
                    label,
                    list,
                    model.timezones.len(),
                    model.timezone_window_start,
                );
            }
        }
        SetupStep::ThemeFrame => {
            layout.set_choices(SetupField::ColorMode, 2, 2);
            let border_row = if compact {
                7
            } else {
                (canvas.height - 1).min(15)
            };
            let label = content_rows(layout.content, 3, 1);
            let list = content_rows(layout.content, 4, border_row - 5);
            let count = ascii_assets::color_schemes().len();
            if model.color_mode == SetupColorMode::Full
                && model.full_color_available
                && !model.field_locked(SetupField::Theme)
            {
                (
                    layout.theme_start,
                    layout.theme_visible_rows,
                    layout.theme_scrollbar,
                ) = layout.set_list(
                    SetupField::Theme,
                    label,
                    list,
                    count,
                    model.theme_window_start,
                );
            } else {
                let row = content_rows(list, 0, 1);
                layout.theme_start = model.color_scheme.min(count - 1);
                layout.theme_visible_rows = 1;
                layout.set_group(SetupField::Theme, label, row, vec![row]);
            }
            layout.set_choices(SetupField::Border, border_row, 2);
        }
        SetupStep::IconsMotion => {
            let [icons, motion] = if compact { [2, 6] } else { [3, 8] };
            layout.set_choices(SetupField::Icons, icons, 2);
            layout.icon_reason = layout.project(content_rows(layout.content, icons + 1, 2));
            layout.set_choices(SetupField::Motion, motion, 2);
        }
    }
    let defaults_width = button_width(&i18n::tr!("app-setup-use-defaults")).min(actions.width / 2);
    let next_width = button_width(&next_label(model.step)).min(actions.width / 3);
    let back_width = button_width(&i18n::tr!("app-setup-touch-back")).min(
        actions
            .width
            .saturating_sub(defaults_width + next_width + 1),
    );
    layout.set_action(
        SetupField::Defaults,
        Rect::new(actions.x, actions.y, defaults_width, actions.height),
    );
    if model.step != SetupStep::LanguageTime && back_width > 0 {
        layout.set_action(
            SetupField::Back,
            Rect::new(
                actions.right() - next_width - 1 - back_width,
                actions.y,
                back_width,
                actions.height,
            ),
        );
    }
    layout.set_action(
        SetupField::Next,
        Rect::new(
            actions.right() - next_width,
            actions.y,
            next_width,
            actions.height,
        ),
    );
    layout
}

fn setup_columns(width: u16) -> [u16; 4] {
    let rail_width = if width >= 68 { 23 } else { 0 };
    let column_x = rail_width + u16::from(rail_width > 0) * 3;
    let main_width = width - column_x;
    let preview_width = if main_width >= 53 {
        (main_width * 2 / 5).min(40)
    } else {
        0
    };
    let preview_gap = u16::from(preview_width > 0) * 3;
    [
        rail_width,
        column_x,
        main_width - preview_width - preview_gap,
        preview_width,
    ]
}

pub(super) fn padded(area: Rect, space: u16) -> Rect {
    let margin = space.min(area.width / 2);
    Rect::new(
        area.x + margin,
        area.y,
        area.width - margin * 2,
        area.height,
    )
}

pub(super) fn content_rows(area: Rect, row: u16, height: u16) -> Rect {
    let row = row.min(area.height);
    Rect::new(
        area.x,
        area.y + row,
        area.width,
        height.min(area.height - row),
    )
}

pub(super) fn next_label(step: SetupStep) -> String {
    if step == SetupStep::IconsMotion {
        i18n::tr!("app-setup-open-home")
    } else {
        i18n::tr!("app-setup-next")
    }
}

fn button_width(label: &str) -> u16 {
    u16::try_from(terminal_width(label))
        .unwrap_or(u16::MAX)
        .saturating_add(2)
}
