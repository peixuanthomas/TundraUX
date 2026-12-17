use ratatui::layout::Rect;
use tundra_sdk::{ListDetail, Record};

use super::commands::{CommandId, Commands};
use super::{Focus, ListDetailController, Overlay};
use crate::components::{
    ButtonRegion, ComponentTone, PageActionBar, PageActionBarLayout, PageActionStatus, Scrollbar,
    ScrollbarLayout, SidebarWorkspaceLayout, right_track, terminal_width, wrapped_lines,
};
use crate::{equal_table_widths, table_header_areas};

pub(super) const SEARCH_PREFIX: &str = "⌕ ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Command(CommandId),
    Search,
    Sort(usize),
    Row(String),
    Details,
}

impl Target {
    pub(super) fn focus(&self) -> Focus {
        match self {
            Self::Command(CommandId::Category(_)) => Focus::Categories,
            Self::Command(id) => Focus::Command(id.clone()),
            Self::Search => Focus::Search,
            Self::Sort(_) | Self::Row(_) => Focus::List,
            Self::Details => Focus::Details,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub(super) target: Target,
    pub(super) area: Rect,
    pub(super) enabled: bool,
}

impl Hit {
    pub(super) fn region(&self, page: &str) -> ButtonRegion {
        let id = match &self.target {
            Target::Command(command) => command.control_id(page),
            Target::Sort(index) => format!("{page}.sort.{index}"),
            Target::Search => format!("{page}.filter"),
            Target::Row(id) => format!("{page}.row.{id}"),
            Target::Details => format!("{page}.details"),
        };
        ButtonRegion {
            id: id.into(),
            area: self.area,
            disabled: !self.enabled,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScrollLayout {
    pub(super) viewport: Rect,
    pub(super) scrollbar: Option<ScrollbarLayout<()>>,
    pub(super) bar: Scrollbar,
}

impl ScrollLayout {
    fn new(region: Rect, len: usize, offset: usize) -> Self {
        let height = usize::from(region.height);
        let max = len.saturating_sub(height);
        let scrollbar = (region.width >= 3)
            .then(|| ScrollbarLayout::new((), right_track(region), len, height, offset, false))
            .flatten();
        let viewport = if scrollbar.is_some() {
            Rect {
                width: region.width - 2,
                ..region
            }
        } else {
            region
        };
        Self {
            viewport,
            scrollbar,
            bar: Scrollbar::new(len, height, offset.min(max)),
        }
    }

    pub(super) fn max(self) -> usize {
        self.bar.content_len.saturating_sub(self.bar.viewport_len)
    }
}

pub(super) struct ViewLayout {
    pub(super) sidebar: SidebarWorkspaceLayout,
    pub(super) active_category: usize,
    pub(super) search: Rect,
    pub(super) refresh: Rect,
    pub(super) list: Rect,
    pub(super) headers: Vec<(usize, Rect)>,
    pub(super) widths: Vec<u16>,
    pub(super) rows: ScrollLayout,
    pub(super) detail: Rect,
    pub(super) detail_title: String,
    pub(super) detail_scroll: ScrollLayout,
    pub(super) detail_lines: Vec<String>,
    pub(super) bar: PageActionBar,
    pub(super) footer: PageActionBarLayout,
    pub(super) hits: Vec<Hit>,
    pub(super) focus_order: Vec<Focus>,
}

impl ViewLayout {
    pub(super) fn hit(&self, point: (u16, u16)) -> Option<&Hit> {
        self.hits.iter().find(|hit| hit.area.contains(point.into()))
    }

    pub(super) fn search_edit_area(&self) -> Rect {
        let prefix = terminal_width(SEARCH_PREFIX).min(usize::from(self.search.width)) as u16;
        Rect::new(
            self.search.x + prefix,
            self.search.y,
            self.search.width - prefix,
            self.search.height,
        )
    }
}

impl ListDetailController {
    pub(super) fn layout(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        area: Rect,
    ) -> ViewLayout {
        let full = self.full_details();
        let labels = commands
            .categories
            .iter()
            .map(|item| item.label.clone())
            .collect::<Vec<_>>();
        let active_category = commands
            .categories
            .iter()
            .position(|command| matches!(&command.id, CommandId::Category(id) if id == page.active))
            .unwrap_or(0);
        let sidebar = SidebarWorkspaceLayout::scrollable(
            area,
            if full { &[] } else { &labels },
            active_category,
        );
        let content = sidebar.content;

        let footer_commands = commands.footer(content.width, full);
        let selected = match &self.focus {
            Focus::Command(id) => Some(id.control_id(page.id).into()),
            _ => None,
        };
        let bar = PageActionBar::new("")
            .with_actions(
                footer_commands
                    .iter()
                    .map(|command| {
                        command
                            .action(page.id)
                            .latched(command.id == CommandId::Select && self.mode)
                    })
                    .collect(),
            )
            .with_selected(selected)
            .with_status(vec![PageActionStatus {
                text: self.status_text(page, commands),
                tone: if page.loading {
                    ComponentTone::Accent
                } else {
                    ComponentTone::Muted
                },
            }]);
        let footer_capacity = content.height.div_ceil(2);
        let mut footer = bar.layout(Rect::new(
            content.x,
            content.bottom() - footer_capacity,
            content.width,
            footer_capacity,
        ));
        if let Some(status) = footer.status.first_mut() {
            let bottom = footer.area.bottom().saturating_sub(1);
            let width = footer
                .actions
                .iter()
                .filter(|action| action.area.contains((action.area.x, bottom).into()))
                .map(|action| action.area.x.saturating_sub(content.x).saturating_sub(2))
                .min()
                .unwrap_or(content.width);
            if width >= 32 && status.y < bottom {
                *status = Rect::new(content.x, bottom, width, 1);
                footer.area.y += 1;
                footer.area.height -= 1;
            }
        }

        let toolbar_height = u16::from(!full && footer.area.y > content.y);
        let refresh_width = commands.refresh.as_ref().map_or(0, |command| {
            command.width().min(usize::from(content.width / 2)) as u16
        });
        let refresh = Rect::new(
            content.right() - refresh_width,
            content.y,
            refresh_width,
            toolbar_height,
        );
        let search = Rect::new(
            content.x,
            content.y,
            content
                .width
                .saturating_sub(refresh_width + 2 * u16::from(refresh_width > 0)),
            toolbar_height,
        );
        let body_y = content.y
            + toolbar_height
            + u16::from(toolbar_height > 0 && footer.area.y.saturating_sub(content.y) >= 5);
        let body = Rect::new(
            content.x,
            body_y,
            content.width,
            footer.area.y.saturating_sub(body_y),
        );
        let wide = body.width >= 92;
        let (list, detail) = if full || wide {
            SidebarWorkspaceLayout::panes(body, full)
        } else {
            let summary = (body.height / 3).min(4);
            let gap = u16::from(summary > 0 && body.height >= 4);
            let list = Rect {
                height: body.height - summary - gap,
                ..body
            };
            (
                list,
                Rect::new(body.x, list.bottom() + gap, body.width, summary),
            )
        };

        let header_height = u16::from(list.height > 0 && !page.columns.is_empty());
        let row_area = Rect::new(
            list.x,
            list.y + header_height,
            list.width,
            list.height - header_height,
        );
        let visible = usize::from(row_area.height);
        if !full {
            if self.reveal_current && visible > 0 {
                if let Some(position) = self.current_position() {
                    self.list_scroll = self
                        .list_scroll
                        .clamp(position.saturating_add(1).saturating_sub(visible), position);
                }
                self.reveal_current = false;
            }
            self.list_scroll = self
                .list_scroll
                .min(self.order.len().saturating_sub(visible));
            self.list_viewport = visible;
            let top = self.record(page, self.list_scroll).map(|record| &record.id);
            if self.top_record.as_ref() != top {
                self.top_record = top.cloned();
            }
        }
        let rows = ScrollLayout::new(row_area, page.rows.len(), self.list_scroll);
        let table = Rect {
            width: rows.viewport.width,
            ..list
        };
        let marker = u16::from(page.multi && (self.mode || page.selection.batch.is_some()))
            * table.width.min(5);
        let mut widths = column_widths(page.columns, table.width.saturating_sub(marker));
        let headers = table_header_areas(
            Rect::new(
                table.x + marker,
                table.y,
                table.width - marker,
                header_height,
            ),
            &widths,
        );
        if marker > 0 {
            widths.insert(0, marker);
        }

        let record = self
            .current_position()
            .and_then(|index| self.record(page, index));
        let (detail_title, detail_text) = record.map_or_else(
            || (String::new(), String::new()),
            |record| detail_content(record, full || wide),
        );
        let detail_body = Rect::new(
            detail.x + u16::from(detail.width >= 2),
            detail.y + u16::from(detail.height > 0),
            detail.width.saturating_sub(2),
            detail.height.saturating_sub(1),
        );
        let offset = if full {
            &mut self.details_scroll
        } else {
            &mut self.summary_scroll
        };
        let mut detail_lines = if detail_text.is_empty() || detail_body.is_empty() {
            Vec::new()
        } else {
            wrapped_lines(&detail_text, detail_body.width)
        };
        let mut detail_scroll = ScrollLayout::new(detail_body, detail_lines.len(), *offset);
        if detail_scroll.scrollbar.is_some() {
            detail_lines = wrapped_lines(&detail_text, detail_scroll.viewport.width);
            detail_scroll = ScrollLayout::new(detail_body, detail_lines.len(), *offset);
        }
        *offset = detail_scroll.bar.offset;

        let mut hits = Vec::new();
        let mut focus_order = Vec::new();
        let mut control = |target: Target, area: Rect, enabled: bool, tab_stop: bool| {
            if area.is_empty() {
                return;
            }
            let focus = target.focus();
            if enabled && tab_stop && !focus_order.contains(&focus) {
                focus_order.push(focus);
            }
            hits.push(Hit {
                target,
                area,
                enabled,
            });
        };
        for (command, &nav) in commands.categories.iter().zip(&sidebar.navigation) {
            control(
                Target::Command(command.id.clone()),
                nav,
                command.enabled(),
                true,
            );
        }
        control(Target::Search, search, true, true);
        if let Some(command) = &commands.refresh {
            control(
                Target::Command(command.id.clone()),
                refresh,
                command.enabled(),
                true,
            );
        }
        for &(index, area) in &headers {
            control(Target::Sort(index), area, true, false);
        }
        if !full {
            for (offset, position) in (self.list_scroll..self.order.len())
                .take(visible)
                .enumerate()
            {
                let record = self.record(page, position).unwrap();
                let row = Rect::new(table.x, rows.viewport.y + offset as u16, table.width, 1);
                control(Target::Row(record.id.clone()), row, true, true);
            }
        }
        control(
            Target::Details,
            detail_scroll.viewport,
            !detail_lines.is_empty(),
            full || detail_scroll.max() > 0,
        );
        let mut action_order = footer.actions.iter().collect::<Vec<_>>();
        action_order.sort_unstable_by_key(|action| (action.area.y, action.area.x));
        for action in action_order {
            control(
                Target::Command(footer_commands[action.index].id.clone()),
                action.area,
                action.enabled,
                true,
            );
        }

        ViewLayout {
            sidebar,
            active_category,
            search,
            refresh,
            list,
            headers,
            widths,
            rows,
            detail,
            detail_title,
            detail_scroll,
            detail_lines,
            bar,
            footer,
            hits,
            focus_order,
        }
    }

    fn status_text(&self, page: &ListDetail<'_>, commands: &Commands) -> String {
        let count = page
            .multi
            .then(|| {
                page.selection
                    .batch
                    .as_ref()
                    .map_or(usize::from(page.selection.current.is_some()), |batch| {
                        batch.len()
                    })
            })
            .map(|count| i18n::tr!("sdk-ui-selected", count = count));
        let reason = self.hovered.as_ref().and_then(|hit| {
            if let Target::Command(id) = &hit.target {
                commands
                    .all()
                    .find(|command| &command.id == id)?
                    .disabled
                    .clone()
            } else {
                None
            }
        });
        let status = reason
            .or_else(|| page.status.as_ref().map(|status| status.render_current()))
            .or_else(|| page.loading.then(|| i18n::tr!("sdk-ui-loading")));
        match (count, status) {
            (Some(left), Some(right)) => {
                i18n::tr!("sdk-ui-inline-join", left = left, right = right)
            }
            (Some(text), None) | (None, Some(text)) => text,
            (None, None) => String::new(),
        }
    }

    pub(super) fn overlay_area(&self, area: Rect) -> Rect {
        let (width, height) = match self.overlay.as_ref() {
            Some(Overlay::Menu(menu)) => {
                let preferred = menu.preferred_area(area.x, area.y, area);
                (preferred.width, preferred.height)
            }
            Some(Overlay::Choice(_)) => (
                area.width.min(72),
                area.height.min(self.choice.as_ref().map_or(8, |choice| {
                    u16::try_from(choice.items.len().saturating_add(7))
                        .unwrap_or(u16::MAX)
                        .max(8)
                })),
            ),
            _ => return area,
        };
        Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        )
    }
}

fn column_widths(labels: &[String], width: u16) -> Vec<u16> {
    if labels.len() <= 1 {
        return vec![width];
    }
    let mut widths = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            terminal_width(label).clamp(4, 16) as u16 + 2 * u16::from(index + 1 < labels.len())
        })
        .collect::<Vec<_>>();
    widths[0] = widths[0].max(10);
    let used = widths
        .iter()
        .map(|width| usize::from(*width))
        .sum::<usize>();
    if used > usize::from(width) {
        return equal_table_widths(width, labels.len());
    }
    let last = widths.len() - 1;
    let mut spare = width - used as u16;
    let leading = (spare.saturating_mul(2) / 3).min(28u16.saturating_sub(widths[0]));
    widths[0] += leading;
    spare -= leading;
    let extra = (usize::from(spare) / last).min(4) as u16;
    for column in &mut widths[1..last] {
        *column += extra;
        spare -= extra;
    }
    widths[last] += spare;
    widths
}

fn detail_content(record: &Record, expanded: bool) -> (String, String) {
    let summary = record.summary.trim();
    let primary = record.cells.first().map_or("", |value| value.trim());
    let mut title = primary.to_owned();
    if !expanded {
        for value in record.cells.iter().skip(1).map(|value| value.trim()) {
            if !value.is_empty() && value != summary && value != primary {
                title = if title.is_empty() {
                    value.to_owned()
                } else {
                    i18n::tr!("sdk-ui-inline-join", left = title, right = value)
                };
            }
        }
    }
    let mut text = if summary == primary {
        String::new()
    } else {
        summary.to_owned()
    };
    if expanded || text.is_empty() {
        let fields = record.details.iter().filter(|(label, value)| {
            let value = value.trim();
            !label.is_empty() && !value.is_empty() && value != summary && value != primary
        });
        for (label, value) in fields.take(if expanded { usize::MAX } else { 1 }) {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&i18n::tr!(
                "sdk-ui-detail-field",
                label = label,
                value = value
            ));
        }
    }
    if title.is_empty() && !text.is_empty() {
        title = i18n::tr!("sdk-ui-details");
    }
    (title, text)
}
