use std::time::{Duration, Instant};

use ratatui::layout::Rect;
use tundra_sdk::{Event, ListDetail};

use super::commands::{CommandId, Commands};
use super::layout::{Hit, Target, ViewLayout};
use super::{Focus, ListDetailController, Overlay};
use crate::components::{
    ComponentEvent, ContextMenu, FormAction, FormDialog, FormEvent, ScrollbarLayout,
};
use crate::{
    InputEvent, InputPhase, Key, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind,
    TableSort,
};

const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

pub(super) struct Press {
    pub(super) hit: Hit,
    button: MouseButton,
    modifiers: KeyModifiers,
    double: bool,
}

pub(super) struct LastClick {
    hit: Hit,
    point: (u16, u16),
    at: Instant,
}

#[derive(Clone, Copy)]
enum Scroller {
    List,
    Details,
}

pub(super) struct ScrollDrag {
    target: Scroller,
    grab: u16,
}

#[derive(Clone, Copy)]
enum SelectionGesture {
    Move,
    Single,
    Toggle,
    Range { additive: bool },
}

impl ListDetailController {
    pub fn handle_event(
        &mut self,
        page: &ListDetail<'_>,
        event: InputEvent,
        area: Rect,
    ) -> Option<Event> {
        self.sync(page);
        self.set_area(area);
        match &event {
            InputEvent::Resize { .. } => {
                self.cancel_pointer();
                return None;
            }
            InputEvent::FocusLost => {
                self.window_focused = false;
                self.cancel_pointer();
                return None;
            }
            InputEvent::FocusGained => {
                self.window_focused = true;
                return None;
            }
            InputEvent::Tick | InputEvent::Shutdown => return None,
            _ if !self.window_focused => return None,
            _ => {}
        }
        let commands = Commands::new(page);
        if self.modal() {
            return self.overlay_event(page, &commands, event, area);
        }
        let layout = self.layout(page, &commands, area);
        match event {
            InputEvent::Key(key) if key.is_press_like() => {
                self.key_event(page, &commands, &layout, key)
            }
            InputEvent::Mouse(mouse) => self.pointer_event(page, &commands, &layout, mouse),
            InputEvent::Paste(text) if self.focus == Focus::Search => {
                self.use_keyboard();
                self.search.set_focused(true);
                self.search
                    .handle_event_borderless(InputEvent::Paste(text), layout.search_edit_area());
                None
            }
            _ => None,
        }
    }

    fn use_keyboard(&mut self) {
        self.cancel_pointer();
        self.keyboard = true;
    }

    fn key_event(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        layout: &ViewLayout,
        key: KeyEvent,
    ) -> Option<Event> {
        let interrupted_gesture = self.pressed.is_some() || self.drag.is_some();
        self.use_keyboard();
        let plain = key.is_unmodified_action_key();
        let press = key.phase == InputPhase::Press;
        let action_key = matches!(key.key, Key::Enter | Key::Space | Key::Char(' '));
        let editing = self.focus == Focus::Search;
        if plain && key.key == Key::Escape {
            return if press && !interrupted_gesture {
                self.back(page)
            } else {
                None
            };
        }
        if plain && key.key == Key::F(1) && press {
            let mut dialog = FormDialog::new(
                format!("{}.help", page.id),
                i18n::tr!("sdk-ui-help"),
                Vec::new(),
            );
            dialog.message = commands.help_text(page.multi);
            dialog.dismiss_only = true;
            dialog.cancel_label = Some(i18n::tr!("sdk-ui-close"));
            self.overlay = Some(Overlay::Help(dialog));
            return None;
        }
        if !key.has_non_shift_modifier() && matches!(key.key, Key::Tab | Key::BackTab) {
            self.step_focus(
                &layout.focus_order,
                key.key == Key::BackTab || key.modifiers.shift,
            );
            return None;
        }
        if press
            && key.key == Key::F(6)
            && key.modifiers.is_control()
            && !(key.modifiers.alt
                || key.modifiers.super_key
                || key.modifiers.meta
                || key.modifiers.hyper)
        {
            if !self.full_details() && !page.columns.is_empty() {
                let sort = if key.modifiers.shift {
                    let sort = self.sort.unwrap_or_default();
                    TableSort {
                        descending: !sort.descending,
                        ..sort
                    }
                } else {
                    let column = self
                        .sort
                        .map_or(0, |sort| (sort.column + 1) % page.columns.len());
                    TableSort {
                        column,
                        descending: false,
                    }
                };
                self.set_sort(page, sort);
            }
            return None;
        }
        if press && plain && key.key == Key::Char('/') && !editing && !self.full_details() {
            self.focus = Focus::Search;
            return None;
        }
        if press && plain && key.key == Key::Menu {
            self.open_menu(page, commands);
            return None;
        }
        if press {
            let mut stroke = key.stroke();
            stroke.modifiers.control = stroke.modifiers.is_control();
            stroke.modifiers.ctrl = stroke.modifiers.control;
            if let Key::Char(letter) = stroke.key {
                stroke.key = Key::Char(letter.to_ascii_lowercase());
                stroke.modifiers.shift = false;
            }
            if (!editing || !matches!(stroke.key, Key::Char(_)))
                && let Some(command) = commands
                    .all()
                    .find(|command| command.shortcut.as_ref() == Some(&stroke))
            {
                return self.activate(page, commands, &command.id);
            }
        }
        if editing {
            if plain && matches!(key.key, Key::Up | Key::Down) {
                self.focus = Focus::List;
                return None;
            }
            if plain && press && key.key == Key::Enter {
                self.focus = Focus::List;
                return Some(Event::Filter(self.search.value().to_owned()));
            }
            self.search.set_focused(true);
            self.search
                .handle_event_borderless(InputEvent::Key(key), layout.search_edit_area());
            return None;
        }
        if page.multi
            && !self.full_details()
            && press
            && key.key == Key::Enter
            && key.modifiers.shift
            && !key.has_non_shift_modifier()
        {
            self.focus = Focus::List;
            return self.select_at(page, self.current_position()?, SelectionGesture::Toggle);
        }
        if !plain {
            return None;
        }
        match self.focus.clone() {
            Focus::Categories => {
                let active = layout.active_category;
                let category = match key.key {
                    Key::Home => commands
                        .categories
                        .iter()
                        .find(|category| category.enabled()),
                    Key::End => commands
                        .categories
                        .iter()
                        .rev()
                        .find(|category| category.enabled()),
                    Key::Up | Key::Left => commands.categories[..active]
                        .iter()
                        .rev()
                        .find(|category| category.enabled()),
                    Key::Down | Key::Right => commands
                        .categories
                        .iter()
                        .skip(active + 1)
                        .find(|category| category.enabled()),
                    _ if press && action_key => commands.categories.get(active),
                    _ => None,
                }?;
                self.activate(page, commands, &category.id)
            }
            Focus::List if press && action_key && self.mode => {
                self.select_at(page, self.current_position()?, SelectionGesture::Toggle)
            }
            Focus::List if press && key.key == Key::Enter => {
                self.activate(page, commands, &CommandId::Details)
            }
            Focus::List => {
                let last = self.order.len().checked_sub(1)?;
                let current = self.current_position();
                let page_size = usize::from(layout.rows.viewport.height.max(1));
                let next = match key.key {
                    Key::Up => current.map_or(last, |current| current.saturating_sub(1)),
                    Key::Down => current.map_or(0, |current| (current + 1).min(last)),
                    Key::PageUp => current
                        .unwrap_or(self.list_scroll)
                        .saturating_sub(page_size),
                    Key::PageDown => (current.unwrap_or(self.list_scroll) + page_size).min(last),
                    Key::Home => 0,
                    Key::End => last,
                    _ => return None,
                };
                self.reveal_current = true;
                self.select_at(page, next, SelectionGesture::Move)
            }
            Focus::Details => {
                let scroll = layout.detail_scroll;
                let offset = scroll.bar.offset;
                let next = match key.key {
                    Key::Up => offset.saturating_sub(1),
                    Key::Down => offset + 1,
                    Key::PageUp => offset.saturating_sub(scroll.bar.viewport_len),
                    Key::PageDown => offset.saturating_add(scroll.bar.viewport_len),
                    Key::Home => 0,
                    Key::End => scroll.max(),
                    _ => return None,
                };
                self.set_scroll(Scroller::Details, next.min(scroll.max()));
                None
            }
            Focus::Command(id)
                if press && action_key && layout.focus_order.contains(&self.focus) =>
            {
                self.activate(page, commands, &id)
            }
            _ => None,
        }
    }

    fn step_focus(&mut self, order: &[Focus], backwards: bool) {
        if order.is_empty() {
            return;
        }
        let next = match order.iter().position(|focus| focus == &self.focus) {
            Some(index) if backwards => (index + order.len() - 1) % order.len(),
            Some(index) => (index + 1) % order.len(),
            None if backwards => order.len() - 1,
            None => 0,
        };
        self.focus.clone_from(&order[next]);
    }

    fn activate(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        id: &CommandId,
    ) -> Option<Event> {
        if !commands
            .all()
            .any(|command| &command.id == id && command.enabled())
        {
            return None;
        }
        match id {
            CommandId::Category(id) if !self.full_details() => Some(Event::Command(id.clone())),
            CommandId::Category(_) => None,
            CommandId::Action(id) => Some(Event::Command(id.clone())),
            CommandId::Details => {
                if self.full_details() {
                    self.close_details();
                    return None;
                }
                let id = self.current.as_ref()?.clone();
                self.return_focus = Some(std::mem::replace(&mut self.focus, Focus::Details));
                self.details_scroll = 0;
                self.cancel_pointer();
                Some(Event::Details(id))
            }
            CommandId::Back => {
                self.close_details();
                None
            }
            CommandId::Select => self.switch_selection_mode(page),
            CommandId::More => {
                self.open_menu(page, commands);
                None
            }
        }
    }

    fn back(&mut self, page: &ListDetail<'_>) -> Option<Event> {
        if self.full_details() {
            self.close_details();
        } else if self.mode || page.selection.batch.is_some() {
            let mut selection = page.selection.clone();
            selection.mode = false;
            selection.batch = None;
            self.anchor.clone_from(&selection.current);
            return Some(Event::Selection(selection));
        } else if self.focus == Focus::Search
            || !self.search.value().is_empty()
            || !self.filter.is_empty()
        {
            self.focus = Focus::List;
            if self.search.value() != self.filter {
                self.search.set_value(&self.filter);
            } else if !self.filter.is_empty() {
                self.search.set_value("");
                return Some(Event::Filter(String::new()));
            }
        }
        None
    }

    fn switch_selection_mode(&mut self, page: &ListDetail<'_>) -> Option<Event> {
        if !page.multi {
            return None;
        }
        let mut selection = page.selection.clone();
        selection.mode = !selection.mode;
        if selection.mode {
            selection.batch.get_or_insert_default();
        } else {
            selection.batch = None;
        }
        self.anchor.clone_from(&selection.current);
        self.focus = Focus::List;
        Some(Event::Selection(selection))
    }

    fn select_at(
        &mut self,
        page: &ListDetail<'_>,
        index: usize,
        gesture: SelectionGesture,
    ) -> Option<Event> {
        let record = self.record(page, index)?;
        let mut selection = page.selection.clone();
        match gesture {
            SelectionGesture::Move => {
                if selection.batch.is_none() {
                    self.anchor = Some(record.id.clone());
                }
            }
            SelectionGesture::Single => {
                selection.batch = None;
                self.anchor = Some(record.id.clone());
            }
            SelectionGesture::Toggle => {
                let batch = selection
                    .batch
                    .get_or_insert_with(|| selection.current.iter().cloned().collect());
                if !batch.remove(&record.id) {
                    batch.insert(record.id.clone());
                }
                self.anchor = Some(record.id.clone());
            }
            SelectionGesture::Range { additive } => {
                let anchor = self
                    .anchor
                    .as_ref()
                    .and_then(|id| self.positions.get(id))
                    .copied()
                    .or_else(|| self.current_position())
                    .unwrap_or(index);
                self.anchor = self.record(page, anchor).map(|row| row.id.clone());
                let batch = selection.batch.get_or_insert_default();
                if !additive && !selection.mode {
                    batch.clear();
                }
                batch.extend(
                    (anchor.min(index)..=anchor.max(index))
                        .filter_map(|row| self.record(page, row))
                        .map(|row| row.id.clone()),
                );
            }
        }
        selection.current = Some(record.id.clone());
        (selection != page.selection).then_some(Event::Selection(selection))
    }

    fn set_sort(&mut self, page: &ListDetail<'_>, sort: TableSort) {
        self.sort = Some(sort);
        self.rebuild_order(page);
        self.reveal_current = true;
        self.cancel_pointer();
    }

    fn pointer_event(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        view: &ViewLayout,
        mouse: MouseEvent,
    ) -> Option<Event> {
        let point = mouse.coordinates();
        let moved = self.pointer.replace(point) != Some(point);
        let hit = view.hit(point);
        match mouse.kind {
            MouseKind::Moved if !moved => return None,
            MouseKind::Moved => {
                self.keyboard = false;
                if self
                    .pressed
                    .as_ref()
                    .is_some_and(|press| Some(&press.hit) != hit)
                {
                    self.pressed = None;
                }
                if self
                    .click
                    .as_ref()
                    .is_some_and(|click| !click.matches(hit, point))
                {
                    self.click = None;
                }
                self.hovered = hit.cloned();
                return None;
            }
            _ => self.keyboard = false,
        }
        let scrolls = [
            (Scroller::List, view.rows),
            (Scroller::Details, view.detail_scroll),
        ];
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                self.cancel_pointer();
                let delta = if mouse.kind == MouseKind::ScrollUp {
                    -3
                } else {
                    3
                };
                if let Some((target, scroll)) = scrolls.iter().find(|(_, scroll)| {
                    scroll.viewport.contains(point.into())
                        || scroll.scrollbar.is_some_and(|bar| bar.hit_test(point))
                }) {
                    self.set_scroll(
                        *target,
                        scroll
                            .bar
                            .offset
                            .saturating_add_signed(delta)
                            .min(scroll.max()),
                    );
                }
            }
            MouseKind::Down(button @ (MouseButton::Left | MouseButton::Right)) => {
                self.drag = None;
                self.pressed = None;
                if button == MouseButton::Left
                    && let Some((target, bar)) = scrolls.iter().find_map(|(target, scroll)| {
                        scroll
                            .scrollbar
                            .filter(|bar| bar.hit_test(point))
                            .map(|bar| (*target, bar))
                    })
                {
                    self.start_scroll(target, bar, point);
                    return None;
                }
                self.hovered = hit.cloned();
                let click = self.click.take();
                if let Some(hit) = hit.filter(|hit| hit.enabled) {
                    let double = button == MouseButton::Left
                        && click.is_some_and(|click| {
                            click.matches(Some(hit), point)
                                && click.at.elapsed() <= DOUBLE_CLICK_INTERVAL
                        });
                    self.pressed = Some(Press {
                        hit: hit.clone(),
                        button,
                        modifiers: mouse.modifiers,
                        double,
                    });
                }
            }
            MouseKind::Drag(button) => {
                self.click = None;
                if let Some(drag) = &self.drag {
                    let scroll = match drag.target {
                        Scroller::List => view.rows,
                        Scroller::Details => view.detail_scroll,
                    };
                    if let Some(bar) = scroll.scrollbar {
                        self.set_scroll(drag.target, bar.offset_at(point, drag.grab));
                    } else {
                        self.drag = None;
                    }
                } else if self
                    .pressed
                    .as_ref()
                    .is_some_and(|press| press.button != button || Some(&press.hit) != hit)
                {
                    self.pressed = None;
                } else if let Some(press) = &mut self.pressed {
                    press.double = false;
                }
                self.hovered = hit.cloned();
            }
            MouseKind::Up(button) => {
                self.hovered = None;
                if self.drag.take().is_some() {
                    return None;
                }
                if let Some(press) = self
                    .pressed
                    .take()
                    .filter(|press| press.button == button && Some(&press.hit) == hit)
                {
                    return self.release(page, commands, view, mouse, press);
                }
            }
            MouseKind::Click(button) | MouseKind::DoubleClick(button) => {
                self.cancel_pointer();
                if let Some(hit) = hit.filter(|hit| hit.enabled) {
                    let press = Press {
                        hit: hit.clone(),
                        button,
                        modifiers: mouse.modifiers,
                        double: matches!(mouse.kind, MouseKind::DoubleClick(_)),
                    };
                    return self.release(page, commands, view, mouse, press);
                }
            }
            _ => self.cancel_pointer(),
        }
        None
    }

    fn release(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        view: &ViewLayout,
        mouse: MouseEvent,
        press: Press,
    ) -> Option<Event> {
        if press.button == MouseButton::Right {
            let selection = if let Target::Row(id) = &press.hit.target {
                self.focus = Focus::List;
                let gesture = if self.mode
                    || page
                        .selection
                        .batch
                        .as_ref()
                        .is_some_and(|batch| batch.contains(id))
                {
                    SelectionGesture::Move
                } else {
                    SelectionGesture::Single
                };
                self.select_at(page, *self.positions.get(id)?, gesture)
            } else {
                None
            };
            self.open_menu(page, commands);
            return selection;
        }
        if press.button != MouseButton::Left {
            return None;
        }
        self.focus = press.hit.target.focus();
        match &press.hit.target {
            Target::Command(id) => self.activate(page, commands, id),
            Target::Sort(column) => {
                self.set_sort(page, TableSort::toggle(self.sort, *column));
                None
            }
            Target::Search => {
                let area = view.search_edit_area();
                self.search.handle_event_borderless(
                    InputEvent::Mouse(MouseEvent::click(
                        mouse.column().max(area.x),
                        mouse.row(),
                        MouseButton::Left,
                    )),
                    area,
                );
                None
            }
            Target::Row(id) => {
                let modifier = press.modifiers.is_control()
                    || press.modifiers.super_key
                    || press.modifiers.meta;
                let gesture = if page.multi && press.modifiers.shift {
                    SelectionGesture::Range { additive: modifier }
                } else if page.multi && (modifier || self.mode) {
                    SelectionGesture::Toggle
                } else {
                    if press.double && self.current.as_ref() == Some(id) {
                        return self.activate(page, commands, &CommandId::Details);
                    }
                    self.click = Some(LastClick {
                        hit: press.hit.clone(),
                        point: mouse.coordinates(),
                        at: Instant::now(),
                    });
                    SelectionGesture::Single
                };
                self.select_at(page, *self.positions.get(id)?, gesture)
            }
            Target::Details => None,
        }
    }

    fn start_scroll(&mut self, target: Scroller, bar: ScrollbarLayout<()>, point: (u16, u16)) {
        self.click = None;
        self.hovered = None;
        let grab = if bar.thumb.y <= point.1 && point.1 < bar.thumb.bottom() {
            bar.grab_at(point)
        } else {
            let grab = bar.thumb.height / 2;
            self.set_scroll(target, bar.offset_at(point, grab));
            grab
        };
        self.drag = Some(ScrollDrag { target, grab });
    }

    fn set_scroll(&mut self, target: Scroller, offset: usize) {
        match target {
            Scroller::List => {
                self.list_scroll = offset;
                self.reveal_current = false;
            }
            Scroller::Details if self.full_details() => self.details_scroll = offset,
            Scroller::Details => self.summary_scroll = offset,
        }
    }

    fn open_menu(&mut self, page: &ListDetail<'_>, commands: &Commands) {
        self.cancel_pointer();
        let mut menu = ContextMenu::new(
            format!("{}.menu", page.id),
            commands.menu_items(page.id, self.full_details()),
        )
        .titled(i18n::tr!("sdk-ui-more"))
        .with_scrollbar();
        menu.open();
        self.overlay = Some(Overlay::Menu(menu));
    }

    pub(super) fn refresh_overlay(&mut self, page: &ListDetail<'_>, commands: &Commands) {
        let full_details = self.full_details();
        match &mut self.overlay {
            Some(Overlay::Menu(menu)) => {
                let items = commands.menu_items(page.id, full_details);
                if items != menu.items {
                    menu.cancel_pointer();
                    let selected = menu
                        .selected_index()
                        .and_then(|index| menu.items.get(index))
                        .and_then(|old| {
                            items
                                .iter()
                                .position(|item| item.id == old.id && !item.disabled)
                        });
                    menu.items = items;
                    menu.set_selected(selected);
                }
                menu.title = Some(i18n::tr!("sdk-ui-more"));
            }
            Some(Overlay::Help(form)) => {
                form.title = i18n::tr!("sdk-ui-help");
                form.message = commands.help_text(page.multi);
                form.cancel_label = Some(i18n::tr!("sdk-ui-close"));
            }
            Some(Overlay::Choice(picker)) => {
                if let Some(choice) = page.choice {
                    picker.title = choice.title.render_current();
                }
            }
            None => {}
        }
    }

    fn overlay_event(
        &mut self,
        page: &ListDetail<'_>,
        commands: &Commands,
        event: InputEvent,
        area: Rect,
    ) -> Option<Event> {
        self.refresh_overlay(page, commands);
        let overlay_area = self.overlay_area(area);
        match &event {
            InputEvent::Key(key) => {
                if !key.is_press_like()
                    || key.phase == InputPhase::Repeat
                        && matches!(
                            key.key,
                            Key::Enter | Key::Escape | Key::Space | Key::Char(' ') | Key::F(1)
                        )
                {
                    return None;
                }
                self.use_keyboard();
                if key.key == Key::F(1)
                    && key.is_unmodified_action_key()
                    && matches!(self.overlay, Some(Overlay::Help(_)))
                {
                    self.overlay = None;
                    return None;
                }
            }
            InputEvent::Mouse(mouse) => {
                let moved = self.pointer.replace(mouse.coordinates()) != Some(mouse.coordinates());
                if mouse.kind == MouseKind::Moved && !moved {
                    return None;
                }
                self.keyboard = false;
                match mouse.kind {
                    MouseKind::Down(_) => self.overlay_press = true,
                    MouseKind::Up(_) if !std::mem::take(&mut self.overlay_press) => return None,
                    _ => {}
                }
            }
            _ => {}
        }
        match self.overlay.as_mut()? {
            Overlay::Help(form) => {
                if let FormEvent::Action(FormAction::Cancel) = form.handle_event(event, area) {
                    self.overlay = None;
                }
                None
            }
            Overlay::Menu(menu) => match menu.handle_event(event, overlay_area) {
                ComponentEvent::Activated(id) => {
                    self.overlay = None;
                    let command = commands
                        .all()
                        .find(|command| command.id.control_id(page.id) == id.as_str())?;
                    self.activate(page, commands, &command.id)
                }
                ComponentEvent::Dismissed(_) => {
                    self.overlay = None;
                    None
                }
                _ => None,
            },
            Overlay::Choice(picker) => match picker.handle_event(event, overlay_area) {
                ComponentEvent::Activated(id) => {
                    self.overlay = None;
                    Some(Event::Choice(Some(id.into_string())))
                }
                ComponentEvent::Dismissed(_) => {
                    self.overlay = None;
                    Some(Event::Choice(None))
                }
                _ => None,
            },
        }
    }
}

impl LastClick {
    fn matches(&self, hit: Option<&Hit>, point: (u16, u16)) -> bool {
        hit == Some(&self.hit)
            && self.point.0.abs_diff(point.0) <= 1
            && self.point.1.abs_diff(point.1) <= 1
    }
}
