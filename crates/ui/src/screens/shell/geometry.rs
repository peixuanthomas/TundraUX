use crate::*;
use ratatui::layout::Rect;
use std::cell::OnceCell;

// Each frame is bound to one page. Drawing, input and overlays borrow its measurements.
macro_rules! template_layout {
    ($($name:ident: $model:ty => $layout:ty, $measure:path;)+) => {
        pub struct TemplateLayout {
            shell: ShellFrameLayout,
            $($name: OnceCell<Box<$layout>>,)+
        }

        impl TemplateLayout {
            pub fn new(shell: ShellFrameLayout) -> Self {
                Self {
                    shell,
                    $($name: OnceCell::new(),)+
                }
            }

            $(
                pub fn $name(&self, model: &$model) -> &$layout {
                    self.$name.get_or_init(|| Box::new($measure(self.shell.main, model)))
                }
            )+
        }
    };
}

template_layout! {
    grid: HomeViewModel => HomeLayout, home_layout;
    search_grid: LauncherViewModel => LauncherLayout, launcher_layout;
    wizard: SetupViewModel => SetupLayout, setup_layout;
    directory: ExplorerViewModel => ExplorerLayout, explorer_layout;
    document: EditorViewModel => EditorLayout, editor_layout;
    script: ScriptViewModel => ScriptLayout, script_layout;
    web: browser::BrowserView => browser::BrowserLayout, browser::layout;
    preferences: SettingsViewModel => SettingsLayout, settings_layout;
    dashboard: SystemStatusViewModel => SystemStatusLayout, system_status_layout;
    logs: LogsViewModel => LogsLayout, logs_layout;
    diagnostics: DiagnosticsViewModel => DiagnosticsLayout, diagnostics_layout;
    clock: ClockViewModel => ClockPageLayout, clock_page_layout;
    table: ManagementViewModel => ManagementLayout, management_layout;
}

impl std::ops::Deref for TemplateLayout {
    type Target = ShellFrameLayout;

    fn deref(&self) -> &Self::Target {
        &self.shell
    }
}

impl TemplateLayout {
    pub fn overlay_area(&self, content: ContentArea<'_>, kind: MotionOverlayKind) -> Option<Rect> {
        match content {
            ContentArea::Clock(model) => self
                .clock(model)
                .create_dialog
                .as_ref()
                .map(|dialog| dialog.dialog),
            ContentArea::Dashboard(model) => self
                .dashboard(model)
                .diagnostics_repair_dialog
                .as_ref()
                .map(|dialog| dialog.dialog),
            ContentArea::Diagnostics(model) => self
                .diagnostics(model)
                .repair_dialog
                .as_ref()
                .map(|dialog| dialog.dialog),
            ContentArea::Table(model) => {
                let layout = self.table(model);
                Some(layout.choice_panel.unwrap_or(layout.form))
            }
            ContentArea::Logs(model) => {
                let layout = self.logs(model);
                if model.more_selected.is_some() {
                    Some(layout.menu)
                } else {
                    layout
                        .filter_form
                        .as_ref()
                        .map(|form| form.choice_panel.unwrap_or(form.form))
                }
            }
            ContentArea::Directory(model) => self
                .directory(model)
                .overlay
                .as_ref()
                .map(|overlay| overlay.area),
            ContentArea::SearchGrid(model) => self.search_grid(model).overlay_area(),
            ContentArea::Document(model) => editor_overlay(self.document(model), kind),
            ContentArea::Script(model) => editor_overlay(&self.script(model).editor, kind),
            ContentArea::Preferences(model) => {
                let layout = self.preferences(model);
                layout
                    .number_editor
                    .as_ref()
                    .map(|editor| editor.dialog)
                    .or_else(|| layout.picker.as_ref().map(|picker| picker.dialog.area))
                    .or(layout.animation_editor.as_ref().map(|editor| editor.form))
                    .or(layout.color_editor)
                    .or(layout.weather_location_editor)
                    .or_else(|| {
                        let form = layout.default_apps.as_ref()?.form.as_ref()?;
                        Some(form.choice_panel.unwrap_or(form.form))
                    })
                    .or(layout.time_sync_server_editor)
                    .or(layout.update_confirmation)
            }
            _ => None,
        }
    }
}

fn editor_overlay(layout: &EditorLayout, kind: MotionOverlayKind) -> Option<Rect> {
    if let Some((dialog, _)) = &layout.vim_install {
        return Some(dialog.area);
    }
    match kind {
        MotionOverlayKind::Popover => layout.menu_popup.or(layout.quick_menu_popup),
        MotionOverlayKind::Dialog => layout.settings.as_ref().map(|settings| settings.form),
        MotionOverlayKind::Toast => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn rendering_and_hit_testing_share_one_layout_until_resize() {
        let context = RenderContext::default();
        let clock = ClockViewModel::new("12:00");
        let layout = |width| {
            TemplateLayout::new(ShellFrameLayout::new(
                Rect::new(0, 0, width, 36),
                None,
                &context,
            ))
        };
        let page = layout(120);
        assert!(page.clock.get().is_none());
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|frame| {
                clock.render_content(frame, &page, &context, None, None);
                let drawn = page.clock.get().expect("clock layout");
                clock.render_overlay(frame, &page, &context);
                assert!(std::ptr::eq(drawn.as_ref(), page.clock(&clock)));
                assert!(page.directory.get().is_none());
            })
            .unwrap();
        let resized = layout(180);
        assert!(resized.clock.get().is_none());
        assert!(!std::ptr::eq(page.clock(&clock), resized.clock(&clock)));
    }
}
