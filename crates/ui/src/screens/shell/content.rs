//! Only the UI implementation can paint. Applications supply SDK data and actions.
use crate::*;
use ratatui::Frame;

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
    Logs(&'a LogsViewModel),
    Preferences(&'a SettingsViewModel),
    Dashboard(&'a SystemStatusViewModel),
    Diagnostics(&'a DiagnosticsViewModel),
    Clock(&'a ClockViewModel),
}

pub trait ScreenContent {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Standard
    }
    fn busy_visible(&self, _layout: &TemplateLayout) -> bool {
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
        layout: &TemplateLayout,
        context: &RenderContext,
        home_icons: Option<&dyn HomeIconRenderer>,
        launcher_icons: Option<&dyn LauncherIconRenderer>,
    );
    fn render_overlay(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        self.render_overlay_underlay(frame, layout, context);
        self.render_overlay_top(frame, layout, context);
    }
    fn render_overlay_underlay(
        &self,
        _frame: &mut Frame<'_>,
        _layout: &TemplateLayout,
        _context: &RenderContext,
    ) {
    }
    fn render_overlay_top(
        &self,
        _frame: &mut Frame<'_>,
        _layout: &TemplateLayout,
        _context: &RenderContext,
    ) {
    }
}

pub struct WorkspaceSurface;

impl ScreenContent for WorkspaceSurface {
    fn render_content(
        &self,
        _: &mut Frame<'_>,
        _: &TemplateLayout,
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
        layout: &TemplateLayout,
        context: &RenderContext,
        icons: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_home_content_with_layout(
            frame,
            layout.main,
            self,
            context,
            icons,
            layout.grid(self),
        );
    }
}

impl ScreenContent for LauncherViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::SearchGrid(self)
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        icons: Option<&dyn LauncherIconRenderer>,
    ) {
        render_launcher_content_with_layout(
            frame,
            layout.main,
            self,
            context,
            icons,
            layout.search_grid(self),
        );
    }
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        render_launcher_overlay_with_layout(
            frame,
            layout.main,
            self,
            context,
            layout.search_grid(self),
        );
    }
}

macro_rules! content {
    ($draw:path, $geometry:ident) => {
        fn render_content(
            &self,
            frame: &mut Frame<'_>,
            layout: &TemplateLayout,
            context: &RenderContext,
            _: Option<&dyn HomeIconRenderer>,
            _: Option<&dyn LauncherIconRenderer>,
        ) {
            $draw(frame, layout.main, self, context, layout.$geometry(self));
        }
    };
}

macro_rules! overlay {
    ($draw:path, $geometry:ident) => {
        fn render_overlay_top(
            &self,
            frame: &mut Frame<'_>,
            layout: &TemplateLayout,
            context: &RenderContext,
        ) {
            $draw(frame, layout.main, self, context, layout.$geometry(self));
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
    content!(render_setup_content_with_layout, wizard);
}

impl ScreenContent for ExplorerViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Directory(self)
    }
    fn render_content(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_explorer_content_with_layout(frame, layout.directory(self), self, context);
    }
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        render_explorer_overlay_with_layout(
            frame,
            layout.main,
            self,
            context,
            &context.compatibility_theme(),
            layout.directory(self),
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
        layout: &TemplateLayout,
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
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        layout.document(self).loading_row().is_some()
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_editor_with_layout, document);
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        render_editor_overlay(frame, layout.document(self), self, context);
    }
}

impl ScreenContent for ScriptViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Script(self)
    }
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        layout.script(self).editor.loading_row().is_some()
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_script_with_layout, script);
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        render_script_overlay(frame, layout.script(self), self, context);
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
        layout: &TemplateLayout,
        context: &RenderContext,
        _: Option<&dyn HomeIconRenderer>,
        _: Option<&dyn LauncherIconRenderer>,
    ) {
        render_settings_content(frame, layout.preferences(self), self, context);
    }
    fn render_overlay_underlay(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        crate::screens::settings::render_settings_overlay_underlay(
            frame,
            layout.preferences(self),
            self,
            context,
        );
    }
    fn render_overlay_top(
        &self,
        frame: &mut Frame<'_>,
        layout: &TemplateLayout,
        context: &RenderContext,
    ) {
        crate::screens::settings::render_settings_overlay_top(
            frame,
            layout.preferences(self),
            self,
            context,
        );
    }
}

impl ScreenContent for SystemStatusViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Dashboard(self)
    }
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        system_status_busy_visible_with_layout(layout.main, self, layout.dashboard(self))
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
    content!(render_system_status_content_with_layout, dashboard);
    overlay!(render_system_status_overlay_with_layout, dashboard);
}

impl ScreenContent for LogsViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Logs(self)
    }
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        logs_busy_visible_with_layout(layout.main, self, layout.logs(self))
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_logs_content_with_layout, logs);
    overlay!(render_logs_overlay_with_layout, logs);
}

impl ScreenContent for ManagementViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Table(self)
    }
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        management_busy_visible_with_layout(layout.main, self, layout.table(self))
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_management_content_with_layout, table);
    overlay!(render_management_overlay_with_layout, table);
}

impl ScreenContent for DiagnosticsViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Diagnostics(self)
    }
    fn busy_visible(&self, layout: &TemplateLayout) -> bool {
        diagnostics_busy_visible_with_layout(layout.main, self, layout.diagnostics(self))
    }
    content!(render_diagnostics_page_content_with_layout, diagnostics);
    overlay!(render_diagnostics_overlay_with_layout, diagnostics);
}

impl ScreenContent for browser::BrowserView {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Web(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(browser::render_browser_with_layout, web);
}

impl ScreenContent for ClockViewModel {
    fn area(&self) -> ContentArea<'_> {
        ContentArea::Clock(self)
    }
    fn renders_in_compact(&self) -> bool {
        true
    }
    content!(render_clock_content_with_layout, clock);
    overlay!(render_clock_overlay_with_layout, clock);
}
