use std::borrow::Cow;
use std::time::Duration;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Borders, Paragraph, Widget};

use crate::TundraTheme;

use super::foundation::terminal_width;
use super::{
    ComponentEvent, ComponentId, ComponentState, InputEvent, Key, MouseKind, RainbowText,
    contains_point,
};

/// The exact rectangle painted by a shared button, reused by the host for
/// pointer capture. IDs distinguish adjacent controls across redraws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonRegion {
    pub id: ComponentId,
    pub area: Rect,
    pub disabled: bool,
}

/// Explicit per-frame interaction context. Compatibility themes share this
/// collector, so nested dialogs and legacy pages register the same rectangles
/// they paint without a second, potentially divergent button layout.
#[derive(Debug, Clone)]
pub struct ButtonFrame {
    pub keyboard_focus_visible: bool,
    pub hover_position: Option<(u16, u16)>,
    pub(super) surface_hover_position: Option<(u16, u16)>,
    pub background: ratatui::style::Color,
    pub accent: ratatui::style::Color,
    pub pressed_color: ratatui::style::Color,
    pub hovered: Option<ButtonRegion>,
    pub pressed: Option<ButtonRegion>,
    regions: std::sync::Arc<std::sync::Mutex<Vec<ButtonRegion>>>,
}

impl PartialEq for ButtonFrame {
    fn eq(&self, other: &Self) -> bool {
        self.background == other.background
            && self.keyboard_focus_visible == other.keyboard_focus_visible
            && self.hover_position == other.hover_position
            && self.surface_hover_position == other.surface_hover_position
            && self.accent == other.accent
            && self.pressed_color == other.pressed_color
            && self.hovered == other.hovered
            && self.pressed == other.pressed
            && std::sync::Arc::ptr_eq(&self.regions, &other.regions)
    }
}
impl Eq for ButtonFrame {}

impl ButtonFrame {
    pub fn new(
        hovered: Option<ButtonRegion>,
        pressed: Option<ButtonRegion>,
        theme: &TundraTheme,
    ) -> Self {
        Self {
            keyboard_focus_visible: true,
            hover_position: None,
            surface_hover_position: None,
            background: theme.background,
            accent: theme.accent_color,
            pressed_color: theme.button_pressed_color(),
            hovered,
            pressed,
            regions: Default::default(),
        }
    }

    pub fn regions(&self) -> Vec<ButtonRegion> {
        self.regions.lock().expect("button frame registry").clone()
    }

    /// Match buttons and list rows against the geometry painted on this surface.
    pub fn set_surface_hover_position(&mut self, position: Option<(u16, u16)>) {
        self.surface_hover_position = position;
    }

    pub(crate) fn block_button_hover(&mut self, blocks: impl FnOnce((u16, u16)) -> bool) {
        if self.surface_hover_position.is_some_and(blocks) {
            self.surface_hover_position = None;
        }
    }

    /// Registers a visible button after a scrolling page translates its canvas.
    pub fn register_region(&self, region: ButtonRegion) {
        if region.area.width > 0 && region.area.height > 0 {
            self.regions
                .lock()
                .expect("button frame registry")
                .push(region);
        }
    }
}

/// Fills the narrow separator between neighboring controls with their painted backgrounds.
pub fn fill_button_gaps(buffer: &mut Buffer, areas: impl IntoIterator<Item = Rect>) {
    let mut previous: Option<Rect> = None;
    for current in areas.into_iter().filter(|area| !area.is_empty()) {
        if let Some(other) = previous {
            let (left, right) = if current.x > other.x {
                (other, current)
            } else {
                (current, other)
            };
            let gap = right.x.saturating_sub(left.right());
            if left.y == right.y && left.height == right.height && (1..=2).contains(&gap) {
                for y in left.y..left.bottom() {
                    let (Some(a), Some(b)) = (
                        buffer.cell((left.x, y)),
                        buffer.cell((right.x, y)),
                    ) else {
                        continue;
                    };
                    let (a, b) = (a.bg, b.bg);
                    for offset in 0..gap {
                        let cell = &mut buffer[(left.right() + offset, y)];
                        cell.reset();
                        if gap == 1 && a != b {
                            cell.set_symbol("▌").set_fg(a).set_bg(b);
                        } else {
                            cell.set_bg(if offset == 0 { a } else { b });
                        }
                    }
                }
            }
        }
        previous = Some(current);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonEmphasis {
    #[default]
    Normal,
    Primary,
    Close,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub id: ComponentId,
    pub label: String,
    pub state: ComponentState,
    pub bracketed_label: bool,
    pub latched: bool,
    pub current: bool,
    pub centered_label: bool,
    pub pressed_fill: bool,
    pub emphasis: ButtonEmphasis,
    pub focus_fill: Option<ratatui::style::Color>,
    pub surface_border: bool,
    pub label_alignment: HorizontalAlignment,
    background: Option<Color>,
    capture_role: &'static str,
    sensitive: bool,
    capture_selected: Option<bool>,
    capture_name: Option<String>,
    rainbow_elapsed: Option<Duration>,
}

impl Button {
    pub fn render_with_context(
        &self,
        area: Rect,
        buffer: &mut Buffer,
        context: &crate::RenderContext,
    ) {
        self.render(area, buffer, &context.compatibility_theme());
    }

    pub fn new(id: impl Into<ComponentId>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state: ComponentState::default(),
            bracketed_label: false,
            latched: false,
            current: false,
            centered_label: false,
            pressed_fill: false,
            emphasis: ButtonEmphasis::Normal,
            focus_fill: None,
            surface_border: true,
            label_alignment: HorizontalAlignment::Center,
            background: None,
            capture_role: "button",
            sensitive: false,
            capture_selected: None,
            capture_name: None,
            rainbow_elapsed: None,
        }
    }

    /// Keeps the shared button's interaction styles while allowing literal keycaps.
    pub fn with_bracketed_label(mut self, bracketed: bool) -> Self {
        self.bracketed_label = bracketed;
        self
    }

    /// Persistent pressed feedback, independent of pointer or keyboard focus.
    pub fn with_latched(mut self, latched: bool) -> Self {
        self.latched = latched;
        self
    }

    /// Highlights the current page or value independently of input focus.
    pub fn with_current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    pub fn with_centered_label(mut self, centered: bool) -> Self {
        self.centered_label = centered;
        self
    }

    /// Cycles rainbow text from real elapsed time in every interaction state.
    /// Background, border, modifiers and input handling retain their usual feedback.
    pub fn with_rainbow_label(mut self, elapsed: Duration) -> Self {
        self.rainbow_elapsed = Some(elapsed);
        self
    }

    /// Fill held or latched keycaps and keep their legends readable.
    pub fn with_pressed_fill(mut self, filled: bool) -> Self {
        self.pressed_fill = filled;
        self
    }

    pub fn with_emphasis(mut self, emphasis: ButtonEmphasis) -> Self {
        self.emphasis = emphasis;
        self
    }

    pub fn with_focus_fill(mut self, fill: Option<ratatui::style::Color>) -> Self {
        self.focus_fill = fill;
        self
    }

    pub fn with_background(mut self, background: Color) -> Self {
        self.background = Some(background);
        self
    }

    /// Controls the frame around rich content; ordinary bordered rendering is unchanged.
    pub fn with_surface_border(mut self, bordered: bool) -> Self {
        self.surface_border = bordered;
        self
    }

    pub fn with_label_alignment(mut self, alignment: HorizontalAlignment) -> Self {
        self.label_alignment = alignment;
        self
    }

    /// Describes fields and checkboxes that reuse the shared button painting.
    pub fn with_capture_role(mut self, role: &'static str) -> Self {
        self.capture_role = role;
        self
    }

    pub fn with_sensitive(mut self, sensitive: bool) -> Self {
        self.sensitive = sensitive;
        self
    }

    /// A checkbox value is independent of the field currently receiving input.
    pub fn with_capture_selected(mut self, selected: bool) -> Self {
        self.capture_selected = Some(selected);
        self
    }

    pub fn with_capture_name(mut self, name: impl Into<String>) -> Self {
        self.capture_name = Some(name.into());
        self
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.state.focused = focused;
        if !focused {
            self.state.active = false;
        }
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.state.disabled = disabled;
        if disabled {
            self.state.active = false;
            self.state.hovered = false;
        }
    }

    pub fn handle_event(&mut self, event: InputEvent, area: Rect) -> ComponentEvent {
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
                self.state.hovered = false;
                ComponentEvent::Consumed
            }
            InputEvent::Key(key) if self.state.focused => match key.key {
                Key::Enter | Key::Space => ComponentEvent::Activated(self.id.clone()),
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
                    MouseKind::Down(button) if inside && button == super::MouseButton::Left => {
                        self.state.focused = true;
                        self.state.hovered = true;
                        self.state.active = true;
                        ComponentEvent::FocusRequested(self.id.clone())
                    }
                    MouseKind::Up(super::MouseButton::Left) => {
                        self.state.hovered = false;
                        let was_active = self.state.active;
                        self.state.active = false;
                        if was_active && inside {
                            ComponentEvent::Activated(self.id.clone())
                        } else if was_active {
                            ComponentEvent::Consumed
                        } else {
                            ComponentEvent::None
                        }
                    }
                    MouseKind::Drag(super::MouseButton::Left) if self.state.active && !inside => {
                        self.state.hovered = false;
                        self.state.active = false;
                        ComponentEvent::Consumed
                    }
                    MouseKind::Click(button) if inside && button == super::MouseButton::Left => {
                        self.state.focused = true;
                        self.state.hovered = false;
                        self.state.active = false;
                        ComponentEvent::Activated(self.id.clone())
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

    /// Renders the bordered button through a Ratatui [`Frame`].
    pub fn render_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        frame.render_widget(self.bordered_widget(area, theme), area);
    }

    /// Renders a single-line button without a surrounding block.
    pub fn render_borderless(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        self.borderless_widget(area, theme).render(area, buffer);
    }

    /// Renders a single-line button without a surrounding block through a Ratatui [`Frame`].
    pub fn render_borderless_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        frame.render_widget(self.borderless_widget(area, theme), area);
    }

    /// Alias for [`Button::render_borderless_frame`] for inline action rows.
    pub fn render_inline_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        self.render_borderless_frame(frame, area, theme);
    }

    /// Renders only the interactive surface for a rich-content button.
    ///
    /// The caller may overlay specialized content such as an application icon,
    /// while the shared component remains responsible for the themed border,
    /// background, focus, disabled, and selected states.
    pub fn render_surface(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        self.surface_widget(area, theme).render(area, buffer);
    }

    /// Frame variant of [`Button::render_surface`].
    pub fn render_surface_frame(&self, frame: &mut Frame<'_>, area: Rect, theme: &TundraTheme) {
        frame.render_widget(self.surface_widget(area, theme), area);
    }

    /// Width of the button label after applying its configured decoration.
    pub fn rendered_label_width(&self) -> usize {
        self.display_label()
            .lines()
            .map(terminal_width)
            .max()
            .unwrap_or(0)
    }

    fn bordered_widget<'a>(&'a self, area: Rect, theme: &TundraTheme) -> Paragraph<'a> {
        let state = self.render_state(area, theme);
        let style = self.style_for_state(state, theme, false);
        let background_style = style.remove_modifier(Modifier::UNDERLINED);
        Paragraph::new(self.label_text(area.height.saturating_sub(2), style, theme))
            .alignment(self.label_alignment)
            .style(background_style)
            .block(
                theme
                    .block()
                    .borders(Borders::ALL)
                    .style(background_style)
                    .border_style(self.border_style(state, theme).bg(style.bg.unwrap())),
            )
    }

    fn borderless_widget<'a>(&'a self, area: Rect, theme: &TundraTheme) -> Paragraph<'a> {
        let state = self.render_state(area, theme);
        let style = self.style_for_state(state, theme, false);
        Paragraph::new(self.label_text(area.height, style, theme))
            .alignment(self.label_alignment)
            .style(style.remove_modifier(Modifier::UNDERLINED))
    }

    fn label_text(&self, height: u16, style: Style, theme: &TundraTheme) -> Text<'_> {
        let mut lines = Text::from(self.display_label()).lines;
        if style.add_modifier.contains(Modifier::UNDERLINED) {
            for line in &mut lines {
                let Some(span) = line.spans.first() else {
                    continue;
                };
                let value = span.content.as_ref();
                let label = value.trim();
                if label.is_empty() {
                    continue;
                }
                let start = value.len() - value.trim_start().len();
                let end = start + label.len();
                *line = Line::from(vec![
                    Span::raw(value[..start].to_owned()),
                    Span::styled(label.to_owned(), style),
                    Span::raw(value[end..].to_owned()),
                ]);
            }
        }
        if self.centered_label {
            let padding = usize::from(height).saturating_sub(lines.len()) / 2;
            lines.splice(0..0, std::iter::repeat_n(Line::default(), padding));
        }
        let text = Text::from(lines);
        match self.rainbow_elapsed {
            Some(elapsed)
                if theme.color_capability == crate::ColorCapability::TrueColor
                    && !self.state.disabled =>
            {
                RainbowText::new(text, elapsed).into_text()
            }
            _ => text,
        }
    }

    fn display_label(&self) -> Cow<'_, str> {
        if !self.bracketed_label {
            return Cow::Borrowed(self.label.as_str());
        }
        let trimmed = self.label.trim();
        if trimmed.is_empty() || (trimmed.starts_with('[') && trimmed.ends_with(']')) {
            return Cow::Borrowed(self.label.as_str());
        }

        // Reuse up to two existing ASCII padding cells so fixed-width inline
        // buttons retain their established layout after adding the brackets.
        let leading_len = self
            .label
            .len()
            .saturating_sub(self.label.trim_start().len());
        let trailing_start = leading_len.saturating_add(trimmed.len());
        let mut leading = &self.label[..leading_len];
        let mut trailing = &self.label[trailing_start..];
        let mut reclaimed = 0;
        while reclaimed < 2 && trailing.ends_with(' ') {
            trailing = &trailing[..trailing.len().saturating_sub(1)];
            reclaimed += 1;
        }
        while reclaimed < 2 && leading.ends_with(' ') {
            leading = &leading[..leading.len().saturating_sub(1)];
            reclaimed += 1;
        }

        Cow::Owned(format!("{leading}[{trimmed}]{trailing}"))
    }

    fn surface_widget(&self, area: Rect, theme: &TundraTheme) -> Paragraph<'static> {
        let state = self.render_state(area, theme);
        let style = self
            .style_for_state(state, theme, true)
            .remove_modifier(Modifier::UNDERLINED);
        Paragraph::new("")
            .alignment(HorizontalAlignment::Left)
            .style(style)
            .block(
                theme
                    .block()
                    .borders(if self.surface_border {
                        Borders::ALL
                    } else {
                        Borders::NONE
                    })
                    .style(style)
                    .border_style(self.border_style(state, theme).bg(style.bg.unwrap())),
            )
    }

    /// Resolves the rich-content label style without registering another region.
    /// Apply it to the label text to keep the focus underline out of the surrounding cells.
    pub fn surface_style(&self, area: Rect, theme: &TundraTheme) -> Style {
        self.style_for_state(self.resolved_state(area, theme), theme, true)
    }

    fn render_state(&self, area: Rect, theme: &TundraTheme) -> ComponentState {
        let mut captured_state = self.state;
        captured_state.focused |= self.state.selected && !self.current;
        captured_state.selected |= self.current || self.latched;
        if crate::automation::enabled() {
            let mut node = crate::automation::node(
                self.id.as_str(),
                self.capture_role,
                self.capture_name.as_deref().unwrap_or(&self.label),
                area,
            );
            node.focused = captured_state.focused;
            node.selected = self.capture_selected.unwrap_or(captured_state.selected);
            node.enabled = !captured_state.disabled;
            node.sensitive = self.sensitive;
            node.actions = if self.capture_role == "textbox" {
                vec!["click".into(), "text".into(), "key".into()]
            } else {
                vec!["click".into()]
            };
            crate::automation::record(node);
        }
        if let Some(frame) = &theme.buttons {
            frame.register_region(ButtonRegion {
                id: self.id.clone(),
                area,
                disabled: self.state.disabled,
            });
        }
        self.resolved_state(area, theme)
    }

    fn resolved_state(&self, area: Rect, theme: &TundraTheme) -> ComponentState {
        let mut state = self.state;
        if let Some(frame) = &theme.buttons {
            state.focused &= frame.keyboard_focus_visible;
            state.selected &= frame.keyboard_focus_visible;
            let matches = |region: &ButtonRegion| {
                region.id == self.id && region.area == area && region.disabled == state.disabled
            };
            state.hovered = !state.disabled
                && (frame.hovered.as_ref().is_some_and(matches)
                    || frame
                        .surface_hover_position
                        .is_some_and(|(x, y)| contains_point(area, x, y)));
            state.active = state.hovered && frame.pressed.as_ref().is_some_and(matches);
        }
        state.active |= self.latched && !state.disabled;
        state.selected |= self.current;
        state
    }

    fn border_style(&self, state: ComponentState, theme: &TundraTheme) -> Style {
        if state.disabled {
            return theme.disabled_style();
        }
        if theme.color_capability == crate::ColorCapability::Ansi {
            return theme.border_style();
        }
        if self.emphasis == ButtonEmphasis::Danger {
            let style = self.style_for_state(state, theme, false);
            return theme.border_style().fg(style.fg.unwrap());
        }
        if state.active {
            if self.pressed_fill {
                return theme
                    .border_style()
                    .fg(theme.button_pressed_color())
                    .bg(theme.button_pressed_color());
            }
            return theme.border_style().fg(theme.button_pressed_color());
        }
        if state.hovered || state.focused || (state.selected && !self.current) {
            return theme.border_style().fg(theme.button_accent_color());
        }
        if self.emphasis == ButtonEmphasis::Primary {
            theme.border_style().fg(theme.button_accent_color())
        } else {
            theme.border_style()
        }
    }

    fn style_for_state(&self, state: ComponentState, theme: &TundraTheme, surface: bool) -> Style {
        if state.disabled {
            let style = theme.disabled_style();
            return self.background.map_or(style, |color| style.bg(color));
        }

        let focused = state.focused || (state.selected && !self.current);
        let mut style = if theme.color_capability == crate::ColorCapability::Ansi {
            self.classic_style(state, focused, &theme.tokens())
        } else {
            self.full_color_style(state, focused, surface, theme)
        };
        if self.current || state.active || focused || self.emphasis == ButtonEmphasis::Primary {
            style = style.add_modifier(Modifier::BOLD);
        }
        if focused {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        style
    }

    fn classic_style(
        &self,
        state: ComponentState,
        focused: bool,
        tokens: &crate::ThemeTokens,
    ) -> Style {
        let danger = matches!(
            self.emphasis,
            ButtonEmphasis::Close | ButtonEmphasis::Danger
        );
        if state.active {
            return tokens.filled_style(if danger { tokens.danger } else { tokens.accent });
        }
        if danger && state.hovered {
            return tokens.filled_style(Color::Red);
        }
        let foreground = if danger {
            tokens.danger
        } else if state.hovered && (self.current || self.emphasis == ButtonEmphasis::Primary) {
            tokens.focus
        } else if self.current
            || focused
            || state.hovered
            || self.emphasis == ButtonEmphasis::Primary
        {
            tokens.accent
        } else {
            tokens.text
        };
        Style::default().fg(foreground).bg(tokens.canvas)
    }

    fn full_color_style(
        &self,
        state: ComponentState,
        focused: bool,
        surface: bool,
        theme: &TundraTheme,
    ) -> Style {
        let tokens = theme.tokens();
        let base = if self.current {
            tokens.selected_row_background()
        } else {
            self.background.unwrap_or(if self.pressed_fill {
                tokens.canvas
            } else if surface {
                tokens.surface
            } else {
                tokens.control_background()
            })
        };
        let background = if state.active || state.hovered {
            tokens.interaction_background(base, state.active)
        } else if focused && !self.current {
            self.focus_fill.unwrap_or(base)
        } else {
            base
        };
        let accent = theme.button_accent_color();
        let pressed = theme.button_pressed_color();
        let mut style = match self.emphasis {
            ButtonEmphasis::Primary => {
                let fill = if state.active {
                    pressed
                } else if state.hovered {
                    theme.button_hover_fill()
                } else {
                    accent
                };
                tokens.filled_style(fill)
            }
            ButtonEmphasis::Danger if state.hovered || state.active => {
                let red = crate::theme::lighten(tokens.danger, if state.active { 25 } else { 12 });
                // Keep the shared button fill and adjust the red label when contrast is low.
                let foreground = [0, 250, 500, 750]
                    .into_iter()
                    .map(|amount| crate::theme::interpolate_color(red, tokens.text, amount))
                    .find(|&tint| crate::theme::readable_foreground(tint, background) == tint)
                    .unwrap_or_else(|| crate::theme::readable_foreground(red, background));
                Style::default().bg(background).fg(foreground)
            }
            ButtonEmphasis::Danger => Style::default()
                .fg(tokens.danger)
                .bg(crate::theme::readable_foreground(background, tokens.danger)),
            _ if self.pressed_fill && state.active => tokens.filled_style(pressed),
            _ => Style::default().bg(background).fg(if state.active {
                pressed
            } else if state.hovered || focused {
                accent
            } else {
                tokens.text
            }),
        };
        if (state.active || state.hovered)
            && !self.pressed_fill
            && self.emphasis != ButtonEmphasis::Danger
        {
            style = style.fg(crate::theme::readable_foreground(
                style.fg.unwrap(),
                style.bg.unwrap(),
            ));
        }
        style
    }
}

#[cfg(test)]
#[path = "../../tests/unit/components/button_emphasis/tests.rs"]
mod emphasis_tests;
