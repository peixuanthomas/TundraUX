use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::widgets::Paragraph;

use super::{DefaultAppsViewModel, Focus};
use crate::RenderContext;
use crate::components::{
    Button, ButtonRegion, ComponentTone, FormLayout, ListViewport, PageAction, PageActionBar,
    PageActionBarLayout, PageActionStatus, Scrollbar, TextInput, right_track, selection_matches,
    terminal_width, truncate_to_terminal_width,
};

const PAGE: &str = "settings.default-apps";
const SEARCH: &str = "settings.default-apps.search";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    source: usize,
    pub(super) suffix: String,
}

impl Row {
    fn id(&self) -> String {
        format!("{PAGE}.row.{}", self.suffix)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultAppsLayout {
    pub area: Rect,
    pub search: Rect,
    pub edit: Rect,
    pub list: Rect,
    pub scrollbar: Option<Rect>,
    pub total: usize,
    pub offset: usize,
    pub buttons: PageActionBarLayout,
    pub form: Option<FormLayout>,
    header: Rect,
    bar: PageActionBar,
    pub(super) writable: bool,
    pub(super) rows: Vec<Row>,
    pub(super) current: usize,
    pub(super) targets: Vec<String>,
}

impl DefaultAppsLayout {
    pub(in crate::screens::settings) fn new(
        area: Rect,
        model: &DefaultAppsViewModel,
        form: Option<FormLayout>,
    ) -> Self {
        let state = &model.state;
        let rows = model
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                state.query.is_empty()
                    || selection_matches(
                        &state.query,
                        [format!(".{}", row.suffix).as_str(), row.handler.as_str()],
                    )
            })
            .map(|(source, row)| Row {
                source,
                suffix: row.suffix.clone(),
            })
            .collect::<Vec<_>>();
        let total = rows.len();
        let exact = state.query.trim().trim_start_matches('.');
        let current = rows
            .iter()
            .position(|row| Some(&row.suffix) == state.current.as_ref())
            .or_else(|| {
                rows.iter()
                    .position(|row| row.suffix.eq_ignore_ascii_case(exact))
            })
            .unwrap_or(0);
        let mut modified = false;
        let mut targets = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let selected = if state.multi {
                state.selected.contains(&row.suffix)
            } else {
                current == index
            };
            if selected {
                modified |= model.rows[row.source].modified;
                targets.push(row.suffix.clone());
            }
        }

        let mut bar = PageActionBar::new(PAGE).with_actions(vec![
            PageAction::new("edit", i18n::tr!("ui-settings-default-apps-edit"))
                .primary()
                .disabled(!model.writable || targets.is_empty()),
            PageAction::new("restore", i18n::tr!("ui-settings-default-apps-restore"))
                .disabled(!model.writable || !modified),
            PageAction::new(
                "select",
                i18n::tr!(if state.multi {
                    "selection-finish"
                } else {
                    "selection-start"
                }),
            )
            .latched(state.multi)
            .disabled(!model.writable || (!state.multi && total == 0)),
            PageAction::new("add", i18n::tr!("ui-settings-default-apps-add"))
                .disabled(!model.writable),
        ]);
        if state.multi {
            bar = bar.with_status(vec![PageActionStatus {
                text: i18n::tr!("selection-count", count = targets.len()),
                tone: ComponentTone::Muted,
            }]);
        }
        let buttons = bar.layout(area);
        let height = buttons.area.y.saturating_sub(area.y);
        let search = Rect::new(area.x, area.y, area.width, height.min(1));
        let edit = TextInput::borderless_edit_area(search, &i18n::tr!("ui-settings-search-padded"));
        let header = Rect::new(area.x, search.bottom(), area.width, u16::from(height >= 3));
        let list = Rect::new(
            area.x,
            header.bottom(),
            area.width,
            buttons.area.y.saturating_sub(header.bottom()),
        );
        let viewport = ListViewport::new(total, usize::from(list.height), state.offset);
        let scrollbar = (viewport.max_start() > 0 && !list.is_empty()).then(|| right_track(list));
        let offset = if state.manually_scrolled {
            viewport.start()
        } else {
            viewport.reveal(current).start()
        };
        Self {
            area,
            search,
            edit,
            list,
            scrollbar,
            total,
            offset,
            buttons,
            form,
            header,
            bar,
            writable: model.writable,
            rows,
            current,
            targets,
        }
    }

    pub(super) fn viewport(&self) -> ListViewport {
        ListViewport::new(self.total, usize::from(self.list.height), self.offset)
    }

    fn rows_area(&self) -> Rect {
        let mut rows = self.list;
        // The scrollbar also accepts presses in its neighboring cell.
        rows.width = rows
            .width
            .saturating_sub(2 * u16::from(self.scrollbar.is_some()));
        rows
    }

    fn row_area(&self, index: usize) -> Rect {
        let area = self.rows_area();
        Rect::new(area.x, area.y + (index - self.offset) as u16, area.width, 1)
    }

    pub(super) fn row_at(&self, point: (u16, u16)) -> Option<usize> {
        if !self.rows_area().contains(point.into()) {
            return None;
        }
        self.viewport().at(usize::from(point.1 - self.list.y))
    }

    pub fn button_at(&self, point: (u16, u16)) -> Option<ButtonRegion> {
        if self.form.is_some() {
            return None;
        }
        if self.search.contains(point.into()) {
            return Some(ButtonRegion {
                id: SEARCH.into(),
                area: self.search,
                disabled: false,
            });
        }
        if let Some(index) = self.row_at(point) {
            return Some(ButtonRegion {
                id: self.rows[index].id().into(),
                area: self.row_area(index),
                disabled: !self.writable,
            });
        }
        let button = self
            .buttons
            .actions
            .iter()
            .find(|button| button.area.contains(point.into()))?;
        Some(ButtonRegion {
            id: format!("{PAGE}.{}", button.id).into(),
            area: button.area,
            disabled: !button.enabled,
        })
    }

    pub(in crate::screens::settings) fn render(
        &self,
        frame: &mut Frame<'_>,
        model: &DefaultAppsViewModel,
        focused: bool,
        context: &RenderContext,
    ) {
        let focused = focused && self.form.is_none();
        let state = &model.state;
        let theme = &context.compatibility_theme();
        let mut search = state
            .editing
            .input(SEARCH, &state.query)
            .with_placeholder(i18n::tr!("ui-settings-default-apps-query"));
        search.set_focused(focused && state.search_focused());
        search.render_borderless_frame_with_prefix(
            frame,
            self.search,
            theme,
            &i18n::tr!("ui-settings-search-padded"),
        );

        let extension = i18n::tr!("ui-settings-default-apps-extension");
        let custom = i18n::tr!("ui-settings-default-apps-custom");
        let available =
            usize::from(self.rows_area().width).saturating_sub(if state.multi { 4 } else { 0 });
        let suffix_width = self
            .rows
            .iter()
            .map(|row| terminal_width(&row.suffix) + 1)
            .max()
            .unwrap_or(0)
            .max(terminal_width(&extension))
            .min((available / 3).min(24));
        let custom_width = terminal_width(&custom);
        let handler_width = available.saturating_sub(suffix_width + custom_width + 4);
        let header = format!(
            "{}{}  {}",
            if state.multi { "    " } else { "" },
            column(&extension, suffix_width),
            i18n::tr!("ui-settings-default-apps-opens-with")
        );
        frame.render_widget(
            Paragraph::new(header).style(theme.muted_style()),
            self.header,
        );
        if self.total == 0 {
            frame.render_widget(
                Paragraph::new(i18n::tr!("ui-settings-default-apps-empty"))
                    .style(theme.muted_style()),
                self.list,
            );
        }
        for index in self.viewport().range() {
            let row = &self.rows[index];
            let item = &model.rows[row.source];
            let suffix = format!(".{}", row.suffix);
            let current = self.current == index;
            let checked = state.selected.contains(&row.suffix);
            let prefix = match (state.multi, checked) {
                (true, true) => "[x] ",
                (true, false) => "[ ] ",
                _ => "",
            };
            let status = if item.modified { custom.as_str() } else { "" };
            let label = format!(
                "{prefix}{}  {}  {status}",
                column(&suffix, suffix_width),
                column(&item.handler, handler_width)
            );
            let mut button = Button::new(row.id(), label)
                .with_label_alignment(HorizontalAlignment::Left)
                .with_capture_name(format!("{suffix} {} {status}", item.handler).trim_end())
                .with_capture_role(if state.multi { "checkbox" } else { "row" })
                .with_capture_selected(if state.multi { checked } else { current })
                .with_current(current || checked);
            button.set_focused(focused && state.focus == Focus::Rows && current);
            button.set_disabled(!self.writable);
            button.render_borderless_frame(frame, self.row_area(index), theme);
        }
        if let Some(track) = self.scrollbar {
            Scrollbar::new(self.total, usize::from(self.list.height), self.offset)
                .render_frame(frame, track, context);
        }
        let selected = match &state.focus {
            Focus::Action(id) if focused => Some(id.clone()),
            _ => None,
        };
        self.bar
            .clone()
            .with_selected(selected)
            .render_layout(frame, &self.buttons, context);
    }
}

fn column(value: &str, width: usize) -> String {
    let mut value = if width > 0 && terminal_width(value) > width {
        format!("{}…", truncate_to_terminal_width(value, width - 1))
    } else {
        truncate_to_terminal_width(value, width)
    };
    value.push_str(&" ".repeat(width.saturating_sub(terminal_width(&value))));
    value
}
