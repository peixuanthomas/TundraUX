use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Widget};

use crate::{RenderContext, TundraTheme};

/// A neutral container. Accent colour is intentionally excluded
/// from normal surfaces; it is reserved for focus and interaction state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub focused: bool,
    pub title: Option<String>,
    pub bordered: bool,
    pub raised: bool,
    pub background: Option<Color>,
    pub border_shape: Option<crate::BorderShape>,
}

impl Default for Surface {
    fn default() -> Self {
        Self::new()
    }
}

impl Surface {
    pub const fn new() -> Self {
        Self {
            focused: false,
            title: None,
            bordered: false,
            raised: false,
            background: None,
            border_shape: None,
        }
    }
    pub const fn border_shape(mut self, border_shape: crate::BorderShape) -> Self {
        self.border_shape = Some(border_shape);
        self
    }

    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub const fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    pub const fn raised(mut self, raised: bool) -> Self {
        self.raised = raised;
        self
    }

    pub const fn background(mut self, background: Color) -> Self {
        self.background = Some(background);
        self
    }

    pub const fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn inner(&self, area: Rect) -> Rect {
        if self.bordered {
            Rect::new(
                area.x.saturating_add(area.width.min(1)),
                area.y.saturating_add(area.height.min(1)),
                area.width.saturating_sub(2),
                area.height.saturating_sub(2),
            )
        } else if self.title.is_some() {
            Rect::new(
                area.x,
                area.y.saturating_add(area.height.min(1)),
                area.width,
                area.height.saturating_sub(1),
            )
        } else {
            area
        }
    }

    pub fn render(&self, area: Rect, buffer: &mut Buffer, context: &RenderContext) {
        self.capture(area);
        self.block(context).render(area, buffer);
    }

    pub fn render_frame(&self, frame: &mut Frame<'_>, area: Rect, context: &RenderContext) {
        self.capture(area);
        frame.render_widget(self.block(context), area);
    }

    /// Render a vertically scrolled surface without moving its title or end borders
    /// onto content rows when the viewport clips the original top or bottom.
    pub fn render_scrolled_frame(
        &self,
        frame: &mut Frame<'_>,
        viewport: Rect,
        y: i32,
        height: u16,
        context: &RenderContext,
    ) {
        let Some((visible, skipped)) =
            super::visible_scrolled_rect(viewport.x, y, viewport.width, height, viewport)
        else {
            return;
        };
        let mut surface = self.clone();
        self.capture(visible);
        if skipped > 0 {
            surface.title = None;
        }
        let mut block = surface.block(context);
        if self.bordered {
            let mut borders = Borders::LEFT | Borders::RIGHT;
            if skipped == 0 {
                borders |= Borders::TOP;
            }
            if y + i32::from(height) <= i32::from(viewport.bottom()) {
                borders |= Borders::BOTTOM;
            }
            block = block.borders(borders);
        }
        frame.render_widget(block, visible);
    }

    pub fn render_with_theme(&self, area: Rect, buffer: &mut Buffer, theme: &TundraTheme) {
        self.render(
            area,
            buffer,
            &RenderContext::from_theme(
                theme,
                Default::default(),
                crate::RenderCapabilities {
                    color: theme.color_capability,
                    ..Default::default()
                },
            ),
        );
    }

    fn block(&self, context: &RenderContext) -> Block<'_> {
        let tokens = context.theme;
        let background = self.background.unwrap_or(if self.raised {
            tokens.raised
        } else {
            tokens.surface
        });
        let style = Style::default()
            .fg(crate::theme::readable_foreground(tokens.text, background))
            .bg(background);
        let mut block = Block::default().style(style);
        if self.bordered {
            // Colour the border glyphs without painting a band around the panel.
            block = block
                .borders(Borders::ALL)
                .border_type(
                    self.border_shape
                        .unwrap_or(context.theme.border_shape)
                        .border_type(),
                )
                .border_style(
                    Style::default()
                        .fg(
                            if self.focused
                                && context.capabilities.color == crate::ColorCapability::TrueColor
                                && context
                                    .buttons
                                    .as_ref()
                                    .is_none_or(|buttons| buttons.keyboard_focus_visible)
                            {
                                tokens.accent
                            } else {
                                tokens.border
                            },
                        )
                        .bg(tokens.canvas),
                );
        }
        if let Some(title) = &self.title {
            let title_background = if self.bordered {
                tokens.canvas
            } else {
                background
            };
            let mut title_style = Style::default()
                .fg(crate::theme::readable_foreground(
                    tokens.text,
                    title_background,
                ))
                .bg(title_background)
                .add_modifier(Modifier::BOLD);
            if self.focused
                && context
                    .buttons
                    .as_ref()
                    .is_none_or(|buttons| buttons.keyboard_focus_visible)
            {
                title_style = title_style.add_modifier(Modifier::UNDERLINED);
            }
            block = block.title(title.as_str()).title_style(title_style);
        }
        block
    }

    fn capture(&self, area: Rect) {
        crate::automation::control(
            "",
            "surface",
            self.title.as_deref().unwrap_or(""),
            area,
            super::ComponentState {
                focused: self.focused,
                ..Default::default()
            },
            &[],
        );
    }
}

/// A named raised surface used for settings groups, cards, and inspectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    surface: Surface,
}

impl Panel {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            surface: Surface::new().titled(title).bordered(true).raised(true),
        }
    }

    pub fn inner(&self, area: Rect) -> Rect {
        self.surface.inner(area)
    }

    pub fn render(&self, area: Rect, buffer: &mut Buffer, context: &RenderContext) {
        self.surface.render(area, buffer, context);
    }

    pub fn render_frame(&self, frame: &mut Frame<'_>, area: Rect, context: &RenderContext) {
        self.surface.render_frame(frame, area, context);
    }
}
