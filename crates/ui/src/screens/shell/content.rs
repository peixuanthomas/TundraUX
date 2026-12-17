//! Only the UI implementation can paint. Applications supply SDK data and actions.
use crate::*;
use ratatui::{Frame, layout::Rect};

/// The prepared data used for drawing, input geometry, and visible-range requests.
#[derive(Clone, Copy)]
pub enum ContentArea<'a> {
    Standard,
    Grid(&'a HomeViewModel),
    SearchGrid(&'a LauncherViewModel),
    Wizard(&'a SetupViewModel),
    Directory(&'a ExplorerViewModel),
    Web(&'a browser::BrowserView),
    Terminal(&'a CommandLineViewModel),
    Document(&'a EditorViewModel),
    Script(&'a ScriptViewModel),
    Table(&'a ManagementViewModel),
    Preferences(&'a SettingsViewModel),
    Diagnostics(&'a DiagnosticsViewModel),
    Clock(&'a ClockViewModel),
}

pub trait ScreenContent {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Standard
    }
    fn busy_visible(&self, _main: Rect) -> bool {
        false
    }
    fn renders_in_compact(&self) -> bool {
        false
    }
    fn render_context(&self, context: &RenderContext) -> RenderContext {
        context.clone()
    }
    fn progress(&mut self, _animate: &mut dyn FnMut(String, Option<u16>) -> Option<u16>) {}
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        home_icons: Option<&dyn HomeIconRenderer>,
        launcher_icons: Option<&dyn LauncherIconRenderer>,
    );
    fn render_overlay(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        self.render_overlay_underlay(frame, layout, context);
        self.render_overlay_top(frame, layout, context);
    }
    fn render_overlay_underlay(
        &self,
        _frame: &mut Frame<'_>,
        _layout: &ShellFrameLayout,
        _context: &RenderContext,
    ) {
    }
    fn render_overlay_top(
        &self,
        _frame: &mut Frame<'_>,
        _layout: &ShellFrameLayout,
        _context: &RenderContext,
    ) {
    }
}

pub struct WorkspaceSurface;

impl ScreenContent for WorkspaceSurface {
    fn render_content(
        &self,
        _: &mut Frame<'_>,
        _: &ShellFrameLayout,
        _: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
    }
}

impl ScreenContent for HomeViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Grid(self)
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        icons: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_home_content(frame, layout.main, self, context, icons);
    }
}

impl ScreenContent for LauncherViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::SearchGrid(self)
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        icons: Option<&dyn LauncherIconRenderer>,
    ) {
        render_launcher_content(frame, layout.main, self, context, icons);
    }
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        render_launcher_overlay(frame, layout.main, self, context);
    }
}

macro_rules! content {
    ($draw:expr) => {
        fn render_content(
            &self,
            frame: &mut Frame<'_>,
            layout: &ShellFrameLayout,
            context: &RenderContext,
            _: Option<&dyn HomeIconRenderer>,
            _: Option<&dyn LauncherIconRenderer>,
        ) {
            ($draw)(frame, layout.main, self, context);
        }
    };
}

macro_rules! overlay {
    ($draw:path) => {
        fn render_overlay_top(
            &self,
            frame: &mut Frame<'_>,
            layout: &ShellFrameLayout,
            context: &RenderContext,
        ) {
            $draw(frame, layout.main, self, context);
        }
    };
}

impl ScreenContent for SetupViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Wizard(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    fn render_context(&self, context: &RenderContext) -> RenderContext {
        setup_render_context(self, context)
    }
    content!(render_setup_content);
}

impl ScreenContent for ExplorerViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Directory(self)
    }
    content!(render_explorer_content);
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        render_explorer_overlay(
            frame,
            layout.main,
            self,
            context,
            &context.compatibility_theme(),
        );
    }
}

impl ScreenContent for CommandLineViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Terminal(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_command_line_content(
            frame,
            layout.main,
            command_line_terminal_area_in(layout),
            self,
            context,
        );
    }
}

impl ScreenContent for EditorViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Document(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_editor_contextual);
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        render_editor_overlay(frame, &editor_layout(layout.main, self), self, context);
    }
}

impl ScreenContent for ScriptViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Script(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_script_contextual);
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        render_script_overlay(frame, &script_layout(layout.main, self), self, context);
    }
}

impl ScreenContent for SettingsViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Preferences(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    fn progress(&mut self, animate: &mut dyn FnMut(String, Option<u16>) -> Option<u16>) {
        let Some(update) = self.update.as_mut() else {
            return;
        };
        let activity = match &mut update.panel {
            SettingsUpdatePanel::Idle => return,
            SettingsUpdatePanel::Release { activity, .. }
            | SettingsUpdatePanel::Source { activity, .. } => activity,
        };
        for (key, meter) in [
            ("update.download", &mut activity.download),
            ("update.compilation", &mut activity.compilation),
        ] {
            meter.display_basis_points = animate(key.into(), meter.percent);
        }
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_settings_content(frame, &settings_layout(layout.main, self), self, context);
    }
    fn render_overlay_underlay(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        crate::screens::settings::render_settings_overlay_underlay(
            frame,
            &settings_layout(layout.main, self),
            self,
            context,
        );
    }
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &ShellFrameLayout,
        context: &RenderContext,
    ) {
        crate::screens::settings::render_settings_overlay_top(
            frame,
            &settings_layout(layout.main, self),
            self,
            context,
        );
    }
}

impl ScreenContent for SystemStatusViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Diagnostics(&self.diagnostics)
    }
    fn busy_visible(&self, main: Rect) -> bool {
        system_status_busy_visible(main, self)
    }
    fn progress(&mut self, animate: &mut dyn FnMut(String, Option<u16>) -> Option<u16>) {
        for widget in self
            .dashboard
            .wide_widgets
            .iter_mut()
            .chain(&mut self.dashboard.narrow_widgets)
            .chain(&mut self.dashboard.overview_metrics)
        {
            widget.display_basis_points =
                animate(format!("status.{:?}", widget.kind), widget.progress_percent);
        }
    }
    content!(render_system_status_content);
    overlay!(render_system_status_overlay);
}

impl ScreenContent for LogsViewModel {
    fn busy_visible(&self, main: Rect) -> bool {
        logs_busy_visible(main, self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_logs_content);
    overlay!(render_logs_overlay);
}

impl ScreenContent for ManagementViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Table(self)
    }
    fn busy_visible(&self, main: Rect) -> bool {
        management_busy_visible(main, self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_management_content);
    overlay!(render_management_overlay);
}

impl ScreenContent for DiagnosticsViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Diagnostics(self)
    }
    fn busy_visible(&self, main: Rect) -> bool {
        diagnostics_busy_visible(main, self)
    }
    content!(render_diagnostics_page_content);
    overlay!(render_diagnostics_overlay);
}

impl ScreenContent for browser::BrowserView {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Web(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(browser::render_browser);
}

impl ScreenContent for ClockViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Clock(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_clock_content);
    overlay!(render_clock_overlay);
}
