//! A command result marker composed as a styled span in terminal output.
use ratatui::style::Style;
use ratatui::text::Span;

use crate::TundraTheme;

pub use terminal_types::CommandStatus;

pub trait CommandStatusSpan {
    fn span(self, theme: &TundraTheme) -> Span<'static>;
}

impl CommandStatusSpan for CommandStatus {
    fn span(self, theme: &TundraTheme) -> Span<'static> {
        let (symbol, style) = match self {
            Self::Pending => ("○", theme.muted_style()),
            Self::Succeeded => (
                "●",
                Style::default()
                    .fg(theme.tokens().success)
                    .bg(theme.background),
            ),
            Self::Failed => ("×", theme.error_style()),
        };
        Span::styled(symbol, style)
    }
}
