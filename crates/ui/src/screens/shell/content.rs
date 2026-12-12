//! Page-only rendering inputs. The shell compositor owns frame ordering and chrome.
use crate::*;
use ratatui::Frame;

#[derive(Clone, Copy)]
pub enum ScreenContent<'a> {
    Home(&'a HomeViewModel),
    Setup(&'a SetupViewModel),
    Explorer(&'a ExplorerViewModel),
    Launcher(&'a LauncherViewModel),
    CommandLine(&'a CommandLineViewModel),
    Editor(&'a EditorViewModel),
    Script(&'a ScriptViewModel),
    Settings(&'a SettingsViewModel),
    Logs(&'a LogsViewModel),
    Management(&'a ManagementViewModel),
    Diagnostics(&'a DiagnosticsViewModel),
    SystemStatus(&'a SystemStatusViewModel),
    Music(&'a music::MusicView),
    Browser(&'a browser::BrowserView),
    Clock(&'a ClockViewModel),
}

impl ScreenContent<'_> {
    pub fn busy_visible(self, main: ratatui::layout::Rect) -> bool {
        match self {
            Self::Management(model) => management_busy_visible(main, model),
            Self::Diagnostics(model) => diagnostics_busy_visible(main, model),
            Self::Logs(model) => logs_busy_visible(main, model),
            Self::SystemStatus(model) => system_status_busy_visible(main, model),
            _ => false,
        }
    }

    pub fn renders_in_compact(self) -> bool {
        matches!(
            self,
            Self::Editor(_)
                | Self::Script(_)
                | Self::Settings(_)
                | Self::Management(_)
                | Self::Logs(_)
                | Self::Setup(_)
                | Self::Music(_)
                | Self::Browser(_)
                | Self::Clock(_)
        )
    }
    pub fn render_context(self, context: &RenderContext) -> RenderContext {
        match self {
            Self::Setup(model) => setup_render_context(model, context),
            _ => context.clone(),
        }
    }
    pub fn render_content(
        self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        home_icons: Option<&dyn HomeIconRenderer>,
        launcher_icons: Option<&dyn LauncherIconRenderer>,
    ) {
        let main = layout.main;
        match self {
            Self::Home(model) => render_home_content(frame, main, model, context, home_icons),
            Self::Setup(model) => render_setup_content(frame, main, model, context),
            Self::Explorer(model) => render_explorer_content(frame, main, model, context),
            Self::Launcher(model) => {
                render_launcher_content(frame, main, model, context, launcher_icons)
            }
            Self::CommandLine(model) => render_command_line_content(
                frame,
                main,
                command_line_terminal_area_in(layout),
                model,
                context,
            ),
            Self::Editor(model) => {
                render_editor_contextual(frame, main, model, context);
            }
            Self::Script(model) => {
                render_script_contextual(frame, main, model, context);
            }
            Self::Settings(model) => {
                render_settings_content(frame, &settings_layout(main, model), model, context)
            }
            Self::Logs(model) => render_logs_content(frame, main, model, context),
            Self::Management(model) => render_management_content(frame, main, model, context),
            Self::Diagnostics(model) => {
                render_diagnostics_page_content(frame, main, model, context)
            }
            Self::SystemStatus(model) => render_system_status_content(frame, main, model, context),
            Self::Music(model) => music::render_music(frame, main, model, context),
            Self::Browser(model) => browser::render_browser(frame, main, model, context),
            Self::Clock(model) => render_clock_content(frame, main, model, context),
        }
    }
    pub fn render_overlay(
        self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        self.render_overlay_underlay(frame, layout, context);
        self.render_overlay_top(frame, layout, context);
    }

    pub fn render_overlay_underlay(
        self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        if let Self::Settings(model) = self {
            crate::screens::settings::render_settings_overlay_underlay(
                frame,
                &settings_layout(layout.main, model),
                model,
                context,
            );
        }
    }

    pub fn render_overlay_top(
        self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        let main = layout.main;
        match self {
            Self::Management(model) => render_management_overlay(frame, main, model, context),
            Self::Explorer(model) => {
                render_explorer_overlay(frame, main, model, context, &context.compatibility_theme())
            }
            Self::Launcher(model) => render_launcher_overlay(frame, main, model, context),
            Self::Editor(model) => {
                render_editor_overlay(frame, &editor_layout(main, model), model, context)
            }
            Self::Script(model) => {
                render_script_overlay(frame, &script_layout(main, model), model, context)
            }
            Self::Settings(model) => crate::screens::settings::render_settings_overlay_top(
                frame,
                &settings_layout(main, model),
                model,
                context,
            ),
            Self::Logs(model) => render_logs_overlay(frame, main, model, context),
            Self::Diagnostics(model) => render_diagnostics_overlay(frame, main, model, context),
            Self::SystemStatus(model) => render_system_status_overlay(frame, main, model, context),
            Self::Clock(model) => render_clock_overlay(frame, main, model, context),
            _ => {}
        }
    }
}
