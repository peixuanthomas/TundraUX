use crate::{RenderContext, components::Button};
use ratatui::{
    Frame,
    layout::{HorizontalAlignment, Rect},
};
use std::cmp::Ordering;

pub fn table_header_areas(area: Rect, widths: &[u16]) -> Vec<(usize, Rect)> {
    let mut x = area.x;
    widths
        .iter()
        .enumerate()
        .filter_map(|(index, width)| {
            let rect = Rect::new(
                x.min(area.right()),
                area.y,
                (*width).min(area.right().saturating_sub(x)),
                u16::from(area.height > 0),
            );
            x = x.saturating_add(*width);
            (!rect.is_empty()).then_some((index, rect))
        })
        .collect()
}

pub fn equal_table_widths(width: u16, count: usize) -> Vec<u16> {
    if count == 0 {
        return Vec::new();
    }
    let base = usize::from(width) / count;
    (0..count)
        .map(|i| (base + usize::from(i < usize::from(width) % count)) as u16)
        .collect()
}

/// Wrap full labels, then align each row against the right edge.
pub fn right_aligned_actions(area: Rect, widths: &[u16]) -> Vec<Rect> {
    let mut x = area.x;
    let mut y = area.y;
    let mut result = Vec::new();
    for width in widths {
        let width = (*width).min(area.width);
        if x > area.x && x.saturating_add(width) > area.right() {
            x = area.x;
            y = y.saturating_add(1);
        }
        result.push(Rect::new(
            x,
            y.min(area.bottom()),
            width,
            u16::from(y < area.bottom()),
        ));
        x = x.saturating_add(width).saturating_add(1);
    }
    for row in area.y..y.saturating_add(1).min(area.bottom()) {
        let end = result
            .iter()
            .filter(|r| r.y == row)
            .map(|r| r.right())
            .max()
            .unwrap_or(area.right());
        for rect in result.iter_mut().filter(|r| r.y == row) {
            rect.x += area.right().saturating_sub(end);
        }
    }
    result
}

pub fn render_table_headers(
    frame: &mut Frame<'_>,
    areas: &[(usize, Rect)],
    labels: &[String],
    sort: Option<TableSort>,
    id: &str,
    context: &RenderContext,
) {
    let theme = context.compatibility_theme();
    for (column, area) in areas {
        if let Some(label) = labels.get(*column) {
            let label = sort.map_or_else(|| label.clone(), |sort| sort.label(*column, label));
            Button::new(
                format!("{id}.sort.{column}"),
                table_header_text(&label, area.width),
            )
            .with_background(context.theme.raised)
            .with_label_alignment(HorizontalAlignment::Left)
            .render_borderless_frame(frame, *area, &theme);
        }
    }
}

// Pad to replace any header already drawn by the table underneath it.
pub(crate) fn table_header_text(label: &str, width: u16) -> String {
    use crate::components::{terminal_width, truncate_to_terminal_width};
    let width = usize::from(width);
    let arrow = [" ▲", " ▼", " ↑", " ↓"]
        .into_iter()
        .find(|arrow| label.ends_with(arrow));
    let text = if let Some(arrow) = arrow.filter(|_| width >= 2) {
        format!(
            "{}{}",
            truncate_to_terminal_width(label.strip_suffix(arrow).unwrap(), width - 2),
            arrow
        )
    } else {
        truncate_to_terminal_width(label, width)
    };
    let padding = width.saturating_sub(terminal_width(&text));
    format!("{text}{}", " ".repeat(padding))
}

/// A column selection shared by the built-in list pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableSort {
    pub column: usize,
    pub descending: bool,
}

impl TableSort {
    /// Reversing keeps the active column. Cycling starts at the first column.
    pub fn next_column(current: Option<usize>, count: usize, reverse: bool) -> Option<usize> {
        if count == 0 {
            return None;
        }
        Some(match current.filter(|&column| column < count) {
            Some(column) if reverse => column,
            Some(column) => (column + 1) % count,
            None => 0,
        })
    }

    pub(crate) fn sort_indices<'a>(
        self,
        order: &mut [usize],
        cells: impl Fn(usize) -> &'a [String],
    ) {
        order.sort_by(|&a, &b| self.compare_rows(cells(a), cells(b)));
    }

    /// Move whole records, never just the displayed cells, and retain selection.
    pub fn reorder<T>(self, rows: &mut Vec<T>, cells: &[Vec<String>], selected: &mut usize) {
        if rows.len() != cells.len() {
            return;
        }
        let mut order = (0..rows.len()).collect::<Vec<_>>();
        self.sort_indices(&mut order, |index| &cells[index]);
        *selected = order
            .iter()
            .position(|index| index == selected)
            .unwrap_or(0);
        let mut original = std::mem::take(rows)
            .into_iter()
            .map(Some)
            .collect::<Vec<_>>();
        *rows = order
            .into_iter()
            .map(|index| original[index].take().unwrap())
            .collect();
    }

    pub fn toggle(current: Option<Self>, column: usize) -> Self {
        Self {
            column,
            descending: current.is_some_and(|sort| sort.column == column && !sort.descending),
        }
    }

    pub fn label(self, column: usize, label: &str) -> String {
        if self.column == column {
            format!("{label} {}", if self.descending { "▼" } else { "▲" })
        } else {
            label.to_owned()
        }
    }

    pub fn order(self, order: Ordering) -> Ordering {
        if self.descending {
            order.reverse()
        } else {
            order
        }
    }

    pub fn compare(self, left: &str, right: &str) -> Ordering {
        self.order(compare_table_cells(left, right))
    }

    pub fn compare_rows(self, left: &[String], right: &[String]) -> Ordering {
        self.compare(
            left.get(self.column).map_or("", String::as_str),
            right.get(self.column).map_or("", String::as_str),
        )
    }
}

pub use tundra_sdk::grid::compare_table_cells;
