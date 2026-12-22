mod input;
use crate::session::*;
use i18n::LocalizedText;

const PAGE_FEEDBACK: &str = "page.feedback";

impl ShellSession {
    pub(in crate::session) fn shell_modal_area(&self) -> Rect {
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        self.shell_frame_layout_for(bounds).modal_area()
    }

    pub(in crate::session) fn handle_notification_scrollbar(&mut self, mouse: MouseInput) -> bool {
        let Some(id) = self.notification_active_modal_id() else {
            self.notification_scrollbar_drag = None;
            return false;
        };
        if self
            .notification_scrollbar_drag
            .is_some_and(|(owner, _)| owner != id)
        {
            self.notification_scrollbar_drag = None;
        }
        if matches!(mouse.kind, ui::MouseEventKind::Up(PointerButton::Left)) {
            return self.notification_scrollbar_drag.take().is_some();
        }
        if !matches!(
            mouse.kind,
            ui::MouseEventKind::Down(PointerButton::Left)
                | ui::MouseEventKind::Drag(PointerButton::Left)
        ) {
            return false;
        }
        let Some(model) = self.notification_active_modal_view_model() else {
            return false;
        };
        let area = self.shell_modal_area();
        let Some((viewport, track, count, offset)) =
            ui::notification_layout(area, &model).scroll_geometry()
        else {
            return false;
        };
        let Some(track) = track else {
            self.notification_scrollbar_drag = None;
            return false;
        };
        let scrollbar = ui::components::Scrollbar::new(count, viewport.height as usize, offset);
        let (start, thumb_len) = scrollbar.thumb_range(track);
        match mouse.kind {
            ui::MouseEventKind::Down(PointerButton::Left)
                if ScrollbarOrientation::VerticalRight.hit_test(track, mouse.coordinates()) =>
            {
                let relative = mouse.row().saturating_sub(track.y);
                let grab = if (start..start.saturating_add(thumb_len)).contains(&relative) {
                    relative - start
                } else {
                    thumb_len / 2
                };
                self.notification_scrollbar_drag = Some((id, grab));
                self.notification_pointer_capture = None;
                self.notification_history.pressed = None;
            }
            ui::MouseEventKind::Drag(PointerButton::Left)
                if self.notification_scrollbar_drag.is_some() => {}
            _ => return false,
        }
        self.pages.common.notification_message_scroll = scrollbar_window_start(
            mouse.row(),
            self.notification_scrollbar_drag.unwrap().1,
            track.y,
            track.height,
            thumb_len,
            count,
            viewport.height as usize,
        );
        true
    }

    pub fn status_text(&self) -> &LocalizedText {
        self.app.notification_center().status()
    }

    /// Render on demand using this session's snapshot, including outside a draw scope.
    pub fn status(&self) -> String {
        if self.services_unavailable {
            return self
                .language
                .render(&i18n::msg!("workspace-services-unavailable"));
        }
        self.language.render_text(self.status_text())
    }

    pub(in crate::session) fn notify_page_error(&mut self, message: impl Into<LocalizedText>) {
        self.notify_page_alert_with_key(PAGE_FEEDBACK, message, ui::NotificationTone::Error);
    }

    pub fn notify_status(&mut self, message: impl Into<LocalizedText>) {
        // New feedback replaces a transient failure, leaving its report and unrelated alerts intact.
        if self.page_alert_message_for_key(PAGE_FEEDBACK).is_some() {
            self.resolve_page_alert(PAGE_FEEDBACK);
        }
        self.dispatch_notification(
            session_core::NotificationCommand::SetStatus(message.into()),
            Instant::now(),
        );
    }

    pub fn notify_toast(&mut self, message: impl Into<LocalizedText>) {
        self.dispatch_notification(
            session_core::NotificationCommand::ShowToast(message.into()),
            Instant::now(),
        );
    }

    pub fn notify_alert(&mut self, message: impl Into<LocalizedText>) {
        self.notify_alert_with_tone(message, ui::NotificationTone::Warning);
    }

    pub fn notify_alert_with_tone(
        &mut self,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
    ) {
        self.notify_alert_with_key(DEFAULT_ALERT_KEY, message, tone);
    }

    pub fn notify_alert_with_key(
        &mut self,
        key: impl Into<String>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
    ) {
        self.dispatch_notification(
            session_core::NotificationCommand::ShowAlert {
                key: key.into(),
                message: message.into(),
                tone,
            },
            Instant::now(),
        );
    }

    pub fn resolve_notification_alert(&mut self, key: &str) {
        self.resolve_notification_alert_at(key, Instant::now());
    }

    pub(in crate::session) fn notify_page_alert_with_key(
        &mut self,
        key: impl Into<String>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
    ) {
        let Some(page) = self.pages.common.selected_id() else {
            return;
        };
        self.dispatch_notification(
            session_core::NotificationCommand::ShowPageAlert {
                page,
                key: key.into(),
                message: message.into(),
                tone,
            },
            Instant::now(),
        );
    }

    pub(in crate::session) fn resolve_page_alert(&mut self, key: &str) {
        let Some(page) = self.pages.common.selected_id() else {
            return;
        };
        self.dispatch_notification(
            session_core::NotificationCommand::ResolvePageAlert {
                page,
                key: key.into(),
            },
            Instant::now(),
        );
    }

    pub(in crate::session) fn page_alert_message_for_key(
        &self,
        key: &str,
    ) -> Option<&LocalizedText> {
        let page = self.pages.common.selected_id()?;
        self.app
            .notification_center()
            .page_alert_message_for_key(page, key)
    }

    pub fn clear_notification_alert(&mut self) {
        self.dispatch_notification(
            session_core::NotificationCommand::ClearAlerts,
            Instant::now(),
        );
    }

    pub fn notify_modal(
        &mut self,
        title: impl Into<LocalizedText>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
        actions: Vec<ShellNotificationAction>,
    ) -> u64 {
        self.notify_modal_with_options(
            ShellNotification::modal(title, message, tone, actions)
                .with_component(ShellComponent::NotificationDialog),
        )
    }

    pub(in crate::session) fn notify_problem_modal(
        &mut self,
        title: impl Into<LocalizedText>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
        actions: Vec<ShellNotificationAction>,
    ) -> u64 {
        self.notify_modal_with_options(
            ShellNotification::modal(title, message, tone, actions).reporting_problem(),
        )
    }

    pub fn notify_critical_modal(
        &mut self,
        title: impl Into<LocalizedText>,
        message: impl Into<LocalizedText>,
        actions: Vec<ShellNotificationAction>,
    ) -> u64 {
        self.capture_modal_focus_context();
        let notification =
            ShellNotification::modal(title, message, ui::NotificationTone::Critical, actions)
                .reporting_problem()
                .with_component(ShellComponent::NotificationDialog);
        let app_notification = notification.to_app_notification();
        let id = self.app.push_critical_notification_modal(app_notification);
        self.collect_desktop_reports();
        self.cancel_pointer_gestures_for_modal();
        self.pages.common.notification_message_scroll = 0;
        self.ui.notification_bindings.bind(id, &notification);
        self.pages.common.active_popup = None;
        self.notification_pointer_capture = None;
        if let Some(component) = self.notification_active_modal_component() {
            self.pages.common.focused_component = component;
        }
        self.refresh_hit_map();
        id
    }

    pub fn take_notification_response(&mut self) -> Option<ShellNotificationResponse> {
        self.app.take_notification_response().map(Into::into)
    }

    pub fn to_notification_view_model(&self) -> Option<ui::NotificationViewModel> {
        self.notification_active_modal_view_model()
    }

    pub(in crate::session) fn dispatch_notification(
        &mut self,
        command: session_core::NotificationCommand,
        at: Instant,
    ) {
        // Record alert lifecycle metadata only. The producing operation owns the
        // failure record; notification text may contain user content.
        let transition = match &command {
            session_core::NotificationCommand::ShowPageAlert {
                page, key, message, ..
            } if self
                .app
                .notification_center()
                .page_alert_message_for_key(*page, key)
                != Some(message) =>
            {
                Some((key.clone(), "alert_shown"))
            }
            session_core::NotificationCommand::ResolvePageAlert { page, key }
                if self
                    .app
                    .notification_center()
                    .page_alert_message_for_key(*page, key)
                    .is_some() =>
            {
                Some((key.clone(), "alert_resolved"))
            }
            session_core::NotificationCommand::ShowAlert { key, message, .. }
                if self.app.notification_center().alert_message_for_key(key) != Some(message) =>
            {
                Some((key.clone(), "alert_shown"))
            }
            session_core::NotificationCommand::ResolveAlert(key)
                if self
                    .app
                    .notification_center()
                    .alert_message_for_key(key)
                    .is_some() =>
            {
                Some((key.clone(), "alert_resolved"))
            }
            session_core::NotificationCommand::ClearAlerts
                if self.app.notification_center().alert_count() > 0 =>
            {
                Some((String::new(), "alerts_cleared"))
            }
            _ => None,
        };
        let previous_modal = self.notification_active_modal_id();
        self.app
            .dispatch_at(crate::host_state::SessionCommand::Notification(command), at);
        self.collect_desktop_reports();
        if previous_modal != self.notification_active_modal_id() {
            self.pages.common.notification_message_scroll = 0;
        }
        if let Some((key, operation)) = transition {
            let mut event = runtime_log::RuntimeLogEvent::new(
                self.operation_log_context("ux.notifications", operation),
                runtime_log::LogLevel::Info,
                runtime_log::LogPhase::Observed,
                "Notification state changed",
            );
            event.alert_key = (!key.is_empty()).then_some(key);
            record_shell_runtime_event(event);
        }
    }

    pub(in crate::session) fn notification_expire(&mut self, now: Instant) -> bool {
        let changed = self
            .app
            .notification_center()
            .poll_deadline()
            .is_some_and(|at| now >= at);
        self.app
            .dispatch_at(crate::host_state::SessionCommand::Tick, now);
        changed
    }

    pub(in crate::session) fn notification_poll_timeout(
        &self,
        now: Instant,
        maximum: Duration,
    ) -> Duration {
        self.app.notification_center().poll_timeout(now, maximum)
    }

    pub(in crate::session) fn notification_has_active_modal(&self) -> bool {
        self.app.notification_center().active_modal().is_some()
    }

    pub(in crate::session) fn notification_active_modal_id(&self) -> Option<u64> {
        self.app.notification_center().active_modal_id()
    }

    pub(in crate::session) fn notification_active_modal_component(&self) -> Option<ShellComponent> {
        self.ui
            .notification_bindings
            .active_component(self.app.notification_center())
    }

    pub(in crate::session) fn notification_active_modal_view_model(
        &self,
    ) -> Option<ui::NotificationViewModel> {
        let _language = i18n::enter_snapshot(self.language.clone());
        let mut model = self
            .ui
            .notification_bindings
            .active_view_model(self.app.notification_center())?;
        model.stacked_actions =
            self.notification_active_modal_component() == Some(ShellComponent::ExitDialog);
        model.scroll_offset = self.pages.common.notification_message_scroll;
        if self.status_details_visible() {
            let mut panel = self
                .notification_history
                .panel(self.diagnostics_can_view_details());
            panel.pointer = self.interaction.hover_position();
            if !self.interaction.keyboard_focus_visible() {
                panel.focus = None;
            }
            model.panel = Some(panel);
            model.message = self
                .displayed_status
                .clone()
                .unwrap_or_else(|| self.to_shell_chrome_view_model().status.full_message());
        }
        Some(model)
    }

    /// Scroll wrapped message lines without changing the selected notification action.
    pub(in crate::session) fn scroll_notification_message(
        &mut self,
        delta: isize,
        page: bool,
    ) -> ShellAction {
        let _language = i18n::enter_snapshot(self.language.clone());
        self.notification_pointer_capture = None;
        let Some(model) = self.notification_active_modal_view_model() else {
            self.pages.common.notification_message_scroll = 0;
            return ShellAction::Redraw;
        };
        let area = self.shell_modal_area();
        let Some((viewport, _, count, offset)) =
            ui::notification_layout(area, &model).scroll_geometry()
        else {
            return ShellAction::Redraw;
        };
        let step = if page {
            usize::from(viewport.height).max(1)
        } else {
            1
        };
        let distance = delta.unsigned_abs().saturating_mul(step);
        self.pages.common.notification_message_scroll = if delta < 0 {
            offset.saturating_sub(distance)
        } else {
            offset
                .saturating_add(distance)
                .min(count.saturating_sub(usize::from(viewport.height)))
        };
        ShellAction::Redraw
    }

    pub(in crate::session) fn notification_action_index_for_input(
        &self,
        input: &KeyInput,
    ) -> Option<usize> {
        self.ui
            .notification_bindings
            .action_index_for_input(self.app.notification_center(), input)
    }

    pub(in crate::session) fn notification_select_next_action(&mut self) {
        self.dispatch_notification(
            session_core::NotificationCommand::SelectNextAction,
            Instant::now(),
        );
    }

    pub(in crate::session) fn notification_select_previous_action(&mut self) {
        self.dispatch_notification(
            session_core::NotificationCommand::SelectPreviousAction,
            Instant::now(),
        );
    }

    pub(in crate::session) fn notification_select_action(&mut self, index: usize) {
        self.dispatch_notification(
            session_core::NotificationCommand::SelectAction(index),
            Instant::now(),
        );
    }

    pub(in crate::session) fn notification_cancel_action_index(&self) -> Option<usize> {
        self.app.notification_center().cancel_action_index()
    }

    pub(in crate::session) fn notification_explicit_cancel_action_index(&self) -> Option<usize> {
        self.app
            .notification_center()
            .explicit_cancel_action_index()
    }

    pub(in crate::session) fn notification_dismiss_active_modal_without_response(
        &mut self,
    ) -> bool {
        let had_active = self.notification_has_active_modal();
        self.dispatch_notification(
            session_core::NotificationCommand::DismissActiveModal,
            Instant::now(),
        );
        self.ui
            .notification_bindings
            .prune(self.app.notification_center());
        had_active
    }

    pub(in crate::session) fn notification_dismiss_modal_by_key(&mut self, key: &str) {
        self.dispatch_notification(
            session_core::NotificationCommand::DismissPageModalByKey {
                key: key.to_string(),
                page: self.pages.common.selected_id(),
            },
            Instant::now(),
        );
        self.ui
            .notification_bindings
            .prune(self.app.notification_center());
    }

    pub(in crate::session) fn resolve_notification_alert_at(&mut self, key: &str, now: Instant) {
        self.dispatch_notification(
            session_core::NotificationCommand::ResolveAlert(key.to_string()),
            now,
        );
    }

    #[cfg(test)]
    pub(in crate::session) fn notification_alert_message_for_key(
        &self,
        key: &str,
    ) -> Option<&LocalizedText> {
        self.app.notification_center().alert_message_for_key(key)
    }

    pub(in crate::session) fn notify_modal_with_options(
        &mut self,
        mut notification: ShellNotification,
    ) -> u64 {
        let owner = (!notification.session_scope).then(|| {
            self.pages
                .common
                .selected_id()
                .unwrap_or(self.content_page_id())
        });
        let visible = owner.is_none_or(|id| id == self.active_page_id());
        if visible {
            self.capture_modal_focus_context();
        }
        if let Some(owner) = owner {
            notification.map_replies(|command| ShellCommand::PageAction(owner, Box::new(command)));
        }
        let mut app_notification = notification.to_app_notification();
        app_notification.page = owner;
        let previous_modal = self.notification_active_modal_id();
        let id = if notification.key.as_deref() == Some(EXIT_CONFIRM_NOTIFICATION_KEY) {
            self.app.push_critical_notification_modal(app_notification)
        } else {
            self.app.push_notification_modal(app_notification)
        };
        self.collect_desktop_reports();
        self.ui.notification_bindings.bind(id, &notification);
        if !visible {
            return id;
        }
        self.cancel_pointer_gestures_for_modal();
        if previous_modal != self.notification_active_modal_id()
            || self.notification_active_modal_id() == Some(id)
        {
            self.pages.common.notification_message_scroll = 0;
        }
        self.pages.common.active_popup = None;
        self.notification_pointer_capture = None;
        if let Some(component) = self.notification_active_modal_component() {
            self.pages.common.focused_component = component;
        }
        self.refresh_hit_map();
        id
    }

    pub(in crate::session) fn activate_notification_selected(&mut self) -> ShellAction {
        self.notification_pointer_capture = None;
        let previous_modal = self.notification_active_modal_id();
        let response = self.app.activate_selected_notification_action();
        if previous_modal != self.notification_active_modal_id() {
            self.pages.common.notification_message_scroll = 0;
        }
        let follow_up = response
            .as_ref()
            .and_then(|response| self.ui.notification_bindings.take_follow_up(response));
        self.apply_notification_follow_up(follow_up)
    }

    pub(in crate::session) fn activate_notification_action(&mut self, index: usize) -> ShellAction {
        self.notification_pointer_capture = None;
        let previous_modal = self.notification_active_modal_id();
        let response = self.app.activate_notification_action(index);
        if previous_modal != self.notification_active_modal_id() {
            self.pages.common.notification_message_scroll = 0;
        }
        let follow_up = response
            .as_ref()
            .and_then(|response| self.ui.notification_bindings.take_follow_up(response));
        self.apply_notification_follow_up(follow_up)
    }

    pub(in crate::session) fn apply_notification_follow_up(
        &mut self,
        follow_up: Option<ShellCommand>,
    ) -> ShellAction {
        if let Some(component) = self.notification_active_modal_component() {
            self.pages.common.focused_component = component;
            self.refresh_hit_map();
        } else {
            self.prepare_modal_focus_for_follow_up();
        }

        if let Some(command) = follow_up {
            self.pending_notification_commands.push_back(command);
        }
        ShellAction::Redraw
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/notifications/scrolling_tests.rs"]
mod scrolling_tests;
