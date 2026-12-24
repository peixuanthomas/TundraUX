use std::ops::RangeInclusive;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Borders, HighlightSpacing, List as RatatuiList, ListItem as RatatuiListItem,
    ListState as RatatuiListState, StatefulWidget,
};

use crate::TundraTheme;

use super::{
    ComponentEvent, ComponentId, ComponentState, ComponentTone, InputEvent, Key, KeyModifiers,
    MouseButton, MouseKind, Surface, contains_point, foundation::row_style,
};

mod viewport;
pub use viewport::{ListNavigation, ListViewport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListPointerSelection {
    Single,
    Toggle,
    Range { additive: bool },
}

impl ListPointerSelection {
    pub fn from_modifiers(modifiers: KeyModifiers, multi: bool, mode: bool) -> Self {
        if multi {
            let primary = modifiers.is_control() || modifiers.super_key || modifiers.meta;
            Self::for_multi(modifiers.shift, primary, mode)
        } else {
            Self::Single
        }
    }

    pub(crate) fn for_multi(range: bool, primary: bool, mode: bool) -> Self {
        if range {
            Self::Range { additive: primary }
        } else if primary || mode {
            Self::Toggle
        } else {
            Self::Single
        }
    }
}

/// Keeps a range start by record ID as the visible list order changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListRangeAnchor(Option<String>);

impl ListRangeAnchor {
    pub fn set(&mut self, id: Option<String>) {
        self.0 = id;
    }

    pub fn retain(&mut self, present: impl FnOnce(&str) -> bool) {
        if self.0.as_deref().is_some_and(|id| !present(id)) {
            self.0 = None;
        }
    }

    /// Resolves the inclusive range in visible order, using the current row if needed.
    pub fn range(
        &mut self,
        target: usize,
        current: usize,
        position: impl FnOnce(&str) -> Option<usize>,
        id_at: impl FnOnce(usize) -> Option<String>,
    ) -> RangeInclusive<usize> {
        let anchor = self.0.as_deref().and_then(position);
        let anchor = anchor.unwrap_or_else(|| {
            self.0 = id_at(current);
            current
        });
        anchor.min(target)..=anchor.max(target)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub id: ComponentId,
    pub label: String,
    pub description: Option<String>,
    pub disabled: bool,
    pub tone: ComponentTone,
}

impl ListItem {
    pub fn new(id: impl Into<ComponentId>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            disabled: false,
            tone: ComponentTone::Default,
        }
    }
    pub const fn tone(mut self, tone: ComponentTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub id: ComponentId,
    pub title: Option<String>,
    pub items: Vec<ListItem>,
    pub state: ComponentState,
    selected: Option<usize>,
    hovered: Option<usize>,
    pub(super) viewport_start: Option<usize>,
    highlight_symbol: Option<String>,
    background: Option<Color>,
}

impl List {
    /// Automatic viewport origin that keeps an absolute selection visible.
    pub const fn automatic_viewport_start(selected: usize, visible_height: usize) -> usize {
        if visible_height == 0 {
            0
        } else {
            selected.saturating_add(1).saturating_sub(visible_height)
        }
    }
    pub fn render_with_context(
        &self,
        area: Rect,
        buffer: &mut Buffer,
        context: &crate::RenderContext,
    ) {
        self.render(area, buffer, &context.compatibility_theme());
    }

    pub fn render_borderless_with_context(
        &self,
        area: Rect,
        buffer: &mut Buffer,
        context: &crate::RenderContext,
    ) {
        self.render_borderless(area, buffer, &context.compatibility_theme());
    }

    pub fn new(id: impl Into<ComponentId>, items: Vec<ListItem>) -> Self {
        let selected = items.iter().position(|item| !item.disabled);
        Self {
            id: id.into(),
            title: None,
            items,
            state: ComponentState::default(),
            selected,
            hovered: None,
            viewport_start: None,
            highlight_symbol: Some("▌ ".to_string()),
            background: None,
        }
    }
    pub const fn with_viewport_start(mut self, start: usize) -> Self {
        self.set_viewport_start(start);
        self
    }

    pub(crate) const fn set_viewport_start(&mut self, start: usize) {
        self.viewport_start = Some(start);
    }
    pub fn with_highlight_symbol(mut self, symbol: Option<impl Into<String>>) -> Self {
        self.highlight_symbol = symbol.map(Into::into);
        self
    }

    pub const fn with_background(mut self, background: Color) -> Self {
        self.background = Some(background);
        self
    }

    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_item(&self) -> Option<&ListItem> {
        self.selected.and_then(|index| self.items.get(index))
    }

    pub fn hovered_index(&self) -> Option<usize> {
        self.hovered
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.state.focused = focused;
    }

    pub fn set_selected(&mut self, index: Option<usize>) {
        self.selected = index
            .filter(|index| self.items.get(*index).is_some())
            .or_else(|| self.items.iter().position(|item| !item.disabled));
    }

    pub(crate) fn set_hovered(&mut self, index: Option<usize>) {
        self.hovered = index.filter(|index| self.items.get(*index).is_some());
    }

    pub fn handle_event(&mut self, event: InputEvent, area: Rect) -> ComponentEvent {
        self.handle_event_in(event, area, true)
    }

    /// Handles input for a list rendered without a surrounding block.
    pub fn handle_event_borderless(&mut self, event: InputEvent, area: Rect) -> ComponentEvent {
        self.handle_event_in(event, area, false)
    }

    pub fn borderless_item_index_at(&self, area: Rect, column: u16, row: u16) -> Option<usize> {
        self.item_index_at(area, column, row, false)
    }

    fn handle_event_in(&mut self, event: InputEvent, area: Rect, bordered: bool) -> ComponentEvent {
        match event {
            InputEvent::Key(key) if !key.is_press_like() => ComponentEvent::None,
            InputEvent::FocusGained => {
                self.set_focused(true);
                ComponentEvent::Consumed
            }
            InputEvent::FocusLost => {
                self.set_focused(false);
                self.hovered = None;
                ComponentEvent::Consumed
            }
            InputEvent::Key(key) if self.state.focused => {
                let result = match key.key {
                    Key::Up => self.select_previous(),
                    Key::Down => self.select_next(),
                    Key::Home => self.select_first(),
                    Key::End => self.select_last(),
                    Key::Enter | Key::Space => self
                        .selected_item()
                        .map(|item| ComponentEvent::Activated(item.id.clone()))
                        .unwrap_or(ComponentEvent::Consumed),
                    _ => ComponentEvent::None,
                };
                if result.is_consumed() {
                    self.hovered = None;
                }
                if matches!(key.key, Key::Up | Key::Down | Key::Home | Key::End)
                    && let (Some(start), Some(selected)) = (self.viewport_start, self.selected)
                {
                    let next = self
                        .viewport(area, bordered, start)
                        .reveal(selected)
                        .start();
                    self.viewport_start = Some(next);
                    if next != start && result == ComponentEvent::Consumed {
                        return ComponentEvent::Changed(self.id.clone());
                    }
                }
                result
            }
            InputEvent::Mouse(mouse) => {
                let index = self.item_index_at(area, mouse.column(), mouse.row(), bordered);
                match mouse.kind {
                    MouseKind::Move => {
                        if self.hovered != index {
                            self.hovered = index;
                            ComponentEvent::Changed(self.id.clone())
                        } else {
                            ComponentEvent::None
                        }
                    }
                    MouseKind::ScrollUp | MouseKind::ScrollDown
                        if contains_point(area, mouse.column(), mouse.row()) =>
                    {
                        self.hovered = None;
                        let start = self.viewport_offset(area, bordered);
                        let delta = if mouse.kind == MouseKind::ScrollDown {
                            1
                        } else {
                            -1
                        };
                        self.viewport_start = Some(
                            self.viewport(area, bordered, start.saturating_add_signed(delta))
                                .start(),
                        );
                        ComponentEvent::Changed(self.id.clone())
                    }
                    MouseKind::Down(MouseButton::Left) | MouseKind::Click(MouseButton::Left) => {
                        self.select_from_pointer(index)
                    }
                    MouseKind::DoubleClick(MouseButton::Left) => {
                        match self.select_from_pointer(index) {
                            ComponentEvent::Selected(_, index) => {
                                ComponentEvent::Activated(self.items[index].id.clone())
                            }
                            event => event,
                        }
                    }
                    _ => ComponentEvent::None,
                }
            }
            _ => ComponentEvent::None,
        }
    }

    pub fn render(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        let mut state = self.ratatui_state(area, true);
        StatefulWidget::render(
            self.ratatui_widget(theme, area, true),
            area,
            buffer,
            &mut state,
        );
    }

    /// Renders the bordered list through a Ratatui [`Frame`].
    pub fn render_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        let mut state = self.ratatui_state(area, true);
        frame.render_stateful_widget(self.ratatui_widget(theme, area, true), area, &mut state);
    }

    /// Renders the list with Ratatui's official `List` widget and no surrounding block.
    pub fn render_borderless(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        let mut state = self.ratatui_state(area, false);
        StatefulWidget::render(
            self.ratatui_widget(theme, area, false),
            area,
            buffer,
            &mut state,
        );
    }

    /// Renders a borderless list through a Ratatui [`Frame`].
    pub fn render_borderless_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        let mut state = self.ratatui_state(area, false);
        frame.render_stateful_widget(self.ratatui_widget(theme, area, false), area, &mut state);
    }

    fn select_from_pointer(&mut self, index: Option<usize>) -> ComponentEvent {
        let Some(index) = index else {
            return ComponentEvent::None;
        };
        if self.items.get(index).is_none_or(|item| item.disabled) {
            return ComponentEvent::Consumed;
        }

        self.state.focused = true;
        self.hovered = None;
        self.selected = Some(index);
        ComponentEvent::Selected(self.id.clone(), index)
    }

    fn select_first(&mut self) -> ComponentEvent {
        self.select_index(self.items.iter().position(|item| !item.disabled))
    }

    fn select_last(&mut self) -> ComponentEvent {
        self.select_index(self.items.iter().rposition(|item| !item.disabled))
    }

    fn select_previous(&mut self) -> ComponentEvent {
        let selected = self.selected.unwrap_or(self.items.len());
        let next = self.items[..selected]
            .iter()
            .rposition(|item| !item.disabled);
        self.select_index(next)
    }

    fn select_next(&mut self) -> ComponentEvent {
        let start = self
            .selected
            .map(|index| index.saturating_add(1))
            .unwrap_or(0);
        let next = self.items[start..]
            .iter()
            .position(|item| !item.disabled)
            .map(|index| index + start);
        self.select_index(next)
    }

    fn select_index(&mut self, index: Option<usize>) -> ComponentEvent {
        let Some(index) = index else {
            return ComponentEvent::Consumed;
        };
        if self.selected == Some(index) {
            ComponentEvent::Consumed
        } else {
            self.selected = Some(index);
            ComponentEvent::Selected(self.id.clone(), index)
        }
    }

    fn item_index_at(&self, area: Rect, column: u16, row: u16, bordered: bool) -> Option<usize> {
        let inner = self.inner(area, bordered);
        if !contains_point(inner, column, row) {
            return None;
        }

        self.viewport(area, bordered, self.viewport_offset(area, bordered))
            .at(usize::from(row.saturating_sub(inner.y)))
    }

    fn ratatui_widget<'a>(
        &'a self,
        theme: &TundraTheme,
        area: Rect,
        bordered: bool,
    ) -> RatatuiList<'a> {
        let start = self.viewport_offset(area, bordered);
        let hovered = match theme
            .buttons
            .as_ref()
            .and_then(|buttons| buttons.surface_hover_position)
        {
            Some((x, y)) => self.item_index_at(area, x, y, bordered),
            None => self.hovered,
        };
        let tokens = theme.tokens();
        let background = self.background.unwrap_or(tokens.surface);
        let items = self
            .items
            .iter()
            .enumerate()
            .skip(start)
            .take(usize::from(self.inner(area, bordered).height))
            .map(|(index, item)| {
                let selected = self.selected == Some(index);
                let state = ComponentState {
                    focused: self.state.focused && selected,
                    selected,
                    hovered: hovered == Some(index),
                    disabled: self.state.disabled || item.disabled,
                    ..Default::default()
                };
                let mut style = row_style(state, theme, background);
                if !state.disabled && item.tone != ComponentTone::Default {
                    let foreground = item.tone.color(&tokens);
                    let foreground = if theme.color_capability == crate::ColorCapability::Ansi {
                        theme.readable_foreground_on(foreground, style.bg.unwrap())
                    } else {
                        foreground
                    };
                    style = style.fg(foreground);
                }
                let mut label = Line::from(Span::styled(item.label.as_str(), style));
                if let Some(description) = &item.description {
                    let hint = if state.disabled {
                        style
                    } else {
                        style.fg(crate::theme::readable_foreground(
                            tokens.muted,
                            style.bg.unwrap(),
                        ))
                    };
                    label
                        .spans
                        .push(Span::styled(format!(" - {description}"), hint));
                }
                RatatuiListItem::new(label).style(style.remove_modifier(Modifier::UNDERLINED))
            });
        let selected_disabled = self
            .selected
            .and_then(|index| self.items.get(index))
            .is_some_and(|item| item.disabled)
            || self.state.disabled;
        let marker = self.highlight_symbol.as_deref().unwrap_or("");
        let marker = if selected_disabled {
            Span::raw(" ".repeat(super::terminal_width(marker)))
        } else {
            let state = ComponentState::default()
                .selected(true)
                .hovered(hovered == self.selected && self.selected.is_some());
            let background = row_style(state, theme, background).bg.unwrap();
            Span::styled(
                marker,
                Style::default().fg(theme.readable_foreground_on(tokens.accent, background)),
            )
        };
        let widget = RatatuiList::new(items)
            .style(theme.surface_style().bg(background))
            .highlight_symbol(marker)
            .highlight_spacing(if self.highlight_symbol.is_some() {
                HighlightSpacing::Always
            } else {
                HighlightSpacing::Never
            });

        if !bordered && self.title.is_none() {
            return widget;
        }

        let block = match self.title.as_deref() {
            Some(title) => theme
                .block()
                .title(title)
                .title_style(theme.title_style())
                .borders(if bordered {
                    Borders::ALL
                } else {
                    Borders::NONE
                })
                .border_style(theme.selectable_border_style(self.state.focused))
                .style(theme.surface_style().bg(background)),
            None => theme
                .block()
                .borders(Borders::ALL)
                .border_style(theme.selectable_border_style(self.state.focused))
                .style(theme.surface_style().bg(background)),
        };
        widget.block(block)
    }

    fn ratatui_state(&self, area: Rect, bordered: bool) -> RatatuiListState {
        self.capture(area, bordered);
        let start = self.viewport_offset(area, bordered);
        RatatuiListState::default().with_selected(
            self.selected
                .and_then(|selected| selected.checked_sub(start))
                .filter(|row| *row < usize::from(self.inner(area, bordered).height)),
        )
    }

    fn capture(&self, area: Rect, bordered: bool) {
        if !crate::automation::enabled() {
            return;
        }
        let _scope = crate::automation::scope(
            self.id.as_str(),
            "list",
            self.title.as_deref().unwrap_or(""),
            area,
        );
        let inner = self.inner(area, bordered);
        let start = self.viewport_offset(area, bordered);
        for (index, item) in self
            .items
            .iter()
            .enumerate()
            .skip(start)
            .take(usize::from(inner.height))
        {
            let mut state = self.state;
            state.selected = self.selected == Some(index);
            state.focused &= state.selected;
            state.disabled |= item.disabled;
            crate::automation::control(
                item.id.as_str(),
                "listitem",
                &item.label,
                Rect::new(inner.x, inner.y + (index - start) as u16, inner.width, 1),
                state,
                &["click", "double_click"],
            );
        }
    }

    fn viewport_offset(&self, area: Rect, bordered: bool) -> usize {
        let height = usize::from(self.inner(area, bordered).height);
        if height == 0 {
            return 0;
        }

        if let Some(start) = self.viewport_start {
            self.viewport(area, bordered, start).start()
        } else {
            self.viewport(area, bordered, 0)
                .reveal(self.selected.unwrap_or(0))
                .start()
        }
    }

    fn viewport(&self, area: Rect, bordered: bool, offset: usize) -> ListViewport {
        ListViewport::new(
            self.items.len(),
            usize::from(self.inner(area, bordered).height),
            offset,
        )
    }

    fn inner(&self, area: Rect, bordered: bool) -> Rect {
        let mut surface = Surface::new().bordered(bordered);
        surface.title = self.title.clone();
        surface.inner(area)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/components/list/viewport_tests.rs"]
mod viewport_tests;
