use crate::session::*;
use tundra_sdk::App as _;
impl ShellSession {
    pub fn current_time_label(&self) -> String {
        clock_display_label(self.app.current_clock_display())
    }

    pub fn time_sync_failure_dialog_visible(&self) -> bool {
        self.time_sync_dialog_visible
    }

    pub fn time_sync_failure_message(&self) -> Option<String> {
        self.time_sync_failure_message
            .as_ref()
            .map(i18n::LocalizedText::render_current)
    }

    pub fn apply_time_sync_result(&mut self, result: TimeSyncResult) {
        self.time_sync_attempted = true;
        match result {
            Ok(utc) => self.apply_time_sync_success_utc(utc),
            Err(error) => {
                self.app.dispatch_at(
                    crate::host_state::SessionCommand::ApplyTimeSync(Err(error)),
                    Instant::now(),
                );
                if self.last_time_sync_utc.is_none() {
                    self.publish_workspace_clock(None);
                }
                self.report_time_sync_fallback(i18n::msg!("time-sync-network-failed"));
            }
        }
        self.restore_clock_profile_after_initial_sync();
    }

    #[doc(hidden)]
    pub fn apply_time_sync_utc_for_test(&mut self, utc: DateTime<Utc>) {
        self.apply_time_sync_utc(utc);
    }

    pub(in crate::session) fn apply_time_sync_utc(&mut self, utc: DateTime<Utc>) {
        self.time_sync_attempted = true;
        self.apply_time_sync_success_utc(utc);
        self.restore_clock_profile_after_initial_sync();
    }

    #[doc(hidden)]
    pub fn apply_time_sync_failure_for_test(&mut self, message: &str) {
        self.apply_time_sync_failure_message(message);
    }

    pub(in crate::session) fn apply_time_sync_failure_message(
        &mut self,
        message: impl Into<i18n::LocalizedText>,
    ) {
        self.time_sync_attempted = true;
        if self.last_time_sync_utc.is_none() {
            self.publish_workspace_clock(None);
            let app_snapshot = self.app.snapshot();
            let timezone_id = app_snapshot.clock_timezone_id.map(str::to_owned);
            self.app.dispatch_at(
                crate::host_state::SessionCommand::SetClockTimezone {
                    timezone_id,
                    synchronized_utc: None,
                },
                Instant::now(),
            );
        }
        self.report_time_sync_fallback(message);
        self.restore_clock_profile_after_initial_sync();
    }

    fn report_time_sync_fallback(&mut self, message: impl Into<i18n::LocalizedText>) {
        let message = message.into();
        let message = i18n::msg!("startup-time-sync-fallback", reason = message);
        self.time_sync_failure_message = Some(message.clone().into());
        self.notify_status(message);
    }

    pub(in crate::session) fn apply_time_sync_success_utc(&mut self, utc: DateTime<Utc>) {
        self.last_time_sync_utc = Some(utc);
        self.app.dispatch_at(
            crate::host_state::SessionCommand::ApplyTimeSync(Ok(utc)),
            Instant::now(),
        );
        self.publish_workspace_clock(Some(utc));

        if !self.window_owner.is_app()
            && self.clock_scheduler.is_some()
            && self.app.auth_session().is_some()
        {
            let snapshot = self.app.snapshot().clock;
            if crate::session_services::SessionServicesClient::current().is_some() {
                self.clock_persist_pending = true;
            } else {
                match self.persist_clock_scheduler_at(&snapshot, Instant::now()) {
                    Ok(()) => {
                        self.clock_persist_pending = false;
                        self.clock_reminders
                            .update(tundra_sdk::clock::Event::RemindersSaved);
                        self.resolve_notification_alert(CLOCK_STORAGE_ALERT_KEY);
                    }
                    Err(error) => {
                        self.clock_persist_pending = true;
                        self.report_clock_storage_error(error);
                    }
                }
            }
        }
        if self.time_sync_failure_message.is_some() {
            self.time_sync_dialog_visible = false;
            self.time_sync_failure_message = None;
            self.notification_dismiss_modal_by_key(TIME_SYNC_NOTIFICATION_KEY);
            self.notify_status(i18n::msg!("time-sync-ready"));
        }

        self.finish_modal_focus_transition();
    }

    pub(in crate::session) fn show_time_sync_failure_dialog(
        &mut self,
        message: impl Into<i18n::LocalizedText>,
    ) {
        let message = message.into();
        self.time_sync_dialog_visible = true;
        self.time_sync_failure_message = Some(message.clone());
        self.pages.common.active_popup = None;
        self.notify_status(message.clone());
        self.notify_modal_with_options(
            ShellNotification::modal(
                i18n::msg!("time-sync-title"),
                message,
                ui::NotificationTone::Error,
                vec![
                    ShellNotificationAction::new("ok", i18n::msg!("time-sync-ok"))
                        .with_shortcut(InputKey::Escape)
                        .cancel()
                        .with_follow_up(ShellCommand::CloseTimeSyncDialog),
                ],
            )
            .reporting_problem()
            .for_session()
            .with_key(TIME_SYNC_NOTIFICATION_KEY)
            .with_component(ShellComponent::TimeSyncDialog),
        );
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_time_sync_dialog(&mut self) {
        self.time_sync_dialog_visible = false;
        self.time_sync_failure_message = None;
        self.notification_dismiss_modal_by_key(TIME_SYNC_NOTIFICATION_KEY);
        self.notify_status(i18n::msg!("time-sync-ready"));
        self.refresh_hit_map();
    }

    pub(in crate::session) fn status_time_button_visible(&self) -> bool {
        self.app.storage_config().top_bar.show_time
            && clock_button_active_for_screen(self.content_screen())
    }

    pub(in crate::session) fn status_time_button_label(&self) -> Option<String> {
        self.status_time_button_visible()
            .then(|| self.current_time_label())
    }

    pub(in crate::session) fn time_button_selected(&self) -> bool {
        self.pages.common.focused_component == ShellComponent::ClockButton
            || self.content_screen() == ShellScreen::Clock
    }

    pub(in crate::session) fn replace_storage_config(
        &mut self,
        mut config: storage::StorageConfig,
    ) {
        if self.platform_kind == PlatformKind::Linux && !storage::selected_at_launch("time_sync") {
            config.time_sync.source = storage::TimeSyncSource::OperatingSystem;
            config.time_sync.server_url = None;
        }
        self.settings_task_runtime
            .reconfigure_system_services(&config);
        let synchronized_utc = self
            .last_time_sync_utc
            .map(|_| self.app.snapshot().clock.utc);
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetStorageConfig {
                config,
                synchronized_utc,
            },
            Instant::now(),
        );
    }
}
