use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{
    ExplorerConflictChoice, ExplorerEntryViewModel, ExplorerFocus, ExplorerLayout,
    ExplorerOverlayControl, ExplorerOverlayLayout, ExplorerOverlayViewModel, ExplorerSaveFocus,
    ExplorerSearchViewModel, ExplorerSortColumn, ExplorerToolbarAction,
    ExplorerToolbarButtonViewModel, ExplorerViewModel, explorer_layout,
};
use crate::components::{
    Button, ButtonEmphasis, ComponentTone, DataTable, DialogLayout, List, ListItem, PageAction,
    PageActionBar, PageActionStatus, Scrollbar, SidebarWorkspaceLayout, Surface, TextInput,
    terminal_width,
};
use crate::screens::shell::fit_cell;
use crate::{RuntimeAsciiAssets, TundraTheme};

pub fn render_explorer_content(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ExplorerViewModel,
    context: &crate::RenderContext,
) {
    render_explorer_content_with_layout(frame, &explorer_layout(area, model), model, context);
}

pub fn render_explorer_content_with_layout(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    context: &crate::RenderContext,
) {
    let mut content_context = context.clone();
    if model.overlay.is_some() {
        content_context.buttons = None;
    }
    let context = &content_context;
    let theme = &context.compatibility_theme();
    let mut surface = Surface::new().background(context.theme.canvas);
    if let Some(title_id) = layout.title_id {
        surface = surface.titled(i18n::tr!(title_id));
    }
    surface.render_frame(frame, layout.panel, context);

    Surface::new().render_frame(frame, layout.table, context);
    let Some(assets) = model.ascii_assets.as_ref() else {
        frame.render_widget(
            Paragraph::new(i18n::tr!(
                "ui-explorer-explorer-ascii-assets-are-unavailable"
            ))
            .style(theme.error_style())
            .alignment(HorizontalAlignment::Center),
            layout.table,
        );
        return;
    };

    Surface::new().render_frame(frame, layout.path_bar, context);
    render_explorer_toolbar(frame, layout, model, assets, theme);
    render_explorer_path_bar(frame, layout, model, &DialogLayout::body_theme(context));
    crate::components::fill_button_gaps(
        frame.buffer_mut(),
        layout
            .toolbar_buttons
            .iter()
            .filter(|button| ExplorerToolbarAction::PATH_ACTIONS.contains(&button.action))
            .map(|button| button.area)
            .chain(layout.breadcrumbs.first().map(|crumb| crumb.area)),
    );
    render_explorer_sidebar(frame, layout, model, assets, context, theme);
    render_explorer_table(frame, layout, model, assets, context);
    render_explorer_footer(frame, layout, model, assets, context);
    if let Some(picker) = &model.save_picker {
        Surface::new().raised(true).render_frame(
            frame,
            layout.save_name_label.union(layout.save_cancel),
            context,
        );
        let focused = model.focus == ExplorerFocus::SavePicker(ExplorerSaveFocus::Filename);
        frame.render_widget(
            Paragraph::new(i18n::tr!("ui-explorer-save-filename")).style(if focused {
                theme.title_style().fg(theme.accent_color)
            } else {
                theme.body_style()
            }),
            layout.save_name_label,
        );
        let mut input = picker.input.clone();
        input.set_focused(focused);
        input.render_borderless_frame_with_prefix(
            frame,
            layout.save_name,
            &DialogLayout::body_theme(context),
            "",
        );
        for (area, id, label, focus) in [
            (
                layout.save_button,
                "explorer.save",
                i18n::tr!("ui-explorer-save-confirm"),
                ExplorerSaveFocus::Save,
            ),
            (
                layout.save_cancel,
                "explorer.save.cancel",
                i18n::tr!("ui-explorer-save-cancel"),
                ExplorerSaveFocus::Cancel,
            ),
        ] {
            let mut button = Button::new(id, label);
            if focus == ExplorerSaveFocus::Save {
                button = button.with_emphasis(ButtonEmphasis::Primary);
            }
            button.set_focused(model.focus == ExplorerFocus::SavePicker(focus));
            button.render_inline_frame(frame, area, theme);
        }
        crate::components::fill_button_gaps(
            frame.buffer_mut(),
            [layout.save_button, layout.save_cancel],
        );
    }
}

fn render_explorer_toolbar(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
    theme: &TundraTheme,
) {
    for button_layout in &layout.toolbar_buttons {
        let Some(button) = model
            .toolbar
            .buttons
            .iter()
            .find(|button| button.action == button_layout.action)
        else {
            continue;
        };
        let text = if ExplorerToolbarAction::PATH_ACTIONS.contains(&button.action) {
            explorer_icon_line(assets, &button.icon_key)
        } else if button.action == ExplorerToolbarAction::Subfolders {
            format!(
                "[{}] {}",
                if button.active { 'x' } else { ' ' },
                button.label
            )
        } else {
            explorer_action_label(button, assets)
        };
        let mut action = Button::new(format!("explorer.toolbar.{:?}", button.action), text)
            .with_capture_name(&button.label)
            .with_latched(button.active);
        action.set_focused(model.focus == ExplorerFocus::Toolbar(button.action) && button.enabled);
        action.set_disabled(!button.enabled);
        action.render_inline_frame(frame, button_layout.area, theme);
    }
}

fn render_explorer_path_bar(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    theme: &TundraTheme,
) {
    render_explorer_button(
        frame,
        layout.address_button,
        Button::new(
            "explorer.address.edit",
            fit_cell(
                &i18n::tr!("ui-explorer-edit-button"),
                usize::from(layout.address_button.width),
            ),
        ),
        model.focus == ExplorerFocus::Address && !model.address_editing,
        true,
        theme,
    );
    if model.address_editing {
        let mut input = TextInput::new("explorer.address.input")
            .with_capture_name(i18n::tr!("ui-explorer-edit-button"))
            .with_cursor_symbol("_")
            .with_horizontal_scroll(true);
        input.set_value(&model.address_value);
        if let Some(cursor) = model.address_cursor {
            input.set_cursor(cursor);
        }
        input.set_selection_anchor(model.address_selection_anchor);
        input.set_focused(true);
        input.render_borderless_frame_with_prefix(frame, layout.address_input, theme, "");
    } else if model.breadcrumbs.is_empty() {
        frame.render_widget(
            Paragraph::new(model.address_value.as_str()),
            layout.address_input,
        );
    }
    for crumb_layout in &layout.breadcrumbs {
        let Some(crumb) = model.breadcrumbs.get(crumb_layout.index) else {
            continue;
        };
        let suffix = if crumb_layout.index + 1 < model.breadcrumbs.len() {
            " > "
        } else {
            ""
        };
        let mut button = Button::new(
            format!("explorer.breadcrumb.{}", crumb.id),
            fit_cell(
                &format!("{}{suffix}", crumb.label),
                usize::from(crumb_layout.area.width),
            ),
        )
        .with_current(crumb.drop_target);
        button.set_focused(model.focus == ExplorerFocus::Breadcrumb(crumb_layout.index));
        button.set_disabled(!crumb.enabled);
        button.render_inline_frame(frame, crumb_layout.area, theme);
    }

    render_explorer_search(frame, layout.search, model.search.as_ref(), theme);
}

fn render_explorer_sidebar(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
    context: &crate::RenderContext,
    theme: &TundraTheme,
) {
    if let Some(sidebar) = layout.sidebar {
        Surface::new()
            .raised(true)
            .render_frame(frame, sidebar, context);
    }
    if let Some(track) = layout.quick_location_scrollbar {
        Scrollbar::new(
            model.quick_locations.len(),
            layout.quick_location_visible_capacity,
            layout.quick_location_visible_start,
        )
        .render_frame(frame, track, context);
    }
    if let Some(header) = layout.sidebar_header {
        frame.render_widget(
            Paragraph::new(format!("  {}", i18n::tr!("ui-explorer-quick-access")))
                .alignment(HorizontalAlignment::Left)
                .style(theme.title_style().bg(context.theme.raised)),
            header,
        );
    }
    for location_layout in &layout.quick_locations {
        let Some(location) = model.quick_locations.get(location_layout.index) else {
            continue;
        };
        let icon = explorer_icon_line(assets, &location.icon_key);
        let label = format!("{icon} {}", location.label);
        let region = location_layout.button_region(location.enabled);
        let mut button = Button::new(region.id, label);
        button.set_focused(
            model.focus == ExplorerFocus::Sidebar
                && model.quick_location_focus == Some(location_layout.index),
        );
        button.set_disabled(region.disabled);
        SidebarWorkspaceLayout::render_navigation_button(
            frame,
            &button,
            region.area,
            location.current || location.drop_target,
            context,
        );
    }
}

fn explorer_table_header(
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
) -> Vec<String> {
    let last_column = layout.columns.last().map(|column| column.column);
    let cells = layout.columns.iter().map(|column| {
        let mut label = column.column.label().to_string();
        if model.sort_column == column.column {
            label.push(' ');
            label.push_str(&explorer_icon_line(
                assets,
                super::explorer_sort_direction_icon_key(model.sort_direction),
            ));
        }
        explorer_table_cell(
            &label,
            column.area.width,
            Some(column.column) != last_column,
        )
    });
    cells.collect()
}

fn explorer_table_row(
    row: &super::ExplorerRowLayout,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
) -> Option<(Vec<String>, ComponentTone)> {
    let entry = model.entry(row.index)?;
    let presentation = model.entry_presentation(row.index);
    let icon_key = presentation
        .map(|presentation| presentation.icon_key.as_str())
        .unwrap_or_else(|| legacy_explorer_icon_key(entry));
    let icon = explorer_icon_line(assets, icon_key);
    let selected = presentation
        .map(|presentation| presentation.selected)
        .unwrap_or(entry.selected);
    let focused = presentation
        .map(|presentation| presentation.focused)
        .unwrap_or(model.selected_index == Some(row.index));
    let cut = presentation.is_some_and(|presentation| presentation.cut);
    let drop_target = presentation.is_some_and(|presentation| presentation.drop_target);
    let marker = if model.selection_mode {
        if selected { "[x] " } else { "[ ] " }
    } else if selected {
        "* "
    } else {
        "  "
    };
    let name = format!("{marker}{icon} {}", entry.name);
    let values = [
        (ExplorerSortColumn::Name, name),
        (ExplorerSortColumn::Type, entry.kind.clone()),
        (
            ExplorerSortColumn::Size,
            entry.size.clone().unwrap_or_else(|| "--".to_string()),
        ),
        (
            ExplorerSortColumn::Modified,
            entry.modified.clone().unwrap_or_else(|| "--".to_string()),
        ),
    ];
    let tone = if cut {
        ComponentTone::Muted
    } else if selected || focused || drop_target {
        ComponentTone::Accent
    } else {
        ComponentTone::Default
    };
    let cells = layout
        .columns
        .iter()
        .enumerate()
        .map(|(column_index, column)| {
            let value = values
                .iter()
                .find_map(|(candidate, value)| (*candidate == column.column).then_some(value))
                .map(String::as_str)
                .unwrap_or("");
            explorer_table_cell(
                value,
                column.area.width,
                column_index + 1 < layout.columns.len(),
            )
        });
    Some((cells.collect(), tone))
}

fn render_explorer_table(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
    context: &crate::RenderContext,
) {
    if let (Some(first), Some(last)) = (layout.columns.first(), layout.columns.last()) {
        let widths = layout
            .columns
            .iter()
            .map(|column| column.area.width)
            .collect();
        let row_data = layout
            .rows
            .iter()
            .filter_map(|row| explorer_table_row(row, layout, model, assets))
            .collect::<Vec<_>>();
        let rows = row_data
            .iter()
            .map(|(row, _)| row.clone())
            .collect::<Vec<_>>();
        let tones = row_data.iter().map(|(_, tone)| *tone).collect();
        let mut table = DataTable::new(
            "explorer.table",
            explorer_table_header(layout, model, assets),
            rows,
        )
        .bordered(false)
        .with_column_widths(widths)
        .with_row_tones(tones)
        .with_selected_rows(
            layout
                .rows
                .iter()
                .enumerate()
                .filter_map(|(visible, row)| {
                    let selected = model
                        .entry_presentation(row.index)
                        .map(|entry| entry.selected)
                        .unwrap_or_else(|| {
                            model.entry(row.index).is_some_and(|entry| entry.selected)
                        });
                    selected.then_some(visible)
                })
                .collect(),
        );
        // File selection persists in mouse mode and can contain several rows;
        // the keyboard cursor alone must not paint an unselected file as selected.
        table.selected = None;
        if model.focus == ExplorerFocus::Files {
            table.capture_focused_row = layout.rows.iter().position(|row| {
                model
                    .entry_presentation(row.index)
                    .map_or(model.selected_index == Some(row.index), |entry| {
                        entry.focused
                    })
            });
        }
        table.row_ids = layout
            .rows
            .iter()
            .map(|row| {
                model
                    .entry_presentation(row.index)
                    .map_or_else(|| format!("{}", row.index), |entry| entry.id.clone())
            })
            .collect();
        table.render_frame(
            frame,
            Rect::new(
                first.area.x,
                layout.table_header.y,
                last.area.right().saturating_sub(first.area.x),
                layout
                    .table_header
                    .height
                    .saturating_add(layout.table_body.height),
            ),
            context,
        );
    }

    if model.entry_count() == 0 && layout.table_body.height > 0 {
        let label = if model.is_trash {
            i18n::tr!("ui-explorer-trash-is-empty")
        } else {
            i18n::tr!("ui-explorer-empty-directory")
        };
        let focused = model.focus == ExplorerFocus::Files;
        let theme = context.compatibility_theme();
        crate::automation::control(
            "explorer.table.empty",
            "status",
            &label,
            layout.table_body,
            crate::components::ComponentState {
                focused,
                ..Default::default()
            },
            &[],
        );
        frame.render_widget(
            Paragraph::new(label)
                .style(if focused && theme.keyboard_focus_visible() {
                    theme.title_style().fg(theme.accent_color)
                } else {
                    theme.muted_style()
                })
                .alignment(HorizontalAlignment::Center),
            layout.table_body,
        );
    }

    if let Some(scrollbar) = layout.scrollbar {
        Scrollbar::new(
            model.entry_count(),
            layout.visible_capacity,
            layout.visible_start,
        )
        .render_frame(frame, scrollbar.track, context);
    }
}

pub(super) fn explorer_action_bar(model: &ExplorerViewModel) -> PageActionBar {
    let has_focused_entry = model
        .selected_index
        .is_some_and(|index| index < model.entry_count());
    let actions: Vec<_> = super::layout::explorer_page_action_buttons(model)
        .into_iter()
        .map(|button| {
            let action = button.action;
            let label = model.ascii_assets.as_ref().map_or_else(
                || button.label.clone(),
                |assets| explorer_action_label(&button, assets),
            );
            let page = PageAction::new(format!("toolbar.{action:?}"), label)
                .disabled(!button.enabled)
                .latched(button.active);
            if action.role() == tundra_sdk::Role::Danger {
                page.danger()
            } else if (action == super::ExplorerToolbarAction::Open && has_focused_entry)
                || (action == super::ExplorerToolbarAction::New && !has_focused_entry)
                || action == super::ExplorerToolbarAction::Restore
            {
                page.primary()
            } else {
                page
            }
        })
        .collect();
    let mut status = Vec::new();
    if let Some(text) = &model.search_status {
        status.push(PageActionStatus {
            text: text.clone(),
            tone: ComponentTone::Muted,
        });
    }
    if let Some(operation) = &model.operation {
        let text = operation.percent().map_or_else(
            || {
                i18n::tr!(
                    "ui-explorer-operation-items",
                    operation = operation.label.clone(),
                    count = operation.completed_items.clone()
                )
            },
            |percent| format!("{}: {percent}%", operation.label),
        );
        status.push(PageActionStatus {
            text,
            tone: ComponentTone::Accent,
        });
    }
    let count = model.effective_selected_count();
    if model.selection_mode || count > 1 {
        status.push(PageActionStatus {
            text: i18n::tr!("selection-count", count = count),
            tone: ComponentTone::Muted,
        });
    }
    let selected = match model.focus {
        ExplorerFocus::Toolbar(action) => {
            let id = format!("toolbar.{action:?}");
            actions
                .iter()
                .find(|button| button.enabled && button.id.as_str() == id)
                .map(|button| button.id.clone())
        }
        _ => None,
    };
    PageActionBar::new("explorer")
        .with_status(status)
        .with_actions(actions)
        .with_selected(selected)
}

fn explorer_action_label(
    button: &ExplorerToolbarButtonViewModel,
    assets: &RuntimeAsciiAssets,
) -> String {
    format!(
        "{} {}",
        explorer_icon_line(assets, &button.icon_key),
        button.label
    )
}

fn render_explorer_footer(
    frame: &mut Frame<'_>,
    layout: &ExplorerLayout,
    model: &ExplorerViewModel,
    assets: &RuntimeAsciiAssets,
    context: &crate::RenderContext,
) {
    explorer_action_bar(model).render_layout(frame, &layout.action_bar, context);
    if let (Some(cancel), Some(operation)) = (layout.cancel_operation, model.operation.as_ref()) {
        let icon = explorer_icon_line(assets, "cancel");
        render_explorer_button(
            frame,
            cancel,
            Button::new(
                "explorer.operation.cancel",
                fit_cell(
                    &format!("{icon} {}", operation.cancel_label),
                    usize::from(cancel.width),
                ),
            ),
            model.focus == ExplorerFocus::CancelOperation,
            true,
            &context.compatibility_theme(),
        );
    }
}

pub fn render_explorer_overlay(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ExplorerViewModel,
    context: &crate::RenderContext,
    theme: &TundraTheme,
) {
    if model.overlay.is_some() {
        render_explorer_overlay_with_layout(
            frame,
            area,
            model,
            context,
            theme,
            &explorer_layout(area, model),
        );
    }
}

pub fn render_explorer_overlay_with_layout(
    frame: &mut Frame<'_>,
    _area: Rect,
    model: &ExplorerViewModel,
    context: &crate::RenderContext,
    _theme: &TundraTheme,
    layout: &ExplorerLayout,
) {
    let (Some(overlay), Some(overlay_layout)) = (&model.overlay, &layout.overlay) else {
        return;
    };
    if let Some(form_layout) = overlay_layout.form.as_deref() {
        match overlay {
            ExplorerOverlayViewModel::Archive(form) => form.render_in(frame, form_layout, context),
            ExplorerOverlayViewModel::Name(dialog) => dialog
                .form(model.overlay_selection)
                .render_in(frame, form_layout, context),
            _ => {}
        }
        return;
    }
    let mut overlay_context = context.clone();
    if matches!(overlay, ExplorerOverlayViewModel::ContextMenu(_)) {
        overlay_context.theme.surface = context.theme.control_background();
    }
    let context = &overlay_context;
    let title = match overlay {
        ExplorerOverlayViewModel::ContextMenu(menu) => menu.title.clone(),
        ExplorerOverlayViewModel::Name(_) | ExplorerOverlayViewModel::Archive(_) => return,
        ExplorerOverlayViewModel::Options(options) => options.title.clone(),
        ExplorerOverlayViewModel::Conflict(conflict) => conflict.title.clone(),
        ExplorerOverlayViewModel::Properties(properties) => properties.title.clone(),
    };
    overlay_layout.chrome.render_frame(frame, &title, context);
    let body_theme = &DialogLayout::body_theme(context);
    let footer_theme = &DialogLayout::footer_theme(context);

    match overlay {
        ExplorerOverlayViewModel::ContextMenu(menu) => {
            let rows = overlay_layout
                .controls
                .iter()
                .filter_map(|control| {
                    let ExplorerOverlayControl::ContextItem(index) = control.control else {
                        return None;
                    };
                    menu.items.get(index).map(|item| (control, index, item))
                })
                .collect::<Vec<_>>();
            if let (Some((first, _, _)), Some((last, _, _))) = (rows.first(), rows.last()) {
                let items = rows
                    .iter()
                    .map(|(control, index, item)| {
                        let shortcut = item
                            .shortcut
                            .as_ref()
                            .map(|shortcut| format!("  {shortcut}"))
                            .unwrap_or_default();
                        let text = fit_cell(
                            &item.label,
                            usize::from(control.area.width.saturating_sub(2)),
                        );
                        let tone = if !item.enabled {
                            ComponentTone::Muted
                        } else if item.dangerous {
                            ComponentTone::Danger
                        } else {
                            ComponentTone::Default
                        };
                        ListItem::new(format!("explorer.context.{index}"), text)
                            .with_description(shortcut.trim())
                            .disabled(!item.enabled)
                            .tone(tone)
                    })
                    .collect();
                let mut list = List::new("explorer.context", items);
                let selected = rows
                    .iter()
                    .position(|(_, index, _)| menu.selected_index == Some(*index));
                list.set_selected(selected);
                list.set_focused(true);
                list.render_borderless_with_context(
                    Rect::new(
                        first.area.x,
                        first.area.y,
                        first.area.width,
                        last.area.bottom().saturating_sub(first.area.y),
                    ),
                    frame.buffer_mut(),
                    context,
                );
            }
        }
        ExplorerOverlayViewModel::Name(_) | ExplorerOverlayViewModel::Archive(_) => unreachable!(),
        ExplorerOverlayViewModel::Options(options) => {
            for control in &overlay_layout.controls {
                match control.control {
                    ExplorerOverlayControl::Option(index) => {
                        let Some(option) = options.options.get(index) else {
                            continue;
                        };
                        let text = fit_cell(
                            &format!(
                                "{}{}: {}",
                                if option.modified { "* " } else { "" },
                                option.label,
                                option.value
                            ),
                            usize::from(control.area.width),
                        );
                        let mut button =
                            Button::new(format!("explorer.options.{}", option.id), text);
                        button.set_focused(option.focused);
                        button.state.selected = option.focused;
                        button.set_disabled(!control.enabled);
                        button.render_inline_frame(frame, control.area, body_theme);
                    }
                    ExplorerOverlayControl::OptionsClose => render_explorer_button(
                        frame,
                        control.area,
                        Button::new(
                            "explorer.options.close",
                            format!("Esc {}", options.close_label),
                        )
                        .with_emphasis(ButtonEmphasis::Close),
                        model.overlay_selection == options.options.len(),
                        control.enabled,
                        footer_theme,
                    ),
                    _ => {}
                }
            }
        }
        ExplorerOverlayViewModel::Conflict(conflict) => {
            render_explorer_conflict_dialog(
                frame,
                overlay_layout,
                conflict,
                model.overlay_selection,
                body_theme,
                footer_theme,
            );
        }
        ExplorerOverlayViewModel::Properties(properties) => {
            for (index, property) in properties
                .properties
                .iter()
                .take(usize::from(overlay_layout.content.height))
                .enumerate()
            {
                let area = Rect::new(
                    overlay_layout.content.x,
                    overlay_layout
                        .content
                        .y
                        .saturating_add(u16::try_from(index).unwrap_or(u16::MAX)),
                    overlay_layout.content.width,
                    1,
                );
                frame.render_widget(
                    Paragraph::new(format!("{}: {}", property.label, property.value))
                        .alignment(HorizontalAlignment::Left),
                    area,
                );
            }
            for control in &overlay_layout.controls {
                let permissions = control.control == ExplorerOverlayControl::PropertiesPermissions;
                let button = if permissions {
                    Button::new(
                        "explorer.properties.permissions",
                        i18n::tr!("permissions-edit"),
                    )
                } else {
                    Button::new(
                        "explorer.properties.close",
                        format!("Esc {}", properties.close_label),
                    )
                    .with_emphasis(ButtonEmphasis::Close)
                };
                render_explorer_button(
                    frame,
                    control.area,
                    button,
                    model.overlay_selection == usize::from(!permissions),
                    control.enabled,
                    footer_theme,
                );
            }
        }
    }
}

fn render_explorer_conflict_dialog(
    frame: &mut Frame<'_>,
    layout: &ExplorerOverlayLayout,
    conflict: &crate::ExplorerConflictViewModel,
    selection: usize,
    body_theme: &TundraTheme,
    footer_theme: &TundraTheme,
) {
    let lines = vec![
        Line::from(i18n::tr!(
            "ui-explorer-conflict-source",
            source = conflict.source.clone()
        )),
        Line::from(i18n::tr!(
            "ui-explorer-conflict-destination",
            destination = conflict.destination.clone()
        )),
        Line::styled(
            i18n::tr!("ui-explorer-an-item-with-this-name-already-exists"),
            body_theme.muted_style(),
        ),
    ];
    frame.render_widget(
        Paragraph::new(lines).alignment(HorizontalAlignment::Left),
        layout.content,
    );
    for control in &layout.controls {
        match control.control {
            ExplorerOverlayControl::ConflictChoice(choice) => {
                let selected =
                    selection < conflict.choices.len() && conflict.selected_choice == choice;
                let mut button = Button::new(
                    format!("explorer.conflict.{choice:?}"),
                    super::layout::conflict_choice_label(choice),
                );
                if choice == ExplorerConflictChoice::Replace {
                    button = button.with_emphasis(ButtonEmphasis::Danger);
                }
                button.set_focused(selected);
                button.set_disabled(!control.enabled);
                button.render_inline_frame(frame, control.area, footer_theme);
            }
            ExplorerOverlayControl::ApplyToRemaining => {
                let label = fit_cell(
                    &format!(
                        "A {}",
                        i18n::tr!(
                            "ui-explorer-apply-remaining",
                            state = if conflict.apply_to_remaining {
                                i18n::tr!("ui-explorer-on")
                            } else {
                                i18n::tr!("ui-explorer-off")
                            }
                        )
                    ),
                    usize::from(control.area.width),
                );
                let mut button = Button::new("explorer.conflict.apply-to-remaining", label);
                button.set_focused(selection == conflict.choices.len());
                button.state.selected = selection == conflict.choices.len();
                button.set_disabled(!control.enabled);
                button.render_inline_frame(frame, control.area, footer_theme);
            }
            _ => {}
        }
    }
}

fn render_explorer_button(
    frame: &mut Frame<'_>,
    area: Rect,
    mut button: Button,
    emphasized: bool,
    enabled: bool,
    theme: &TundraTheme,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    button.set_disabled(!enabled);
    button.set_focused(emphasized);
    button.state.selected = emphasized;
    button.render_borderless_frame(frame, area, theme);
}

fn render_explorer_search(
    frame: &mut Frame<'_>,
    area: Rect,
    search: Option<&ExplorerSearchViewModel>,
    theme: &TundraTheme,
) {
    let mut input = TextInput::new("explorer.search.input")
        .with_capture_name(i18n::tr!("ui-explorer-search"))
        .with_horizontal_scroll(true)
        .with_cursor_symbol("_");
    if let Some(search) = search {
        input.set_value(&search.query);
        input.set_cursor(search.cursor);
        input.set_selection_anchor(search.selection_anchor);
        input.set_focused(search.active);
    }
    let prefix = i18n::tr!("ui-explorer-search-padded");
    input.render_borderless_frame_with_prefix(frame, area, theme, &prefix);

    let Some(search) = search.filter(|search| !search.query.is_empty()) else {
        return;
    };
    let Some(count) = search.match_count else {
        return;
    };
    let visible_input_width = terminal_width(&prefix)
        .saturating_add(terminal_width(&search.query))
        .saturating_add(usize::from(search.active));
    let visible_input_width = visible_input_width.min(usize::from(area.width));
    let suffix_x = area
        .x
        .saturating_add(u16::try_from(visible_input_width).unwrap_or(u16::MAX));
    let suffix_area = Rect::new(
        suffix_x,
        area.y,
        area.right().saturating_sub(suffix_x),
        area.height,
    );
    frame.render_widget(
        Paragraph::new(i18n::tr!("ui-explorer-filter-matches", count = count))
            .alignment(HorizontalAlignment::Left)
            .style(if search.active {
                theme.title_style()
            } else {
                theme.muted_style()
            }),
        suffix_area,
    );
}

fn explorer_icon_line(assets: &RuntimeAsciiAssets, key: &str) -> String {
    assets
        .explorer_icon(key)
        .unwrap_or_else(|error| panic!("required Explorer icon {key} is unavailable: {error}"))
        .lines()
        .first()
        .cloned()
        .expect("validated Explorer icon must contain one line")
}

fn explorer_table_cell(text: &str, width: u16, separator: bool) -> String {
    let separator_width = if separator { 3 } else { 0 };
    let content_width = usize::from(width.saturating_sub(separator_width));
    let mut cell = fit_cell(text, content_width);
    if separator && width >= 3 {
        cell.push_str(" | ");
    } else {
        cell = fit_cell(&cell, usize::from(width));
    }
    cell
}

fn legacy_explorer_icon_key(entry: &ExplorerEntryViewModel) -> &'static str {
    let kind = entry.kind.to_ascii_lowercase();
    if kind.contains("directory") || kind.contains("folder") {
        return "folder";
    }
    if entry
        .attributes
        .iter()
        .any(|attribute| attribute.eq_ignore_ascii_case("link"))
    {
        return "link";
    }
    if kind.contains("executable") {
        return "executable";
    }
    let extension = entry
        .name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("txt" | "md" | "rst" | "log") => "text",
        Some(
            "rs" | "c" | "h" | "cpp" | "hpp" | "go" | "py" | "rb" | "js" | "ts" | "tsx" | "jsx"
            | "java" | "kt" | "swift" | "toml" | "yaml" | "yml" | "json" | "xml" | "html" | "css"
            | "sh" | "ps1",
        ) => "code",
        Some("pdf" | "doc" | "docx" | "odt" | "rtf") => "document",
        Some("png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico") => "image",
        Some("mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac") => "audio",
        Some("mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v") => "video",
        Some("zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz") => "archive",
        Some(
            "exe" | "com" | "scr" | "cpl" | "msi" | "msp" | "appx" | "bat" | "cmd" | "vbs" | "jar"
            | "app" | "pkg" | "run" | "appimage",
        ) => "executable",
        Some(_) => "file",
        None => "other",
    }
}

pub fn explorer_first_entry_content_line(model: &ExplorerViewModel, content_width: u16) -> usize {
    let width = usize::from(content_width.max(1));
    let mut line = 0usize;
    line += wrapped_line_count(
        &i18n::tr!("ui-explorer-path", path = model.current_path.clone()),
        width,
    );
    line += wrapped_line_count(
        &i18n::tr!(
            "ui-explorer-hidden-files",
            state = if model.show_hidden {
                i18n::tr!("ui-explorer-shown")
            } else {
                i18n::tr!("ui-explorer-hidden")
            }
        ),
        width,
    );
    if let Some(search) = &model.search {
        line += wrapped_line_count(&explorer_search_line(search), width);
    }
    line += 1;
    line += wrapped_line_count(&i18n::tr!("ui-explorer-entries"), width);
    line
}

fn wrapped_line_count(text: &str, width: usize) -> usize {
    terminal_width(text).max(1).div_ceil(width.max(1))
}

fn explorer_search_line(search: &ExplorerSearchViewModel) -> String {
    let query = if search.query.is_empty() {
        i18n::tr!("ui-explorer-empty")
    } else {
        search.query.clone()
    };
    i18n::tr!(
        "ui-explorer-search-query",
        query = query,
        suffix = explorer_search_suffix(search)
    )
}

fn explorer_search_suffix(search: &ExplorerSearchViewModel) -> String {
    let mode = if search.active {
        i18n::tr!("ui-explorer-active")
    } else {
        i18n::tr!("ui-explorer-inactive")
    };
    match search.match_count {
        Some(count) => i18n::tr!("ui-explorer-search-matches", count = count, mode = mode),
        None => format!(" ({mode})"),
    }
}
