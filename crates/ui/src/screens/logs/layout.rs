use ratatui::layout::Rect;

use super::{LogsCategory, LogsViewModel};
use crate::components::{
    ListViewport, PageAction, PageActionBar, SidebarWorkspaceLayout, TabItem, Tabs,
};
use crate::screens::diagnostics::{diagnostic_list_layout, diagnostic_list_panes};
use crate::screens::shell::{centered_rect, inset_rect, line_in_rect, rect_contains};
use crate::{DiagnosticsContentLayout, DiagnosticsHitTarget, DiagnosticsTab};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogsHitTarget {
    Category(LogsCategory),
    Event(usize),
    Refresh,
    Open,
    OpenFolder,
    FilterLevel,
    FilterModule,
    FilterTime,
    ClearFilters,
    RelatedIncident,
    RelatedEvents,
    DetailScrollbar,
    Scrollbar,
    Follow,
    More,
    Expert,
    CloseMore,
    MoreScrollbar,
    Filters,
    FormField(usize),
    FormApply,
    FormCancel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogsCategoryTabLayout {
    pub category: LogsCategory,
    pub area: Rect,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogsControlLayout {
    pub target: LogsHitTarget,
    pub area: Rect,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogsLayout {
    pub panel: Rect,
    pub category_tabs_area: Rect,
    pub category_tabs: Vec<LogsCategoryTabLayout>,
    pub controls: Vec<LogsControlLayout>,
    pub action_bar: crate::components::PageActionBarLayout,
    pub filter_summary: Rect,
    pub content: DiagnosticsContentLayout,
    pub footer: Rect,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub detail_text: Rect,
    pub(super) detail_lines: Vec<String>,
    pub detail_scrollbar: Option<crate::ManagementScrollbar>,
    pub menu: Rect,
    pub(super) menu_chrome: crate::components::DialogLayout,
    pub filter_form: Option<Box<crate::components::FormLayout>>,
    pub menu_controls: Vec<LogsControlLayout>,
    pub menu_scrollbar: Option<crate::ManagementScrollbar>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LogsRefreshPosition {
    Latest,
    Keep { selected: usize, top: Option<usize> },
}

pub fn logs_refresh_position(
    page: &tundra_sdk::logs::Page<'_>,
    background: bool,
    selected: usize,
    selected_id: Option<&str>,
    top_id: Option<&str>,
) -> LogsRefreshPosition {
    if background && page.following {
        return LogsRefreshPosition::Latest;
    }
    let find = |id: &str| page.records.iter().position(|record| record.id == id);
    LogsRefreshPosition::Keep {
        selected: selected_id
            .and_then(find)
            .unwrap_or_else(|| selected.min(page.records.len().saturating_sub(1))),
        top: top_id.filter(|_| background).and_then(find),
    }
}

pub(super) fn category_tabs() -> Tabs {
    Tabs::new(
        "logs.categories",
        vec![
            TabItem::new("logs.ux", i18n::tr!("ui-logs-ux-log")),
            TabItem::new("logs.linux", i18n::tr!("ui-logs-linux-log")),
        ],
    )
}
pub(super) fn controls(model: &LogsViewModel) -> Vec<(LogsHitTarget, String)> {
    let mut controls = vec![
        (LogsHitTarget::Refresh, i18n::tr!("ui-logs-refresh")),
        (
            LogsHitTarget::FilterLevel,
            i18n::tr!("ui-logs-level-filter", level = model.level_filter.as_str()),
        ),
        (LogsHitTarget::Open, i18n::tr!("ui-logs-open")),
        (
            LogsHitTarget::Follow,
            if model.following {
                i18n::tr!("ui-logs-pause-scroll")
            } else {
                i18n::tr!("ui-logs-back-latest", count = model.new_events)
            },
        ),
        (LogsHitTarget::Filters, i18n::tr!("ui-logs-source-filters")),
        (LogsHitTarget::Expert, i18n::tr!("ui-logs-expert")),
    ];
    if model.category == LogsCategory::Ux {
        controls.push((LogsHitTarget::OpenFolder, i18n::tr!("ui-logs-open-folder")));
    }
    if model.expert_open {
        controls.extend(logs_expert_controls());
    }
    controls
}
pub fn logs_expert_controls() -> Vec<(LogsHitTarget, String)> {
    logs_more_controls()
        .into_iter()
        .filter(|(target, _)| {
            !matches!(
                target,
                LogsHitTarget::FilterLevel | LogsHitTarget::CloseMore
            )
        })
        .collect()
}
pub fn logs_more_controls() -> Vec<(LogsHitTarget, String)> {
    vec![
        (LogsHitTarget::FilterLevel, i18n::tr!("ui-logs-l-level")),
        (LogsHitTarget::FilterModule, i18n::tr!("ui-logs-m-module")),
        (LogsHitTarget::FilterTime, i18n::tr!("ui-logs-t-time")),
        (
            LogsHitTarget::ClearFilters,
            i18n::tr!("ui-logs-clear-filters"),
        ),
        (
            LogsHitTarget::RelatedIncident,
            i18n::tr!("ui-logs-show-incident"),
        ),
        (
            LogsHitTarget::RelatedEvents,
            i18n::tr!("ui-logs-show-events"),
        ),
        (LogsHitTarget::CloseMore, i18n::tr!("management-form-close")),
    ]
}

/// Geometry is derived from the same Tabs and diagnostics composition used to render.
pub fn logs_layout(main: Rect, model: &LogsViewModel) -> LogsLayout {
    let inner = if model.show_title {
        crate::components::Surface::new().titled("").inner(main)
    } else {
        main
    };
    let bar = logs_action_bar(model);
    let bar_height = bar.height(inner.width).min(inner.height);
    let footer = Rect::new(
        inner.x,
        inner.bottom().saturating_sub(bar_height),
        inner.width,
        bar_height,
    );
    let refresh_label = i18n::tr!("ui-logs-refresh");
    let refresh_width =
        (crate::components::terminal_width(&refresh_label) as u16 + 2).min(inner.width);
    let refresh = Rect::new(inner.x, inner.y, refresh_width, u16::from(inner.height > 0));
    let level_label = i18n::tr!("ui-logs-level-filter", level = model.level_filter.as_str());
    let level = Rect::new(
        refresh.right(),
        inner.y,
        (crate::components::terminal_width(&level_label) as u16 + 2)
            .min(inner.width.saturating_sub(refresh.width)),
        refresh.height,
    );
    let filter_summary = Rect::new(
        level.right().min(inner.right()),
        inner.y,
        inner.width.saturating_sub(refresh.width + level.width),
        refresh.height,
    );
    let content_area = Rect::new(
        inner.x,
        refresh.bottom(),
        inner.width,
        footer.y.saturating_sub(refresh.bottom()),
    );
    let count = if super::render::unavailable_reason(model).is_some() {
        0
    } else {
        model.events.len()
    };
    let panes = if content_area.width < 74 {
        SidebarWorkspaceLayout::panes(content_area, false)
    } else {
        diagnostic_list_panes(content_area, LogsViewModel::TABLE_COLUMNS)
    };
    let mut content = diagnostic_list_layout(
        panes,
        DiagnosticsTab::Health,
        LogsViewModel::TABLE_COLUMNS,
        count,
        model.selected_event,
        model.scroll_offset,
        model.diagnostics.list_window_is_explicit,
    );
    let right = content.detail_panel;
    let action_height = 1.min(right.height);
    let actions = Rect::new(
        right.x,
        right.bottom().saturating_sub(action_height),
        right.width,
        action_height,
    );
    content.detail_panel.height = content.detail_panel.height.saturating_sub(action_height);
    let category_tabs_area = line_in_rect(actions, actions.y);
    let category_tabs = category_tabs()
        .borderless_item_areas(category_tabs_area)
        .into_iter()
        .zip([LogsCategory::Ux, LogsCategory::Linux])
        .map(|(area, category)| LogsCategoryTabLayout { area, category })
        .collect();
    let mut controls = vec![
        LogsControlLayout {
            target: LogsHitTarget::Refresh,
            area: refresh,
        },
        LogsControlLayout {
            target: LogsHitTarget::FilterLevel,
            area: level,
        },
    ];
    let action_bar = bar.layout(footer);
    controls.extend(action_bar.actions.iter().filter_map(|action| {
        crate::screens::logs::layout::controls(model)
            .into_iter()
            .find(|(target, _)| logs_action_id(model, *target) == action.id.as_str())
            .map(|(target, _)| LogsControlLayout {
                target,
                area: action.area,
            })
    }));
    let detail_inner = crate::screens::diagnostics::diagnostics_detail_inner(content.detail_panel);
    let detail_text = Rect::new(
        detail_inner.x,
        detail_inner.y,
        detail_inner.width.saturating_sub(1),
        detail_inner.height,
    );
    let detail_lines =
        crate::management_wrapped_lines(&super::render::logs_detail_text(model), detail_text.width);
    let detail_scrollbar = crate::management_scrollbar(
        crate::ManagementScrollTarget::Details,
        Rect::new(
            detail_inner.right().saturating_sub(1),
            detail_inner.y,
            u16::from(detail_inner.width > 0),
            detail_inner.height,
        ),
        detail_lines.len(),
        usize::from(detail_text.height),
        model.detail_scroll,
        false,
    );
    let height = usize::from(detail_text.height);
    let start = ListViewport::new(detail_lines.len(), height, model.detail_scroll).start();
    let detail_lines = detail_lines.into_iter().skip(start).take(height).collect();
    let menu_items = logs_more_controls();
    let menu_bounds = if main.width >= 12 && main.height >= 8 {
        inset_rect(main, 1)
    } else {
        main
    };
    let menu_width = menu_items
        .iter()
        .map(|(_, label)| crate::components::terminal_width(label) as u16 + 9)
        .max()
        .unwrap_or(40)
        .max(40)
        .min(menu_bounds.width);
    let menu_height = (menu_items.len() as u16 + 7).min(menu_bounds.height);
    let menu = centered_rect(menu_bounds, menu_width, menu_height);
    let chrome = crate::components::DialogLayout::new(menu, 1, None);
    let menu_body = chrome.body;
    let close_label = &menu_items.last().unwrap().1;
    let close = crate::right_aligned_actions(
        chrome.footer,
        &[crate::components::terminal_width(close_label) as u16 + 2],
    )[0];
    let capacity = usize::from(menu_body.height);
    let option_count = menu_items.len().saturating_sub(1);
    let start = model
        .more_selected
        .unwrap_or(0)
        .min(option_count.saturating_sub(1))
        .saturating_sub(capacity.saturating_sub(1))
        .min(option_count.saturating_sub(capacity));
    let menu_scrollbar = if model.more_selected.is_some() {
        crate::management_scrollbar(
            crate::ManagementScrollTarget::Choices,
            Rect::new(
                menu_body.right().saturating_sub(1),
                menu_body.y,
                u16::from(menu_body.width > 0),
                capacity as u16,
            ),
            option_count,
            capacity,
            start,
            false,
        )
    } else {
        None
    };
    let menu_controls = if model.more_selected.is_some() {
        menu_items
            .into_iter()
            .take(option_count)
            .skip(start)
            .take(capacity)
            .enumerate()
            .map(|(index, (target, _))| LogsControlLayout {
                target,
                area: Rect::new(
                    menu_body.x,
                    menu_body.y + index as u16,
                    menu_body
                        .width
                        .saturating_sub(u16::from(menu_scrollbar.is_some()) * 2),
                    1,
                ),
            })
            .chain((!close.is_empty()).then_some(LogsControlLayout {
                target: LogsHitTarget::CloseMore,
                area: close,
            }))
            .collect()
    } else {
        vec![]
    };
    let filter_form = model
        .filter_form
        .as_ref()
        .map(|form| Box::new(form.layout(main)));
    LogsLayout {
        panel: main,
        category_tabs_area,
        category_tabs,
        controls,
        action_bar,
        filter_summary,
        footer,
        visible_start: content.visible_start,
        visible_capacity: content.visible_capacity,
        content,
        detail_text,
        detail_lines,
        detail_scrollbar,
        menu,
        menu_chrome: chrome,
        filter_form,
        menu_controls,
        menu_scrollbar,
    }
}

pub fn logs_hit_test(
    main: Rect,
    model: &LogsViewModel,
    position: (u16, u16),
) -> Option<LogsHitTarget> {
    logs_hit_test_with_layout(model, &logs_layout(main, model), position)
}

pub fn logs_hit_test_with_layout(
    model: &LogsViewModel,
    layout: &LogsLayout,
    position: (u16, u16),
) -> Option<LogsHitTarget> {
    let (x, y) = position;
    if let Some(form_layout) = &layout.filter_form {
        if rect_contains(form_layout.submit, x, y) {
            return Some(LogsHitTarget::FormApply);
        }
        if rect_contains(form_layout.cancel, x, y) {
            return Some(LogsHitTarget::FormCancel);
        }
        return form_layout
            .fields
            .iter()
            .find(|(_, area)| rect_contains(*area, x, y))
            .map(|(index, _)| LogsHitTarget::FormField(*index));
    }
    if model.more_selected.is_some() {
        if layout
            .menu_scrollbar
            .is_some_and(|bar| bar.hit_test((x, y)))
        {
            return Some(LogsHitTarget::MoreScrollbar);
        }
        return layout
            .menu_controls
            .iter()
            .find(|control| {
                rect_contains(control.area, x, y)
                    && super::render::logs_control_enabled(model, control.target)
            })
            .map(|control| control.target);
    }
    if let Some(tab) = layout
        .category_tabs
        .iter()
        .find(|tab| rect_contains(tab.area, x, y))
    {
        return Some(LogsHitTarget::Category(tab.category));
    }
    if let Some(control) = layout
        .controls
        .iter()
        .find(|control| rect_contains(control.area, x, y))
    {
        if !super::render::logs_control_enabled(model, control.target) {
            return None;
        }
        return Some(control.target);
    }
    if super::render::unavailable_reason(model).is_some() {
        return None;
    }
    if layout
        .detail_scrollbar
        .is_some_and(|bar| bar.hit_test((x, y)))
    {
        return Some(LogsHitTarget::DetailScrollbar);
    }
    layout
        .content
        .hit_test(x, y)
        .and_then(|target| match target {
            DiagnosticsHitTarget::Check(index) => Some(LogsHitTarget::Event(index)),
            DiagnosticsHitTarget::Scrollbar => Some(LogsHitTarget::Scrollbar),
            _ => None,
        })
}

fn logs_action_id(model: &LogsViewModel, target: LogsHitTarget) -> String {
    super::render::logs_control_id(model, target)
        .trim_start_matches("logs.")
        .to_owned()
}

pub(super) fn logs_action_bar(model: &LogsViewModel) -> PageActionBar {
    let primary = if super::render::logs_control_enabled(model, LogsHitTarget::Open) {
        LogsHitTarget::Open
    } else {
        LogsHitTarget::Follow
    };
    let mut labels = controls(model)
        .into_iter()
        .filter(|(target, _)| {
            !matches!(target, LogsHitTarget::Refresh | LogsHitTarget::FilterLevel)
        })
        .collect::<Vec<_>>();
    labels.sort_by_key(|(target, _)| *target != primary);
    let actions = labels
        .into_iter()
        .map(|(target, label)| {
            let action = PageAction::new(logs_action_id(model, target), label)
                .disabled(!super::render::logs_control_enabled(model, target))
                .latched(
                    target == LogsHitTarget::Follow && model.following
                        || target == LogsHitTarget::Expert && model.expert_open,
                );
            if target == primary {
                action.primary()
            } else {
                action
            }
        })
        .collect();
    let mut bar = PageActionBar::new("logs").with_actions(actions);
    bar.selected = model.expert_focus.and_then(|index| {
        logs_expert_controls()
            .get(index)
            .map(|(target, _)| logs_action_id(model, *target).into())
    });
    bar
}
