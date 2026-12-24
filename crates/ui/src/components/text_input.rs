use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Borders, Paragraph, Widget};

use crate::TundraTheme;

use super::foundation::{
    char_index_for_terminal_column, terminal_width, truncate_to_terminal_width,
};
use super::text_clipboard::{TextClipboardAction, read_text_clipboard, write_text_clipboard};
use super::{
    ComponentEvent, ComponentId, ComponentState, InputEvent, Key, MouseButton, MouseKind,
    byte_index_for_char, char_count, contains_point, inner_area,
};

/// Keeps the cursor and selection when the text belongs to an existing form model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextEditState {
    cursor: Option<usize>,
    selection_anchor: Option<usize>,
}

impl TextEditState {
    pub fn from_input(input: &TextInput) -> Self {
        Self {
            cursor: Some(input.cursor()),
            selection_anchor: input.selection_anchor(),
        }
    }

    pub fn input(&self, id: impl Into<ComponentId>, value: &str) -> TextInput {
        let mut input = TextInput::new(id).with_horizontal_scroll(true);
        input.set_value(value);
        if let Some(cursor) = self.cursor {
            input.set_cursor(cursor);
        }
        input.set_selection_anchor(self.selection_anchor);
        input.set_focused(true);
        input
    }

    pub fn handle_event(
        &mut self,
        value: &mut String,
        event: InputEvent,
        area: Rect,
    ) -> ComponentEvent {
        let mut input = self.input("", value);
        let result = input.handle_event_borderless(event, area);
        *value = input.value().to_owned();
        self.cursor = Some(input.cursor());
        self.selection_anchor = input.selection_anchor();
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextInput {
    pub id: ComponentId,
    pub placeholder: String,
    pub state: ComponentState,
    text: String,
    cursor: usize,
    selection_anchor: Option<usize>,
    horizontal_scroll: bool,
    cursor_symbol: String,
    placeholder_when_focused: bool,
    sensitive: bool,
    capture_focused: Option<bool>,
    capture_name: Option<String>,
    background: Option<Color>,
}

impl TextInput {
    pub fn render_with_context(
        &self,
        area: Rect,
        buffer: &mut Buffer,
        context: &crate::RenderContext,
    ) {
        self.render(area, buffer, &context.compatibility_theme());
    }

    pub fn new(id: impl Into<ComponentId>) -> Self {
        Self {
            id: id.into(),
            placeholder: String::new(),
            state: ComponentState::default(),
            text: String::new(),
            cursor: 0,
            selection_anchor: None,
            horizontal_scroll: false,
            cursor_symbol: "_".to_string(),
            placeholder_when_focused: false,
            sensitive: false,
            capture_focused: None,
            capture_name: None,
            background: None,
        }
    }

    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub const fn with_background(mut self, background: Color) -> Self {
        self.background = Some(background);
        self
    }

    /// Password content is always hidden in exported snapshots, even during reveal.
    pub fn with_sensitive(mut self, sensitive: bool) -> Self {
        self.sensitive = sensitive;
        self
    }

    /// Allows an enclosing field to own the cursor styling while exposing its focus.
    pub fn with_capture_focused(mut self, focused: bool) -> Self {
        self.capture_focused = Some(focused);
        self
    }

    pub fn with_capture_name(mut self, name: impl Into<String>) -> Self {
        self.capture_name = Some(name.into());
        self
    }

    pub fn with_cursor_symbol(mut self, cursor_symbol: impl Into<String>) -> Self {
        self.cursor_symbol = cursor_symbol.into();
        self
    }

    pub fn with_horizontal_scroll(mut self, enabled: bool) -> Self {
        self.horizontal_scroll = enabled;
        self
    }

    /// Controls how an empty focused input is rendered.
    ///
    /// The default (`false`) renders the cursor instead of the placeholder.
    /// When enabled, the placeholder remains visible and the character cursor
    /// is suppressed so the two never overlap.
    pub fn with_placeholder_when_focused(mut self, visible: bool) -> Self {
        self.placeholder_when_focused = visible;
        self
    }

    pub fn value(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn selection_anchor(&self) -> Option<usize> {
        self.selection_anchor
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection_range().map(|range| {
            self.text
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect()
        })
    }

    /// Selection positions, like the cursor, count characters rather than UTF-8 bytes.
    pub fn set_selection_anchor(&mut self, anchor: Option<usize>) {
        self.selection_anchor = anchor.map(|anchor| anchor.min(char_count(&self.text)));
    }

    fn selection_range(&self) -> Option<std::ops::Range<usize>> {
        self.selection_anchor
            .filter(|anchor| *anchor != self.cursor)
            .map(|anchor| anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    pub fn set_value(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = char_count(&self.text);
        self.selection_anchor = None;
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.state.focused = focused;
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        self.cursor = cursor.min(char_count(&self.text));
        self.selection_anchor = None;
    }

    pub fn handle_event(&mut self, event: InputEvent, area: Rect) -> ComponentEvent {
        self.handle_event_in(event, area, true)
    }

    /// Handles input for a text field rendered without a surrounding block.
    pub fn handle_event_borderless(&mut self, event: InputEvent, area: Rect) -> ComponentEvent {
        self.handle_event_in(event, area, false)
    }

    /// Editable cells of a borderless input with a non-editable prefix.
    pub(crate) fn borderless_edit_area(area: Rect, prefix: &str) -> Rect {
        let width = terminal_width(prefix).min(usize::from(area.width)) as u16;
        Rect::new(area.x + width, area.y, area.width - width, area.height)
    }

    fn handle_event_in(&mut self, event: InputEvent, area: Rect, bordered: bool) -> ComponentEvent {
        if self.state.disabled {
            return ComponentEvent::None;
        }

        match event {
            InputEvent::Key(key) if !key.is_press_like() => ComponentEvent::None,
            InputEvent::FocusGained => {
                self.set_focused(true);
                ComponentEvent::Consumed
            }
            InputEvent::FocusLost => {
                self.set_focused(false);
                ComponentEvent::Consumed
            }
            InputEvent::Paste(value) if self.state.focused => self.paste_text(&value),
            InputEvent::Key(key)
                if self.state.focused
                    && let Some(action) = TextClipboardAction::for_key(&key) =>
            {
                if key.phase != crate::InputPhase::Press {
                    return ComponentEvent::Consumed;
                }
                match action {
                    TextClipboardAction::Paste => read_text_clipboard()
                        .map_or(ComponentEvent::None, |text| self.paste_text(&text)),
                    TextClipboardAction::Copy | TextClipboardAction::Cut => {
                        if self.sensitive {
                            return ComponentEvent::Consumed;
                        }
                        let Some(text) = self.selected_text() else {
                            return ComponentEvent::Consumed;
                        };
                        if !write_text_clipboard(text) {
                            return ComponentEvent::None;
                        }
                        if action == TextClipboardAction::Cut && self.delete_selection() {
                            ComponentEvent::Changed(self.id.clone())
                        } else {
                            ComponentEvent::Consumed
                        }
                    }
                }
            }
            InputEvent::Key(key) if self.state.focused => match key.key {
                Key::Char('a' | 'A')
                    if (key.modifiers.control || key.modifiers.super_key) && !key.modifiers.alt =>
                {
                    self.selection_anchor = Some(0);
                    self.cursor = char_count(&self.text);
                    ComponentEvent::Consumed
                }
                Key::Char(character) if !key.has_non_shift_modifier() => {
                    self.insert_char(character);
                    ComponentEvent::Changed(self.id.clone())
                }
                Key::Space => {
                    self.insert_char(' ');
                    ComponentEvent::Changed(self.id.clone())
                }
                Key::Backspace => {
                    if self.delete_before_cursor() {
                        ComponentEvent::Changed(self.id.clone())
                    } else {
                        ComponentEvent::Consumed
                    }
                }
                Key::Delete => {
                    if self.delete_at_cursor() {
                        ComponentEvent::Changed(self.id.clone())
                    } else {
                        ComponentEvent::Consumed
                    }
                }
                Key::Left => {
                    let cursor = if !key.modifiers.shift {
                        self.selection_range().map(|range| range.start)
                    } else {
                        None
                    }
                    .unwrap_or_else(|| self.cursor.saturating_sub(1));
                    self.move_cursor(cursor, key.modifiers.shift);
                    ComponentEvent::Consumed
                }
                Key::Right => {
                    let cursor = if !key.modifiers.shift {
                        self.selection_range().map(|range| range.end)
                    } else {
                        None
                    }
                    .unwrap_or_else(|| self.cursor.saturating_add(1).min(char_count(&self.text)));
                    self.move_cursor(cursor, key.modifiers.shift);
                    ComponentEvent::Consumed
                }
                Key::Home => {
                    self.move_cursor(0, key.modifiers.shift);
                    ComponentEvent::Consumed
                }
                Key::End => {
                    self.move_cursor(char_count(&self.text), key.modifiers.shift);
                    ComponentEvent::Consumed
                }
                Key::Enter => ComponentEvent::Activated(self.id.clone()),
                _ => ComponentEvent::None,
            },
            InputEvent::Mouse(mouse) => {
                let inside = contains_point(area, mouse.column(), mouse.row());
                match mouse.kind {
                    MouseKind::Move => {
                        if self.state.hovered != inside {
                            self.state.hovered = inside;
                            ComponentEvent::Changed(self.id.clone())
                        } else {
                            ComponentEvent::None
                        }
                    }
                    MouseKind::Down(MouseButton::Left) | MouseKind::Click(MouseButton::Left)
                        if inside =>
                    {
                        self.state.focused = true;
                        self.cursor = self.cursor_for_column(area, mouse.column(), bordered);
                        self.selection_anchor = None;
                        ComponentEvent::FocusRequested(self.id.clone())
                    }
                    _ => ComponentEvent::None,
                }
            }
            _ => ComponentEvent::None,
        }
    }

    pub fn render(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        self.bordered_widget(area, theme).render(area, buffer);
    }

    /// Renders the bordered text input through a Ratatui [`Frame`].
    pub fn render_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        frame.render_widget(self.bordered_widget(area, theme), area);
    }

    /// Renders the text input without a surrounding block.
    pub fn render_borderless(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        self.render_borderless_with_prefix(area, buffer, theme, "");
    }

    /// Renders a borderless text input with a non-editable prefix.
    pub fn render_borderless_with_prefix(
        &self,
        area: Rect,
        buffer: &mut Buffer,
        theme: &TundraTheme,
        prefix: &str,
    ) {
        self.borderless_widget(area, theme, prefix)
            .render(area, buffer);
    }

    /// Renders the borderless text input through a Ratatui [`Frame`].
    pub fn render_borderless_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        self.render_borderless_frame_with_prefix(frame, area, theme, "");
    }

    /// Renders a borderless text input with a non-editable prefix through a Ratatui [`Frame`].
    pub fn render_borderless_frame_with_prefix(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        theme: &TundraTheme,
        prefix: &str,
    ) {
        frame.render_widget(self.borderless_widget(area, theme, prefix), area);
    }

    fn visible_start(&self, max_width: usize) -> usize {
        if !self.horizontal_scroll || !self.state.focused || self.placeholder_is_visible() {
            return 0;
        }
        let available = max_width.saturating_sub(terminal_width(&self.cursor_symbol));
        let mut start = char_count(&self.text);
        for (byte, _) in self.text.char_indices().rev() {
            if terminal_width(&self.text[byte..]) > available {
                break;
            }
            start -= 1;
        }
        start.min(self.cursor)
    }

    fn display_line(
        &self,
        max_width: usize,
        theme: &TundraTheme,
        background: Color,
    ) -> Line<'static> {
        let placeholder_visible = self.placeholder_is_visible();
        let mut display = if placeholder_visible {
            self.placeholder.clone()
        } else {
            self.text.clone()
        };

        let cursor_visible = self.state.focused && !self.state.disabled && !placeholder_visible;
        if cursor_visible {
            let insert_at = byte_index_for_char(&display, self.cursor);
            display.insert_str(insert_at, &self.cursor_symbol);
        }

        let start = self.visible_start(max_width);
        let visible =
            truncate_to_terminal_width(&display[byte_index_for_char(&display, start)..], max_width);
        let selection = self.selection_range().filter(|_| self.state.focused);
        let cursor_len = if cursor_visible {
            char_count(&self.cursor_symbol)
        } else {
            0
        };
        let tokens = theme.tokens();
        let selected_style = tokens.filled_style(tokens.focus);
        let mut spans = Vec::new();
        let mut run = String::new();
        let mut run_style = Style::default();
        for (index, character) in visible.chars().enumerate() {
            let display_index = start + index;
            let is_cursor =
                cursor_visible && (self.cursor..self.cursor + cursor_len).contains(&display_index);
            let text_index = if cursor_visible && display_index >= self.cursor + cursor_len {
                display_index - cursor_len
            } else {
                display_index
            };
            let selected = !is_cursor
                && selection
                    .as_ref()
                    .is_some_and(|range| range.contains(&text_index));
            let style = if is_cursor {
                Style::default()
                    .fg(theme.readable_foreground_on(tokens.accent, background))
                    .add_modifier(Modifier::BOLD | Modifier::SLOW_BLINK)
            } else if selected {
                selected_style
            } else {
                Style::default()
            };
            if style != run_style && !run.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut run), run_style));
            }
            run_style = style;
            run.push(character);
        }
        spans.push(Span::styled(run, run_style));
        Line::from(spans)
    }

    fn bordered_widget(&self, area: Rect, theme: &TundraTheme) -> Paragraph<'static> {
        self.capture(area);
        let tokens = theme.tokens();
        let style = self.field_style(theme, tokens.surface);
        let hovered = theme
            .buttons
            .as_ref()
            .map_or(self.state.hovered, |buttons| {
                buttons
                    .hover_position
                    .is_some_and(|(x, y)| contains_point(area, x, y))
            });
        let border = if theme.color_capability == crate::ColorCapability::TrueColor
            && !self.state.disabled
            && ((self.state.focused && theme.keyboard_focus_visible()) || hovered)
        {
            crate::theme::readable_foreground(tokens.accent, style.bg.unwrap())
        } else {
            tokens.border
        };
        let block = theme
            .block()
            .borders(Borders::ALL)
            .style(style)
            .border_style(crate::theme::solid_border_style(style.fg(border)));
        let line = self.display_line(block.inner(area).width as usize, theme, style.bg.unwrap());
        Paragraph::new(line)
            .alignment(HorizontalAlignment::Left)
            .style(style)
            .block(block)
    }

    fn borderless_widget(
        &self,
        area: Rect,
        theme: &TundraTheme,
        prefix: &str,
    ) -> Paragraph<'static> {
        self.capture(area);
        let edit_area = Self::borderless_edit_area(area, prefix);
        let tokens = theme.tokens();
        let style = self.field_style(theme, tokens.raised);
        let background = style.bg.unwrap();
        let mut line = self.display_line(usize::from(edit_area.width), theme, background);
        let prefix_style = if self.state.disabled {
            style
        } else {
            style.fg(crate::theme::readable_foreground(tokens.muted, background))
        };
        line.spans
            .insert(0, Span::styled(prefix.to_string(), prefix_style));
        Paragraph::new(line)
            .alignment(HorizontalAlignment::Left)
            .style(style)
    }

    fn field_style(&self, theme: &TundraTheme, base: Color) -> Style {
        let tokens = theme.tokens();
        let background = self.background.unwrap_or(base);
        if self.state.disabled {
            return theme.disabled_style().bg(background);
        }
        let foreground = if self.placeholder_is_visible() {
            tokens.muted
        } else if self.state.focused && theme.keyboard_focus_visible() {
            tokens.accent
        } else {
            tokens.text
        };
        Style::default()
            .fg(theme.readable_foreground_on(foreground, background))
            .bg(background)
            .remove_modifier(Modifier::SLOW_BLINK)
    }

    fn capture(&self, area: Rect) {
        if !crate::automation::enabled() {
            return;
        }
        let mut node = crate::automation::node(
            self.id.as_str(),
            "textbox",
            self.capture_name.as_deref().unwrap_or(&self.placeholder),
            area,
        );
        node.focused = self.capture_focused.unwrap_or(self.state.focused);
        node.selected = self.selection_range().is_some();
        node.enabled = !self.state.disabled;
        node.sensitive = self.sensitive;
        node.actions = vec!["click".into(), "text".into(), "key".into()];
        crate::automation::record(node);
    }

    fn insert_char(&mut self, character: char) {
        self.delete_selection();
        let byte_index = byte_index_for_char(&self.text, self.cursor);
        self.text.insert(byte_index, character);
        self.cursor = self.cursor.saturating_add(1);
    }

    fn paste_text(&mut self, value: &str) -> ComponentEvent {
        let text: String = value.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() {
            return ComponentEvent::Consumed;
        }
        self.delete_selection();
        let offset = byte_index_for_char(&self.text, self.cursor);
        self.text.insert_str(offset, &text);
        self.cursor += char_count(&text);
        ComponentEvent::Changed(self.id.clone())
    }

    fn delete_before_cursor(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }

        let remove_at = byte_index_for_char(&self.text, self.cursor.saturating_sub(1));
        self.text.remove(remove_at);
        self.cursor = self.cursor.saturating_sub(1);
        true
    }

    fn delete_at_cursor(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor >= char_count(&self.text) {
            return false;
        }

        let remove_at = byte_index_for_char(&self.text, self.cursor);
        self.text.remove(remove_at);
        true
    }

    pub(crate) fn edit_word(&mut self, key: &crate::KeyEvent) -> ComponentEvent {
        let byte = byte_index_for_char(&self.text, self.cursor);
        let target = match key.key {
            Key::Left | Key::Backspace => {
                let mut before = self.text[..byte].chars().rev().peekable();
                let mut target = self.cursor;
                while before.next_if(|c| c.is_whitespace()).is_some() {
                    target -= 1;
                }
                while before.next_if(|c| !c.is_whitespace()).is_some() {
                    target -= 1;
                }
                target
            }
            Key::Right | Key::Delete => {
                let mut after = self.text[byte..].chars().peekable();
                let mut target = self.cursor;
                while after.next_if(|c| !c.is_whitespace()).is_some() {
                    target += 1;
                }
                while after.next_if(|c| c.is_whitespace()).is_some() {
                    target += 1;
                }
                target
            }
            Key::Home => 0,
            Key::End => char_count(&self.text),
            _ => return ComponentEvent::None,
        };
        if matches!(key.key, Key::Backspace | Key::Delete) {
            if self.selection_range().is_none() {
                self.move_cursor(target, true);
            }
            if self.delete_selection() {
                return ComponentEvent::Changed(self.id.clone());
            }
        } else {
            self.move_cursor(target, key.modifiers.shift);
        }
        ComponentEvent::Consumed
    }

    fn move_cursor(&mut self, cursor: usize, selecting: bool) {
        if selecting {
            self.selection_anchor.get_or_insert(self.cursor);
        } else {
            self.selection_anchor = None;
        }
        self.cursor = cursor;
    }

    fn delete_selection(&mut self) -> bool {
        let range = self.selection_range();
        self.selection_anchor = None;
        let Some(range) = range else {
            return false;
        };
        let start = byte_index_for_char(&self.text, range.start);
        let end = byte_index_for_char(&self.text, range.end);
        self.text.replace_range(start..end, "");
        self.cursor = range.start;
        true
    }

    fn cursor_for_column(&self, area: Rect, column: u16, bordered: bool) -> usize {
        let inner = if bordered { inner_area(area) } else { area };
        let start = self.visible_start(usize::from(inner.width));
        if inner.width == 0 || column <= inner.x {
            return start;
        }

        start
            + char_index_for_terminal_column(
                &self.text[byte_index_for_char(&self.text, start)..],
                usize::from(column.saturating_sub(inner.x)),
            )
    }

    fn placeholder_is_visible(&self) -> bool {
        self.text.is_empty()
            && !self.placeholder.is_empty()
            && (!self.state.focused || self.placeholder_when_focused)
    }
}
