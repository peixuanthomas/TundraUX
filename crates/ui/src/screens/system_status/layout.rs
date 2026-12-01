use super::model::*;
use crate::components::{Dialog, DialogAction, DialogLayout, ScrollbarOrientation};
use crate::screens::shell::{line_in_rect, rect_contains, usize_to_u16};
use crate::{
    DiagnosticsContentLayout, DiagnosticsHitTarget, DiagnosticsRepairDialogLayout,
    diagnostics_content_hit_test, diagnostics_content_layout, diagnostics_repair_dialog_hit_test,
    diagnostics_repair_dialog_layout,
};
use ratatui::layout::{Constraint, Flex, Layout, Rect};

pub(super) const PROCESS_COLUMN_WIDTHS: [Constraint; 4] = [
    Constraint::Length(6),
    Constraint::Length(7),
    Constraint::Length(10),
    Constraint::Fill(1),
];

pub const LOGICAL_ROW_HEIGHT: u16 = 2;
pub const LOGICAL_ROW_GAP: u16 = 1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemStatusWidgetLayout {
    pub kind: SystemStatusWidgetKind,
    pub size: SystemStatusWidgetSize,
    pub logical_column: u16,
    pub logical_row: u16,
    pub area: Rect,
    pub preview: bool,
    pub preview_valid: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemStatusRowLayout {
    pub index: usize,
    pub area: Rect,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemStatusHitTarget {
    Widget(SystemStatusWidgetKind),
    PickerItem(usize),
    SizePickerItem(usize),
    Row(usize),
    ProcessSort(SystemStatusProcessSortColumn),
    Diagnostics(DiagnosticsHitTarget),
    Refresh,
    Edit,
    Add,
    Size,
    Remove,
    Save,
    CancelEdit,
    OpenDiagnostics,
    DialogConfirm,
    DialogCancel,
    Scrollbar,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemStatusLayout {
    pub panel: Rect,
    pub header: Rect,
    pub content_panel: Rect,
    pub canvas: Rect,
    pub footer: Rect,
    pub action_bar: crate::components::PageActionBarLayout,
    pub cancel_button: Rect,
    pub diagnostics_button: Rect,
    pub profile: SystemStatusDashboardProfile,
    pub column_count: u16,
    pub column_stride: u16,
    pub widgets: Vec<SystemStatusWidgetLayout>,
    pub picker_items: Vec<SystemStatusRowLayout>,
    pub picker_viewport_start: usize,
    pub picker_max_start: usize,
    pub size_picker_items: Vec<SystemStatusRowLayout>,
    pub(super) picker_chrome: Option<DialogLayout>,
    pub(super) size_picker_chrome: Option<DialogLayout>,
    pub dialog_actions: Vec<SystemStatusRowLayout>,
    pub visible_row_start: u16,
    pub visible_row_end: u16,
    pub scrollbar: Option<Rect>,
    pub empty_canvas: bool,
    pub refresh_button: Rect,
    pub edit_button: Rect,
    pub add_button: Rect,
    pub size_button: Rect,
    pub remove_button: Rect,
    pub save_button: Rect,
    pub notice_area: Option<Rect>,
    pub detail_summary_area: Rect,
    pub detail_trend_area: Rect,
    pub rows_area: Rect,
    pub table_headers: Vec<(usize, Rect)>,
    pub process_sort_headers: Vec<(SystemStatusProcessSortColumn, Rect)>,
    pub rows: Vec<SystemStatusRowLayout>,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub diagnostics_content: Option<DiagnosticsContentLayout>,
    pub diagnostics_repair_dialog: Option<DiagnosticsRepairDialogLayout>,
}
pub(super) fn system_status_picker_area(
    panel: Rect,
    width: u16,
    height: u16,
    anchor: Option<(u16, u16)>,
) -> Rect {
    let width = panel.width.min(width);
    let height = panel.height.min(height);
    let (x, y) = anchor.map_or_else(
        || {
            (
                panel.x + panel.width.saturating_sub(width) / 2,
                panel.y + panel.height.saturating_sub(height) / 2,
            )
        },
        |(x, y)| {
            (
                x.clamp(panel.x, panel.right().saturating_sub(width)),
                y.clamp(panel.y, panel.bottom().saturating_sub(height)),
            )
        },
    );
    Rect::new(x, y, width, height)
}

pub fn system_status_layout(main: Rect, model: &SystemStatusViewModel) -> SystemStatusLayout {
    let panel = main;
    let inner = if model.show_title {
        crate::components::Surface::new().titled("").inner(panel)
    } else {
        panel
    };
    let header = line_in_rect(inner, inner.y);
    let footer_height = match model.route {
        SystemStatusRoute::Detail(detail) if detail.diagnostics_tab().is_some() => {
            let mut diagnostics = model.diagnostics.clone();
            diagnostics.tab = detail.diagnostics_tab().unwrap();
            crate::diagnostics_toolbar_height(inner.width, &diagnostics)
        }
        _ => system_status_action_bar(model).height(inner.width),
    }
    .min(inner.height.saturating_sub(2));
    let footer = Rect::new(
        inner.x,
        inner.bottom().saturating_sub(footer_height),
        inner.width,
        footer_height,
    );
    let content_panel = Rect::new(
        inner.x,
        header.bottom(),
        inner.width,
        footer.y.saturating_sub(header.bottom()),
    );
    let canvas = content_panel;
    let wide = content_panel.width.saturating_sub(14) / 8 >= 10;
    let profile = if wide {
        SystemStatusDashboardProfile::Wide
    } else {
        SystemStatusDashboardProfile::Narrow
    };
    let column_count: u16 = if wide { 8 } else { 4 };
    let action_bar = system_status_action_bar(model).layout(footer);
    let action_rect = |id: &str| {
        action_bar
            .actions
            .iter()
            .find(|action| action.id.as_str() == id)
            .map(|action| action.area)
            .unwrap_or_default()
    };
    let refresh_button = action_rect("refresh");
    let mut edit_button = action_rect("edit");
    let save_button = action_rect("save");
    let remove_button = action_rect("remove");
    let size_button = action_rect("size");
    let add_button = action_rect("add");
    let cancel_button = action_rect("cancel");
    let diagnostics_button = action_rect("diagnostics");
    let empty_canvas = canvas.height < 5;
    let visible_rows =
        canvas.height.saturating_add(LOGICAL_ROW_GAP) / (LOGICAL_ROW_HEIGHT + LOGICAL_ROW_GAP);
    let all = model.dashboard.widgets(profile);
    let max_row = all
        .iter()
        .map(|w| w.row.saturating_add(w.size.rows()))
        .max()
        .unwrap_or(0);
    let visible_row_start = model
        .dashboard
        .scroll_row
        .min(max_row.saturating_sub(visible_rows));
    let visible_row_end = visible_row_start.saturating_add(visible_rows);
    let dashboard_scrollbar = (max_row > visible_rows && canvas.width > 2 && !empty_canvas)
        .then(|| Rect::new(canvas.right().saturating_sub(1), canvas.y, 1, canvas.height));
    let grid_width = canvas
        .width
        .saturating_sub(if dashboard_scrollbar.is_some() { 2 } else { 0 });
    let gaps = column_count.saturating_sub(1).saturating_mul(2);
    let cell_w = grid_width.saturating_sub(gaps) / column_count;
    let column_stride = cell_w.saturating_add(2);
    let rect_for = |column: u16, row: u16, size: SystemStatusWidgetSize| {
        let stride = i32::from(LOGICAL_ROW_HEIGHT + LOGICAL_ROW_GAP);
        let full_y = i32::from(canvas.y) + (i32::from(row) - i32::from(visible_row_start)) * stride;
        let full_height = i32::from(
            size.rows()
                .saturating_mul(LOGICAL_ROW_HEIGHT)
                .saturating_add(
                    size.rows()
                        .saturating_sub(1)
                        .saturating_mul(LOGICAL_ROW_GAP),
                ),
        );
        let clipped_y = full_y.max(i32::from(canvas.y));
        let clipped_bottom = full_y
            .saturating_add(full_height)
            .min(i32::from(canvas.bottom()))
            .max(clipped_y);
        Rect::new(
            canvas
                .x
                .saturating_add(column.saturating_mul(column_stride)),
            u16::try_from(clipped_y).unwrap_or(canvas.y),
            size.cols()
                .saturating_mul(cell_w)
                .saturating_add(size.cols().saturating_sub(1).saturating_mul(2)),
            u16::try_from(clipped_bottom.saturating_sub(clipped_y)).unwrap_or(0),
        )
        .intersection(canvas)
    };
    let mut widgets = if empty_canvas {
        vec![]
    } else {
        all.iter()
            .filter(|w| {
                w.row < visible_row_end
                    && w.row.saturating_add(w.size.rows()) > visible_row_start
                    && w.column.saturating_add(w.size.cols()) <= column_count
            })
            .map(|w| SystemStatusWidgetLayout {
                kind: w.kind,
                size: w.size,
                logical_column: w.column,
                logical_row: w.row,
                area: rect_for(w.column, w.row, w.size),
                preview: false,
                preview_valid: true,
            })
            .collect()
    };
    if let Some(d) = model.dashboard.dragging.filter(|_| model.dashboard.editing) {
        if let Some(source) = all.iter().find(|w| w.kind == d.kind) {
            widgets.push(SystemStatusWidgetLayout {
                kind: d.kind,
                size: source.size,
                logical_column: d.column,
                logical_row: d.row,
                area: rect_for(d.column, d.row, source.size).intersection(canvas),
                preview: true,
                preview_valid: d.valid,
            });
        }
    }
    // Detail tables and diagnostics reuse the established inner content geometry.
    let detail = match model.route {
        SystemStatusRoute::Detail(d) => Some(d),
        _ => None,
    };
    if detail.is_some() {
        widgets.clear();
        edit_button = Rect::default();
    }
    let item_count = model.item_count();
    let formatted_detail = detail.is_some_and(|detail| {
        !matches!(
            detail,
            SystemStatusDetail::Storage
                | SystemStatusDetail::Network
                | SystemStatusDetail::Diagnostics
        )
    });
    let detail_summary_height = if detail == Some(SystemStatusDetail::Processes) {
        // Keep a header and at least one process visible in short terminals.
        canvas.height.saturating_sub(2).min(4)
    } else if formatted_detail {
        canvas.height.min(4)
    } else {
        0
    };
    let detail_trend_height = if formatted_detail
        && detail != Some(SystemStatusDetail::Processes)
        && detail
            .and_then(|detail| model.detail_widget(detail))
            .and_then(|widget| widget.trend.as_ref())
            .is_some_and(|trend| !trend.is_empty())
        && canvas.height > detail_summary_height.saturating_add(2)
    {
        2
    } else {
        0
    };
    let detail_summary_area = Rect::new(canvas.x, canvas.y, canvas.width, detail_summary_height);
    let detail_trend_area = Rect::new(
        canvas.x,
        detail_summary_area.bottom(),
        canvas.width,
        detail_trend_height,
    );
    let table_inner = if formatted_detail {
        Rect::new(
            canvas.x,
            detail_trend_area.bottom(),
            canvas.width,
            canvas.bottom().saturating_sub(detail_trend_area.bottom()),
        )
    } else {
        canvas
    };
    let visible_capacity =
        usize::from(table_inner.height.saturating_sub(u16::from(item_count > 0)));
    let maximum_start = item_count.saturating_sub(visible_capacity);
    let requested_start = model.scroll_offset.min(maximum_start);
    let visible_start = if visible_capacity == 0 {
        requested_start
    } else if model.selected_row < requested_start {
        model.selected_row.min(maximum_start)
    } else if model.selected_row >= requested_start.saturating_add(visible_capacity) {
        model
            .selected_row
            .saturating_add(1)
            .saturating_sub(visible_capacity)
            .min(maximum_start)
    } else {
        requested_start
    };
    let detail_has_scroll = item_count > visible_capacity
        && !matches!(
            model.route,
            SystemStatusRoute::Detail(SystemStatusDetail::Diagnostics)
        );
    let rows_area = Rect::new(
        table_inner.x,
        table_inner.y,
        table_inner
            .width
            .saturating_sub(u16::from(detail_has_scroll) * 2),
        table_inner.height,
    );
    let process_sort_headers =
        if detail == Some(SystemStatusDetail::Processes) && !rows_area.is_empty() {
            let columns = Layout::horizontal(PROCESS_COLUMN_WIDTHS)
                .spacing(2)
                .flex(Flex::Start)
                .split(Rect::new(rows_area.x, rows_area.y, rows_area.width, 1));
            vec![
                (SystemStatusProcessSortColumn::Pid, columns[0]),
                (SystemStatusProcessSortColumn::Name, columns[3]),
                (SystemStatusProcessSortColumn::Cpu, columns[1]),
                (SystemStatusProcessSortColumn::Memory, columns[2]),
            ]
        } else {
            Vec::new()
        };
    let rows = (visible_start..item_count)
        .take(visible_capacity)
        .enumerate()
        .map(|(o, index)| SystemStatusRowLayout {
            index,
            area: Rect::new(
                rows_area.x,
                rows_area
                    .y
                    .saturating_add(1)
                    .saturating_add(usize_to_u16(o)),
                rows_area.width,
                1,
            ),
        })
        .collect();
    let mut picker_viewport_start = 0;
    let mut picker_max_start = 0;
    let mut picker_start = |selected, total: usize, height| {
        picker_max_start = total.saturating_sub(height);
        picker_viewport_start = model
            .dashboard
            .picker_window_start
            .unwrap_or_else(|| crate::components::List::automatic_viewport_start(selected, height))
            .min(picker_max_start);
        picker_viewport_start
    };
    let mut picker_chrome = None;
    let picker_items = model
        .dashboard
        .picker
        .as_ref()
        .map(|p| {
            let w = panel.width.min(42);
            let h = panel
                .height
                .min((p.items.len() as u16).saturating_add(7).max(9));
            let area = system_status_picker_area(panel, w, h, model.dashboard.picker_anchor);
            let chrome = DialogLayout::new(area, 0, None);
            picker_chrome = Some(chrome);
            let rows = crate::components::selection_search_areas(chrome.body).1;
            let indices = p.visible_indices();
            let selected = indices
                .iter()
                .position(|index| *index == p.selected)
                .unwrap_or(0);
            let start = picker_start(selected, indices.len(), usize::from(rows.height));
            indices
                .into_iter()
                .skip(start)
                .take(usize::from(rows.height))
                .enumerate()
                .map(|(row, index)| SystemStatusRowLayout {
                    index,
                    area: Rect::new(rows.x, rows.y + row as u16, rows.width, 1),
                })
                .collect()
        })
        .unwrap_or_default();
    let mut size_picker_chrome = None;
    let size_picker_items = model
        .dashboard
        .size_picker
        .as_ref()
        .map(|picker| {
            let w = panel.width.min(42);
            let h = panel.height.min(10);
            let area = system_status_picker_area(panel, w, h, model.dashboard.picker_anchor);
            let chrome = DialogLayout::new(area, 0, None);
            size_picker_chrome = Some(chrome);
            let rows = crate::components::selection_search_areas(chrome.body).1;
            let indices = picker.visible_indices();
            let selected = indices
                .iter()
                .position(|index| *index == picker.selected)
                .unwrap_or(0);
            let start = picker_start(selected, indices.len(), usize::from(rows.height));
            indices
                .into_iter()
                .skip(start)
                .take(usize::from(rows.height))
                .enumerate()
                .map(|(row, index)| SystemStatusRowLayout {
                    index,
                    area: Rect::new(rows.x, rows.y + row as u16, rows.width, 1),
                })
                .collect()
        })
        .unwrap_or_default();
    let dialog_actions = model
        .dashboard
        .dialog
        .as_ref()
        .map(|dialog_model| {
            let w = panel.width.min(48);
            let h = panel.height.min(8);
            let area = Rect::new(
                panel.x + (panel.width - w) / 2,
                panel.y + (panel.height - h) / 2,
                w,
                h,
            );
            let dialog = Dialog::new(
                "system-status.dialog",
                &dialog_model.title,
                dialog_model.message.clone(),
                vec![
                    DialogAction::new("confirm", dialog_model.confirm_button_label()),
                    DialogAction::new("cancel", dialog_model.cancel_button_label()),
                ],
            );
            dialog
                .action_areas(area)
                .into_iter()
                .map(|(index, area)| SystemStatusRowLayout { index, area })
                .collect()
        })
        .unwrap_or_default();
    let diagnostics_content = detail
        .and_then(SystemStatusDetail::diagnostics_tab)
        .map(|tab| {
            let mut diagnostics = model.diagnostics.clone();
            diagnostics.tab = tab;
            diagnostics_content_layout(canvas, &diagnostics)
        });
    let diagnostics_repair_dialog = (detail == Some(SystemStatusDetail::Diagnostics))
        .then_some(())
        .and_then(|_| {
            model
                .diagnostics
                .repair_dialog
                .as_ref()
                .map(|d| diagnostics_repair_dialog_layout(main, d))
        });
    let scrollbar = match model.route {
        SystemStatusRoute::Dashboard => dashboard_scrollbar,
        SystemStatusRoute::Detail(SystemStatusDetail::Diagnostics) => None,
        SystemStatusRoute::Detail(_) => detail_has_scroll.then(|| {
            Rect::new(
                table_inner.right().saturating_sub(1),
                table_inner.y,
                1,
                table_inner.height,
            )
        }),
    };
    SystemStatusLayout {
        panel,
        header,
        content_panel,
        canvas,
        footer,
        action_bar,
        cancel_button,
        diagnostics_button,
        profile,
        column_count,
        column_stride,
        widgets,
        picker_items,
        picker_viewport_start,
        picker_max_start,
        size_picker_items,
        picker_chrome,
        size_picker_chrome,
        dialog_actions,
        visible_row_start,
        visible_row_end,
        scrollbar,
        empty_canvas,
        refresh_button,
        edit_button,
        add_button,
        size_button,
        remove_button,
        save_button,
        notice_area: None,
        detail_summary_area,
        detail_trend_area,
        rows_area,
        table_headers: crate::table_header_areas(
            rows_area,
            &crate::equal_table_widths(rows_area.width, model.table_data().0.len()),
        ),
        process_sort_headers,
        rows,
        visible_start,
        visible_capacity,
        diagnostics_content,
        diagnostics_repair_dialog,
    }
}
pub fn system_status_hit_test(
    l: &SystemStatusLayout,
    p: (u16, u16),
) -> Option<SystemStatusHitTarget> {
    let (x, y) = p;
    if !l.dialog_actions.is_empty() {
        return l
            .dialog_actions
            .iter()
            .find(|action| rect_contains(action.area, x, y))
            .and_then(|action| match action.index {
                0 => Some(SystemStatusHitTarget::DialogConfirm),
                1 => Some(SystemStatusHitTarget::DialogCancel),
                _ => None,
            });
    }
    if l.picker_chrome.is_some() {
        return l
            .picker_items
            .iter()
            .find(|r| rect_contains(r.area, x, y))
            .map(|r| SystemStatusHitTarget::PickerItem(r.index));
    }
    if l.size_picker_chrome.is_some() {
        return l
            .size_picker_items
            .iter()
            .find(|r| rect_contains(r.area, x, y))
            .map(|r| SystemStatusHitTarget::SizePickerItem(r.index));
    }
    if let Some(d) = &l.diagnostics_repair_dialog {
        return diagnostics_repair_dialog_hit_test(d, p).map(SystemStatusHitTarget::Diagnostics);
    }
    if let Some(d) = &l.diagnostics_content {
        if let Some(t) = diagnostics_content_hit_test(d, p) {
            return Some(SystemStatusHitTarget::Diagnostics(t));
        }
    }
    for (a, t) in [
        (l.refresh_button, SystemStatusHitTarget::Refresh),
        (l.edit_button, SystemStatusHitTarget::Edit),
        (l.add_button, SystemStatusHitTarget::Add),
        (l.size_button, SystemStatusHitTarget::Size),
        (l.remove_button, SystemStatusHitTarget::Remove),
        (l.save_button, SystemStatusHitTarget::Save),
        (l.cancel_button, SystemStatusHitTarget::CancelEdit),
        (l.diagnostics_button, SystemStatusHitTarget::OpenDiagnostics),
    ] {
        if rect_contains(a, x, y) {
            return Some(t);
        }
    }
    if l.scrollbar
        .is_some_and(|a| ScrollbarOrientation::VerticalRight.hit_test(a, (x, y)))
    {
        return Some(SystemStatusHitTarget::Scrollbar);
    }
    if let Some(w) = l
        .widgets
        .iter()
        .rev()
        .find(|w| !w.preview && rect_contains(w.area, x, y))
    {
        return Some(SystemStatusHitTarget::Widget(w.kind));
    }
    if let Some((column, _)) = l
        .process_sort_headers
        .iter()
        .find(|(_, area)| rect_contains(*area, x, y))
    {
        return Some(SystemStatusHitTarget::ProcessSort(*column));
    }
    l.rows
        .iter()
        .find(|r| rect_contains(r.area, x, y))
        .map(|r| SystemStatusHitTarget::Row(r.index))
}

pub(super) fn system_status_action_bar(
    model: &SystemStatusViewModel,
) -> crate::components::PageActionBar {
    use crate::components::{ComponentTone, PageAction, PageActionBar, PageActionStatus};
    let state = model.dashboard.actions;
    let refresh = PageAction::new(
        "refresh",
        if model.refreshing {
            i18n::tr!("ui-system-status-refreshing")
        } else {
            i18n::tr!("ui-system-status-refresh")
        },
    )
    .disabled(state.refresh_disabled || model.refreshing);
    let actions = if model.route != SystemStatusRoute::Dashboard {
        vec![refresh]
    } else if model.dashboard.editing {
        vec![
            PageAction::new("save", i18n::tr!("ui-system-status-save"))
                .primary()
                .disabled(state.save_disabled),
            PageAction::new("add", i18n::tr!("ui-system-status-add")).disabled(state.add_disabled),
            PageAction::new("size", i18n::tr!("ui-system-status-size"))
                .disabled(state.size_disabled),
            PageAction::new("remove", i18n::tr!("ui-system-status-remove"))
                .danger()
                .disabled(state.remove_disabled),
            PageAction::new(
                "cancel",
                i18n::tr!(
                    "ui-system-status-cancel-shortcut",
                    label = i18n::tr!("ui-system-status-cancel")
                ),
            ),
        ]
    } else {
        vec![
            PageAction::new("edit", i18n::tr!("ui-system-status-edit"))
                .primary()
                .disabled(state.edit_disabled),
            refresh,
            PageAction::new(
                "diagnostics",
                i18n::tr!("ui-system-status-open-diagnostics"),
            ),
        ]
    };
    let selected = match model.dashboard.focus {
        SystemStatusDashboardFocus::Edit => Some("edit"),
        SystemStatusDashboardFocus::Refresh => Some("refresh"),
        SystemStatusDashboardFocus::Add => Some("add"),
        SystemStatusDashboardFocus::Size => Some("size"),
        SystemStatusDashboardFocus::Remove => Some("remove"),
        SystemStatusDashboardFocus::Save => Some("save"),
        SystemStatusDashboardFocus::Cancel => Some("cancel"),
        SystemStatusDashboardFocus::Diagnostics => Some("diagnostics"),
        _ => None,
    }
    .map(Into::into);
    let status = model
        .dashboard
        .feedback
        .iter()
        .map(|text| PageActionStatus {
            text: text.clone(),
            tone: ComponentTone::Muted,
        })
        .collect();
    PageActionBar::new("system-status")
        .with_actions(actions)
        .with_selected(selected)
        .with_status(status)
}
