use super::*;
use crate::components::{ButtonRegion, Key, KeyInput, ListNavigation, ListViewport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsPickerOptionLayout {
    pub index: usize,
    pub area: Rect,
    source_index: usize,
    enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPickerLayout {
    pub dialog: DialogLayout,
    pub list: Rect,
    pub scrollbar: Option<Rect>,
    pub options: Vec<SettingsPickerOptionLayout>,
    pub search: Option<Rect>,
    pub edit: Option<Rect>,
    pub viewport: ListViewport,
    rows: Rect,
    selected: usize,
    count: usize,
}

impl SettingsPickerLayout {
    pub(super) fn new(area: Rect, picker: &SettingsPickerViewModel) -> Self {
        let area = settings_picker_dialog(area, picker);
        let dialog =
            DialogLayout::with_min_body(area, 1, None, 1 + u16::from(picker.searchable) * 2);
        let mut list = dialog.body;
        let search = picker.searchable.then(|| {
            let input = Rect::new(list.x, list.y, list.width, list.height.min(1));
            let height = list.height.min(2);
            list.y += height;
            list.height -= height;
            input
        });
        let edit = search.map(|area| {
            TextInput::borderless_edit_area(area, &i18n::tr!("ui-settings-search-padded"))
        });
        if picker.kind == SettingsPickerKind::Timezone && area.width >= 70 {
            list.width /= 2;
        }
        let count = picker.options.len();
        let viewport = ListViewport::new(count, usize::from(list.height), picker.window_start);
        let scrollbar = (viewport.max_start() > 0 && !list.is_empty())
            .then(|| Rect::new(list.right() - 1, list.y, 1, list.height));
        let mut rows = list;
        rows.width = rows
            .width
            .saturating_sub(2 * u16::from(scrollbar.is_some()));
        let options = viewport
            .range()
            .enumerate()
            .map(|(row, index)| {
                let option = &picker.options[index];
                SettingsPickerOptionLayout {
                    index,
                    area: Rect::new(rows.x, rows.y.saturating_add(row as u16), rows.width, 1),
                    source_index: option.source_index.unwrap_or(index),
                    enabled: option.enabled,
                }
            })
            .collect();
        Self {
            dialog,
            list,
            scrollbar,
            rows,
            options,
            search,
            edit,
            viewport,
            count,
            selected: picker.selected_index,
        }
    }

    pub fn selection_start(&self) -> usize {
        self.viewport.reveal(self.selected).start()
    }

    pub fn navigate(&self, key: &KeyInput) -> Option<(usize, usize)> {
        if !key.is_press_like() || key.has_non_shift_modifier() {
            return None;
        }
        let movement = match key.key {
            Key::BackTab => ListNavigation::Previous,
            Key::Tab if key.modifiers.shift => ListNavigation::Previous,
            Key::Tab => ListNavigation::Next,
            _ => ListNavigation::from_key(key)?,
        };
        let index = movement.index(self.selected, self.count, usize::from(self.list.height));
        Some((index, self.viewport.reveal(index).start()))
    }

    pub fn option_at(&self, point: (u16, u16)) -> Option<&SettingsPickerOptionLayout> {
        self.options
            .iter()
            .find(|option| contains(option.area, point))
    }

    pub fn button_at(&self, point: (u16, u16)) -> Option<ButtonRegion> {
        let option = self.option_at(point)?;
        Some(ButtonRegion {
            id: option_id(option.source_index).into(),
            area: option.area,
            disabled: !option.enabled,
        })
    }
}

fn option_id(index: usize) -> String {
    format!("settings.picker.{index}")
}

pub(super) fn render_picker(
    frame: &mut Frame<'_>,
    layout: &SettingsPickerLayout,
    picker: &SettingsPickerViewModel,
    context: &RenderContext,
) {
    let theme = &DialogLayout::body_theme(context);
    layout.dialog.render_frame(frame, &picker.title, context);
    if let Some(query_area) = layout.search {
        picker
            .editing
            .input("settings.picker-search", &picker.query)
            .with_cursor_symbol("_")
            .render_borderless_frame_with_prefix(
                frame,
                query_area,
                theme,
                &i18n::tr!("ui-settings-search-padded"),
            );
    }
    let rows = layout.rows;
    let start = layout.viewport.start();
    let label_width = usize::from(rows.width.saturating_sub(2));
    let items = picker
        .options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            let detail = if option.detail.is_empty() {
                String::new()
            } else {
                format!("  {}", option.detail)
            };
            ComponentListItem::new(
                option_id(option.source_index.unwrap_or(index)),
                truncate(&format!("{}{detail}", option.label), label_width),
            )
            .disabled(!option.enabled)
            .tone(if option.enabled {
                ComponentTone::Default
            } else {
                ComponentTone::Muted
            })
        })
        .collect::<Vec<_>>();
    let mut component_list = ComponentList::new("settings.picker", items)
        .with_background(context.theme.surface)
        .with_viewport_start(start);
    component_list.set_focused(true);
    component_list.set_selected(Some(picker.selected_index));
    component_list.render_borderless_frame(frame, rows, theme);
    if picker.options.is_empty() {
        frame.render_widget(
            Paragraph::new(i18n::tr!("management-empty")).style(theme.muted_style()),
            rows,
        );
    }
    if let Some(track) = layout.scrollbar {
        Scrollbar::new(picker.options.len(), usize::from(rows.height), start)
            .render_frame(frame, track, context);
    }

    let list = layout.list;
    if list.width < layout.dialog.body.width {
        let map = Rect::new(
            list.right() + 2,
            list.y,
            layout.dialog.body.right().saturating_sub(list.right() + 2),
            list.height,
        );
        if let Some(option) = picker.options.get(picker.selected_index) {
            let mut widget = TimezoneMapWidget::themed(&[], theme)
                .selected_timezone_id(option.timezone_id.as_deref());
            if let (Some(longitude), Some(latitude)) = (option.longitude, option.latitude) {
                widget = widget.city(longitude, latitude);
            }
            frame.render_widget(widget, map);
        }
    }
}

fn settings_picker_dialog(area: Rect, picker: &SettingsPickerViewModel) -> Rect {
    // A timezone map needs its canvas; other pickers grow with their visible rows.
    if picker.kind == SettingsPickerKind::Timezone {
        return centered(area, area.width.min(78), area.height.min(24));
    }
    let content = picker
        .options
        .iter()
        .map(|option| terminal_width(&format!("{}  {}", option.label, option.detail)) + 2)
        .max()
        .unwrap_or(0);
    let width = content
        .max(terminal_width(&picker.title))
        .max(
            terminal_width(&i18n::tr!("ui-settings-touch-apply"))
                + terminal_width(&i18n::tr!("ui-settings-touch-cancel"))
                + 4,
        )
        .saturating_add(6)
        .clamp(32, 78)
        .min(usize::from(area.width)) as u16;
    let height = picker
        .options
        .len()
        .max(1)
        .saturating_add(8 + usize::from(picker.searchable) * 2)
        .min(24)
        .min(usize::from(area.height)) as u16;
    centered(area, width, height)
}
