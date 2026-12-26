use ratatui::buffer::CellWidth;
use ratatui::layout::Rect;
use ratatui::text::Line;

use super::model::*;
use crate::components::{
    ButtonRegion, DialogLayout, FormLayout, ListViewport, Scrollbar, ScrollbarOrientation,
    SidebarWorkspaceLayout, terminal_width,
};
use crate::screens::shell::{centered_rect, line_in_rect, rect_contains, usize_to_u16};

const EXPLORER_SIDEBAR_MIN_WIDTH: u16 = 96;
const EXPLORER_DETAILED_MIN_WIDTH: u16 = 72;
const EXPLORER_SIDEBAR_WIDTH: u16 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerScrollbarLayout {
    pub track: Rect,
    pub thumb: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerLayoutMode {
    DetailedWithSidebar,
    Detailed,
    Compact,
}

impl ExplorerLayoutMode {
    pub const fn shows_all_columns(self) -> bool {
        !matches!(self, Self::Compact)
    }

    pub const fn shows_sidebar(self) -> bool {
        matches!(self, Self::DetailedWithSidebar)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerToolbarButtonLayout {
    pub action: ExplorerToolbarAction,
    pub area: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerBreadcrumbLayout {
    pub index: usize,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerQuickLocationLayout {
    pub index: usize,
    pub area: Rect,
}

impl ExplorerQuickLocationLayout {
    pub(super) fn button_region(&self, enabled: bool) -> ButtonRegion {
        ButtonRegion {
            id: format!("explorer.quick.{}", self.index).into(),
            area: self.area,
            disabled: !enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerColumnLayout {
    pub column: ExplorerSortColumn,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorerRowLayout {
    pub index: usize,
    pub area: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerOverlayControl {
    ContextItem(usize),
    NameInput,
    Confirm,
    Cancel,
    Option(usize),
    OptionsClose,
    ConflictChoice(ExplorerConflictChoice),
    ApplyToRemaining,
    PropertiesClose,
    PropertiesPermissions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerOverlayControlLayout {
    pub control: ExplorerOverlayControl,
    pub area: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerOverlayLayout {
    pub(super) chrome: DialogLayout,
    pub form: Option<Box<FormLayout>>,
    pub area: Rect,
    pub content: Rect,
    pub controls: Vec<ExplorerOverlayControlLayout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerHitTarget {
    SavePicker(ExplorerSaveFocus),
    Toolbar(ExplorerToolbarAction),
    PageAction(ExplorerToolbarAction),
    Address,
    Breadcrumb(usize),
    Search,
    QuickLocation(usize),
    Column(ExplorerSortColumn),
    Entry(usize),
    Scrollbar,
    CancelOperation,
    Overlay(ExplorerOverlayControl),
    OverlaySurface,
    EmptyTable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerLayout {
    pub(super) title_id: Option<&'static str>,
    pub save_name_label: Rect,
    pub save_name: Rect,
    pub save_button: Rect,
    pub save_cancel: Rect,
    pub mode: ExplorerLayoutMode,
    pub panel: Rect,
    pub toolbar_buttons: Vec<ExplorerToolbarButtonLayout>,
    pub page_actions: Vec<ExplorerToolbarButtonLayout>,
    pub action_bar: crate::components::PageActionBarLayout,
    pub path_bar: Rect,
    pub address_button: Rect,
    pub address_input: Rect,
    pub breadcrumbs: Vec<ExplorerBreadcrumbLayout>,
    pub search: Rect,
    pub sidebar: Option<Rect>,
    pub sidebar_header: Option<Rect>,
    pub quick_location_visible_start: usize,
    pub quick_location_scrollbar: Option<Rect>,
    pub quick_location_visible_capacity: usize,
    pub quick_locations: Vec<ExplorerQuickLocationLayout>,
    pub table: Rect,
    pub table_header: Rect,
    pub columns: Vec<ExplorerColumnLayout>,
    pub table_body: Rect,
    pub rows: Vec<ExplorerRowLayout>,
    pub scrollbar: Option<ExplorerScrollbarLayout>,
    pub footer: Rect,
    pub cancel_operation: Option<Rect>,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub overlay: Option<ExplorerOverlayLayout>,
}

impl ExplorerLayout {
    pub fn next_focus(&self, model: &ExplorerViewModel, reverse: bool) -> Option<ExplorerFocus> {
        let targets = self.focus_targets(model);
        let len = targets.len();
        if len == 0 {
            return None;
        }
        let index = targets.iter().position(|(focus, _)| *focus == model.focus);
        let next = match (index, reverse) {
            (Some(index), true) => (index + len - 1) % len,
            (Some(index), false) => (index + 1) % len,
            (None, true) => len - 1,
            (None, false) => 0,
        };
        Some(targets[next].0)
    }

    pub fn focus_after_reflow(&self, model: &ExplorerViewModel) -> Option<ExplorerFocus> {
        let targets = self.focus_targets(model);
        if targets.iter().any(|(focus, _)| *focus == model.focus) {
            return None;
        }
        targets
            .iter()
            .find(|(focus, _)| *focus == ExplorerFocus::Files)
            .or_else(|| targets.first())
            .map(|(focus, _)| *focus)
    }

    pub fn focus_targets(&self, model: &ExplorerViewModel) -> Vec<(ExplorerFocus, Rect)> {
        let mut targets = self
            .toolbar_buttons
            .iter()
            .chain(&self.page_actions)
            .filter(|button| button.enabled)
            .map(|button| (ExplorerFocus::Toolbar(button.action), button.area))
            .collect::<Vec<_>>();
        targets.extend(self.breadcrumbs.iter().filter_map(|crumb| {
            model.breadcrumbs[crumb.index]
                .enabled
                .then_some((ExplorerFocus::Breadcrumb(crumb.index), crumb.area))
        }));
        let address = if model.address_editing {
            self.address_input
        } else {
            self.address_button
        };
        targets.extend([
            (ExplorerFocus::Address, address),
            (ExplorerFocus::Search, self.search),
            (ExplorerFocus::Files, self.table_body),
            (
                ExplorerFocus::SavePicker(ExplorerSaveFocus::Filename),
                self.save_name,
            ),
            (
                ExplorerFocus::SavePicker(ExplorerSaveFocus::Save),
                self.save_button,
            ),
            (
                ExplorerFocus::SavePicker(ExplorerSaveFocus::Cancel),
                self.save_cancel,
            ),
        ]);
        if let (Some(sidebar), true) = (
            self.sidebar,
            model
                .quick_locations
                .iter()
                .any(|location| location.enabled),
        ) && self.quick_location_visible_capacity > 0
        {
            targets.push((ExplorerFocus::Sidebar, sidebar));
        }
        if let Some(cancel) = self.cancel_operation {
            targets.push((ExplorerFocus::CancelOperation, cancel));
        }
        targets.retain(|(_, area)| !area.is_empty());
        targets.sort_by_key(|(_, area)| (area.y, area.x));
        targets
    }

    pub fn hit_test(&self, x: u16, y: u16) -> Option<ExplorerHitTarget> {
        if let Some(overlay) = &self.overlay {
            if let Some(control) = overlay
                .controls
                .iter()
                .find(|control| control.enabled && rect_contains(control.area, x, y))
            {
                return Some(ExplorerHitTarget::Overlay(control.control.clone()));
            }
            return rect_contains(overlay.area, x, y).then_some(ExplorerHitTarget::OverlaySurface);
        }

        for (area, focus) in [
            (self.save_name, ExplorerSaveFocus::Filename),
            (self.save_button, ExplorerSaveFocus::Save),
            (self.save_cancel, ExplorerSaveFocus::Cancel),
        ] {
            if rect_contains(area, x, y) {
                return Some(ExplorerHitTarget::SavePicker(focus));
            }
        }

        if let Some(button) = self
            .toolbar_buttons
            .iter()
            .find(|button| button.enabled && rect_contains(button.area, x, y))
        {
            return Some(ExplorerHitTarget::Toolbar(button.action));
        }
        if let Some(button) = self
            .page_actions
            .iter()
            .find(|button| button.enabled && rect_contains(button.area, x, y))
        {
            return Some(ExplorerHitTarget::PageAction(button.action));
        }
        if rect_contains(self.search, x, y) {
            return Some(ExplorerHitTarget::Search);
        }
        if rect_contains(self.address_button, x, y) {
            return Some(ExplorerHitTarget::Address);
        }
        if let Some(crumb) = self
            .breadcrumbs
            .iter()
            .find(|crumb| rect_contains(crumb.area, x, y))
        {
            return Some(ExplorerHitTarget::Breadcrumb(crumb.index));
        }
        if let Some(location) = self.quick_location_at(x, y) {
            return Some(ExplorerHitTarget::QuickLocation(location.index));
        }
        if let Some(column) = self
            .columns
            .iter()
            .find(|column| rect_contains(column.area, x, y))
        {
            return Some(ExplorerHitTarget::Column(column.column));
        }
        if self.scrollbar.is_some_and(|scrollbar| {
            ScrollbarOrientation::VerticalRight.hit_test(scrollbar.track, (x, y))
        }) {
            return Some(ExplorerHitTarget::Scrollbar);
        }
        if let Some(row) = self.rows.iter().find(|row| rect_contains(row.area, x, y)) {
            return Some(ExplorerHitTarget::Entry(row.index));
        }
        if self
            .cancel_operation
            .is_some_and(|cancel| rect_contains(cancel, x, y))
        {
            return Some(ExplorerHitTarget::CancelOperation);
        }
        rect_contains(self.table_body, x, y).then_some(ExplorerHitTarget::EmptyTable)
    }

    fn quick_location_at(&self, x: u16, y: u16) -> Option<&ExplorerQuickLocationLayout> {
        self.quick_locations
            .iter()
            .find(|location| rect_contains(location.area, x, y))
    }

    pub fn quick_location_button_at(
        &self,
        model: &ExplorerViewModel,
        point: (u16, u16),
    ) -> Option<ButtonRegion> {
        let row = self.quick_location_at(point.0, point.1)?;
        Some(row.button_region(model.quick_locations.get(row.index)?.enabled))
    }

    pub fn row_index_at(&self, x: u16, y: u16) -> Option<usize> {
        self.rows
            .iter()
            .find_map(|row| rect_contains(row.area, x, y).then_some(row.index))
    }
}

/// Computes the complete Explorer render and mouse-hit geometry.
///
/// Widths are intentionally based on the page area rather than terminal-global
/// coordinates: `>=96` enables the 20-cell quick-access sidebar, `>=72` keeps
/// every metadata column, and narrower pages show only Name and Type.
pub fn explorer_layout(area: Rect, model: &ExplorerViewModel) -> ExplorerLayout {
    let mode = if area.width >= EXPLORER_SIDEBAR_MIN_WIDTH && model.show_sidebar {
        ExplorerLayoutMode::DetailedWithSidebar
    } else if area.width >= EXPLORER_DETAILED_MIN_WIDTH {
        ExplorerLayoutMode::Detailed
    } else {
        ExplorerLayoutMode::Compact
    };
    let panel = area;
    let title_id = if model.save_picker.is_some() {
        Some(i18n::ids::UI_EXPLORER_SAVE_TITLE)
    } else {
        model.browse_title_id
    };
    let mut inner = if title_id.is_some() {
        crate::components::Surface::new().titled("").inner(panel)
    } else {
        panel
    };
    let side = u16::from(area.width >= EXPLORER_SIDEBAR_MIN_WIDTH) * 2;
    inner.x += side;
    inner.width -= side * 2;
    let (save_name_label, save_name, save_button, save_cancel) = if model.save_picker.is_some() {
        let height = inner.height.min(1);
        inner.height = inner.height.saturating_sub(height);
        let row = Rect::new(inner.x, inner.bottom(), inner.width, height);
        let cancel_width =
            (terminal_width(&i18n::tr!("ui-explorer-save-cancel")) as u16 + 4).min(row.width);
        let save_width = (terminal_width(&i18n::tr!("ui-explorer-save-confirm")) as u16 + 4)
            .min(row.width.saturating_sub(cancel_width + 1));
        let cancel = Rect::new(
            row.right().saturating_sub(cancel_width),
            row.y,
            cancel_width,
            height,
        );
        let save = Rect::new(
            cancel.x.saturating_sub(save_width + 1),
            row.y,
            save_width,
            height,
        );
        let label_width = (terminal_width(&i18n::tr!("ui-explorer-save-filename")) as u16 + 1)
            .min(save.x.saturating_sub(row.x));
        let label = Rect::new(row.x, row.y, label_width, u16::from(height > 0));
        let input = Rect::new(
            label.right(),
            label.y,
            save.x.saturating_sub(label.right() + 1),
            label.height,
        );
        (label, input, save, cancel)
    } else {
        (
            Rect::default(),
            Rect::default(),
            Rect::default(),
            Rect::default(),
        )
    };
    let remaining_height = inner.height.saturating_sub(4);
    let bar = super::render::explorer_action_bar(model);
    let footer_height = bar.height(inner.width).min(remaining_height);
    let footer = Rect::new(
        inner.x,
        inner.bottom().saturating_sub(footer_height),
        inner.width,
        footer_height,
    );
    let path_bar = line_in_rect(inner, inner.y);
    let mut toolbar_buttons = Vec::new();
    let mut address_x = path_bar.x;
    for action in ExplorerToolbarAction::PATH_ACTIONS {
        if let Some(button) = model.toolbar.buttons.iter().find(|b| b.action == action) {
            let width = path_bar.right().saturating_sub(address_x).min(3);
            toolbar_buttons.push(ExplorerToolbarButtonLayout {
                action,
                area: Rect::new(address_x, path_bar.y, width, path_bar.height),
                enabled: button.enabled,
            });
            address_x = address_x
                .saturating_add(width)
                .saturating_add(1)
                .min(path_bar.right());
        }
    }
    let address_button_width = (i18n::tr!("ui-explorer-edit-button").cell_width() + 2)
        .min(path_bar.right().saturating_sub(address_x));
    let address_button = Rect::new(
        path_bar.right().saturating_sub(address_button_width),
        path_bar.y,
        address_button_width,
        path_bar.height,
    );
    let address_input = Rect::new(
        address_x,
        path_bar.y,
        address_button.x.saturating_sub(address_x.saturating_add(1)),
        path_bar.height,
    );
    let breadcrumbs = if model.address_editing {
        Vec::new()
    } else {
        explorer_breadcrumb_layouts(address_input, model)
    };
    let refresh_width = model
        .toolbar
        .buttons
        .iter()
        .find(|b| b.action == ExplorerToolbarAction::Refresh)
        .map_or(0, |b| (b.label.cell_width() + 4).min(inner.width));
    let search_x = inner
        .x
        .saturating_add(refresh_width)
        .saturating_add(u16::from(refresh_width > 0))
        .min(inner.right());
    let toolbar = line_in_rect(inner, path_bar.bottom());
    let subfolders = model
        .toolbar
        .buttons
        .iter()
        .find(|b| b.action == ExplorerToolbarAction::Subfolders);
    let subfolders_width = subfolders.map_or(0, |button| {
        (button.label.cell_width() + 6).min(inner.right().saturating_sub(search_x))
    });
    let search_width = inner
        .right()
        .saturating_sub(search_x + subfolders_width)
        .saturating_sub(u16::from(subfolders.is_some()));
    // Leave room for at least six wide characters after the localized search prefix.
    let search = if search_width < i18n::tr!("ui-explorer-search-padded").cell_width() + 12
        && footer.y.saturating_sub(toolbar.bottom()) >= 3
    {
        line_in_rect(inner, toolbar.bottom())
    } else {
        Rect::new(search_x, toolbar.y, search_width, toolbar.height)
    };
    let body = Rect::new(
        inner.x,
        search.bottom(),
        inner.width,
        footer.y.saturating_sub(search.bottom()),
    );
    if let Some(button) = model
        .toolbar
        .buttons
        .iter()
        .find(|b| b.action == ExplorerToolbarAction::Refresh)
    {
        toolbar_buttons.push(ExplorerToolbarButtonLayout {
            action: button.action,
            area: Rect::new(inner.x, toolbar.y, refresh_width, toolbar.height),
            enabled: button.enabled,
        });
    }
    if let Some(button) = subfolders {
        toolbar_buttons.push(ExplorerToolbarButtonLayout {
            action: button.action,
            area: Rect::new(
                inner.right() - subfolders_width,
                toolbar.y,
                subfolders_width,
                toolbar.height,
            ),
            enabled: button.enabled,
        });
    }
    let (sidebar, table) = if mode.shows_sidebar() {
        let sidebar_width = EXPLORER_SIDEBAR_WIDTH.min(body.width);
        let gap = 2.min(body.width.saturating_sub(sidebar_width));
        (
            Some(Rect::new(body.x, body.y, sidebar_width, body.height)),
            Rect::new(
                body.x.saturating_add(sidebar_width).saturating_add(gap),
                body.y,
                body.width.saturating_sub(sidebar_width).saturating_sub(gap),
                body.height,
            ),
        )
    } else {
        (None, body)
    };
    let sidebar_header = sidebar.map(|sidebar| line_in_rect(sidebar, sidebar.y));
    let location_height = SidebarWorkspaceLayout::list_item_height(
        sidebar.map_or(0, |sidebar| sidebar.height.saturating_sub(1)),
    );
    let quick_location_visible_capacity = sidebar
        .map(|sidebar| usize::from(sidebar.height.saturating_sub(1) / location_height))
        .unwrap_or_default();
    let quick_location_visible_start =
        explorer_quick_location_visible_start(model, quick_location_visible_capacity);
    let quick_location_scrollbar = sidebar
        .filter(|area| {
            area.width > 1
                && area.height > 1
                && model.quick_locations.len() > quick_location_visible_capacity
        })
        .map(|area| Rect::new(area.right() - 1, area.y + 1, 1, area.height - 1));
    let quick_locations = sidebar.map_or_else(Vec::new, |sidebar| {
        model
            .quick_locations
            .iter()
            .enumerate()
            .skip(quick_location_visible_start)
            .take(quick_location_visible_capacity)
            .enumerate()
            .map(|(offset, (index, _))| ExplorerQuickLocationLayout {
                index,
                area: Rect::new(
                    sidebar.x,
                    sidebar
                        .y
                        .saturating_add(1)
                        .saturating_add(usize_to_u16(offset).saturating_mul(location_height)),
                    sidebar
                        .width
                        .saturating_sub(u16::from(quick_location_scrollbar.is_some()) * 2),
                    location_height,
                ),
            })
            .collect()
    });

    let table_header = line_in_rect(table, table.y);
    let table_body = Rect::new(
        table.x,
        table.y.saturating_add(table_header.height),
        table.width,
        table.height.saturating_sub(table_header.height),
    );
    let visible_capacity = usize::from(table_body.height);
    let visible_start = explorer_visible_start(model, visible_capacity);
    let show_scrollbar = visible_capacity > 0 && model.entry_count() > visible_capacity;
    let scrollbar = show_scrollbar.then(|| {
        let track = Rect::new(
            table_body
                .x
                .saturating_add(table_body.width.saturating_sub(1)),
            table_body.y,
            u16::from(table_body.width > 0),
            table_body.height,
        );
        let total = model.entry_count().max(1);
        let (thumb_start, thumb_height) =
            Scrollbar::new(total, visible_capacity, visible_start).thumb_range(track);
        ExplorerScrollbarLayout {
            track,
            thumb: Rect::new(
                track.x,
                track.y.saturating_add(thumb_start),
                track.width,
                thumb_height,
            ),
        }
    });
    let row_width = table_body
        .width
        .saturating_sub(u16::from(show_scrollbar) * 2);
    let rows = (visible_start..model.entry_count())
        .take(visible_capacity)
        .enumerate()
        .map(|(offset, index)| ExplorerRowLayout {
            index,
            area: Rect::new(
                table_body.x,
                table_body.y.saturating_add(usize_to_u16(offset)),
                row_width,
                1,
            ),
        })
        .collect();
    let columns = explorer_column_layouts(
        Rect::new(
            table_header.x,
            table_header.y,
            row_width,
            table_header.height,
        ),
        mode,
    );

    let mut action_bar = bar.layout(footer);
    let cancel_operation = model
        .operation
        .as_ref()
        .filter(|operation| operation.cancellable)
        .and_then(|operation| {
            let status = action_bar.status.first_mut()?;
            let width = (operation.cancel_label.cell_width() + 4).min(status.width);
            let button = Rect::new(status.right() - width, status.y, width, 1);
            status.width = status.width.saturating_sub(width + 1);
            Some(button)
        });
    let page_buttons = explorer_page_action_buttons(model);
    let page_actions = action_bar
        .actions
        .iter()
        .map(|action| ExplorerToolbarButtonLayout {
            action: page_buttons[action.index].action,
            area: action.area,
            enabled: action.enabled,
        })
        .collect();
    let overlay = explorer_overlay_layout(area, model);

    ExplorerLayout {
        title_id,
        save_name_label,
        save_name,
        save_button,
        save_cancel,
        mode,
        panel,
        toolbar_buttons,
        page_actions,
        action_bar,
        path_bar,
        address_button,
        address_input,
        breadcrumbs,
        search,
        sidebar,
        sidebar_header,
        quick_location_visible_start,
        quick_location_scrollbar,
        quick_location_visible_capacity,
        quick_locations,
        table,
        table_header,
        columns,
        table_body,
        rows,
        scrollbar,
        footer,
        cancel_operation,
        visible_start,
        visible_capacity,
        overlay,
    }
}

fn explorer_quick_location_visible_start(model: &ExplorerViewModel, capacity: usize) -> usize {
    if model.quick_locations.is_empty() || capacity == 0 {
        return 0;
    }
    let max_start = model.quick_locations.len().saturating_sub(capacity);
    if let Some(offset) = model.quick_location_viewport_offset {
        return offset.min(max_start);
    }
    model
        .quick_location_focus
        .or_else(|| {
            model
                .quick_locations
                .iter()
                .position(|location| location.current)
        })
        .map(|current| current.saturating_add(1).saturating_sub(capacity))
        .unwrap_or_default()
        .min(max_start)
}

pub fn explorer_hit_test(
    layout: &ExplorerLayout,
    coordinates: (u16, u16),
) -> Option<ExplorerHitTarget> {
    layout.hit_test(coordinates.0, coordinates.1)
}

fn explorer_breadcrumb_layouts(
    area: Rect,
    model: &ExplorerViewModel,
) -> Vec<ExplorerBreadcrumbLayout> {
    let mut x = area.x;
    model
        .breadcrumbs
        .iter()
        .enumerate()
        .filter_map(|(index, crumb)| {
            let remaining = area.x.saturating_add(area.width).saturating_sub(x);
            if remaining == 0 || area.height == 0 {
                return None;
            }
            let desired = usize_to_u16(Line::from(crumb.label.as_str()).width()).saturating_add(3);
            let width = desired.min(remaining);
            let result = ExplorerBreadcrumbLayout {
                index,
                area: Rect::new(x, area.y, width, 1),
            };
            x = x.saturating_add(width);
            Some(result)
        })
        .collect()
}

fn explorer_visible_start(model: &ExplorerViewModel, capacity: usize) -> usize {
    let viewport = ListViewport::new(model.entry_count(), capacity, model.viewport_offset);
    if model.viewport_follows_focus
        && let Some(focused) = model.selected_index
    {
        return viewport.reveal(focused).start();
    }
    viewport.start()
}

fn explorer_column_layouts(area: Rect, mode: ExplorerLayoutMode) -> Vec<ExplorerColumnLayout> {
    if area.width == 0 || area.height == 0 {
        return Vec::new();
    }
    let widths = if mode.shows_all_columns() {
        let kind = 16.min(area.width);
        let size = 12.min(area.width.saturating_sub(kind));
        let modified = 18.min(area.width.saturating_sub(kind).saturating_sub(size));
        let name = area
            .width
            .saturating_sub(kind)
            .saturating_sub(size)
            .saturating_sub(modified);
        vec![
            (ExplorerSortColumn::Name, name),
            (ExplorerSortColumn::Type, kind),
            (ExplorerSortColumn::Size, size),
            (ExplorerSortColumn::Modified, modified),
        ]
    } else {
        let kind = 16.min(area.width / 3).max(u16::from(area.width > 0));
        vec![
            (ExplorerSortColumn::Name, area.width.saturating_sub(kind)),
            (ExplorerSortColumn::Type, kind),
        ]
    };
    let mut x = area.x;
    widths
        .into_iter()
        .filter_map(|(column, width)| {
            if width == 0 {
                return None;
            }
            let result = ExplorerColumnLayout {
                column,
                area: Rect::new(x, area.y, width, 1),
            };
            x = x.saturating_add(width);
            Some(result)
        })
        .collect()
}

fn explorer_overlay_layout(area: Rect, model: &ExplorerViewModel) -> Option<ExplorerOverlayLayout> {
    let overlay = model.overlay.as_ref()?;
    match overlay {
        ExplorerOverlayViewModel::ContextMenu(menu) => {
            let content_width = menu
                .items
                .iter()
                .map(|item| {
                    item.label.cell_width().saturating_add(
                        item.shortcut
                            .as_ref()
                            .map_or(0, |value| value.cell_width().saturating_add(2)),
                    )
                })
                .max()
                .unwrap_or(12);
            let width = content_width
                .saturating_add(8)
                .clamp(16, area.width.max(16));
            let height = usize_to_u16(menu.items.len())
                .saturating_add(5)
                .min(area.height);
            let dialog = if menu.centered {
                centered_rect(area, width, height)
            } else {
                let x = menu
                    .x
                    .clamp(area.x, area.right().saturating_sub(width).max(area.x));
                let y = menu
                    .y
                    .clamp(area.y, area.bottom().saturating_sub(height).max(area.y));
                Rect::new(x, y, width.min(area.width), height)
            };
            let chrome = explorer_overlay_chrome(dialog, overlay);
            let content = chrome.body;
            let visible_count = usize::from(content.height);
            let first = menu
                .selected_index
                .unwrap_or(0)
                .min(menu.items.len().saturating_sub(1))
                .saturating_sub(visible_count.saturating_sub(1));
            let controls = menu
                .items
                .iter()
                .enumerate()
                .skip(first)
                .take(visible_count)
                .enumerate()
                .map(|(row, (index, item))| ExplorerOverlayControlLayout {
                    control: ExplorerOverlayControl::ContextItem(index),
                    area: Rect::new(
                        content.x,
                        content.y.saturating_add(usize_to_u16(row)),
                        content.width,
                        1,
                    ),
                    enabled: item.enabled,
                })
                .collect();
            Some(ExplorerOverlayLayout {
                chrome,
                form: None,
                area: dialog,
                content,
                controls,
            })
        }
        ExplorerOverlayViewModel::Archive(form) => {
            let layout = form.layout(area);
            Some(ExplorerOverlayLayout {
                chrome: layout.dialog,
                area: layout.form,
                content: layout.fields_area,
                controls: Vec::new(),
                form: Some(Box::new(layout)),
            })
        }
        ExplorerOverlayViewModel::Name(dialog) => {
            let form = dialog.form(model.overlay_selection);
            let layout = form.layout(area);
            Some(ExplorerOverlayLayout {
                chrome: layout.dialog,
                area: layout.form,
                content: layout.fields_area,
                controls: vec![
                    ExplorerOverlayControlLayout {
                        control: ExplorerOverlayControl::NameInput,
                        area: crate::management_field_input_area(&layout, 0, &form.fields[0]),
                        enabled: true,
                    },
                    ExplorerOverlayControlLayout {
                        control: ExplorerOverlayControl::Confirm,
                        area: layout.submit,
                        enabled: true,
                    },
                    ExplorerOverlayControlLayout {
                        control: ExplorerOverlayControl::Cancel,
                        area: layout.cancel,
                        enabled: true,
                    },
                ],
                form: Some(Box::new(layout)),
            })
        }
        ExplorerOverlayViewModel::Options(options) => {
            let desired_height = usize_to_u16(options.options.len()).saturating_add(8);
            let dialog = centered_rect(area, area.width.min(64), area.height.min(desired_height));
            let chrome = explorer_overlay_chrome(dialog, overlay);
            let content = chrome.body;
            let option_capacity = usize::from(content.height);
            let start = model
                .overlay_selection
                .min(options.options.len().saturating_sub(1))
                .saturating_sub(option_capacity.saturating_sub(1));
            let mut controls = options
                .options
                .iter()
                .enumerate()
                .skip(start)
                .take(option_capacity)
                .enumerate()
                .map(|(row, (index, option))| ExplorerOverlayControlLayout {
                    control: ExplorerOverlayControl::Option(index),
                    area: Rect::new(
                        content.x,
                        content.y.saturating_add(usize_to_u16(row)),
                        content.width,
                        1,
                    ),
                    enabled: option.enabled,
                })
                .collect::<Vec<_>>();
            controls.push(ExplorerOverlayControlLayout {
                control: ExplorerOverlayControl::OptionsClose,
                area: crate::right_aligned_actions(
                    chrome.footer,
                    &[usize_to_u16(terminal_width(&format!("Esc {}", options.close_label))) + 2],
                )[0],
                enabled: true,
            });
            Some(ExplorerOverlayLayout {
                chrome,
                form: None,
                area: dialog,
                content,
                controls,
            })
        }
        ExplorerOverlayViewModel::Conflict(conflict) => {
            let width = area.width.min(76);
            let desired_height = 10 + conflict_footer_rows(width, conflict);
            let dialog = centered_rect(area, width, area.height.min(desired_height));
            let chrome = explorer_overlay_chrome(dialog, overlay);
            let action_height = chrome
                .footer
                .height
                .saturating_sub(u16::from(conflict.allow_apply_to_remaining));
            let action_area = Rect::new(
                chrome.footer.x,
                chrome.footer.y,
                chrome.footer.width,
                action_height,
            );
            let widths = conflict_choice_widths(conflict);
            let action_rects = crate::right_aligned_actions(action_area, &widths);
            let mut controls = conflict
                .choices
                .iter()
                .zip(action_rects)
                .map(|(choice, area)| ExplorerOverlayControlLayout {
                    control: ExplorerOverlayControl::ConflictChoice(*choice),
                    area,
                    enabled: true,
                })
                .collect::<Vec<_>>();
            if conflict.allow_apply_to_remaining {
                controls.push(ExplorerOverlayControlLayout {
                    control: ExplorerOverlayControl::ApplyToRemaining,
                    area: line_in_rect(chrome.footer, action_area.bottom()),
                    enabled: true,
                });
            }
            Some(ExplorerOverlayLayout {
                chrome,
                form: None,
                area: dialog,
                content: chrome.body,
                controls,
            })
        }
        ExplorerOverlayViewModel::Properties(properties) => {
            let height = usize_to_u16(properties.properties.len()).saturating_add(8);
            let dialog = centered_rect(area, area.width.min(64), area.height.min(height));
            let chrome = explorer_overlay_chrome(dialog, overlay);
            let actions = crate::right_aligned_actions(
                chrome.footer,
                &[
                    usize_to_u16(terminal_width(&format!("Esc {}", properties.close_label))) + 2,
                    usize_to_u16(terminal_width(&i18n::tr!("permissions-edit"))) + 2,
                ],
            );
            Some(ExplorerOverlayLayout {
                chrome,
                form: None,
                area: dialog,
                content: chrome.body,
                controls: vec![
                    ExplorerOverlayControlLayout {
                        control: ExplorerOverlayControl::PropertiesPermissions,
                        area: actions[1],
                        enabled: true,
                    },
                    ExplorerOverlayControlLayout {
                        control: ExplorerOverlayControl::PropertiesClose,
                        area: actions[0],
                        enabled: true,
                    },
                ],
            })
        }
    }
}

fn explorer_overlay_chrome(area: Rect, overlay: &ExplorerOverlayViewModel) -> DialogLayout {
    let rows = match overlay {
        ExplorerOverlayViewModel::ContextMenu(_)
        | ExplorerOverlayViewModel::Name(_)
        | ExplorerOverlayViewModel::Archive(_) => 0,
        ExplorerOverlayViewModel::Conflict(conflict) => conflict_footer_rows(area.width, conflict),
        ExplorerOverlayViewModel::Options(_) | ExplorerOverlayViewModel::Properties(_) => 1,
    };
    DialogLayout::new(area, rows, None)
}

fn conflict_footer_rows(width: u16, conflict: &ExplorerConflictViewModel) -> u16 {
    let width = DialogLayout::content_width(width);
    let actions = crate::right_aligned_actions(
        Rect::new(0, 0, width, u16::MAX),
        &conflict_choice_widths(conflict),
    );
    actions.iter().map(|area| area.bottom()).max().unwrap_or(0)
        + u16::from(conflict.allow_apply_to_remaining)
}

fn conflict_choice_widths(conflict: &ExplorerConflictViewModel) -> Vec<u16> {
    conflict
        .choices
        .iter()
        .map(|choice| usize_to_u16(terminal_width(&conflict_choice_label(*choice))) + 2)
        .collect()
}

pub(super) fn conflict_choice_label(choice: ExplorerConflictChoice) -> String {
    let shortcut = match choice {
        ExplorerConflictChoice::KeepBoth => "K",
        ExplorerConflictChoice::Replace => "R",
        ExplorerConflictChoice::Skip => "S",
        ExplorerConflictChoice::Cancel => "Esc/N",
    };
    format!("{shortcut} {}", choice.label())
}

pub(super) fn explorer_page_action_buttons(
    model: &ExplorerViewModel,
) -> Vec<ExplorerToolbarButtonViewModel> {
    let wanted: &[ExplorerToolbarAction] = if model.save_picker.is_some() {
        &[ExplorerToolbarAction::Open, ExplorerToolbarAction::New]
    } else if model.is_trash {
        &[
            ExplorerToolbarAction::Restore,
            ExplorerToolbarAction::DumpTrash,
            ExplorerToolbarAction::SelectionMode,
            ExplorerToolbarAction::Menu,
        ]
    } else {
        // PageActionBar places the rightmost controls first.
        &[
            ExplorerToolbarAction::Menu,
            ExplorerToolbarAction::Delete,
            ExplorerToolbarAction::SelectionMode,
            ExplorerToolbarAction::Undo,
            ExplorerToolbarAction::Rename,
            ExplorerToolbarAction::Paste,
            ExplorerToolbarAction::Cut,
            ExplorerToolbarAction::Copy,
            ExplorerToolbarAction::New,
            ExplorerToolbarAction::Open,
        ]
    };
    wanted
        .iter()
        .filter_map(|action| {
            model
                .toolbar
                .buttons
                .iter()
                .find(|b| b.action == *action)
                .cloned()
        })
        .collect()
}
