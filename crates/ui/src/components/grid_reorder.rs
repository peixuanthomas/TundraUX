use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::{ScrollbarOrientation, contains_point, truncate_to_terminal_width};
use crate::TundraTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDropSide {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridDropTarget {
    pub item_index: usize,
    pub side: GridDropSide,
}

impl GridDropTarget {
    pub const fn insertion_index(self) -> usize {
        match self.side {
            GridDropSide::Before => self.item_index,
            GridDropSide::After => self.item_index.saturating_add(1),
        }
    }

    pub fn indicator(self, area: Rect) -> Rect {
        let x = match self.side {
            GridDropSide::Before => area.x,
            GridDropSide::After => area.right().saturating_sub(1),
        };
        Rect::new(x, area.y, u16::from(area.width > 0), area.height)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridDrag {
    source: String,
    target: Option<tundra_sdk::grid::Placement>,
}

impl GridDrag {
    pub fn new(source: String) -> Self {
        Self {
            source,
            target: None,
        }
    }

    pub fn update(
        &mut self,
        hit: Option<GridDropTarget>,
        id_at: impl FnOnce(usize) -> Option<String>,
    ) {
        self.target = Self::placement(hit, id_at);
    }

    pub fn indicator(
        &self,
        index_of: impl FnOnce(&str) -> Option<usize>,
    ) -> Option<GridDropTarget> {
        let target = self.target.as_ref()?;
        Some(GridDropTarget {
            item_index: index_of(&target.neighbor)?,
            side: if target.after {
                GridDropSide::After
            } else {
                GridDropSide::Before
            },
        })
    }

    pub fn finish(
        self,
        hit: Option<GridDropTarget>,
        id_at: impl FnOnce(usize) -> Option<String>,
    ) -> Option<tundra_sdk::grid::Event> {
        let target = self.target?;
        // A refresh between the last drag event and release can replace the tile under the pointer.
        (Self::placement(hit, id_at).as_ref() == Some(&target)).then_some(
            tundra_sdk::grid::Event::Move {
                id: self.source,
                target,
            },
        )
    }

    fn placement(
        hit: Option<GridDropTarget>,
        id_at: impl FnOnce(usize) -> Option<String>,
    ) -> Option<tundra_sdk::grid::Placement> {
        let hit = hit?;
        Some(tundra_sdk::grid::Placement {
            neighbor: id_at(hit.item_index)?,
            after: hit.side == GridDropSide::After,
        })
    }
}

pub(crate) fn grid_drop_target(
    content: Rect,
    items: impl Iterator<Item = (usize, Rect)>,
    scrollbar: Option<Rect>,
    point: (u16, u16),
) -> Option<GridDropTarget> {
    if !contains_point(content, point.0, point.1)
        || scrollbar.is_some_and(|area| ScrollbarOrientation::VerticalRight.hit_test(area, point))
    {
        return None;
    }
    let (x, y) = point;
    let items = items.collect::<Vec<_>>();
    let mut row_end = None;
    for &(index, area) in &items {
        if y >= area.y && y < area.bottom() {
            if x < area.x.saturating_add(area.width / 2) {
                return Some(GridDropTarget {
                    item_index: index,
                    side: GridDropSide::Before,
                });
            }
            row_end = Some(GridDropTarget {
                item_index: index,
                side: GridDropSide::After,
            });
        }
    }
    if row_end.is_some() {
        return row_end;
    }
    // Row gaps insert before the following row, including on scrolled grids.
    if let Some(&(index, _)) = items.iter().find(|(_, area)| y < area.y) {
        return Some(GridDropTarget {
            item_index: index,
            side: GridDropSide::Before,
        });
    }
    items.last().map(|&(index, _)| GridDropTarget {
        item_index: index,
        side: GridDropSide::After,
    })
}

pub(crate) fn render_grid_drop_indicator(frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
    for y in area.y..area.bottom() {
        frame.render_widget(
            Paragraph::new("┃").style(theme.title_style().fg(theme.button_accent_color())),
            Rect::new(area.x, y, area.width, 1),
        );
    }
}

pub(crate) fn grid_drag_label(label: &str, width: u16, style: Style) -> Line<'static> {
    // Leave the tile edges available for the insertion line when the label fits.
    let label_width = width - 2 * u16::from(width > 4);
    let marker = if label_width > 3 { "# " } else { "#" };
    let label =
        truncate_to_terminal_width(label, usize::from(label_width).saturating_sub(marker.len()));
    Line::from(vec![
        Span::styled(marker, style.remove_modifier(Modifier::UNDERLINED)),
        Span::styled(label, style),
    ])
    .centered()
}
