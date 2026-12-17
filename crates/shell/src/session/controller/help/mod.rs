mod input;
use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn open_page_help(&mut self) -> ShellAction {
        if self.help_open
            || !self.help_button_available()
            || self.auto_admin_visible()
            || self
                .interactive_overlays()
                .iter()
                .any(|overlay| overlay.target.is_some())
        {
            return ShellAction::Redraw;
        }
        self.capture_modal_focus_context();
        self.help_open = true;
        self.help_scroll = 0;
        self.help_scrollbar_drag = None;
        self.synchronize_overlay_focus();
        self.refresh_hit_map();
        ShellAction::Redraw
    }

    pub(in crate::session) fn close_page_help(&mut self) -> ShellAction {
        self.help_open = false;
        self.help_scroll = 0;
        self.help_scrollbar_drag = None;
        self.synchronize_overlay_focus();
        self.refresh_hit_map();
        ShellAction::Redraw
    }

    pub(in crate::session) fn to_page_help_view_model(&self) -> ui::PageHelpViewModel {
        use crate::process_host::registry::Entry;
        use ui::{PageHelpScreen, PageHelpViewModel, page_help};

        let entry = match self.content_screen() {
            ShellScreen::Home | ShellScreen::ExitConfirm => Entry::Home,
            ShellScreen::FirstRunSetup => Entry::Setup,
            ShellScreen::Explorer => Entry::Explorer,
            ShellScreen::Launcher => Entry::Launcher,
            ShellScreen::CommandLine => Entry::CommandLine,
            ShellScreen::Editor if self.pages.editor.editor_video.is_some() => {
                return page_help(PageHelpScreen::Video);
            }
            ShellScreen::Editor if self.pages.editor.editor_pdf.is_some() => {
                return page_help(PageHelpScreen::Pdf);
            }
            ShellScreen::Editor if self.pages.editor.script_enabled() => Entry::ScriptEditor,
            ShellScreen::Editor => Entry::Editor,
            ShellScreen::Settings => Entry::Settings,
            ShellScreen::Logs => Entry::Logs,
            ShellScreen::Management => {
                let Some(kind) = self.management_help_kind() else {
                    return page_help(PageHelpScreen::Management);
                };
                Entry::Management(kind)
            }
            ShellScreen::Diagnostics => return page_help(PageHelpScreen::Diagnostics),
            ShellScreen::SystemStatus => Entry::SystemStatus,
            ShellScreen::Browser => Entry::Browser,
            ShellScreen::Clock => Entry::Clock,
        };
        match entry.registration().and_then(|app| app.help) {
            Some(help) => PageHelpViewModel::application(help()),
            None => page_help(PageHelpScreen::Management),
        }
    }

    pub(in crate::session) fn page_help_layout(&self) -> ui::NotificationLayout {
        let model = ui::page_help_notification(&self.to_page_help_view_model(), self.help_scroll);
        ui::notification_layout(self.shell_modal_area(), &model)
    }
}
