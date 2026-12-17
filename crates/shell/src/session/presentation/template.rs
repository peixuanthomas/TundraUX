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
    match state.content_screen() {
        ShellScreen::Home | ShellScreen::ExitConfirm => Box::new(state.to_home_view_model()),
        ShellScreen::FirstRunSetup => Box::new(state.to_setup_view_model()),
        ShellScreen::Explorer => Box::new(state.to_explorer_layout_view_model()),
        ShellScreen::Launcher => Box::new(state.to_launcher_view_model()),
        ShellScreen::CommandLine => Box::new(
            command_line
                .into()
                .expect("terminal service for a terminal page")
                .view_model(),
        ),
        ShellScreen::Editor if state.pages.editor.script_enabled() => {
            Box::new(state.to_script_view_model())
        }
        ShellScreen::Editor => Box::new(state.to_editor_view_model()),
        ShellScreen::Settings => Box::new(
            state
                .to_settings_view_model()
                .expect("Settings requires an authenticated session"),
        ),
        ShellScreen::Logs => Box::new(state.to_logs_display_model()),
        ShellScreen::Management => Box::new(state.to_management_view_model()),
        ShellScreen::Diagnostics => Box::new(state.to_diagnostics_view_model()),
        ShellScreen::SystemStatus => Box::new(
            state
                .to_system_status_view_model()
                .expect("System Status requires an authenticated session"),
        ),
        ShellScreen::Browser => Box::new(state.pages.browser.view.clone()),
        ShellScreen::Clock => Box::new(
            state
                .to_clock_view_model_at(&state.app.snapshot().clock, now)
                .with_terminal_cell_aspect_ratio(aspect),
        ),
    }
}
