use super::*;

impl ShellSession {
    /// Navigation owns Escape. All other overlay keys use the same owner as
    /// focus, pointer input and the compositor.
    pub(in crate::session) fn route_overlay_key(
        &self,
        key: &KeyInput,
    ) -> Option<(RoutedTarget, ShellCommand)> {
        let overlay = self.interactive_overlays().pop()?;
        let target = overlay.target?;
        if !key.phase.is_press_like()
            || (!self.overlay_interaction_ready && key.key != InputKey::Escape)
        {
            return Some((target, ShellCommand::Noop));
        }
        if self.auto_admin_visible() {
            return Some((target, ShellCommand::CaptureOverlayInput));
        }
        if self.notification_has_active_modal() {
            return Some(self.route_notification_key(key));
        }
        if self.time_sync_dialog_visible {
            return Some(self.route_time_sync_dialog_key(key));
        }
        if self.active_screen() == ShellScreen::ExitConfirm {
            return Some(self.route_exit_confirm_key(key));
        }
        Some(match overlay.component()? {
            ShellComponent::FirstRunGuide
                if key.phase == InputPhase::Press
                    && key.is_unmodified_action_key()
                    && matches!(
                        key.key,
                        InputKey::Escape | InputKey::Enter | InputKey::Space | InputKey::Char(' ')
                    ) =>
            {
                (target, ShellCommand::CloseFirstRunGuide)
            }
            ShellComponent::HelpDialog => self.route_help_key(key),
            ShellComponent::ContextMenu => self.route_popup_key(key),
            ShellComponent::Explorer => self.route_explorer_key(key),
            ShellComponent::Launcher => self.route_launcher_key(key),
            ShellComponent::ClockCreateInput => self.route_clock_key(key),
            ShellComponent::DiagnosticsRepairDialog
                if self.content_screen() == ShellScreen::SystemStatus =>
            {
                self.route_system_status_key(key)
            }
            ShellComponent::DiagnosticsRepairDialog => self.route_diagnostics_key(key),
            ShellComponent::SystemStatus => self.route_system_status_key(key),
            ShellComponent::Editor => (target, ShellCommand::EditorKey(key.clone())),
            ShellComponent::Settings => (target, ShellCommand::SettingsKey(key.clone())),
            ShellComponent::Logs => (target, ShellCommand::LogsKey(key.clone())),
            ShellComponent::Management => (target, ShellCommand::ManagementKey(key.clone())),
            _ => (target, ShellCommand::CaptureOverlayInput),
        })
    }

    pub(in crate::session) fn route_overlay_mouse(
        &mut self,
        mouse: MouseInput,
        hit: Option<ShellComponent>,
        at: Instant,
    ) -> Option<(RoutedTarget, ShellCommand)> {
        let overlay = self.interactive_overlays().pop()?;
        let target = overlay.target?;
        if !self.overlay_interaction_ready || self.auto_admin_visible() {
            return Some((target, ShellCommand::CaptureOverlayInput));
        }
        if self.notification_has_active_modal() {
            return Some(self.route_notification_mouse(mouse, hit));
        }
        if self.time_sync_dialog_visible {
            return Some(self.route_time_sync_dialog_mouse(mouse, hit));
        }
        Some(match overlay.component()? {
            ShellComponent::FirstRunGuide
                if hit == Some(ShellComponent::FirstRunGuide)
                    && mouse.kind == ui::MouseEventKind::Down(PointerButton::Left) =>
            {
                (target, ShellCommand::CloseFirstRunGuide)
            }
            ShellComponent::HelpDialog => self.route_help_mouse(mouse),
            ShellComponent::ContextMenu => self.route_popup_mouse(mouse, hit, at),
            ShellComponent::Explorer => self.route_explorer_mouse(mouse, hit, at),
            ShellComponent::Launcher => self.route_launcher_mouse(mouse, at),
            ShellComponent::ClockCreateInput => self.route_clock_mouse(mouse, hit),
            ShellComponent::DiagnosticsRepairDialog
                if self.content_screen() == ShellScreen::SystemStatus =>
            {
                self.route_system_status_mouse(mouse, hit, at)
            }
            ShellComponent::DiagnosticsRepairDialog => self.route_diagnostics_mouse(mouse, hit),
            ShellComponent::SystemStatus => self.route_system_status_mouse(mouse, hit, at),
            ShellComponent::Editor => (target, ShellCommand::EditorPointer(mouse)),
            ShellComponent::Settings => (
                target,
                self.route_touch_pages_pointer(mouse)
                    .unwrap_or(ShellCommand::SettingsPointer(mouse)),
            ),
            ShellComponent::Logs => (target, ShellCommand::LogsPointer(mouse)),
            ShellComponent::Management => (target, ShellCommand::ManagementPointer(mouse)),
            _ => (target, ShellCommand::CaptureOverlayInput),
        })
    }

    pub(in crate::session) fn route_overlay_paste(
        &self,
        value: &str,
    ) -> Option<(RoutedTarget, ShellCommand)> {
        let overlay = self.interactive_overlays().pop()?;
        let target = overlay.target?;
        // Only a form that explicitly handles paste may consume it. In
        // particular, an Editor menu must not paste into the covered document.
        let command = match overlay
            .component()
            .filter(|_| self.overlay_interaction_ready)
        {
            Some(ShellComponent::SystemStatus) => {
                ShellCommand::SystemStatusPickerInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Management) => ShellCommand::ManagementPaste(value.to_owned()),
            Some(ShellComponent::Settings) => {
                ShellCommand::SettingsFormInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Logs) if self.logs_keyboard_target().is_some() => {
                ShellCommand::LogsFormInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Launcher) if self.pages.launcher.entry_editor.is_some() => {
                ShellCommand::LauncherEntryInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Launcher)
                if self.pages.launcher.launcher_run_settings.is_some() =>
            {
                ShellCommand::LauncherRunSettingsPaste(value.to_owned())
            }
            Some(ShellComponent::Explorer)
                if self.resolved_explorer_overlay()
                    == Some(overlays::ResolvedExplorerOverlay::Archive) =>
            {
                ShellCommand::ExplorerArchiveInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Explorer)
                if matches!(
                    self.resolved_explorer_overlay(),
                    Some(overlays::ResolvedExplorerOverlay::Input(_))
                ) && self.pages.explorer.explorer_overlay_selection == 0 =>
            {
                ShellCommand::ExplorerEditInput(InputEvent::Paste(value.to_owned()))
            }
            Some(ShellComponent::Editor)
                if self.config_editor_form_visible()
                    || self
                        .pages
                        .editor
                        .editor_pdf
                        .as_ref()
                        .is_some_and(|pdf| pdf.jump.is_some()) =>
            {
                ShellCommand::EditorPaste(value.to_owned())
            }
            _ => ShellCommand::CaptureOverlayInput,
        };
        Some((target, command))
    }
}
