use super::layout::{LogsLayout, controls, logs_action_bar};
use super::{LogsCategory, LogsEventViewModel, LogsHitTarget, LogsViewModel, logs_layout};
use crate::components::{BusyIndicator, Button, DataTable, DialogLayout, Scrollbar, Surface};
use crate::screens::diagnostics::{diagnostics_status_tone, render_diagnostics_list_panels};
use crate::{
    DiagnosticsCheckViewModel, DiagnosticsContentLayout, DiagnosticsTab, DiagnosticsViewModel,
    RenderContext,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::Line,
    widgets::{Clear, Paragraph, Wrap},
};

pub fn logs_busy_visible(main: Rect, model: &LogsViewModel) -> bool {
    model.loading && logs_busy_visible_with_layout(main, model, &logs_layout(main, model))
}

pub fn logs_busy_visible_with_layout(
    _main: Rect,
    model: &LogsViewModel,
    layout: &LogsLayout,
) -> bool {
    if !model.loading || model.more_selected.is_some() || model.filter_form.is_some() {
        return false;
    }
    !layout.filter_summary.is_empty()
        || (unavailable_reason(model).is_none()
            && model.events.is_empty()
            && !layout.content.list_rows_area.is_empty())
}

pub(super) fn unavailable_reason(model: &LogsViewModel) -> Option<String> {
    if model.category == LogsCategory::Linux {
        if !model.linux_available && !model.selected_file {
            return Some(i18n::tr!(
                "ui-logs-linux-log-is-unavailable-on-windows-and-macos-ux-log-remains-available"
            ));
        }
        if !model.can_view_system {
            return Some(i18n::tr!(
                "ui-logs-linux-log-requires-administrator-access-and-operating-system-log-permissions"
            ));
        }
    } else if !model.diagnostics.can_view_details {
        return Some(i18n::tr!(
            "ui-logs-sign-in-to-view-your-ux-log-guest-access-is-disabled"
        ));
    }
    None
}

pub fn logs_control_enabled(model: &LogsViewModel, target: LogsHitTarget) -> bool {
    if target == LogsHitTarget::CloseMore {
        return true;
    }
    if !model.diagnostics.can_view_details {
        return false;
    }
    if matches!(
        target,
        LogsHitTarget::Follow
            | LogsHitTarget::More
            | LogsHitTarget::Expert
            | LogsHitTarget::Filters
            | LogsHitTarget::FormApply
            | LogsHitTarget::FormCancel
            | LogsHitTarget::FormField(_)
    ) {
        return true;
    }
    if unavailable_reason(model).is_some() || model.loading {
        return false;
    }
    match target {
        LogsHitTarget::Open => !model.events.is_empty(),
        LogsHitTarget::OpenFolder => model.category == LogsCategory::Ux && model.can_view_system,
        LogsHitTarget::RelatedIncident => {
            model.category == LogsCategory::Ux
                && model.can_view_system
                && model
                    .events
                    .get(model.selected_event)
                    .is_some_and(|event| event.incident_id.is_some())
        }
        LogsHitTarget::RelatedEvents => {
            model.category == LogsCategory::Ux
                && model
                    .events
                    .get(model.selected_event)
                    .is_some_and(|event| event.incident_id.is_some())
        }
        _ => true,
    }
}

pub fn logs_control_id(model: &LogsViewModel, target: LogsHitTarget) -> String {
    let selection = model
        .events
        .get(model.selected_event)
        .map(|event| event.id.as_str());
    format!("logs.{target:?}.{:?}.{selection:?}", model.category)
}

pub fn logs_detail_text(model: &LogsViewModel) -> String {
    if let Some(reason) = unavailable_reason(model) {
        return reason;
    }
    model
        .events
        .get(model.selected_event)
        .map(|event| {
            format!(
                "{}\n{}\n{}",
                event.module,
                event.summary,
                logs_event_detail(event)
            )
        })
        .unwrap_or_default()
}

impl super::LogsEventFields<'_> {
    pub fn render(self) -> String {
        let path = |path: &std::path::Path| path.display().to_string();
        i18n::tr!(
            "ui-logs-event-fields",
            run = self.run_id.unwrap_or("—"),
            operation_id = i18n::msg!(
                "ui-logs-operation-id",
                id = self.operation_id.unwrap_or("—")
            ),
            task = self.task_id.unwrap_or("—"),
            phase = self.phase,
            code = self.error_code.unwrap_or("—"),
            os_code = self
                .os_error_code
                .map_or_else(|| "—".to_string(), |code| code.to_string()),
            reasons = self.error_chain.join(" → "),
            source = self.source_path.map(path).unwrap_or_default(),
            target = self.target_path.map(path).unwrap_or_default(),
            count = self.repeat_count,
            retries = self.retry_count,
            note = self
                .timestamp_note
                .map(|note| i18n::tr!("ui-logs-time-note", note = note))
                .unwrap_or_default()
        )
    }
}

fn logs_event_detail(event: &LogsEventViewModel) -> String {
    i18n::tr!(
        "ui-logs-event-detail",
        time = event.timestamp.clone(),
        level = event.level.clone(),
        event = event.id.clone(),
        operation = event.operation.clone(),
        detail = event.detail.clone(),
        incident = event
            .incident_id
            .as_ref()
            .map(|id| i18n::tr!("ui-logs-incident-link", id = id.as_str()))
            .unwrap_or_default()
    )
}

fn logs_table_columns() -> [String; LogsViewModel::TABLE_COLUMNS] {
    [
        i18n::tr!("table-column-time"),
        i18n::tr!("table-column-level"),
        i18n::tr!("table-column-module"),
        i18n::tr!("table-column-operation"),
        i18n::tr!("table-column-message"),
    ]
}

impl LogsViewModel {
    pub fn sort_rows(&self) -> Vec<Vec<String>> {
        self.events
            .iter()
            .map(|event| row_with_level(event, event.level_order.to_string()))
            .collect()
    }
}

fn logs_table_row(event: &LogsEventViewModel) -> Vec<String> {
    row_with_level(event, format!("{} {}", event.status.marker(), event.level))
}

fn row_with_level(event: &LogsEventViewModel, level: String) -> Vec<String> {
    vec![
        event.time_label.clone(),
        level,
        event.module.clone(),
        event.operation.clone(),
        event.summary.clone(),
    ]
}

/// Adapts event data to the existing list/details presentation, without I/O or new widgets.
pub fn logs_content_model(model: &LogsViewModel) -> DiagnosticsViewModel {
    let mut content = model.diagnostics.clone();
    content.sort = model.sort;
    content.repair_dialog = None;
    content.can_repair = false;
    content.table_columns = logs_table_columns().into();
    content.table_rows = model.events.iter().map(logs_table_row).collect();
    content.tab = DiagnosticsTab::Health;
    content.selected_check = model.selected_event;
    content.list_window_start = model.scroll_offset;
    content.checks = model
        .events
        .iter()
        .map(|event| DiagnosticsCheckViewModel {
            id: event.id.clone(),
            label: format!("{} {}", event.time_label, event.operation),
            category: event.module.clone(),
            status: event.status,
            summary: event.summary.clone(),
            detail: logs_event_detail(event),
            remediation: String::new(),
            repairable: false,
        })
        .collect();
    if unavailable_reason(model).is_some() {
        content.checks.clear();
        content.logs.clear();
        content.incidents.clear();
    }
    content
}

pub fn render_logs_content(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &LogsViewModel,
    context: &RenderContext,
) {
    render_logs_content_with_layout(frame, main, model, context, &logs_layout(main, model));
}

pub fn render_logs_content_with_layout(
    frame: &mut Frame<'_>,
    _main: Rect,
    model: &LogsViewModel,
    context: &RenderContext,
    layout: &LogsLayout,
) {
    let mut background_context = context.clone();
    if model.more_selected.is_some() || model.filter_form.is_some() {
        background_context.buttons = None;
    }
    let theme = background_context.compatibility_theme();

    let mut surface = Surface::new().background(context.theme.canvas);
    if model.show_title {
        surface = surface.titled(i18n::tr!("ui-logs-logs"));
    }
    surface.render_frame(frame, layout.panel, context);
    for tab in &layout.category_tabs {
        let label = if tab.category == LogsCategory::Ux {
            i18n::tr!("ui-logs-ux-log")
        } else {
            i18n::tr!("ui-logs-linux-log")
        };
        let button = Button::new(format!("logs.category.{:?}", tab.category), label)
            .with_current(tab.category == model.category);
        button.render_inline_frame(frame, tab.area, &theme);
    }
    let unavailable = unavailable_reason(model);
    for control in layout.controls.iter().filter(|control| {
        matches!(
            control.target,
            LogsHitTarget::Refresh | LogsHitTarget::FilterLevel
        )
    }) {
        let label = controls(model)
            .into_iter()
            .find(|(target, _)| *target == control.target)
            .unwrap()
            .1;
        let mut button = Button::new(logs_control_id(model, control.target), label);
        button.set_disabled(!logs_control_enabled(model, control.target));
        button.render_inline_frame(frame, control.area, &theme);
    }
    logs_action_bar(model).render_layout(frame, &layout.action_bar, &background_context);
    frame.render_widget(
        Paragraph::new(if model.loading {
            BusyIndicator::from_motion(context.motion).label(
                &i18n::tr!("ui-logs-loading-logs"),
                layout.filter_summary.width,
                context,
            )
        } else {
            Line::styled(model.filter_summary.clone(), theme.muted_style())
        }),
        layout.filter_summary,
    );
    if let Some(reason) = unavailable {
        frame.render_widget(
            Paragraph::new(reason)
                .style(theme.muted_style())
                .wrap(Wrap { trim: true }),
            Rect::new(
                layout.content.list_panel.x,
                layout.content.list_panel.y,
                layout
                    .content
                    .detail_panel
                    .right()
                    .saturating_sub(layout.content.list_panel.x),
                layout.content.list_panel.height,
            ),
        );
    } else {
        render_logs_event_table(frame, &layout.content, model, &background_context);
        frame.render_widget(Clear, layout.detail_text);
        Surface::new()
            .raised(true)
            .render_frame(frame, layout.detail_text, context);
        frame.render_widget(
            Paragraph::new(
                layout
                    .detail_lines
                    .iter()
                    .map(|line| Line::from(line.as_str()))
                    .collect::<Vec<_>>(),
            )
            .style(theme.body_style().bg(context.theme.raised)),
            layout.detail_text,
        );
        if let Some(bar) = layout.detail_scrollbar {
            bar.render(frame, context);
        }
    }
}

fn render_logs_event_table(
    frame: &mut Frame<'_>,
    layout: &DiagnosticsContentLayout,
    model: &LogsViewModel,
    context: &RenderContext,
) {
    let title = if model.category == LogsCategory::Linux {
        i18n::tr!("ui-logs-linux-events")
    } else {
        i18n::tr!("ui-logs-ux-log")
    };
    let columns = logs_table_columns();
    render_diagnostics_list_panels(frame, layout, &columns, model.sort, context, &title);
    if model.events.is_empty() {
        let message = if model.loading {
            format!(
                "{} {}",
                BusyIndicator::from_motion(context.motion).symbol(),
                i18n::tr!("ui-logs-loading-events")
            )
        } else {
            i18n::tr!("ui-logs-no-events-match-the-current-query")
        };
        frame.render_widget(
            Paragraph::new(message)
                .style(Style::default().fg(context.theme.muted))
                .wrap(Wrap { trim: true }),
            layout.list_rows_area,
        );
        return;
    }

    let start = layout.visible_start;
    let events = &model.events[start..start + layout.rows.len()];
    let widths = crate::equal_table_widths(layout.list_rows_area.width, columns.len());
    let rows = events.iter().map(logs_table_row);
    let mut table = DataTable::new("diagnostics.rows", columns, rows)
        .with_column_widths(widths)
        .with_row_tones(
            events
                .iter()
                .map(|event| diagnostics_status_tone(event.status))
                .collect(),
        )
        .bordered(false)
        .show_header(false);
    table.row_ids = events.iter().map(|event| event.id.clone()).collect();
    table.selected = model.selected_event.checked_sub(start);
    table.state.focused = true;
    table.render_frame(frame, layout.list_rows_area, context);
    if let Some(scrollbar) = layout.list_scrollbar {
        Scrollbar::new(model.events.len(), layout.rows.len(), start).render_frame(
            frame,
            scrollbar.track,
            context,
        );
    }
}

pub fn render_logs_overlay(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &LogsViewModel,
    context: &RenderContext,
) {
    if model.more_selected.is_none() && model.filter_form.is_none() {
        return;
    }
    render_logs_overlay_with_layout(frame, main, model, context, &logs_layout(main, model));
}

pub fn render_logs_overlay_with_layout(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &LogsViewModel,
    context: &RenderContext,
    layout: &LogsLayout,
) {
    if let Some(selected) = model.more_selected {
        layout
            .menu_chrome
            .render_frame(frame, &i18n::tr!("ui-logs-more"), context);
        let footer = DialogLayout::footer_theme(context);
        let theme = DialogLayout::body_theme(context);
        let options = super::layout::logs_more_controls();
        for control in &layout.menu_controls {
            if let Some((index, (_, label))) = options
                .iter()
                .enumerate()
                .find(|(_, item)| item.0 == control.target)
            {
                let close = control.target == LogsHitTarget::CloseMore;
                let mut button = Button::new(logs_control_id(model, control.target), label.clone())
                    .with_label_alignment(if close {
                        ratatui::layout::HorizontalAlignment::Center
                    } else {
                        ratatui::layout::HorizontalAlignment::Left
                    })
                    .with_background(context.theme.surface)
                    .with_current(index == selected && !close);
                button.set_focused(index == selected);
                button.set_disabled(!logs_control_enabled(model, control.target));
                if close {
                    button.render_inline_frame(frame, control.area, &footer);
                } else {
                    button.render_borderless_frame(frame, control.area, &theme);
                }
            }
        }
        if let Some(bar) = layout.menu_scrollbar {
            bar.render(frame, context);
        }
    }
    if let (Some(form), Some(form_layout)) = (&model.filter_form, &layout.filter_form) {
        crate::render_management_overlay_with_layout(
            frame,
            main,
            &crate::ManagementViewModel {
                form: Some(form.clone()),
                ..Default::default()
            },
            context,
            form_layout,
        );
    }
}
