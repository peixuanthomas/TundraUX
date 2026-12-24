use super::*;
use ratatui::layout::HorizontalAlignment;

impl ShellSession {
    pub fn active_screen(&self) -> ShellScreen {
        self.screen_stack()
            .last()
            .copied()
            .unwrap_or(ShellScreen::Home)
    }

    pub(in crate::session) fn content_screen(&self) -> ShellScreen {
        self.screen_stack()
            .iter()
            .rev()
            .copied()
            .find(|screen| *screen != ShellScreen::ExitConfirm)
            .unwrap_or(ShellScreen::Home)
    }

    pub(in crate::session) fn help_button_available(&self) -> bool {
        self.content_screen() != ShellScreen::CommandLine
    }

    pub(in crate::session) fn help_button_visible(&self) -> bool {
        self.app.storage_config().top_bar.show_help && self.help_button_available()
    }

    pub(in crate::session) fn tasks_available(&self) -> bool {
        self.app.auth_session().is_some() && !self.is_strict_guest()
    }

    pub(in crate::session) fn managed_surface(&self) -> bool {
        self.window_owner == window_launch::WindowOwner::Shell && self.auth_session().is_some()
    }

    pub(in crate::session) fn shell_chrome_visible(&self) -> bool {
        self.content_screen() != ShellScreen::FirstRunSetup
            || self.page_application() != Some(window_launch::WindowApplication::Setup)
    }

    pub(in crate::session) fn shell_frame_layout(
        &self,
        bounds: Rect,
        time_label: Option<&str>,
        context: &ui::RenderContext,
    ) -> ui::ShellFrameLayout {
        if !self.shell_chrome_visible() {
            return ui::ShellFrameLayout::fullscreen(bounds);
        }
        let top_bar = self.app.storage_config().top_bar;
        let mut layout = ui::ShellFrameLayout::new(bounds, time_label, context)
            .with_back_button(top_bar.show_esc, self.back_action())
            .with_help_button(self.help_button_visible());
        layout.status_alignment = match top_bar.status_alignment {
            storage::StatusTextAlignment::Left => HorizontalAlignment::Left,
            storage::StatusTextAlignment::Center => HorizontalAlignment::Center,
            storage::StatusTextAlignment::Right => HorizontalAlignment::Right,
        };
        layout
    }

    pub fn home_mode(&self) -> ShellHomeMode {
        self.home_mode
    }

    pub fn screen_stack(&self) -> &[ShellScreen] {
        self.navigation.path()
    }

    pub fn terminal_size(&self) -> (u16, u16) {
        self.terminal_size
    }

    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    pub fn last_key_event(&self) -> Option<&str> {
        self.last_key_event.as_deref()
    }

    pub fn last_mouse_event(&self) -> Option<&str> {
        self.last_mouse_event.as_deref()
    }

    pub fn last_resize_event(&self) -> Option<&str> {
        self.last_resize_event.as_deref()
    }

    pub fn mouse_coordinates(&self) -> Option<(u16, u16)> {
        self.interaction.pointer_position
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_requested || self.update_restart_requested
    }

    pub fn restart_requested(&self) -> bool {
        self.restart_requested
    }

    pub fn update_apply_manifest(&self) -> Option<&std::path::Path> {
        self.update_apply_manifest.as_deref()
    }

    pub fn terminal_flags(&self) -> ShellTerminalFlags {
        self.terminal_flags
    }

    pub fn mouse_scroll_direction(&self) -> Option<&str> {
        self.mouse_scroll_direction.as_deref()
    }

    pub fn mouse_drag_direction(&self) -> Option<&str> {
        self.mouse_drag_direction.as_deref()
    }

    pub fn platform_capability_summary(&self) -> String {
        i18n::with_snapshot(&self.language, || {
            self.platform_capability_summary.render_current()
        })
    }

    pub fn focused_component(&self) -> ShellComponent {
        self.pages.common.focused_component
    }

    pub fn selected_home_entry_index(&self) -> usize {
        use tundra_sdk::App as _;
        if !self.owns_home() {
            return 0;
        }
        self.home_grid().page().selected_index().unwrap_or(0)
    }

    pub fn hovered_component(&self) -> Option<ShellComponent> {
        self.hovered_component
    }

    pub fn active_popup(&self) -> Option<ShellPopup> {
        self.pages.common.active_popup
    }

    pub fn hit_map(&self) -> &ShellHitMap {
        &self.hit_map
    }

    pub fn hit_map_generation(&self) -> u64 {
        self.hit_map.generation()
    }

    pub fn hit_target_at(&self, coordinates: CellPosition) -> Option<ShellComponent> {
        self.hit_map.target_at(coordinates)
    }

    pub fn last_command(&self) -> Option<&ShellCommand> {
        self.last_command.as_ref()
    }

    pub fn last_routed_target(&self) -> Option<RoutedTarget> {
        self.last_routed_target
    }

    pub(in crate::session) fn home_display_mode(&self) -> ui::HomeDisplayMode {
        if self.content_screen() == ShellScreen::FirstRunSetup {
            return ui::HomeDisplayMode::Auth;
        }

        match self.home_mode {
            ShellHomeMode::Debug => ui::HomeDisplayMode::Debug,
            ShellHomeMode::User => ui::HomeDisplayMode::User,
        }
    }

    pub fn auth_session(&self) -> Option<&AuthSession> {
        self.app.auth_session()
    }
}
