use crate::session::*;

pub(in crate::session) fn bind_template<'a>(
    state: &ShellSession,
    command_line: impl Into<Option<&'a CommandLineHost>>,
    now: Instant,
    aspect: ui::TerminalCellAspectRatio,
) -> Box<dyn ui::ScreenContent> {
    if state.managed_surface() {
        return Box::new(ui::WorkspaceSurface);
    }
    (state.content_screen().binding().view)(
        state,
        page_state::Display {
            terminal: command_line.into(),
            now,
            aspect,
        },
    )
}
