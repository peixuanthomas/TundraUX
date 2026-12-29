mod layout;

use std::collections::BTreeSet;

use crate::InputPhase;
use crate::components::{
    ComponentEvent, ComponentId, FormDialog, InputEvent, Key, KeyInput, ListNavigation,
    ListPointerSelection, ListRangeAnchor, MouseButton, MouseInput, MouseKind, TextEditState,
};
pub use layout::DefaultAppsLayout;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultAppRow {
    /// Canonical suffix without the leading dot.
    pub suffix: String,
    pub handler: String,
    pub modified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultAppsViewModel {
    pub rows: Vec<DefaultAppRow>,
    pub state: DefaultAppsState,
    pub writable: bool,
    pub form: Option<FormDialog>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultAppsAction {
    None,
    Categories,
    Close,
    Add,
    Edit(Vec<String>),
    Restore(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    Search,
    Rows,
    Action(ComponentId),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultAppsState {
    focus: Focus,
    query: String,
    editing: TextEditState,
    current: Option<String>,
    offset: usize,
    manually_scrolled: bool,
    multi: bool,
    selected: BTreeSet<String>,
    anchor: ListRangeAnchor,
}

impl DefaultAppsState {
    pub fn can_cancel(&self) -> bool {
        self.multi || !self.query.is_empty()
    }

    pub fn search_focused(&self) -> bool {
        self.focus == Focus::Search
    }

    pub fn focus_search(&mut self) {
        self.focus = Focus::Search;
    }

    pub fn scroll_to(&mut self, offset: usize) {
        self.offset = offset;
        self.manually_scrolled = true;
    }

    pub fn finish_selection(&mut self) {
        self.focus = Focus::Rows;
        self.multi = false;
        self.selected.clear();
        self.anchor.set(None);
        self.manually_scrolled = false;
    }

    pub fn reveal(&mut self, suffix: &str) {
        self.finish_selection();
        self.current = Some(suffix.to_owned());
        self.query.clear();
        self.editing = TextEditState::default();
    }

    /// Pointer presses on rows and actions have already been confirmed by Shell.
    pub fn handle_event(
        &mut self,
        event: InputEvent,
        layout: &DefaultAppsLayout,
    ) -> DefaultAppsAction {
        if layout.form.is_some() {
            return DefaultAppsAction::None;
        }
        match event {
            InputEvent::Key(key) if key.is_press_like() => self.handle_key(key, layout),
            InputEvent::Mouse(mouse) => self.handle_mouse(mouse, layout),
            InputEvent::Paste(_) => self.edit_query(event, layout),
            _ => DefaultAppsAction::None,
        }
    }

    fn edit_query(&mut self, event: InputEvent, layout: &DefaultAppsLayout) -> DefaultAppsAction {
        self.focus_search();
        if let ComponentEvent::Changed(_) =
            self.editing
                .handle_event(&mut self.query, event, layout.edit)
        {
            self.current = None;
            self.offset = 0;
            self.manually_scrolled = false;
            self.selected.clear();
            self.anchor.set(None);
        }
        DefaultAppsAction::None
    }

    fn handle_key(&mut self, key: KeyInput, layout: &DefaultAppsLayout) -> DefaultAppsAction {
        let press = key.phase == InputPhase::Press;
        let plain = !key.has_non_shift_modifier();
        match key.key {
            Key::Escape if press => {
                if self.multi {
                    self.finish_selection();
                } else if !self.query.is_empty() {
                    *self = Self::default();
                } else {
                    return DefaultAppsAction::Close;
                }
            }
            Key::Tab | Key::BackTab if plain => {
                return self.step_focus(layout, key.modifiers.shift || key.key == Key::BackTab);
            }
            Key::Left | Key::Right if plain && matches!(self.focus, Focus::Action(_)) => {
                return self.step_focus(layout, key.key == Key::Left);
            }
            Key::Left if plain && self.focus == Focus::Rows => {
                return DefaultAppsAction::Categories;
            }
            Key::Right if plain && self.focus == Focus::Rows => {
                return self.step_focus(layout, false);
            }
            Key::Enter | Key::Space | Key::Char(' ')
                if plain && (key.key == Key::Enter || !self.search_focused()) =>
            {
                if !press {
                    return DefaultAppsAction::None;
                }
                if let Focus::Action(id) = &self.focus {
                    return self.activate(id.clone(), layout);
                }
                if layout.total > 0 && layout.writable {
                    let toggle = self.multi || key.modifiers.shift || key.key != Key::Enter;
                    let selection = if toggle {
                        ListPointerSelection::Toggle
                    } else {
                        ListPointerSelection::Single
                    };
                    return self.select(layout.current, selection, layout);
                }
            }
            Key::Home | Key::End if self.search_focused() => {
                return self.edit_query(InputEvent::Key(key), layout);
            }
            _ if plain && let Some(direction) = ListNavigation::from_key(&key) => {
                self.navigate(direction, layout);
            }
            _ if self.search_focused()
                || (plain && matches!(key.key, Key::Char(_) | Key::Backspace)) =>
            {
                return self.edit_query(InputEvent::Key(key), layout);
            }
            _ => {}
        }
        DefaultAppsAction::None
    }

    fn handle_mouse(&mut self, mouse: MouseInput, layout: &DefaultAppsLayout) -> DefaultAppsAction {
        let point = (mouse.column(), mouse.row());
        if !layout.area.contains(point.into()) {
            return DefaultAppsAction::None;
        }
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                let delta = if mouse.kind == MouseKind::ScrollUp {
                    -3
                } else {
                    3
                };
                self.scroll_to(
                    layout
                        .offset
                        .saturating_add_signed(delta)
                        .min(layout.viewport().max_start()),
                );
            }
            MouseKind::Down(MouseButton::Left) | MouseKind::Click(MouseButton::Left) => {
                if layout.search.contains(point.into()) {
                    return self.edit_query(InputEvent::Mouse(mouse), layout);
                }
                if let Some(index) = layout.row_at(point)
                    && layout.writable
                {
                    let selection =
                        ListPointerSelection::from_modifiers(mouse.modifiers, true, self.multi);
                    return self.select(index, selection, layout);
                }
                if let Some(button) = layout
                    .buttons
                    .actions
                    .iter()
                    .find(|b| b.area.contains(point.into()))
                {
                    return self.activate(button.id.clone(), layout);
                }
            }
            _ => {}
        }
        DefaultAppsAction::None
    }

    fn activate(&mut self, id: ComponentId, layout: &DefaultAppsLayout) -> DefaultAppsAction {
        if !layout
            .buttons
            .actions
            .iter()
            .any(|button| button.id == id && button.enabled)
        {
            return DefaultAppsAction::None;
        }
        self.focus = Focus::Action(id.clone());
        match id.as_str() {
            "add" => DefaultAppsAction::Add,
            "edit" => DefaultAppsAction::Edit(layout.targets.clone()),
            "restore" => DefaultAppsAction::Restore(layout.targets.clone()),
            "select" => {
                let multi = !self.multi;
                self.finish_selection();
                self.multi = multi;
                DefaultAppsAction::None
            }
            _ => DefaultAppsAction::None,
        }
    }

    fn select(
        &mut self,
        index: usize,
        selection: ListPointerSelection,
        layout: &DefaultAppsLayout,
    ) -> DefaultAppsAction {
        let suffix = &layout.rows[index].suffix;
        self.move_to(index, layout);
        match selection {
            ListPointerSelection::Single => return DefaultAppsAction::Edit(vec![suffix.clone()]),
            ListPointerSelection::Toggle => {
                self.anchor.set(Some(suffix.clone()));
                if !self.selected.remove(suffix) {
                    self.selected.insert(suffix.clone());
                }
            }
            ListPointerSelection::Range { additive } => {
                let range = self.anchor.range(
                    index,
                    layout.current,
                    |id| layout.rows.iter().position(|row| row.suffix == id),
                    |pos| Some(layout.rows[pos].suffix.clone()),
                );
                if !additive {
                    self.selected.clear();
                }
                self.selected
                    .extend(range.map(|pos| layout.rows[pos].suffix.clone()));
            }
        }
        self.multi = true;
        DefaultAppsAction::None
    }

    fn move_to(&mut self, index: usize, layout: &DefaultAppsLayout) {
        self.current = Some(layout.rows[index].suffix.clone());
        self.focus = Focus::Rows;
        self.offset = layout.viewport().reveal(index).start();
        self.manually_scrolled = false;
    }

    fn navigate(&mut self, direction: ListNavigation, layout: &DefaultAppsLayout) {
        if layout.total == 0
            || (self.focus == Focus::Rows
                && layout.current == 0
                && direction == ListNavigation::Previous)
        {
            self.focus_search();
            return;
        }
        let index = match direction {
            ListNavigation::Previous | ListNavigation::Next if self.focus != Focus::Rows => {
                layout.current
            }
            _ => direction.index(
                layout.current,
                layout.total,
                usize::from(layout.list.height),
            ),
        };
        self.move_to(index, layout);
    }

    fn step_focus(&mut self, layout: &DefaultAppsLayout, reverse: bool) -> DefaultAppsAction {
        let mut stops = vec![Focus::Search];
        if layout.total > 0 {
            stops.push(Focus::Rows);
        }
        stops.extend(
            layout
                .buttons
                .actions
                .iter()
                .rev()
                .filter(|b| b.enabled)
                .map(|b| Focus::Action(b.id.clone())),
        );
        let current = stops
            .iter()
            .position(|focus| self.focus == *focus)
            .unwrap_or(0);
        let Some(next) = current
            .checked_add_signed(if reverse { -1 } else { 1 })
            .and_then(|i| stops.get(i))
        else {
            return DefaultAppsAction::Categories;
        };
        self.focus = next.clone();
        if self.focus == Focus::Rows {
            self.move_to(layout.current, layout);
        }
        DefaultAppsAction::None
    }
}
