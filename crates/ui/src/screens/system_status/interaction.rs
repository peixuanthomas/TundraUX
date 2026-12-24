use super::*;
use crate::components::{ListNavigation, ListViewport, ScrollbarLayout};
use crate::{Key, KeyEvent};
use tundra_sdk::dashboard::{Event, Metric, PlacementChange, SystemStatusDashboardConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardNavigation {
    Focus(isize),
    Neighbor(i8, i8),
    Arrange(i16, i16),
    Page(i8),
}

impl DashboardNavigation {
    pub fn from_key(key: &KeyEvent, editing: bool) -> Option<Self> {
        if !key.is_press_like() || key.has_non_shift_modifier() {
            return None;
        }
        let (column, row) = match key.key {
            Key::BackTab => return Some(Self::Focus(-1)),
            Key::Tab if key.modifiers.shift => return Some(Self::Focus(-1)),
            Key::Tab => return Some(Self::Focus(1)),
            Key::PageUp => return Some(Self::Page(-1)),
            Key::PageDown => return Some(Self::Page(1)),
            Key::Left => (-1, 0),
            Key::Right => (1, 0),
            Key::Up => (0, -1),
            Key::Down => (0, 1),
            _ => return None,
        };
        Some(if editing && key.modifiers.shift {
            Self::Arrange(i16::from(column), i16::from(row))
        } else {
            Self::Neighbor(column, row)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashboardGrab {
    profile: SystemStatusDashboardProfile,
    column: u16,
    row: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardDrag {
    pub grab: DashboardGrab,
    metric: Metric,
    origin: SystemStatusDashboardConfig,
    target: Option<(u8, u16)>,
}

impl DashboardDrag {
    pub fn new(grab: DashboardGrab, metric: Metric, origin: SystemStatusDashboardConfig) -> Self {
        Self {
            grab,
            metric,
            origin,
            target: None,
        }
    }

    pub fn update(&mut self, layout: &SystemStatusLayout, point: (u16, u16)) {
        self.target = layout.widget_drop(self.grab, point);
    }

    pub fn preview(&self, dashboard: &mut SystemStatusDashboardConfig) {
        if *dashboard == self.origin
            && let Some((column, row)) = self.target
        {
            dashboard.move_widget(self.grab.profile, self.metric, column, row);
        }
    }

    pub fn finish(self, layout: &SystemStatusLayout, point: (u16, u16)) -> Option<Event> {
        let (column, row) = layout.widget_drop(self.grab, point)?;
        Some(Event::Arrange {
            profile: self.grab.profile,
            metric: self.metric,
            change: PlacementChange::Place {
                expected: self.origin,
                column,
                row,
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemStatusScrollPosition {
    Dashboard(u16),
    Detail { offset: usize, focused: usize },
}

impl SystemStatusLayout {
    pub fn widget_neighbor(
        &self,
        model: &SystemStatusViewModel,
        focused: Option<SystemStatusWidgetKind>,
        column_delta: i8,
        row_delta: i8,
    ) -> Option<SystemStatusWidgetKind> {
        let widgets = model.dashboard.widgets(self.profile);
        let Some(current) =
            focused.and_then(|kind| widgets.iter().find(|widget| widget.kind == kind))
        else {
            return widgets.first().map(|widget| widget.kind);
        };
        // Logical bounds keep offscreen cards in the navigation order.
        let bounds = |widget: &SystemStatusWidgetViewModel| {
            let x = i32::from(widget.column);
            let y = i32::from(widget.row);
            let right = x + i32::from(widget.size.columns());
            let bottom = y + i32::from(widget.size.rows());
            if column_delta == 0 {
                (y, bottom, x, right)
            } else {
                (x, right, y, bottom)
            }
        };
        let (start, end, cross_start, cross_end) = bounds(current);
        widgets
            .iter()
            .filter(|widget| widget.kind != current.kind)
            .filter_map(|widget| {
                let (other_start, other_end, other_cross_start, other_cross_end) = bounds(widget);
                let primary = match (column_delta, row_delta) {
                    (-1, 0) | (0, -1) => start - other_end,
                    (1, 0) | (0, 1) => other_start - end,
                    _ => return None,
                };
                if primary < 0 {
                    return None;
                }
                let aligned = other_cross_start < cross_end && other_cross_end > cross_start;
                let secondary = (cross_start - other_cross_end)
                    .max(other_cross_start - cross_end)
                    .max(0);
                let distance = i64::from(primary).pow(2) + i64::from(secondary).pow(2);
                let center_offset =
                    (cross_start + cross_end - other_cross_start - other_cross_end).abs();
                // Prefer neighbors across the same edge before considering diagonal cards.
                Some((
                    (!aligned, distance, center_offset, widget.row, widget.column),
                    widget.kind,
                ))
            })
            .min_by_key(|(score, _)| *score)
            .map(|(_, kind)| kind)
    }

    pub fn dashboard_focus_order(
        &self,
        model: &SystemStatusViewModel,
    ) -> Vec<SystemStatusDashboardFocus> {
        let mut widgets = model
            .dashboard
            .widgets(self.profile)
            .iter()
            .collect::<Vec<_>>();
        widgets.sort_by_key(|widget| (widget.row, widget.column));
        let mut order = widgets
            .into_iter()
            .map(|widget| SystemStatusDashboardFocus::Widget(widget.kind))
            .collect::<Vec<_>>();
        let actions = model.dashboard.actions;
        if model.dashboard.editing {
            for (disabled, focus) in [
                (actions.add_disabled, SystemStatusDashboardFocus::Add),
                (actions.size_disabled, SystemStatusDashboardFocus::Size),
                (actions.remove_disabled, SystemStatusDashboardFocus::Remove),
                (actions.save_disabled, SystemStatusDashboardFocus::Save),
                (false, SystemStatusDashboardFocus::Cancel),
            ] {
                if !disabled {
                    order.push(focus);
                }
            }
        } else {
            if !actions.edit_disabled {
                order.push(SystemStatusDashboardFocus::Edit);
            }
            if !actions.refresh_disabled {
                order.push(SystemStatusDashboardFocus::Refresh);
            }
            order.push(SystemStatusDashboardFocus::Diagnostics);
        }
        order
    }

    pub fn step_dashboard_focus(
        &self,
        model: &SystemStatusViewModel,
        delta: isize,
    ) -> Option<SystemStatusDashboardFocus> {
        let order = self.dashboard_focus_order(model);
        let len = order.len();
        if len == 0 {
            return None;
        }
        let current = order
            .iter()
            .position(|focus| *focus == model.dashboard.focus)
            .unwrap_or(if delta < 0 { 0 } else { len - 1 });
        Some(order[(current as isize + delta).rem_euclid(len as isize) as usize])
    }

    pub fn reveal_widget(
        &self,
        model: &SystemStatusViewModel,
        kind: SystemStatusWidgetKind,
    ) -> Option<u16> {
        let widget = model
            .dashboard
            .widgets(self.profile)
            .iter()
            .find(|widget| widget.kind == kind)?;
        let capacity = self.visible_row_end.saturating_sub(self.visible_row_start);
        let end = widget.row.saturating_add(widget.size.rows());
        Some(if widget.row < self.visible_row_start {
            widget.row
        } else if end > self.visible_row_end {
            end.saturating_sub(capacity)
        } else {
            self.visible_row_start
        })
    }

    pub fn grab_widget(
        &self,
        kind: SystemStatusWidgetKind,
        point: (u16, u16),
    ) -> Option<DashboardGrab> {
        let widget = self
            .widgets
            .iter()
            .find(|widget| widget.kind == kind && widget.area.contains(point.into()))?;
        let column = (point.0.saturating_sub(widget.area.x) / self.column_stride.max(1))
            .min(u16::from(widget.size.columns()).saturating_sub(1));
        let hidden = self.visible_row_start.saturating_sub(widget.logical_row);
        let visible =
            point.1.saturating_sub(widget.area.y) / (LOGICAL_ROW_HEIGHT + LOGICAL_ROW_GAP);
        let row = hidden
            .saturating_add(visible)
            .min(widget.size.rows().saturating_sub(1));
        Some(DashboardGrab {
            profile: self.profile,
            column,
            row,
        })
    }

    pub fn widget_drop(&self, grab: DashboardGrab, point: (u16, u16)) -> Option<(u8, u16)> {
        if self.profile != grab.profile || !self.canvas.contains(point.into()) {
            return None;
        }
        let column = (point.0.saturating_sub(self.canvas.x) / self.column_stride.max(1))
            .min(self.column_count.saturating_sub(1));
        let row = self.visible_row_start.saturating_add(
            point.1.saturating_sub(self.canvas.y) / (LOGICAL_ROW_HEIGHT + LOGICAL_ROW_GAP),
        );
        Some((
            u8::try_from(column.saturating_sub(grab.column)).unwrap_or(u8::MAX),
            row.saturating_sub(grab.row),
        ))
    }

    fn scroll_dimensions(&self, model: &SystemStatusViewModel) -> (usize, usize, usize) {
        if model.route == SystemStatusRoute::Dashboard {
            let total = model
                .dashboard
                .widgets(self.profile)
                .iter()
                .map(|widget| widget.row.saturating_add(widget.size.rows()))
                .max()
                .unwrap_or(0);
            (
                usize::from(total),
                usize::from(self.visible_row_end.saturating_sub(self.visible_row_start)),
                usize::from(self.visible_row_start),
            )
        } else {
            (
                model.item_count(),
                self.visible_capacity,
                self.visible_start,
            )
        }
    }

    pub fn scrollbar_layout(&self, model: &SystemStatusViewModel) -> Option<ScrollbarLayout<()>> {
        let (total, capacity, offset) = self.scroll_dimensions(model);
        ScrollbarLayout::new((), self.scrollbar?, total, capacity, offset, false)
    }

    pub fn scroll_position(
        &self,
        model: &SystemStatusViewModel,
        offset: usize,
    ) -> SystemStatusScrollPosition {
        let (total, capacity, _) = self.scroll_dimensions(model);
        let view = ListViewport::new(total, capacity, offset);
        if model.route == SystemStatusRoute::Dashboard {
            SystemStatusScrollPosition::Dashboard(u16::try_from(view.start()).unwrap_or(u16::MAX))
        } else {
            let range = view.range();
            let focused = if range.is_empty() {
                model.selected_row.min(total.saturating_sub(1))
            } else {
                model.selected_row.clamp(range.start, range.end - 1)
            };
            SystemStatusScrollPosition::Detail {
                offset: view.start(),
                focused,
            }
        }
    }

    pub fn scroll(
        &self,
        model: &SystemStatusViewModel,
        delta: i8,
        page: bool,
    ) -> SystemStatusScrollPosition {
        let (_, capacity, offset) = self.scroll_dimensions(model);
        let step = if page { capacity.max(1) as isize } else { 1 };
        self.scroll_position(
            model,
            offset.saturating_add_signed(isize::from(delta) * step),
        )
    }

    pub fn navigate_detail(&self, model: &SystemStatusViewModel, command: ListNavigation) -> usize {
        command.index(
            model.selected_row,
            model.item_count(),
            self.visible_capacity,
        )
    }
}
