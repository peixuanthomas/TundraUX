use crate::{
    RenderContext,
    components::{
        Button, FormLayout, FormScrollTarget, ScrollbarLayout, Surface, TextInput,
        clipped_line as management_clipped_line, right_track,
        text_area_with_scrollbar as text_area,
    },
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use tundra_sdk::{
    help::Key as AppKey,
    management::{ColumnKind, ListCommand},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[path = "management_workspace.rs"]
mod workspace;
pub use workspace::ManagementWorkspace;

pub use crate::components::{
    form_choice_id as management_choice_id, form_control_id as management_form_control_id,
    form_field_id as management_field_id, form_field_input_area as management_field_input_area,
    form_number_buttons as management_number_buttons,
    form_permission_cells as management_permission_cells,
    form_permission_id as management_permission_id, wrapped_lines as management_wrapped_lines,
};

pub use crate::components::{
    FormChoices as ManagementChoices, FormControl as ManagementFormControl,
    FormDialog as ManagementForm, FormField as ManagementFormField,
};
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagementViewModel {
    pub workspace: Option<ManagementWorkspace>,
    pub scope_id: String,
    pub action_ids: Vec<String>,
    /// Actions before this index belong to the toolbar; the rest sit below details.
    pub detail_action_start: Option<usize>,
    pub title: String,
    pub heading: String,
    pub columns: Vec<String>,
    pub sort: Option<crate::TableSort>,
    pub column_width_limits: Vec<usize>,
    pub rows: Vec<Vec<String>>,
    pub empty_message: String,
    pub selected: usize,
    pub selected_rows: Option<Vec<usize>>,
    pub selection_mode: bool,
    pub scroll: usize,
    pub table_scroll: usize,
    pub details: String,
    pub details_scroll: u16,
    pub details_horizontal_scroll: u16,
    pub details_only: bool,
    pub details_expansion: Option<u16>,
    pub actions: Vec<(String, bool)>,
    pub action_help: Vec<String>,
    pub action_tones: Vec<crate::components::ComponentTone>,
    pub selected_action: usize,
    pub action_scroll: Option<usize>,
    pub actions_focused: bool,
    pub filter: String,
    pub filter_edit: crate::components::TextEditState,
    pub filtering: bool,
    pub status: String,
    pub loading: bool,
    pub running: bool,
    pub output: String,
    pub output_scroll: u16,
    pub terminal: bool,
    pub terminal_snapshot: Option<std::sync::Arc<crate::CommandLineTerminalSnapshot>>,
    pub form: Option<ManagementForm>,
}

impl ManagementViewModel {
    pub fn column_limits(columns: &[String], kinds: &[(&str, ColumnKind)]) -> Vec<usize> {
        if kinds.is_empty() {
            return Vec::new();
        }
        columns
            .iter()
            .map(|field| {
                match kinds
                    .iter()
                    .find(|(id, _)| *id == field.as_str())
                    .map(|(_, kind)| kind)
                {
                    Some(ColumnKind::Name) => 20,
                    Some(ColumnKind::Identifier | ColumnKind::Percentage) => 8,
                    Some(ColumnKind::ByteSize) => 12,
                    None => usize::MAX,
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementControl {
    Refresh,
    Search,
    ApplySearch,
    ClearSearch,
    Details,
    Terminal,
}
pub fn management_controls() -> Vec<(ManagementControl, String)> {
    vec![
        (
            ManagementControl::Refresh,
            format!(
                "{} {}",
                ListCommand::Refresh.shortcuts()[1].label(),
                i18n::tr!("shell-refresh")
            ),
        ),
        (
            ManagementControl::ApplySearch,
            i18n::tr!("regression-management-search"),
        ),
    ]
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementScrollTarget {
    Rows,
    Columns,
    Details,
    DetailsColumns,
    Actions,
    Output,
    FormMessage,
    FormFields,
    Choices,
    ChoiceColumns,
}
pub type ManagementScrollbar = ScrollbarLayout<ManagementScrollTarget>;

pub fn management_scrollbar(
    target: ManagementScrollTarget,
    track: Rect,
    content: usize,
    viewport: usize,
    offset: usize,
    horizontal: bool,
) -> Option<ManagementScrollbar> {
    ScrollbarLayout::new(target, track, content, viewport, offset, horizontal)
}

fn pane_inner(area: Rect) -> Rect {
    Surface::new().titled("").inner(area)
}
fn bottom_track(area: Rect) -> Rect {
    Rect::new(
        area.x,
        area.bottom().saturating_sub(1),
        area.width,
        u16::from(area.height > 0),
    )
}
pub fn management_toolbar(
    area: Rect,
    controls: &[(ManagementControl, String)],
) -> Vec<(ManagementControl, Rect)> {
    let mut x = area.x;
    let mut y = area.y;
    let mut result = Vec::new();
    for (target, label) in controls {
        let width = (label.width() as u16).saturating_add(2).min(area.width);
        if x != area.x && x.saturating_add(width) > area.right() {
            x = area.x;
            y = y.saturating_add(1);
        }
        let height = u16::from(y < area.bottom());
        result.push((*target, Rect::new(x, y.min(area.bottom()), width, height)));
        x = x.saturating_add(width).saturating_add(1);
    }
    result
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementLayout {
    pub workspace: Option<crate::components::SidebarWorkspaceLayout>,
    pub compact_actions: bool,
    pub heading: Rect,
    pub filter: Rect,
    pub filter_input: Rect,
    filter_prefix: String,
    pub controls: Vec<(ManagementControl, Rect)>,
    pub list: Rect,
    pub list_rows: Rect,
    pub list_capacity: usize,
    pub headers: Vec<(usize, Rect)>,
    pub column_widths: Vec<usize>,
    pub details: Rect,
    pub details_text: Rect,
    /// Final content geometry; `details_text` is its visible intersection.
    pub details_canvas: Rect,
    pub detail_actions_panel: Rect,
    pub detail_actions_canvas: Rect,
    pub actions_panel: Rect,
    pub actions: Vec<Rect>,
    /// Full rectangles indexed alongside `actions`, before viewport clipping.
    pub action_canvases: Vec<Rect>,
    pub primary_action_bar: crate::components::PageActionBarLayout,
    pub action_start: usize,
    pub action_previous: Rect,
    pub action_next: Rect,
    pub status: Rect,
    pub content: Rect,
    pub output_text: Rect,
    form_layout: FormLayout,
    pub scrollbars: Vec<ManagementScrollbar>,
}

impl std::ops::Deref for ManagementLayout {
    type Target = FormLayout;

    fn deref(&self) -> &Self::Target {
        &self.form_layout
    }
}

impl ManagementLayout {
    pub fn scrollbar_hit_test(&self, bar: &ManagementScrollbar, point: (u16, u16)) -> bool {
        let position = point.into();
        bar.track.contains(position)
            || (bar.hit_test(point)
                && !self
                    .choice_rows
                    .iter()
                    .any(|(_, row)| row.contains(position))
                && !self.choice_cancel.contains(position))
    }
}

fn add_text_bar(
    bars: &mut Vec<ManagementScrollbar>,
    target: ManagementScrollTarget,
    area: Rect,
    text: &str,
    offset: usize,
) {
    let length = management_wrapped_lines(text, area.width.saturating_sub(1)).len();
    if let Some(bar) = management_scrollbar(
        target,
        right_track(area),
        length,
        usize::from(area.height),
        offset,
        false,
    ) {
        bars.push(bar);
    }
}
fn management_action_rects(area: Rect, actions: &[(String, bool)], _compact: bool) -> Vec<Rect> {
    let actions = actions
        .iter()
        .enumerate()
        .map(|(index, (label, enabled))| {
            crate::components::PageAction::new(index.to_string(), label.clone())
                .with_bracketed_label(false)
                .disabled(!enabled)
        })
        .collect::<Vec<_>>();
    let bar = crate::components::PageActionBar::new("").with_actions(actions);
    let mut rects = vec![Rect::default(); bar.actions.len()];
    for action in bar
        .layout(Rect::new(
            area.x,
            area.y,
            area.width,
            bar.height(area.width).min(area.height),
        ))
        .actions
    {
        rects[action.index] = action.area;
    }
    rects
}
fn management_search_button_label(filtering: bool) -> String {
    let key = if filtering {
        AppKey::Enter
    } else {
        ListCommand::Search.shortcuts()[0]
    };
    format!(
        "{} {}",
        key.label(),
        i18n::tr!("regression-management-search")
    )
}
fn management_clear_button_label() -> String {
    format!("× [{}]", ListCommand::ClearInput.keys())
}
pub fn management_layout(main: Rect, model: &ManagementViewModel) -> ManagementLayout {
    if let Some(workspace) = model.workspace.as_ref().filter(|_| !model.terminal) {
        return workspace::layout(main, model, workspace);
    }
    management_content_layout(main, model, main, 0)
}
fn waiting_for_rows(model: &ManagementViewModel) -> bool {
    model.loading && model.rows.is_empty() && !model.terminal && model.form.is_none()
}
pub fn management_busy_visible(main: Rect, model: &ManagementViewModel) -> bool {
    waiting_for_rows(model) && !management_layout(main, model).list_rows.is_empty()
}
pub fn management_busy_visible_with_layout(
    main: Rect,
    model: &ManagementViewModel,
    layout: &ManagementLayout,
) -> bool {
    !main.is_empty() && waiting_for_rows(model) && !layout.list_rows.is_empty()
}
fn management_content_layout(
    main: Rect,
    model: &ManagementViewModel,
    form_area: Rect,
    workspace_footer: u16,
) -> ManagementLayout {
    // Very short content areas give priority to actionable controls.
    let compact_actions = model.detail_action_start.is_some()
        && main.height
            < if model
                .workspace
                .as_ref()
                .is_some_and(|workspace| workspace.navigation_actions.is_empty())
            {
                5
            } else {
                10
            }
        && !model.terminal;
    let heading = Rect::new(
        main.x,
        main.y,
        main.width,
        u16::from(!model.heading.is_empty() && !compact_actions && main.height > 2),
    );
    let header_y = heading.bottom();
    let min_filter_width = management_search_prefix(0).width() as u16 + 3;
    let refresh_width = management_controls()[0].1.width() as u16 + 2;
    let show_refresh = main.width >= refresh_width + 1 + min_filter_width;
    let refresh = Rect::new(
        main.x,
        header_y,
        if show_refresh { refresh_width } else { 0 },
        u16::from(header_y < main.bottom()),
    );
    let filter_x = if show_refresh {
        refresh.right().saturating_add(1)
    } else {
        main.x
    };
    let available = main.right().saturating_sub(filter_x);
    let clear_width = if model.filter.is_empty() {
        0
    } else {
        let width = management_clear_button_label().width() as u16 + 2;
        if available >= width + min_filter_width {
            width
        } else {
            0
        }
    };
    let clear = Rect::new(
        main.right().saturating_sub(clear_width),
        header_y,
        clear_width,
        refresh.height,
    );
    let mut controls = Vec::new();
    if show_refresh {
        controls.push((ManagementControl::Refresh, refresh));
    }
    let search_width = management_search_button_label(model.workspace.is_none() || model.filtering)
        .width() as u16
        + 2;
    let show_search = clear.x.saturating_sub(filter_x) >= search_width + min_filter_width;
    let search = Rect::new(
        clear
            .x
            .saturating_sub(if show_search { search_width } else { 0 }),
        header_y,
        if show_search { search_width } else { 0 },
        refresh.height,
    );
    if show_search {
        controls.push((ManagementControl::ApplySearch, search));
    }
    if clear_width > 0 {
        controls.push((ManagementControl::ClearSearch, clear));
    }
    let filter = Rect::new(
        filter_x,
        header_y,
        search.x.saturating_sub(filter_x),
        refresh.height,
    );
    let filter_prefix = management_search_prefix(filter.width);
    let filter_input = TextInput::borderless_edit_area(filter, &filter_prefix);
    let header_end = header_y.saturating_add(refresh.height).min(main.bottom());
    let status = Rect::new(
        main.x,
        main.bottom()
            .saturating_sub(u16::from(!compact_actions || model.workspace.is_some()))
            .max(main.y),
        main.width,
        u16::from(main.height > 0 && (!compact_actions || model.workspace.is_some())),
    );
    let detail_start = model
        .detail_action_start
        .map(|start| start.min(model.actions.len()));
    let action_capacity = if model.terminal {
        0
    } else {
        detail_start.unwrap_or_else(|| 6.min(model.actions.len()))
    };
    let action_start = if detail_start.is_some() {
        0
    } else {
        model
            .action_scroll
            .unwrap_or_else(|| {
                model
                    .selected_action
                    .saturating_sub(action_capacity.saturating_sub(1))
            })
            .min(model.actions.len().saturating_sub(action_capacity))
    };
    let paging =
        detail_start.is_none() && model.actions.len() > action_capacity && action_capacity > 0;
    let paging_width = if paging {
        let width = ListCommand::PreviousPage
            .keys()
            .width()
            .max(ListCommand::NextPage.keys().width());
        (2 * (width as u16 + 2)).min(main.width)
    } else {
        0
    };
    let action_available = main.width.saturating_sub(paging_width);
    let mut actions = Vec::new();
    let mut action_x = main.x;
    let mut action_y = header_end;
    for index in action_start..action_start + action_capacity {
        let width = (model.actions[index].0.width() as u16)
            .saturating_add(2)
            .min(if compact_actions && action_available >= 32 {
                action_available.saturating_sub(1) / 2
            } else {
                action_available
            });
        if action_x != main.x
            && action_x.saturating_add(width) > main.x.saturating_add(action_available)
        {
            action_x = main.x;
            action_y = action_y.saturating_add(1);
        }
        if action_y >= status.y {
            break;
        }
        actions.push(Rect::new(action_x, action_y, width, u16::from(width > 0)));
        action_x = action_x.saturating_add(width).saturating_add(1);
    }
    let action_height = actions
        .iter()
        .map(|rect| rect.bottom())
        .max()
        .unwrap_or(header_end)
        .saturating_sub(header_end);
    let actions_panel = Rect::new(main.x, header_end, main.width, action_height);
    let action_previous = Rect::new(
        main.right().saturating_sub(paging_width),
        header_end,
        paging_width / 2,
        u16::from(paging && header_end < status.y),
    );
    let action_next = Rect::new(
        action_previous.right(),
        header_end,
        paging_width.saturating_sub(action_previous.width),
        action_previous.height,
    );
    let content = Rect::new(
        main.x,
        actions_panel.bottom(),
        main.width,
        status.y.saturating_sub(actions_panel.bottom()),
    );
    let detail_button_rows = |width: u16| {
        if model.workspace.is_some() {
            return workspace::primary_action_bar(
                model,
                &(0..model.actions.len()).collect::<Vec<_>>(),
            )
            .height(width);
        }
        detail_start.map_or(0, |start| {
            let area = Rect::new(0, 0, width, u16::MAX);
            let rects = if model.workspace.is_some() && !compact_actions {
                workspace::action_rects(area, &model.actions[start..])
            } else {
                management_action_rects(area, &model.actions[start..], compact_actions)
            };
            rects.iter().map(|area| area.bottom()).max().unwrap_or(0)
        })
    };
    let (mut list, mut details) = if model.workspace.is_some() {
        crate::components::SidebarWorkspaceLayout::panes(content, compact_actions)
    } else if compact_actions {
        (Rect::default(), content)
    } else if main.width >= 90 {
        let available = content.width.saturating_sub(2);
        let left = available * 58 / 100;
        (
            Rect::new(content.x, content.y, left, content.height),
            Rect::new(
                content.x + left + 2,
                content.y,
                available.saturating_sub(left),
                content.height,
            ),
        )
    } else {
        let minimum_details = if detail_start.is_some() {
            detail_button_rows(content.width).saturating_add(5)
        } else {
            2
        };
        let available = content.height.saturating_sub(1);
        let list_height = (available * 3 / 4).min(available.saturating_sub(minimum_details));
        (
            Rect::new(content.x, content.y, content.width, list_height),
            Rect::new(
                content.x,
                content.y + list_height + 1,
                content.width,
                available.saturating_sub(list_height),
            ),
        )
    };
    let mut details_canvas = if compact_actions {
        details
    } else {
        crate::expand_trailing_pane(list, details, if model.details_only { 1_000 } else { 0 }).1
    };
    if !compact_actions {
        (list, details) = crate::expand_trailing_pane(
            list,
            details,
            model
                .details_expansion
                .unwrap_or(if model.details_only { 1_000 } else { 0 }),
        );
    }
    list.height = list.height.saturating_sub(workspace_footer);
    let mut detail_actions_panel = Rect::default();
    let mut detail_actions_canvas = Rect::default();
    let mut action_canvases = actions.clone();
    if let Some(start) = detail_start.filter(|_| !model.terminal) {
        let canvas_height = detail_button_rows(details_canvas.width).min(details_canvas.height);
        let height = canvas_height.min(details.height);
        details_canvas.height = details_canvas.height.saturating_sub(canvas_height);
        detail_actions_panel = Rect::new(
            details.x,
            details.bottom().saturating_sub(height),
            details.width,
            height,
        );
        detail_actions_canvas = Rect::new(
            details.right().saturating_sub(details_canvas.width),
            details.bottom().saturating_sub(canvas_height),
            details_canvas.width,
            canvas_height,
        );
        details.height = details.height.saturating_sub(height);
        actions.resize(start, Rect::default());
        action_canvases.resize(start, Rect::default());
        let rects = if model.workspace.is_some() && !compact_actions {
            workspace::action_rects(detail_actions_canvas, &model.actions[start..])
        } else {
            management_action_rects(
                detail_actions_canvas,
                &model.actions[start..],
                compact_actions,
            )
        };
        actions.extend(
            rects
                .iter()
                .map(|rect| rect.intersection(detail_actions_panel)),
        );
        action_canvases.extend(rects);
    }
    let mut column_widths = model
        .columns
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let natural = model
                .rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(|value| value.width())
                .max()
                .unwrap_or(0)
                .max(label.width() + 2)
                .max(4);
            model
                .column_width_limits
                .get(index)
                .map_or(natural, |limit| {
                    natural.min((*limit).max(label.width() + 2))
                })
                + 2
        })
        .collect::<Vec<_>>();
    if column_widths.is_empty() {
        column_widths.push(8);
    }
    let total_width = column_widths.iter().sum::<usize>();
    let horizontal = list.height > 1 && total_width > usize::from(list.width.saturating_sub(1));
    let list_rows = Rect::new(
        list.x,
        list.y.saturating_add(list.height.min(1)),
        list.width.saturating_sub(1),
        list.height.saturating_sub(1 + u16::from(horizontal)),
    );
    let mut offset = 0;
    let mut headers = Vec::new();
    for (index, width) in column_widths
        .iter()
        .copied()
        .enumerate()
        .take(model.columns.len())
    {
        let start = offset.max(model.table_scroll);
        let end = (offset + width).min(model.table_scroll + usize::from(list_rows.width));
        if start < end && list.height > 0 {
            headers.push((
                index,
                Rect::new(
                    list_rows.x + (start - model.table_scroll) as u16,
                    list.y,
                    (end - start) as u16,
                    1,
                ),
            ));
        }
        offset += width;
    }
    let list_capacity = usize::from(list_rows.height);
    details_canvas = text_area(pane_inner(details_canvas));
    let mut details_text = text_area(pane_inner(details)).intersection(details_canvas);
    let output_text = text_area(content);
    let mut scrollbars = Vec::new();
    if let Some(bar) = management_scrollbar(
        ManagementScrollTarget::Rows,
        Rect::new(
            list.right().saturating_sub(1),
            list_rows.y,
            u16::from(list.width > 0),
            list_rows.height,
        ),
        model.rows.len(),
        list_capacity,
        model.scroll,
        false,
    ) {
        scrollbars.push(bar);
    }
    if horizontal {
        if let Some(bar) = management_scrollbar(
            ManagementScrollTarget::Columns,
            bottom_track(list),
            total_width,
            usize::from(list_rows.width),
            model.table_scroll,
            true,
        ) {
            scrollbars.push(bar);
        }
    }
    if model.workspace.is_some() && model.details_only {
        let lines = management_wrapped_lines(&model.details, u16::MAX);
        let width = lines.iter().map(|line| line.width()).max().unwrap_or(0);
        if let Some(bar) = management_scrollbar(
            ManagementScrollTarget::DetailsColumns,
            bottom_track(details_text),
            width,
            usize::from(details_text.width),
            usize::from(model.details_horizontal_scroll)
                .min(width.saturating_sub(usize::from(details_canvas.width))),
            true,
        ) {
            details_text.height = details_text.height.saturating_sub(1);
            details_canvas.height = details_canvas
                .height
                .saturating_sub(u16::from(width > usize::from(details_canvas.width)));
            scrollbars.push(bar);
        }
        if let Some(bar) = management_scrollbar(
            ManagementScrollTarget::Details,
            Rect::new(
                details_text.right(),
                details_text.y,
                u16::from(pane_inner(details).width > 0),
                details_text.height,
            ),
            lines.len(),
            usize::from(details_text.height),
            usize::from(model.details_scroll).min(
                lines
                    .len()
                    .saturating_sub(usize::from(details_canvas.height)),
            ),
            false,
        ) {
            scrollbars.push(bar);
        }
    } else {
        let line_count = management_wrapped_lines(&model.details, details_canvas.width).len();
        if let Some(bar) = management_scrollbar(
            ManagementScrollTarget::Details,
            Rect::new(
                details_text.right(),
                details_text.y,
                u16::from(!details_text.is_empty()),
                details_text.height,
            ),
            line_count,
            usize::from(details_text.height),
            usize::from(model.details_scroll)
                .min(line_count.saturating_sub(usize::from(details_canvas.height))),
            false,
        ) {
            scrollbars.push(bar);
        }
    }
    if model.terminal {
        if let Some(snapshot) = &model.terminal_snapshot {
            let total = snapshot.scrollback_rows + usize::from(snapshot.rows);
            let offset = snapshot
                .scrollback_rows
                .saturating_sub(snapshot.scrollback_offset);
            if let Some(bar) = management_scrollbar(
                ManagementScrollTarget::Output,
                right_track(content),
                total,
                usize::from(snapshot.rows),
                offset,
                false,
            ) {
                scrollbars.push(bar);
            }
        } else {
            add_text_bar(
                &mut scrollbars,
                ManagementScrollTarget::Output,
                content,
                &model.output,
                usize::from(model.output_scroll),
            );
        }
    }
    let form_layout = model
        .form
        .as_ref()
        .map(|form| form.layout(form_area))
        .unwrap_or_default();
    scrollbars.extend(form_layout.scrollbars.iter().map(|bar| {
        bar.with_target(match bar.target {
            FormScrollTarget::Message => ManagementScrollTarget::FormMessage,
            FormScrollTarget::Fields => ManagementScrollTarget::FormFields,
            FormScrollTarget::Choices => ManagementScrollTarget::Choices,
            FormScrollTarget::ChoiceColumns => ManagementScrollTarget::ChoiceColumns,
        })
    }));
    ManagementLayout {
        workspace: None,
        primary_action_bar: Default::default(),
        compact_actions,
        heading,
        filter,
        filter_input,
        filter_prefix,
        controls,
        list,
        list_rows,
        list_capacity,
        headers,
        column_widths,
        details,
        details_text,
        details_canvas,
        detail_actions_panel,
        detail_actions_canvas,
        actions_panel,
        actions,
        action_canvases,
        action_start,
        action_previous,
        action_next,
        status,
        content,
        output_text,
        form_layout,
        scrollbars,
    }
}

pub fn management_control_id(model: &ManagementViewModel, control: ManagementControl) -> String {
    format!("management.control.{}.{control:?}", model.scope_id)
}
pub fn management_header_id(model: &ManagementViewModel, index: usize) -> String {
    format!(
        "management.sort.{}.{}.{:?}",
        model.scope_id, index, model.columns
    )
}
pub fn management_action_id(model: &ManagementViewModel, index: usize) -> String {
    model
        .action_ids
        .get(index)
        .cloned()
        .unwrap_or_else(|| format!("management.action.{}.{index}", model.scope_id))
}
pub fn management_action_page_id(model: &ManagementViewModel, start: usize, next: bool) -> String {
    format!("management.action-page.{}.{start}.{next}", model.scope_id)
}
pub fn management_button_regions(
    main: Rect,
    model: &ManagementViewModel,
) -> Vec<crate::components::ButtonRegion> {
    if main.is_empty() {
        return Vec::new();
    }
    management_button_regions_with_layout(main, model, &management_layout(main, model))
}
pub fn management_button_regions_with_layout(
    main: Rect,
    model: &ManagementViewModel,
    layout: &ManagementLayout,
) -> Vec<crate::components::ButtonRegion> {
    if main.is_empty() {
        return Vec::new();
    }
    let mut buttons = Vec::new();
    let mut push = |id: String, area: Rect, disabled: bool| {
        if area.width > 0 && area.height > 0 {
            buttons.push(crate::components::ButtonRegion {
                id: id.into(),
                area,
                disabled,
            });
        }
    };
    if let Some(form) = &model.form {
        return form.button_regions_in(layout);
    }
    for (control, area) in &layout.controls {
        push(
            management_control_id(model, *control),
            *area,
            *control == ManagementControl::Details
                && model.rows.is_empty()
                && model.details.is_empty(),
        );
    }
    push(
        format!("management.filter.{}", model.scope_id),
        layout.filter,
        false,
    );
    if !model.terminal {
        for (index, area) in &layout.headers {
            push(management_header_id(model, *index), *area, false);
        }
        for (offset, area) in layout.actions.iter().enumerate() {
            let index = layout.action_start + offset;
            push(
                management_action_id(model, index),
                *area,
                !model.actions[index].1,
            );
        }
        push(
            management_action_page_id(model, layout.action_start, false),
            layout.action_previous,
            layout.action_start == 0,
        );
        push(
            management_action_page_id(model, layout.action_start, true),
            layout.action_next,
            layout.action_start + layout.actions.len() >= model.actions.len(),
        );
    }
    buttons
}
fn render_text(
    frame: &mut Frame<'_>,
    area: Rect,
    text: &str,
    offset: usize,
    context: &RenderContext,
) {
    let lines = management_wrapped_lines(text, area.width);
    let offset = offset.min(lines.len().saturating_sub(usize::from(area.height)));
    frame.render_widget(
        Paragraph::new(
            lines
                .into_iter()
                .skip(offset)
                .map(Line::from)
                .collect::<Vec<_>>(),
        )
        .style(context.compatibility_theme().body_style()),
        area,
    );
}
pub fn render_management_content(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &ManagementViewModel,
    context: &RenderContext,
) {
    if !main.is_empty() {
        render_management_content_with_layout(
            frame,
            main,
            model,
            context,
            &management_layout(main, model),
        );
    }
}
pub fn render_management_content_with_layout(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &ManagementViewModel,
    context: &RenderContext,
    layout: &ManagementLayout,
) {
    if main.is_empty() {
        return;
    }
    let mut content_context = context.clone();
    if model.form.is_some() {
        // A form owns the main area's buttons. Keep the covered page visible,
        // but do not register its controls or pass pointer feedback to them.
        content_context.buttons = None;
    }
    let context = &content_context;
    let theme = context.compatibility_theme();
    let list_focused = !model.filtering
        && !model.actions_focused
        && model.form.is_none()
        && model
            .workspace
            .as_ref()
            .is_none_or(|workspace| workspace.focus == crate::components::WorkspaceFocus::List);
    if !layout.heading.is_empty() {
        frame.render_widget(
            Paragraph::new(model.heading.as_str())
                .style(theme.body_style().add_modifier(Modifier::BOLD)),
            layout.heading,
        );
    }
    if let (Some(workspace), Some(workspace_layout)) = (&model.workspace, &layout.workspace) {
        let buttons = workspace
            .navigation_actions
            .iter()
            .map(|index| {
                let mut button = Button::new(
                    management_action_id(model, *index),
                    model.actions[*index].0.clone(),
                );
                button.set_disabled(!model.actions[*index].1);
                button.set_focused(
                    model.actions_focused
                        && model.selected_action == *index
                        && model.form.is_none(),
                );
                button
            })
            .collect::<Vec<_>>();
        workspace_layout.render_navigation(frame, &buttons, workspace.active_navigation, context);
    }
    for (control, area) in &layout.controls {
        let label = match control {
            ManagementControl::ClearSearch => management_clear_button_label(),
            ManagementControl::ApplySearch => management_search_button_label(model.filtering),
            _ => management_controls()[0].1.clone(),
        };
        let mut button = Button::new(management_control_id(model, *control), label);
        button.set_disabled(
            *control == ManagementControl::Details
                && model.rows.is_empty()
                && model.details.is_empty(),
        );
        button.render_borderless_frame(frame, *area, &theme);
    }
    let mut filter = model
        .filter_edit
        .input(
            format!("management.filter.{}", model.scope_id),
            &model.filter,
        )
        .with_capture_name(i18n::tr!("management-search"))
        .with_cursor_symbol("_")
        .with_horizontal_scroll(true);
    filter.set_focused(model.filtering && model.form.is_none());
    filter.render_borderless_frame_with_prefix(frame, layout.filter, &theme, &layout.filter_prefix);
    if model.terminal {
        if let Some(snapshot) = &model.terminal_snapshot {
            super::super::command_line::render_terminal_snapshot(
                frame,
                layout.output_text,
                snapshot,
                &theme,
            );
        } else {
            render_text(
                frame,
                layout.output_text,
                &model.output,
                usize::from(model.output_scroll),
                context,
            );
        }
    } else {
        let details_focused =
            model.workspace.as_ref().is_some_and(|workspace| {
                workspace.focus == crate::components::WorkspaceFocus::Details
            }) && model.form.is_none();
        Surface::new().render_frame(frame, layout.list, context);
        Surface::new()
            .focused(details_focused)
            .titled(i18n::tr!("management-touch-details"))
            .raised(true)
            .render_frame(frame, layout.details, context);
        let details_style = theme.body_style().bg(context.theme.raised);
        Surface::new()
            .raised(true)
            .render_frame(frame, layout.actions_panel, context);
        Surface::new()
            .raised(true)
            .render_frame(frame, layout.detail_actions_panel, context);
        let table_line = |cells: &[String]| {
            cells
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    let width = layout.column_widths.get(index).copied().unwrap_or(6);
                    let value = if value.width() > width.saturating_sub(2) {
                        format!(
                            "{}…",
                            crate::components::truncate_to_terminal_width(
                                value,
                                width.saturating_sub(3)
                            )
                        )
                    } else {
                        value.clone()
                    };
                    format!(
                        "{}{}",
                        value,
                        " ".repeat(width.saturating_sub(value.width()))
                    )
                })
                .collect::<String>()
        };
        let mut lines = vec![Line::styled(
            table_line(&model.columns),
            theme.title_style().bg(context.theme.surface),
        )];
        if crate::automation::enabled() {
            let _table = crate::automation::scope(
                &format!("management.rows.{}", model.scope_id),
                "table",
                &model.title,
                layout.list,
            );
            for (index, row) in model
                .rows
                .iter()
                .enumerate()
                .skip(model.scroll)
                .take(layout.list_capacity)
            {
                let row_area = Rect::new(
                    layout.list_rows.x,
                    layout.list_rows.y + (index - model.scroll) as u16,
                    layout.list_rows.width,
                    1,
                );
                let _row = crate::automation::scope(&format!("row.{index}"), "row", "", row_area);
                crate::automation::control(
                    "select",
                    "listitem",
                    "",
                    row_area,
                    crate::components::ComponentState {
                        selected: model
                            .selected_rows
                            .as_ref()
                            .map_or(index == model.selected, |rows| rows.contains(&index)),
                        focused: index == model.selected && list_focused,
                        ..Default::default()
                    },
                    &["click", "double_click"],
                );
                for (column, header) in &layout.headers {
                    if let Some(value) = row.get(*column) {
                        crate::automation::control(
                            &format!("cell.{column}"),
                            "cell",
                            value,
                            Rect::new(header.x, row_area.y, header.width, 1),
                            Default::default(),
                            &[],
                        );
                    }
                }
            }
        }
        for (index, row) in model
            .rows
            .iter()
            .enumerate()
            .skip(model.scroll)
            .take(layout.list_capacity)
        {
            let row_area = Rect::new(
                layout.list_rows.x,
                layout.list_rows.y + (index - model.scroll) as u16,
                layout.list_rows.width,
                1,
            );
            let state = crate::components::ComponentState {
                selected: model
                    .selected_rows
                    .as_ref()
                    .map_or(index == model.selected, |rows| rows.contains(&index)),
                focused: index == model.selected && list_focused,
                hovered: context
                    .buttons
                    .as_ref()
                    .and_then(|buttons| buttons.hover_position)
                    .is_some_and(|(x, y)| crate::components::contains_point(row_area, x, y)),
                ..Default::default()
            };
            let style = crate::components::row_style(state, &theme, context.theme.surface);
            frame.buffer_mut().set_style(
                row_area,
                Style::default().bg(style.bg.unwrap_or(context.theme.surface)),
            );
            lines.push(Line::styled(table_line(row), style));
        }
        let area = Rect::new(
            layout.list_rows.x,
            layout.list.y,
            layout.list_rows.width,
            layout.list_rows.height.saturating_add(1),
        );
        frame.render_widget(
            Paragraph::new(lines).scroll((0, model.table_scroll.min(u16::MAX as usize) as u16)),
            area.intersection(layout.list),
        );
        if model.rows.is_empty() {
            if model.loading {
                let area = layout.list_rows;
                frame.render_widget(
                    Paragraph::new(crate::BusyIndicator::from_motion(context.motion).label(
                        &i18n::tr!("management-loading"),
                        area.width,
                        context,
                    )),
                    area,
                );
            } else {
                let message = if model.empty_message.is_empty() {
                    i18n::tr!("management-empty")
                } else {
                    model.empty_message.clone()
                };
                frame.render_widget(
                    Paragraph::new(message)
                        .style(Style::default().fg(context.theme.muted))
                        .wrap(ratatui::widgets::Wrap { trim: true }),
                    layout.list_rows,
                );
            }
        }
        for (index, area) in &layout.headers {
            let label = model.sort.map_or_else(
                || model.columns[*index].clone(),
                |sort| sort.label(*index, &model.columns[*index]),
            );
            let hidden = model
                .table_scroll
                .saturating_sub(layout.column_widths[..*index].iter().sum());
            let mut cells = 0;
            let label = label
                .chars()
                .filter(|c| {
                    let visible = cells >= hidden;
                    cells += c.width().unwrap_or(0);
                    visible
                })
                .collect::<String>();
            Button::new(
                management_header_id(model, *index),
                crate::table_sort::table_header_text(&label, area.width),
            )
            .with_background(context.theme.surface)
            .with_bracketed_label(false)
            .render_borderless_frame(frame, *area, &theme);
        }
        if model.workspace.is_some() && model.details_only {
            let offset = |target| {
                layout
                    .scrollbars
                    .iter()
                    .find(|bar| bar.target == target)
                    .map_or(0, |bar| bar.offset.min(u16::MAX as usize) as u16)
            };
            let rows = usize::from(offset(ManagementScrollTarget::Details))
                + usize::from(
                    layout
                        .details_text
                        .y
                        .saturating_sub(layout.details_canvas.y),
                );
            let columns = usize::from(offset(ManagementScrollTarget::DetailsColumns))
                + usize::from(
                    layout
                        .details_text
                        .x
                        .saturating_sub(layout.details_canvas.x),
                );
            frame.render_widget(
                Paragraph::new(
                    management_wrapped_lines(&model.details, u16::MAX)
                        .into_iter()
                        .skip(rows)
                        .take(usize::from(layout.details_text.height))
                        .map(|line| {
                            Line::from(management_clipped_line(
                                &line,
                                columns,
                                layout.details_text.width,
                            ))
                        })
                        .collect::<Vec<_>>(),
                )
                .style(details_style),
                layout.details_text,
            );
        } else {
            let lines = management_wrapped_lines(&model.details, layout.details_canvas.width);
            let offset = usize::from(model.details_scroll).min(
                lines
                    .len()
                    .saturating_sub(usize::from(layout.details_canvas.height)),
            );
            let rows = offset
                + usize::from(
                    layout
                        .details_text
                        .y
                        .saturating_sub(layout.details_canvas.y),
                );
            let columns = usize::from(
                layout
                    .details_text
                    .x
                    .saturating_sub(layout.details_canvas.x),
            );
            frame.render_widget(
                Paragraph::new(
                    lines
                        .into_iter()
                        .skip(rows)
                        .take(usize::from(layout.details_text.height))
                        .map(|line| {
                            Line::from(management_clipped_line(
                                &line,
                                columns,
                                layout.details_text.width,
                            ))
                        })
                        .collect::<Vec<_>>(),
                )
                .style(details_style),
                layout.details_text,
            );
        }
        for (offset, area) in layout.actions.iter().enumerate() {
            let index = layout.action_start + offset;
            if model
                .workspace
                .as_ref()
                .is_some_and(|workspace| workspace.navigation_actions.contains(&index))
                && layout.workspace.is_some()
            {
                continue;
            }
            if let Some((label, enabled)) = model.actions.get(index) {
                let canvas = layout.action_canvases.get(offset).copied().unwrap_or(*area);
                let hidden = usize::from(area.x.saturating_sub(canvas.x));
                let label = management_wrapped_lines(label, canvas.width)
                    .into_iter()
                    .skip(usize::from(area.y.saturating_sub(canvas.y)))
                    .map(|line| management_clipped_line(&line, hidden, area.width))
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut button = Button::new(management_action_id(model, index), label)
                    .with_bracketed_label(false);
                if model.action_tones.get(index) == Some(&crate::components::ComponentTone::Danger)
                {
                    button = button.with_emphasis(crate::components::ButtonEmphasis::Danger);
                } else if model
                    .workspace
                    .as_ref()
                    .is_some_and(|workspace| workspace.primary_actions.first() == Some(&index))
                {
                    button = button.with_emphasis(crate::components::ButtonEmphasis::Primary);
                }
                button.set_disabled(!enabled);
                button.state.selected =
                    model.form.is_none() && model.actions_focused && model.selected_action == index;
                button.render_borderless_frame(frame, *area, &theme);
            }
        }
        for (area, next, disabled) in [
            (layout.action_previous, false, layout.action_start == 0),
            (
                layout.action_next,
                true,
                layout.action_start + layout.actions.len() >= model.actions.len(),
            ),
        ] {
            if area.height > 0 {
                let mut button = Button::new(
                    management_action_page_id(model, layout.action_start, next),
                    if next {
                        ListCommand::NextPage
                    } else {
                        ListCommand::PreviousPage
                    }
                    .keys(),
                );
                button.set_disabled(disabled);
                button.render_borderless_frame(frame, area, &theme);
            }
        }
    }
    for bar in &layout.scrollbars {
        let show = if model.terminal {
            bar.target == ManagementScrollTarget::Output
        } else {
            matches!(
                bar.target,
                ManagementScrollTarget::Rows
                    | ManagementScrollTarget::Columns
                    | ManagementScrollTarget::Details
                    | ManagementScrollTarget::DetailsColumns
                    | ManagementScrollTarget::Actions
            )
        };
        if show {
            bar.render(frame, context);
        }
    }
    frame.render_widget(
        Paragraph::new(model.status.clone()).style(theme.muted_style()),
        layout.status,
    );
}
pub fn render_management_overlay(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &ManagementViewModel,
    context: &RenderContext,
) {
    if !main.is_empty() && model.form.is_some() {
        render_management_overlay_with_layout(
            frame,
            main,
            model,
            context,
            &management_layout(main, model),
        );
    }
}
pub fn render_management_overlay_with_layout(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &ManagementViewModel,
    context: &RenderContext,
    layout: &ManagementLayout,
) {
    if main.is_empty() {
        return;
    }
    let Some(form) = &model.form else {
        return;
    };
    let mut context = context.clone();
    if let Some(buttons) = &mut context.buttons {
        buttons.block_button_hover(|point| {
            layout
                .scrollbars
                .iter()
                .any(|bar| layout.scrollbar_hit_test(bar, point))
        });
    }
    form.render_in(frame, layout, &context);
}

fn management_search_prefix(width: u16) -> String {
    let label = format!("{} ", i18n::tr!("management-search"));
    if usize::from(width) >= label.width() + 5 {
        label
    } else {
        "⌕ ".into()
    }
}
