mod input;
pub(in crate::session) mod sync;
use crate::session::*;
use crate::session_services::SessionServicesClient;
use tundra_sdk::clock::{ClockTemplate, Effect, Entry, Event, Kind, Mutation};
use tundra_sdk::{App, Instance};

fn new_clock() -> Instance<ClockTemplate> {
    crate::process_host::registry::Entry::Clock.model()
}

fn entry_kind(kind: ScheduledClockEntryKind) -> Kind {
    match kind {
        ScheduledClockEntryKind::DailyAlarm => Kind::Alarm,
        ScheduledClockEntryKind::Countdown => Kind::Countdown,
    }
}

impl ShellSession {
    pub(in crate::session) fn open_clock(&mut self) {
        if self.route_window_launch(WindowLaunch::Clock) {
            return;
        }
        self.enter_new_page(ShellScreen::Clock);
        self.pages.common.active_popup = None;
        self.pages.clock.clock_create_state = None;
        self.pages.common.focused_component = if self.is_strict_guest() {
            ShellComponent::ClockButton
        } else {
            ShellComponent::ClockNewButton
        };
        self.sync_clock_selection();
        self.notify_status(WindowLaunch::Clock.localized_title());
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_clock(&mut self) {
        self.return_from_screen(ShellScreen::Clock);
    }

    pub(in crate::session) fn load_clock_for_session(&mut self, session: &AuthSession) {
        self.clock_scheduler = None;
        self.pages.clock.clock_app = None;
        self.pages.clock.clock_entry_window_start = 0;
        self.pages.clock.clock_create_state = None;
        self.clock_persist_pending = false;
        self.update_clock_reminders(Event::RemindersSaved);
        self.clock_profile_pending_sync = None;

        if SessionServicesClient::current().is_some() {
            self.reset_workspace_clock_profile();
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            return;
        };
        let document = match storage.load_clock() {
            Ok(document) => document,
            Err(error) => {
                self.notify_alert_with_key(
                    CLOCK_STORAGE_ALERT_KEY,
                    i18n::msg!("app-clock-load-failed", reason = error.to_string()),
                    ui::NotificationTone::Error,
                );
                return;
            }
        };
        let profile = document
            .profiles
            .get(&session.username)
            .cloned()
            .unwrap_or_default();
        if !self.time_sync_attempted && !profile.entries.is_empty() {
            self.clock_profile_pending_sync = Some(profile);
            self.notify_toast(i18n::LocalizedText::from(i18n::msg!(
                "shell-waiting-for-initial-time-sync-to-restore-reminders"
            )));
            return;
        }
        self.restore_clock_profile(profile);
    }

    pub(in crate::session) fn restore_clock_profile(&mut self, profile: ClockProfile) {
        let snapshot = self.app.snapshot().clock;
        let now = Instant::now();
        let (scheduler, due) = ClockScheduler::restore(profile, &snapshot, now);
        self.clock_scheduler = Some(scheduler);
        self.sync_clock_selection_at(now);
        let ordinary_due = self.handle_clock_due_events(due);
        if let Some(summary) = ordinary_due {
            self.update_clock_reminders(Event::RememberReminder(summary));
        }

        if let Err(error) = self.persist_clock_scheduler_at(&snapshot, now) {
            self.clock_persist_pending = true;
            self.report_clock_storage_error(error);
        } else {
            self.update_clock_reminders(Event::RemindersSaved);
            self.resolve_notification_alert(CLOCK_STORAGE_ALERT_KEY);
        }
    }

    pub(in crate::session) fn restore_clock_profile_after_initial_sync(&mut self) {
        if SessionServicesClient::current().is_some() {
            return;
        }
        if self.app.auth_session().is_none() {
            self.clock_profile_pending_sync = None;
            return;
        }
        if let Some(profile) = self.clock_profile_pending_sync.take() {
            self.restore_clock_profile(profile);
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn persist_clock_scheduler_at(
        &mut self,
        snapshot: &time::ClockSnapshot,
        now: Instant,
    ) -> Result<(), i18n::LocalizedText> {
        if SessionServicesClient::current().is_some() {
            return Err(i18n::msg!("workspace-services-unavailable").into());
        }
        let storage = self.storage_manager.as_ref().ok_or_else(|| {
            i18n::LocalizedText::from(i18n::msg!("shell-clock-storage-is-unavailable"))
        })?;
        let username = self
            .app
            .auth_session()
            .map(|session| session.username.as_str())
            .ok_or_else(|| {
                i18n::LocalizedText::from(i18n::msg!("shell-sign-in-to-save-alarms-and-countdowns"))
            })?;
        let scheduler = self.clock_scheduler.as_ref().ok_or_else(|| {
            i18n::LocalizedText::from(i18n::msg!("shell-clock-scheduler-is-unavailable"))
        })?;
        let mut document = storage
            .load_clock()
            .map_err(|error| i18n::LocalizedText::from(error.to_string()))?;
        document.profiles.insert(
            username.to_string(),
            scheduler.export_profile(snapshot, now),
        );
        storage
            .save_clock(&document)
            .map_err(|error| i18n::LocalizedText::from(error.to_string()))
    }

    pub(in crate::session) fn report_clock_storage_error(
        &mut self,
        message: impl Into<i18n::LocalizedText>,
    ) {
        if let Some(Effect::ReminderSaveError(message)) = self
            .update_clock_reminders(Event::ReminderSaveFailed(message.into()))
            .into_iter()
            .next()
        {
            self.notify_alert_with_key(
                CLOCK_STORAGE_ALERT_KEY,
                message,
                ui::NotificationTone::Error,
            );
        }
    }

    pub(in crate::session) fn commit_clock_mutation(
        &mut self,
        previous: ClockScheduler,
        snapshot: &time::ClockSnapshot,
        now: Instant,
        complete: impl FnOnce(&mut Self, Result<(), i18n::LocalizedText>) + Send + 'static,
    ) {
        let owner = self.active_page_id();
        let draft = (
            self.pages.common.workspace_draft,
            self.pages.clock.clock_create_state.clone(),
        );
        let finish = move |state: &mut Self, result: Result<(), i18n::LocalizedText>| {
            match &result {
                Ok(()) => {
                    state.clock_persist_pending = false;
                    state.update_clock_reminders(Event::RemindersSaved);
                    state.resolve_notification_alert(CLOCK_STORAGE_ALERT_KEY);
                }
                Err(error) => state.report_clock_storage_error(error.clone()),
            }
            state.with_page_context(owner, move |state| {
                if (
                    state.pages.common.workspace_draft,
                    state.pages.clock.clock_create_state.clone(),
                ) == draft
                {
                    complete(state, result);
                } else if let Some(app) = &mut state.pages.clock.clock_app {
                    app.update(Event::Cancel);
                }
            });
        };
        if SessionServicesClient::current().is_some() {
            self.queue_workspace_clock_profile(Some(previous), false, snapshot, now, finish);
        } else {
            let result = self.persist_clock_scheduler_at(snapshot, now);
            if result.is_err() {
                self.clock_scheduler = Some(previous);
            }
            finish(self, result);
        }
    }

    pub(in crate::session) fn advance_clock_background(&mut self) -> bool {
        if self.window_owner.is_app() || self.clock_scheduler.is_none() {
            return false;
        }
        let snapshot = self.app.clock_snapshot();
        self.advance_clock_background_at(&snapshot, Instant::now())
    }

    pub(in crate::session) fn advance_clock_background_at(
        &mut self,
        snapshot: &time::ClockSnapshot,
        now: Instant,
    ) -> bool {
        let changed = self.notification_expire(now);
        if self.window_owner.is_app() {
            return changed;
        }
        if SessionServicesClient::current().is_some() {
            return self.advance_workspace_clock(snapshot, now) || changed;
        }
        let due = self
            .clock_scheduler
            .as_mut()
            .map(|scheduler| scheduler.advance(snapshot, now))
            .unwrap_or_default();
        let has_due = !due.is_empty();
        let ordinary_due = if has_due {
            self.sync_clock_selection_at(now);
            let ordinary_due = self.handle_clock_due_events(due);
            self.refresh_hit_map();
            ordinary_due
        } else {
            None
        };
        if let Some(summary) = ordinary_due {
            self.update_clock_reminders(Event::RememberReminder(summary));
        }
        let changed = changed || has_due || self.clock_persist_pending;
        if has_due || self.clock_persist_pending {
            match self.persist_clock_scheduler_at(snapshot, now) {
                Ok(()) => {
                    self.clock_persist_pending = false;
                    self.update_clock_reminders(Event::RemindersSaved);
                    self.resolve_notification_alert(CLOCK_STORAGE_ALERT_KEY);
                }
                Err(error) => {
                    self.clock_persist_pending = true;
                    self.report_clock_storage_error(error);
                }
            }
        }
        changed
    }

    pub(in crate::session) fn update_clock_reminders(&mut self, event: Event) -> Vec<Effect> {
        if matches!(event, Event::RemindersSaved) && self.clock_reminders.is_none() {
            return Vec::new();
        }
        self.clock_reminders
            .get_or_insert_with(new_clock)
            .update(event)
    }

    pub(in crate::session) fn handle_clock_due_events(
        &mut self,
        due: Vec<DueEvent>,
    ) -> Option<i18n::LocalizedText> {
        if due.is_empty() {
            return None;
        }
        let entries = due
            .into_iter()
            .map(|event| Entry {
                id: event.id,
                kind: entry_kind(event.kind),
                time: event.display_time,
                strong: event.strong,
                snoozed: false,
            })
            .collect();
        let effects = self.update_clock_reminders(Event::Due(entries));
        self.show_clock_reminders(effects)
    }

    fn show_clock_reminders(&mut self, effects: Vec<Effect>) -> Option<i18n::LocalizedText> {
        let mut ordinary = None;
        for effect in effects {
            match effect {
                Effect::Remind {
                    id,
                    title,
                    message,
                    snooze,
                    dismiss,
                } => {
                    let username = self
                        .app
                        .auth_session()
                        .map(|session| session.username.as_str())
                        .unwrap_or("unknown");
                    let key = format!("{CLOCK_DUE_NOTIFICATION_KEY_PREFIX}.{username}.{id}");
                    let mut actions = Vec::new();
                    if let Some(label) = snooze {
                        actions.push(
                            ShellNotificationAction::new("snooze", label)
                                .with_shortcut(InputKey::Char('s'))
                                .with_follow_up(ShellCommand::ClockSnooze(id)),
                        );
                    }
                    actions.push(
                        ShellNotificationAction::new("dismiss", dismiss)
                            .with_shortcut(InputKey::Escape)
                            .cancel(),
                    );
                    self.notify_modal_with_options(
                        ShellNotification::modal(
                            title,
                            message,
                            ui::NotificationTone::Info,
                            actions,
                        )
                        .for_session()
                        .with_key(key)
                        .with_component(ShellComponent::NotificationDialog),
                    );
                }
                Effect::Toast(message) => {
                    self.notify_toast(message.clone());
                    ordinary = Some(message);
                }
                _ => {}
            }
        }
        ordinary
    }

    pub(in crate::session) fn open_clock_create_dialog(&mut self) {
        if self.is_strict_guest() {
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "app-clock-guest-clock-is-read-only"
            )));
            return;
        }
        if self.clock_scheduler.is_none() {
            if self.clock_profile_pending_sync.is_some() {
                self.notify_toast(i18n::LocalizedText::from(i18n::msg!(
                    "shell-waiting-for-initial-time-sync-to-restore-reminders"
                )));
            } else {
                self.notify_toast(i18n::LocalizedText::from(i18n::msg!(
                    "shell-sign-in-to-create-alarms-and-countdowns"
                )));
            }
            return;
        }
        self.capture_modal_focus_context();
        self.begin_workspace_draft();
        let limits = self.clock_app().page().field_limits;
        self.pages.clock.clock_create_state = Some(ClockCreateState::with_limits(limits));
        self.refresh_hit_map();
    }

    pub(in crate::session) fn close_clock_create_dialog(&mut self) {
        if let Some(app) = &mut self.pages.clock.clock_app {
            app.update(Event::Cancel);
        }
        self.pages.clock.clock_create_state = None;
        self.refresh_hit_map();
    }

    pub(in crate::session) fn handle_clock_create_form_input(&mut self, event: InputEvent) {
        use ui::components::{FormAction, FormEvent};
        let area = self.touch_main();
        let Some(dialog) = &mut self.pages.clock.clock_create_state else {
            return;
        };
        let result = dialog.handle_event(event, area);
        self.pages.common.focused_component = match dialog.focus {
            ui::ClockCreateDialogFocus::Input => ShellComponent::ClockCreateInput,
            ui::ClockCreateDialogFocus::CreateAlarm => ShellComponent::ClockCreateAlarmButton,
            ui::ClockCreateDialogFocus::CreateCountdown => {
                ShellComponent::ClockCreateCountdownButton
            }
            ui::ClockCreateDialogFocus::Cancel => ShellComponent::ClockCreateCancelButton,
        };
        match result {
            FormEvent::Action(FormAction::Submit) => {
                self.create_clock_entry(ScheduledClockEntryKind::DailyAlarm)
            }
            FormEvent::Action(FormAction::Custom(_)) => {
                self.create_clock_entry(ScheduledClockEntryKind::Countdown)
            }
            FormEvent::Action(FormAction::Cancel) => self.close_clock_create_dialog(),
            _ => {}
        }
    }

    fn clock_app(&mut self) -> &mut Instance<ClockTemplate> {
        self.pages.clock.clock_app.get_or_insert_with(new_clock)
    }

    fn clock_entries(&self, now: Instant) -> Vec<Entry> {
        self.clock_scheduler
            .as_ref()
            .map(|clock| clock.entries(now))
            .unwrap_or_default()
            .into_iter()
            .map(|entry| Entry {
                id: entry.id,
                kind: entry_kind(entry.kind),
                time: entry.display_time,
                strong: entry.strong,
                snoozed: entry.snoozed,
            })
            .collect()
    }

    fn update_clock_entries(&mut self, now: Instant) {
        let writable = self.clock_scheduler.is_some() && !self.is_strict_guest();
        let entries = self.clock_entries(now);
        self.clock_app()
            .update(Event::Snapshot { entries, writable });
    }

    pub(in crate::session) fn clock_rows(&self, now: Instant) -> Vec<(Entry, i18n::LocalizedText)> {
        if self.clock_scheduler.is_none() {
            return Vec::new();
        }
        let label = self
            .pages
            .clock
            .clock_app
            .as_ref()
            .map(|app| app.page().label)
            .unwrap_or_else(|| new_clock().page().label);
        self.clock_entries(now)
            .into_iter()
            .map(|entry| {
                let text = label(&entry);
                (entry, text)
            })
            .collect()
    }

    pub(in crate::session) fn clock_selected_entry_id(&self) -> Option<u64> {
        self.pages.clock.clock_app.as_ref()?.page().selected
    }

    pub(in crate::session) fn create_clock_entry(&mut self, kind: ScheduledClockEntryKind) {
        let Some(dialog) = &self.pages.clock.clock_create_state else {
            return;
        };
        self.submit_clock_change(Mutation::Create(entry_kind(kind), dialog.input.values));
    }

    fn submit_clock_change(&mut self, mutation: Mutation) {
        let now = Instant::now();
        let Some(previous) = self.clock_scheduler.clone() else {
            if let Some(state) = self.pages.clock.clock_create_state.as_mut() {
                state.error = Some(i18n::msg!("shell-sign-in-to-create-clock-entries").into());
            }
            return;
        };
        self.update_clock_entries(now);
        let (request, mutation) = match self.clock_app().update(Event::Submit(mutation)).pop() {
            Some(Effect::Write(request, mutation)) => (request, mutation),
            Some(Effect::Invalid(error)) => {
                self.clock_change_failed(error);
                return;
            }
            _ => return,
        };
        let snapshot = self.app.snapshot().clock;
        let clock = self.clock_scheduler.as_mut().unwrap();
        let result = match mutation {
            Mutation::Create(kind, [hour, minute, second]) => {
                let time =
                    chrono::NaiveTime::from_hms_opt(hour.into(), minute.into(), second.into())
                        .expect("the Clock app validated the submitted time");
                match kind {
                    Kind::Alarm => clock.add_daily_alarm(time, &snapshot),
                    Kind::Countdown => clock.add_countdown(
                        Duration::from_secs(time.num_seconds_from_midnight().into()),
                        now,
                    ),
                }
                .map(Some)
            }
            Mutation::Delete(id) => clock
                .delete(id)
                .then_some(None)
                .ok_or(ClockSchedulerError::EntryNotFound),
            Mutation::ToggleStrong(id) => clock
                .toggle_strong(id)
                .map(|_| None)
                .ok_or(ClockSchedulerError::EntryNotFound),
        };
        let selected = match result {
            Ok(selected) => selected,
            Err(error) => {
                self.clock_app().update(Event::Cancel);
                self.clock_change_failed(clock_scheduler_error_message(&error));
                return;
            }
        };
        self.commit_clock_mutation(previous, &snapshot, now, move |state, result| {
            let effect = state
                .clock_app()
                .update(Event::Saved(request, result.map(|()| selected)))
                .pop();
            match effect {
                Some(Effect::Saved(message)) => {
                    match mutation {
                        Mutation::Create(..) => {
                            state.pages.clock.clock_create_state = None;
                            state.synchronize_overlay_focus();
                            state.pages.common.focused_component = ShellComponent::ClockEntryList;
                        }
                        Mutation::Delete(id) => {
                            if let Some(username) = state
                                .app
                                .auth_session()
                                .map(|session| session.username.clone())
                            {
                                state.notification_dismiss_modal_by_key(&format!(
                                    "{CLOCK_DUE_NOTIFICATION_KEY_PREFIX}.{username}.{id}"
                                ));
                            }
                        }
                        Mutation::ToggleStrong(_) => {}
                    }
                    state.sync_clock_selection_at(now);
                    state.notify_toast(message);
                    state.refresh_hit_map();
                }
                Some(Effect::Invalid(error)) => state.clock_change_failed(error),
                _ => {}
            }
        });
    }

    fn clock_change_failed(&mut self, error: i18n::LocalizedText) {
        if let Some(dialog) = self.pages.clock.clock_create_state.as_mut() {
            dialog.error = Some(error);
        } else {
            self.notify_toast(error);
        }
    }

    pub(in crate::session) fn ordered_clock_entry_ids_at(&self, now: Instant) -> Vec<u64> {
        let model = self.to_clock_view_model_at(&self.app.snapshot().clock, now);
        model
            .alarms
            .iter()
            .chain(&model.countdowns)
            .map(|entry| entry.id)
            .collect()
    }

    pub(in crate::session) fn sync_clock_selection(&mut self) {
        self.sync_clock_selection_at(Instant::now());
    }

    pub(in crate::session) fn sync_clock_selection_at(&mut self, now: Instant) {
        let selected = self.pages.clock.selected_id();
        for id in self.pages.clock.ids() {
            if Some(id) != selected {
                self.with_page_context(id, |state| state.sync_current_clock(now));
            }
        }
        if selected.is_some() || self.pages.clock.clock_app.is_some() {
            self.sync_current_clock(now);
        }
    }

    fn sync_current_clock(&mut self, now: Instant) {
        let previous = self.clock_selected_entry_id();
        self.update_clock_entries(now);
        if self.clock_selected_entry_id() != previous
            && let Some(&id) = self.ordered_clock_entry_ids_at(now).first()
        {
            self.clock_app().update(Event::Select(id));
        }
        self.sync_clock_window_at(now);
    }

    pub(in crate::session) fn clock_entry_capacity_at(&self, now: Instant) -> usize {
        let _language = i18n::enter_snapshot(self.language.clone());
        let (width, height) = self.terminal_size;
        let area = Rect::new(0, 0, width, height);
        let main = match self.shell_layout_for(area) {
            ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
        };
        let snapshot = self.app.snapshot().clock;
        let model = self.to_clock_view_model_at(&snapshot, now);
        ui::clock_page_layout(main, &model).entry_capacity.max(1)
    }

    pub(in crate::session) fn sync_clock_window_at(&mut self, now: Instant) {
        let ids = self.ordered_clock_entry_ids_at(now);
        let capacity = self.clock_entry_capacity_at(now);
        let max_start = ids.len().saturating_sub(capacity);
        self.pages.clock.clock_entry_window_start =
            self.pages.clock.clock_entry_window_start.min(max_start);
        let Some(index) = self
            .clock_selected_entry_id()
            .and_then(|selected| ids.iter().position(|id| *id == selected))
        else {
            self.pages.clock.clock_entry_window_start = 0;
            return;
        };
        if index < self.pages.clock.clock_entry_window_start {
            self.pages.clock.clock_entry_window_start = index;
        } else if index
            >= self
                .pages
                .clock
                .clock_entry_window_start
                .saturating_add(capacity)
        {
            self.pages.clock.clock_entry_window_start =
                index.saturating_add(1).saturating_sub(capacity);
        }
    }

    pub(in crate::session) fn select_clock_entry_delta(&mut self, delta: isize) {
        let now = Instant::now();
        self.update_clock_entries(now);
        let ids = self.ordered_clock_entry_ids_at(now);
        if ids.is_empty() {
            self.pages.common.focused_component = ShellComponent::ClockNewButton;
            return;
        }
        let current = self
            .clock_selected_entry_id()
            .and_then(|selected| ids.iter().position(|id| *id == selected))
            .unwrap_or(0);
        let next =
            (current as isize + delta).clamp(0, ids.len().saturating_sub(1) as isize) as usize;
        self.clock_app().update(Event::Select(ids[next]));
        self.pages.common.focused_component = ShellComponent::ClockEntryList;
        self.sync_clock_window_at(now);
    }

    pub(in crate::session) fn select_clock_entry_edge(&mut self, last: bool) {
        let now = Instant::now();
        self.update_clock_entries(now);
        let ids = self.ordered_clock_entry_ids_at(now);
        if let Some(&id) = if last { ids.last() } else { ids.first() } {
            self.clock_app().update(Event::Select(id));
            self.pages.common.focused_component = ShellComponent::ClockEntryList;
        }
        self.sync_clock_window_at(now);
    }

    pub(in crate::session) fn select_clock_entry(&mut self, id: u64) {
        self.update_clock_entries(Instant::now());
        if self
            .clock_app()
            .page()
            .entries
            .iter()
            .any(|entry| entry.id == id)
        {
            self.clock_app().update(Event::Select(id));
            self.pages.common.focused_component = ShellComponent::ClockEntryList;
            self.sync_clock_window_at(Instant::now());
        }
    }

    pub(in crate::session) fn show_clock_manage_dialog(&mut self, id: u64) {
        self.update_clock_entries(Instant::now());
        let (title, message, toggle_label) = match self.clock_app().update(Event::Manage(id)).pop()
        {
            Some(Effect::Manage {
                title,
                message,
                toggle,
                ..
            }) => (title, message, toggle),
            Some(Effect::Invalid(error)) => {
                self.notify_toast(error);
                return;
            }
            _ => return,
        };
        let username = self
            .app
            .auth_session()
            .map(|session| session.username.as_str())
            .unwrap_or("unknown");
        self.notify_modal_with_options(
            ShellNotification::modal(
                title,
                message,
                ui::NotificationTone::Info,
                vec![
                    ShellNotificationAction::new(
                        "delete",
                        i18n::LocalizedText::from(i18n::msg!("shell-delete")),
                    )
                    .with_shortcut(InputKey::Char('x'))
                    .with_follow_up(ShellCommand::ClockDeleteEntry(id)),
                    ShellNotificationAction::new("toggle-strong", toggle_label)
                        .with_shortcut(InputKey::Char('t'))
                        .with_follow_up(ShellCommand::ClockToggleStrong(id)),
                    ShellNotificationAction::new(
                        "cancel",
                        i18n::LocalizedText::from(i18n::msg!("shell-cancel")),
                    )
                    .with_shortcut(InputKey::Escape)
                    .cancel(),
                ],
            )
            .with_key(format!(
                "{CLOCK_MANAGE_NOTIFICATION_KEY_PREFIX}.{username}.{id}"
            ))
            .with_cancel_default()
            .with_component(ShellComponent::NotificationDialog),
        );
    }

    pub(in crate::session) fn delete_clock_entry(&mut self, id: u64) {
        self.submit_clock_change(Mutation::Delete(id));
    }

    pub(in crate::session) fn toggle_clock_entry_strong(&mut self, id: u64) {
        self.submit_clock_change(Mutation::ToggleStrong(id));
    }

    pub(in crate::session) fn snooze_clock_alarm(&mut self, id: u64) {
        let snapshot = self.app.snapshot().clock;
        let now = Instant::now();
        let Some(previous) = self.clock_scheduler.clone() else {
            return;
        };
        let mut app = new_clock();
        app.update(Event::Snapshot {
            entries: self.clock_entries(now),
            writable: !self.is_strict_guest(),
        });
        let (duration, message) = match app.update(Event::Snooze(id)).pop() {
            Some(Effect::Snooze { duration, message }) => (duration, message),
            Some(Effect::Invalid(error)) => return self.notify_toast(error),
            _ => return,
        };
        let scheduler = self.clock_scheduler.as_mut().unwrap();
        if let Err(error) = scheduler.snooze(id, duration, now) {
            return self.notify_toast(clock_scheduler_error_message(&error));
        }
        self.commit_clock_mutation(previous, &snapshot, now, move |state, result| {
            if result.is_ok() {
                state.notify_toast(message);
            } else {
                let _ = state.show_clock_reminders(app.update(Event::SnoozeFailed(id)));
            }
            state.refresh_hit_map();
        });
    }
}

fn clock_scheduler_error_message(error: &ClockSchedulerError) -> i18n::LocalizedText {
    match error {
        ClockSchedulerError::IdSpaceExhausted => i18n::msg!("app-clock-input-exhausted").into(),
        ClockSchedulerError::EntryNotFound => i18n::msg!("app-clock-entry-no-longer-exists").into(),
    }
}
