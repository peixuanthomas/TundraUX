//! Host-side controller for the SDK list and detail template.

mod commands;
mod input;
mod layout;
mod render;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use ratatui::layout::Rect;
use tundra_sdk::{Choice, ListDetail, Record};

use self::commands::CommandId;
use self::input::{LastClick, Press, ScrollDrag};
use self::layout::Hit;
use crate::components::{
    BusyIndicator, ContextMenu, FormDialog, SelectionList, SelectionListItem, TextInput,
};
use crate::{ColorCapability, MotionFrame, TableSort};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Focus {
    Categories,
    Search,
    #[default]
    List,
    Details,
    Command(CommandId),
}

enum Overlay {
    Help(FormDialog),
    Menu(ContextMenu),
    Choice(SelectionList),
}

pub struct ListDetailController {
    page_id: Option<&'static str>,
    revision: u64,
    active: String,
    filter: String,
    mode: bool,
    batch: Option<BTreeSet<String>>,
    search: TextInput,
    order: Vec<usize>,
    positions: HashMap<String, usize>,
    sort: Option<TableSort>,
    current: Option<String>,
    anchor: Option<String>,
    top_record: Option<String>,
    list_scroll: usize,
    list_viewport: usize,
    reveal_current: bool,
    summary_scroll: usize,
    details_scroll: usize,
    focus: Focus,
    return_focus: Option<Focus>,
    overlay: Option<Overlay>,
    choice: Option<Choice>,
    area: Rect,
    window_focused: bool,
    keyboard: bool,
    pointer: Option<(u16, u16)>,
    hovered: Option<Hit>,
    pressed: Option<Press>,
    overlay_press: bool,
    click: Option<LastClick>,
    drag: Option<ScrollDrag>,
}

impl Default for ListDetailController {
    fn default() -> Self {
        Self {
            page_id: None,
            revision: 0,
            active: String::new(),
            filter: String::new(),
            mode: false,
            batch: None,
            search: TextInput::new("").with_horizontal_scroll(true),
            order: Vec::new(),
            positions: HashMap::new(),
            sort: None,
            current: None,
            anchor: None,
            top_record: None,
            list_scroll: 0,
            list_viewport: 0,
            reveal_current: false,
            summary_scroll: 0,
            details_scroll: 0,
            focus: Focus::List,
            return_focus: None,
            overlay: None,
            choice: None,
            area: Rect::default(),
            window_focused: true,
            keyboard: true,
            pointer: None,
            hovered: None,
            pressed: None,
            overlay_press: false,
            click: None,
            drag: None,
        }
    }
}

impl ListDetailController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reconcile application state after a host event or service result.
    pub fn sync(&mut self, page: &ListDetail<'_>) {
        let new_page = self.page_id != Some(page.id);
        if new_page {
            *self = Self {
                page_id: Some(page.id),
                window_focused: self.window_focused,
                search: TextInput::new(format!("{}.filter", page.id)).with_horizontal_scroll(true),
                ..Self::default()
            };
        }

        let category_changed = new_page || self.active != page.active;
        let filter_changed = self.filter != page.filter;
        if category_changed || filter_changed {
            self.active = page.active.to_owned();
            self.filter = page.filter.to_owned();
            if self.search.value() != page.filter {
                self.search.set_value(page.filter);
            }
            self.list_scroll = 0;
            self.summary_scroll = 0;
            self.top_record = None;
            self.anchor = None;
            self.close_details();
            self.cancel_pointer();
            if category_changed {
                if page.focus_search {
                    self.focus = Focus::Search;
                } else if self.focus != Focus::Categories {
                    self.focus = Focus::List;
                }
            }
        }

        if category_changed
            || filter_changed
            || self.revision != page.revision
            || self.order.len() != page.rows.len()
        {
            self.revision = page.revision;
            self.sort = self.sort.filter(|sort| sort.column < page.columns.len());
            self.rebuild_order(page);
            if let Some(top) = self
                .top_record
                .as_ref()
                .and_then(|id| self.positions.get(id))
            {
                self.list_scroll = *top;
            }
            if self
                .anchor
                .as_ref()
                .is_some_and(|id| !self.positions.contains_key(id))
            {
                self.anchor = None;
            }
            self.cancel_pointer();
        }
        let current_changed = self.current != page.selection.current;
        let mode = page.multi && page.selection.mode;
        let batch = page.selection.batch.as_ref().filter(|_| page.multi);
        let batch_changed = self.batch.as_ref() != batch;
        if current_changed || self.mode != mode || batch_changed {
            let click = self.click.take().filter(|click| {
                current_changed && click.matches_row(page.selection.current.as_deref())
            });
            self.cancel_pointer();
            self.click = click;
            self.mode = mode;
        }
        if batch_changed {
            self.batch = batch.cloned();
        }
        if current_changed {
            self.current.clone_from(&page.selection.current);
            self.summary_scroll = 0;
            self.reveal_current = true;
            self.close_details();
        }
        if self.choice.as_ref() != page.choice {
            self.cancel_pointer();
            self.choice = page.choice.cloned();
            self.overlay = page.choice.map(|choice| {
                let mut picker = SelectionList::new(
                    format!("{}.choice", page.id),
                    choice
                        .items
                        .iter()
                        .map(|(id, label)| SelectionListItem::new(id.as_str(), label))
                        .collect(),
                )
                .titled(choice.title.render_current())
                .with_placeholder(i18n::tr!("sdk-ui-search-choice"))
                .with_scrollbar();
                picker.open();
                Overlay::Choice(picker)
            });
        }
    }

    pub fn modal(&self) -> bool {
        self.overlay.is_some()
    }

    pub fn can_go_back(&self) -> bool {
        self.modal()
            || self.full_details()
            || self.pressed.is_some()
            || self.drag.is_some()
            || self.mode
            || self.batch.is_some()
            || self.focus == Focus::Search
            || !self.search.value().is_empty()
            || !self.filter.is_empty()
    }

    pub fn accepts_text_input(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Choice(_)))
            || (self.overlay.is_none() && !self.full_details() && self.focus == Focus::Search)
    }

    pub fn keyboard_focus_visible(&self) -> bool {
        self.window_focused && self.keyboard
    }

    pub fn pointer_position(&self) -> Option<(u16, u16)> {
        self.window_focused.then_some(self.pointer).flatten()
    }

    pub fn redraw_interval(
        &self,
        page: &ListDetail<'_>,
        motion: MotionFrame,
        color: ColorCapability,
    ) -> Option<Duration> {
        if page.loading {
            BusyIndicator::redraw_interval(motion, color)
        } else {
            None
        }
    }

    pub fn cancel_pointer(&mut self) {
        self.hovered = None;
        self.pressed = None;
        self.overlay_press = false;
        self.click = None;
        self.drag = None;
        match &mut self.overlay {
            Some(Overlay::Help(form)) => form.interaction.cancel_pointer(),
            Some(Overlay::Choice(picker)) => picker.cancel_pointer(),
            Some(Overlay::Menu(menu)) => menu.cancel_pointer(),
            None => {}
        }
    }

    fn set_area(&mut self, area: Rect) {
        if self.area != area {
            self.cancel_pointer();
            if self.current_position().is_some_and(|position| {
                (self.list_scroll..self.list_scroll.saturating_add(self.list_viewport))
                    .contains(&position)
            }) {
                self.reveal_current = true;
            }
            self.area = area;
        }
    }

    fn rebuild_order(&mut self, page: &ListDetail<'_>) {
        self.order.clear();
        self.order.extend(0..page.rows.len());
        if let Some(sort) = self.sort {
            self.order.sort_by(|&left, &right| {
                sort.compare_rows(&page.rows[left].cells, &page.rows[right].cells)
            });
        }
        self.positions.clear();
        self.positions.extend(
            self.order
                .iter()
                .enumerate()
                .map(|(position, &row)| (page.rows[row].id.clone(), position)),
        );
    }

    fn record<'a>(&self, page: &ListDetail<'a>, position: usize) -> Option<&'a Record> {
        self.order
            .get(position)
            .and_then(|&index| page.rows.get(index))
    }

    fn current_position(&self) -> Option<usize> {
        self.current
            .as_ref()
            .and_then(|id| self.positions.get(id))
            .copied()
    }

    fn full_details(&self) -> bool {
        self.return_focus.is_some()
    }

    fn close_details(&mut self) {
        if let Some(focus) = self.return_focus.take() {
            self.focus = focus;
            self.cancel_pointer();
        }
    }
}
