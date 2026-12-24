use ratatui::layout::Rect;
use tundra_sdk::wizard::{ActionKind, Event, Field, FieldKind, Id, Preview};

use super::{AuthViewport, SetupViewModel, WizardInteraction, auth_viewport};
use crate::components::{ScrollbarLayout, contains_point, terminal_width};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardControl {
    pub step: Id,
    pub field: Id,
    pub area: Rect,
    pub enabled: bool,
    pub automation_id: String,
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardFieldLayout {
    pub id: Id,
    pub group: Rect,
    pub label: Rect,
    pub note: Rect,
    pub options: Vec<Rect>,
    pub start: usize,
    pub visible_rows: usize,
    pub scroll: Option<ScrollbarLayout<Id>>,
    raw: Rect,
    rows: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupLayout {
    pub viewport: AuthViewport,
    pub controls: Vec<WizardControl>,
    pub fields: Vec<WizardFieldLayout>,
    pub(super) rail: Rect,
    pub(super) heading: Rect,
    pub(super) preview: Rect,
    pub(super) preview_inner: Rect,
    pub(super) icon_previews: [(Rect, Rect); 2],
    pub(super) error: Rect,
}

impl SetupLayout {
    pub(super) fn rail_step_row(&self, index: usize) -> Rect {
        content_rows(
            padded(self.rail, 1),
            3 + index.min(u16::MAX as usize / 2 - 2) as u16 * 2,
            1,
        )
    }

    pub fn field_layout(&self, id: Id) -> Option<&WizardFieldLayout> {
        self.fields.iter().find(|field| field.id == id)
    }

    pub fn field(&self, id: Id) -> Rect {
        self.field_layout(id).map_or_else(
            || {
                self.controls
                    .iter()
                    .find(|control| control.field == id)
                    .map(|control| control.area)
                    .unwrap_or_default()
            },
            |field| field.group,
        )
    }

    pub fn options(&self, id: Id) -> &[Rect] {
        self.field_layout(id)
            .map_or(&[], |field| field.options.as_slice())
    }

    pub fn button_at(&self, point: (u16, u16)) -> Option<&WizardControl> {
        self.controls
            .iter()
            .find(|control| contains_point(control.area, point.0, point.1))
    }

    pub fn ensure_focus_visible(
        &self,
        model: &SetupViewModel,
        interaction: &mut WizardInteraction,
    ) {
        if interaction.pointer_scrolled {
            return;
        }
        for field in &self.fields {
            if !field.rows {
                continue;
            }
            let Some(model_field) = model.page.field(field.id) else {
                continue;
            };
            if model_field.kind != FieldKind::List {
                continue;
            }
            let Some(selected) = model_field.selected_index() else {
                continue;
            };
            let visible = field.visible_rows.max(1);
            let start = field
                .start
                .clamp(selected.saturating_add(1).saturating_sub(visible), selected)
                .min(model_field.choices.len().saturating_sub(visible));
            interaction.list_offsets.insert(field.id, start);
        }
        let Some(field) = interaction.focused.and_then(|id| self.field_layout(id)) else {
            return;
        };
        let selected = model
            .page
            .field(field.id)
            .and_then(Field::selected_index)
            .unwrap_or(0);
        let raw = if field.rows {
            let start = interaction
                .list_offsets
                .get(&field.id)
                .copied()
                .unwrap_or(0);
            content_rows(
                field.raw,
                selected.saturating_sub(start).min(u16::MAX as usize) as u16,
                1,
            )
        } else {
            field.raw
        };
        let viewport = self.viewport;
        if raw.is_empty() {
            return;
        }
        interaction.page_offset = viewport
            .offset
            .clamp(
                raw.bottom().saturating_sub(viewport.area.height).min(raw.y),
                raw.y,
            )
            .min(viewport.content.height.saturating_sub(viewport.area.height));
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
    let status = model
        .error
        .clone()
        .or_else(|| model.page.error.as_ref().map(|text| text.render_current()))
        .or_else(|| model.page.status.as_ref().map(|text| text.render_current()))
        .or_else(|| model.launch_note.clone());
    let status_height = status.as_ref().map_or(0, |note| {
        if workspace.height >= 8
            && (model.page.saving
                || model.error.is_some()
                || model.page.error.is_some()
                || terminal_width(note) > usize::from(workspace.width))
        {
            2
        } else {
            1
        }
    });
    let body_height = workspace.height.saturating_sub(1 + status_height);
    let footer = content_rows(workspace, workspace.height.saturating_sub(1), 1);
    let body = content_rows(
        workspace,
        0,
        body_height.saturating_sub(u16::from(body_height >= 14)),
    );
    let compact = body.height <= 10;
    let controls_width = columns(body.width.saturating_sub(1))[2];
    let first: u16 = if compact || model.page.fields.len() > 2 {
        2
    } else {
        3
    };
    let field_gap = u16::from(model.page.fields.len() < 3);
    let rendered: Vec<_> = model
        .page
        .fields
        .iter()
        .map(|field| {
            let stacked = match field.kind {
                FieldKind::List => true,
                FieldKind::Summary => false,
                FieldKind::Choices { .. } => {
                    let count = field.choices.len().max(1);
                    let button_width =
                        usize::from(controls_width).saturating_sub(count - 1) / count;
                    field.choices.iter().any(|choice| {
                        terminal_width(&choice.label.render_current()).saturating_add(2)
                            > button_width
                    })
                }
            };
            let rows = match field.kind {
                FieldKind::List => field.choices.len().clamp(1, 2) as u16,
                FieldKind::Choices { .. } if stacked => u16::try_from(field.choices.len())
                    .unwrap_or(u16::MAX)
                    .max(1),
                _ => 1,
            };
            let note = field.note.as_ref().map_or(0, |text| {
                if field.choices.is_empty() {
                    0
                } else if terminal_width(&text.render_current()) > usize::from(controls_width) {
                    2
                } else {
                    1
                }
            });
            (stacked, rows, note)
        })
        .collect();
    let required = rendered
        .iter()
        .fold(first.saturating_sub(1u16), |total, (_, rows, note)| {
            total
                .saturating_add(1 + field_gap + note)
                .saturating_add(*rows)
        })
        .saturating_sub(field_gap);
    let preview_min = match model.page.preview {
        Preview::Clock { system: false, .. } => 13,
        Preview::Icons { .. } if !compact => 13,
        _ if compact => 8,
        _ => 11,
    };
    let viewport = auth_viewport(
        body,
        required.max(preview_min),
        model.interaction.page_offset,
    );
    let canvas = viewport.content;
    let [rail_width, column_x, controls_width, preview_width] = columns(canvas.width);
    let preview = Rect::new(
        canvas.width - preview_width,
        2,
        preview_width,
        canvas.height.saturating_sub(2).min(12),
    );
    let preview_inner = padded(preview, 2);
    let mut layout = SetupLayout {
        viewport,
        controls: Vec::new(),
        fields: Vec::new(),
        rail: Rect::new(
            0,
            0,
            rail_width,
            canvas
                .height
                .min((model.page.steps.len() * 2 + 6).max(13) as u16),
        ),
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
        error: content_rows(workspace, body_height, status_height),
    };
    for (index, step) in model.page.steps.iter().enumerate() {
        if let Some(action) = step
            .review
            .as_ref()
            .filter(|_| step.id != model.page.step && step.complete)
        {
            let rect = layout.project(layout.rail_step_row(index));
            push_action(&mut layout.controls, model.page.step, action, rect);
        }
    }
    let content = Rect::new(column_x, 0, controls_width, canvas.height);
    let mut row = first - 1;
    let mut extra = canvas.height.saturating_sub(required);
    for (field, (stacked, minimum, note_height)) in model.page.fields.iter().zip(rendered) {
        let label = layout.project(content_rows(content, row, 1));
        row = row.saturating_add(1);
        let is_list = field.kind == FieldKind::List;
        let available = if is_list {
            let added = extra
                .min(9u16.saturating_sub(minimum))
                .min((field.choices.len().min(9) as u16).saturating_sub(minimum));
            extra -= added;
            minimum + added
        } else {
            minimum
        };
        let raw = content_rows(content, row, available);
        let count = field.choices.len();
        let visible_rows = usize::from(raw.height).max(1);
        let start = if is_list {
            model
                .interaction
                .list_offsets
                .get(&field.id)
                .copied()
                .unwrap_or(0)
                .min(count.saturating_sub(visible_rows))
        } else {
            0
        };
        let scroll = (is_list && count > visible_rows && raw.width > 1)
            .then(|| layout.project(Rect::new(raw.right() - 1, raw.y, 1, raw.height)))
            .and_then(|track| {
                ScrollbarLayout::new(field.id, track, count, visible_rows, start, false)
            });
        let rows = Rect {
            width: raw.width.saturating_sub(u16::from(scroll.is_some())),
            ..raw
        };
        let option_count = if stacked { visible_rows } else { count };
        let mut remainder = rows;
        let options = field
            .choices
            .iter()
            .skip(start)
            .take(option_count)
            .enumerate()
            .map(|(index, choice)| {
                let area = if stacked {
                    content_rows(rows, index as u16, 1)
                } else {
                    let slots = (count - index) as u16;
                    let width = remainder.width.saturating_sub(slots - 1) / slots;
                    let area = Rect::new(remainder.x, remainder.y, width, 1);
                    let offset = (width + 1).min(remainder.width);
                    remainder.x += offset;
                    remainder.width -= offset;
                    area
                };
                let area = layout.project(area.intersection(rows));
                if !area.is_empty() {
                    layout.controls.push(WizardControl {
                        step: model.page.step,
                        field: field.id,
                        area,
                        enabled: choice.enabled,
                        automation_id: choice.automation_id.clone(),
                        event: Event::Choose {
                            field: field.id,
                            value: choice.value.clone(),
                        },
                    });
                }
                area
            })
            .collect();
        row = row.saturating_add(raw.height);
        let note = if field.choices.is_empty() {
            layout.project(raw)
        } else {
            layout.project(content_rows(content, row, note_height))
        };
        layout.fields.push(WizardFieldLayout {
            id: field.id,
            group: layout.project(raw),
            raw,
            rows: stacked,
            label,
            note,
            options,
            start,
            visible_rows,
            scroll,
        });
        row = row.saturating_add(note_height).saturating_add(field_gap);
    }
    let mut left = footer.x;
    let mut right = footer.right();
    for action in model
        .page
        .actions
        .iter()
        .rev()
        .filter(|action| action.kind != ActionKind::Auxiliary)
    {
        let width = button_width(&action.label.render_current())
            .min(footer.width / 3)
            .min(right.saturating_sub(left));
        right -= width;
        push_action(
            &mut layout.controls,
            model.page.step,
            action,
            Rect::new(right, footer.y, width, footer.height),
        );
        right = right.saturating_sub(1);
    }
    for action in model
        .page
        .actions
        .iter()
        .filter(|action| action.kind == ActionKind::Auxiliary)
    {
        let width = button_width(&action.label.render_current())
            .min(footer.width / 2)
            .min(right.saturating_sub(left));
        push_action(
            &mut layout.controls,
            model.page.step,
            action,
            Rect::new(left, footer.y, width, footer.height),
        );
        left = left.saturating_add(width + 1);
    }
    layout
}

fn push_action(
    controls: &mut Vec<WizardControl>,
    step: Id,
    action: &tundra_sdk::wizard::Action,
    area: Rect,
) {
    if !area.is_empty() {
        controls.push(WizardControl {
            step,
            field: action.id,
            area,
            enabled: action.enabled,
            automation_id: action.automation_id.into(),
            event: Event::Invoke(action.id),
        });
    }
}

fn columns(width: u16) -> [u16; 4] {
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

fn button_width(label: &str) -> u16 {
    u16::try_from(terminal_width(label))
        .unwrap_or(u16::MAX)
        .saturating_add(2)
}
