use crate::session::*;

pub(in crate::session) fn command_line_authorization(
    policy: DebugPolicy,
    auth: Option<&AuthSession>,
) -> identity::Authorization {
    PermissionService::new(policy).authorize(
        auth,
        PermissionAction::ExecuteCommandLine,
        Some(launch_service::COMMAND_LINE_ID),
    )
}

impl ShellSession {
    #[cfg(test)]
    pub(in crate::session) fn open_command_line(&mut self) {
        self.open_command_line_at(None);
    }

    pub(in crate::session) fn open_command_line_at(&mut self, directory: Option<PathBuf>) {
        self.open_terminal_page(directory, None, None, false);
    }

    pub(in crate::session) fn open_terminal_page(
        &mut self,
        directory: Option<PathBuf>,
        external: Option<ExternalTerminalLaunch>,
        launcher_id: Option<String>,
        new_session: bool,
    ) {
        let authorization = command_line_authorization(self.debug_policy, self.app.auth_session());
        if !authorization.allowed {
            let message = match authorization.reason.as_deref() {
                Some("not_authenticated") => i18n::LocalizedText::from(i18n::msg!(
                    "shell-login-required-to-use-command-line"
                )),
                _ => i18n::LocalizedText::from(i18n::msg!(
                    "shell-only-administrators-can-use-command-line"
                )),
            };
            self.pages.common.error_message = Some(message.clone());
            self.notify_alert_with_tone(message, ui::NotificationTone::Error);
            return;
        }

        if self.route_window_request(
            WindowLaunch::CommandLine {
                directory: directory.clone().map(PathBuf::into_os_string),
                external: external.clone(),
                launcher_id,
            },
            new_session,
        ) {
            return;
        }
        let (width, height) = self.terminal_size;
        let (minimum_width, minimum_height) = if self.window_owner.is_view() {
            let minimum = workspace_protocol::MIN_CONTENT_SIZE;
            (minimum.width, minimum.height + 2)
        } else {
            (
                ui::MIN_COMMAND_LINE_TERMINAL_WIDTH,
                ui::MIN_COMMAND_LINE_TERMINAL_HEIGHT,
            )
        };
        if width < minimum_width || height < minimum_height {
            let message = i18n::LocalizedText::from(i18n::msg!(
                "shell-command-line-needs-at-least-arg1xarg2-terminal-cells-current-widthxheight",
                arg1 = minimum_width,
                arg2 = minimum_height,
                width = width,
                height = height
            ));
            self.update_launcher_state(|state| state.error = Some(message.clone()));
            self.notify_alert_with_tone(message, ui::NotificationTone::Error);
            return;
        }

        if external.is_some() || self.active_screen() != ShellScreen::CommandLine {
            self.enter_new_page(ShellScreen::CommandLine);
            self.pages.command_line.command_line_start_directory = directory;
            self.pages.command_line.command_line_external = external;
        }
        self.pages.common.focused_component = ShellComponent::CommandLine;
        if let Some(launcher) = self.pages.launcher.initialized_mut() {
            launcher.launcher_pending_confirmation = None;
            launcher.launcher_drag = None;
        }
        let title = self
            .pages
            .command_line
            .command_line_external
            .as_ref()
            .map_or_else(
                || {
                    self.window_owner
                        .template_entry(window_launch::WindowApplication::CommandLine)
                        .registered()
                        .metadata
                        .descriptor
                        .localized_name()
                },
                |launch| i18n::LocalizedText::from(launch.title()),
            );
        self.notify_status(title);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_command_line(&mut self) {
        self.return_from_screen(ShellScreen::CommandLine);
    }

    pub(in crate::session) fn request_command_line_close(&mut self) {
        if self.active_screen() == ShellScreen::CommandLine
            && self.interactive_overlays().is_empty()
        {
            self.command_line_close_request = Some((self.active_page_id(), false));
        }
    }

    pub(in crate::session) fn confirm_command_line_close(&mut self, id: PageInstanceId) {
        if self.active_screen() == ShellScreen::CommandLine && self.active_page_id() == id {
            self.command_line_close_request = Some((id, true));
        }
    }

    pub(in crate::session) fn show_command_line_close_confirmation(
        &mut self,
        id: PageInstanceId,
        prompt: tundra_sdk::terminal::ClosePrompt,
    ) {
        self.notify_modal(
            prompt.title,
            prompt.message,
            ui::NotificationTone::Warning,
            vec![
                ShellNotificationAction::new("continue-command-line", prompt.cancel).cancel(),
                ShellNotificationAction::new("terminate-command-line", prompt.confirm)
                    .with_follow_up(ShellCommand::ConfirmCommandLineClose(id)),
            ],
        );
    }
}
