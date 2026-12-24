use ratatui::layout::Rect;

use super::{GridDropTarget, ScrollbarLayout, contains_point, grid_drop_target};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridItemLayout {
    pub index: usize,
    pub area: Rect,
    pub icon_area: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridLayout {
    pub content: Rect,
    pub items: Vec<GridItemLayout>,
    pub scrollbar: Option<Rect>,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub columns: usize,
    /// Empty slots in the final row count toward scrollbar movement.
    pub scroll_content_len: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum GridDensity {
    Fit {
        min_width: u16,
        max_columns: usize,
        min_height: u16,
        max_height: u16,
    },
    Fixed {
        min_width: u16,
        row_height: u16,
        gap: u16,
    },
}

impl GridDensity {
    pub(crate) fn columns(self, width: u16, count: usize) -> usize {
        let (min_width, limit) = match self {
            Self::Fit {
                min_width,
                max_columns,
                ..
            } => (min_width, count.clamp(1, max_columns)),
            Self::Fixed { min_width, .. } => (min_width, usize::MAX),
        };
        usize::from((width / min_width).max(1)).min(limit)
    }

    fn row_capacity(self, height: u16, count: usize, columns: usize) -> usize {
        match self {
            Self::Fit { min_height, .. } => {
                // Keep frequently used shortcuts in view when a compact tile will fit.
                let total = count.div_ceil(columns);
                let available = usize::from(height.saturating_add(1));
                let minimum = if total.saturating_mul(usize::from(min_height + 1)) > available {
                    1
                } else {
                    min_height
                };
                (available / usize::from(minimum + 1)).min(total).max(1)
            }
            Self::Fixed { row_height, .. } => usize::from((height / row_height).max(1)),
        }
    }
}

impl GridLayout {
    pub(crate) fn measure(
        content: Rect,
        density: GridDensity,
        count: usize,
        selected: Option<usize>,
        requested: usize,
        icon_area: impl Fn(usize, Rect) -> Rect,
    ) -> Self {
        let mut columns = density.columns(content.width, count);
        let mut rows = density.row_capacity(content.height, count, columns);
        let scrollbar = (count > columns.saturating_mul(rows) && !content.is_empty())
            .then(|| Rect::new(content.right() - 1, content.y, 1, content.height));
        let width = content
            .width
            .saturating_sub(2 * u16::from(scrollbar.is_some()));
        if scrollbar.is_some() {
            columns = density.columns(width, count);
            rows = density.row_capacity(content.height, count, columns);
        }
        let visible_capacity = columns.saturating_mul(rows);
        let scroll_content_len = count.div_ceil(columns).saturating_mul(columns);
        let last_start = scroll_content_len.saturating_sub(visible_capacity) / columns;
        let mut first_row = (requested / columns).min(last_start);
        if let Some(selected) = selected.filter(|selected| *selected < count) {
            let selected_row = selected / columns;
            first_row = first_row
                .clamp(
                    selected_row.saturating_add(1).saturating_sub(rows),
                    selected_row,
                )
                .min(last_start);
        }
        let visible_start = first_row * columns;
        let columns_u16 = columns as u16;
        let rows_u16 = rows as u16;
        let (column_stride, row_stride, tile_height, horizontal_gap, stretch_last) = match density {
            GridDensity::Fit { max_height, .. } => {
                let gap = u16::from(columns > 1);
                let tile_width = width.saturating_sub(columns_u16 - 1) / columns_u16;
                let tile_height =
                    (content.height.saturating_sub(rows_u16 - 1) / rows_u16).min(max_height);
                (
                    tile_width + gap,
                    tile_height.saturating_add(1),
                    tile_height,
                    gap,
                    false,
                )
            }
            GridDensity::Fixed {
                row_height, gap, ..
            } => (
                width / columns_u16,
                row_height,
                row_height - gap,
                if columns > 1 { gap } else { 0 },
                true,
            ),
        };
        let items = (visible_start..count)
            .take(visible_capacity)
            .enumerate()
            .filter_map(|(slot, index)| {
                let column = slot % columns;
                let offset = column as u16 * column_stride;
                let x = content.x + offset;
                let y = content
                    .y
                    .saturating_add((slot / columns) as u16 * row_stride);
                let tile_width = if stretch_last && column + 1 == columns {
                    width - offset
                } else {
                    column_stride
                };
                let area = Rect::new(
                    x,
                    y,
                    tile_width.saturating_sub(horizontal_gap),
                    tile_height.min(content.bottom().saturating_sub(y)),
                );
                (!area.is_empty()).then(|| GridItemLayout {
                    index,
                    area,
                    icon_area: icon_area(index, area),
                })
            })
            .collect();
        Self {
            content,
            items,
            scrollbar,
            visible_start,
            visible_capacity,
            columns,
            scroll_content_len,
        }
    }

    pub fn entry_at(&self, point: (u16, u16)) -> Option<usize> {
        self.items
            .iter()
            .find(|item| contains_point(item.area, point.0, point.1))
            .map(|item| item.index)
    }

    pub fn drop_target(&self, point: (u16, u16)) -> Option<GridDropTarget> {
        grid_drop_target(
            self.content,
            self.items.iter().map(|item| (item.index, item.area)),
            self.scrollbar,
            point,
        )
    }

    pub fn scrollbar_offset_at(&self, point: (u16, u16)) -> Option<u16> {
        let scrollbar = self.scrollbar_layout()?;
        scrollbar.hit_test(point).then(|| {
            if scrollbar.thumb.contains(point.into()) {
                scrollbar.grab_at(point)
            } else {
                scrollbar.thumb.height / 2
            }
        })
    }

    pub fn scroll_to(&self, point: (u16, u16), grab_offset: u16) -> Option<usize> {
        let requested = self.scrollbar_layout()?.offset_at(point, grab_offset);
        Some(requested / self.columns * self.columns)
    }

    pub fn selection_within(&self, selected: usize, start: usize) -> usize {
        selected.clamp(
            start,
            start.saturating_add(self.visible_capacity.saturating_sub(1)),
        )
    }

    pub fn page_start(&self, delta: isize) -> usize {
        self.visible_start
            .saturating_add_signed(delta.saturating_mul(self.visible_capacity as isize))
            .min(
                self.scroll_content_len
                    .saturating_sub(self.visible_capacity),
            )
    }

    pub fn next_row(&self, selected: usize, count: usize, delta: isize) -> usize {
        let row = selected / self.columns;
        let last = count.saturating_sub(1);
        if (delta < 0 && row == 0) || (delta > 0 && row == last / self.columns) {
            return selected;
        }
        selected
            .saturating_add_signed(delta.saturating_mul(self.columns as isize))
            .min(last)
    }

    fn scrollbar_layout(&self) -> Option<ScrollbarLayout<()>> {
        ScrollbarLayout::new(
            (),
            self.scrollbar?,
            self.scroll_content_len,
            self.visible_capacity,
            self.visible_start,
            false,
        )
    }
}
