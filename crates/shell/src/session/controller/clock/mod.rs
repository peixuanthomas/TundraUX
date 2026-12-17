mod input;
pub(in crate::session) mod sync;
use crate::session::*;
use crate::session_services::SessionServicesClient;
use tundra_sdk::clock::{ClockTemplate, Effect, Entry, Event, Kind, Mutation};
use tundra_sdk::{App, Instance, Launch};

fn new_clock() -> Instance<ClockTemplate> {
    let mut app = crate::process_host::registry::clock();
    app.start(Launch::default());
    app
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
        self.notify_status(i18n::msg!("app-clock-name"));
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
        self.clock_pending_due_summary = None;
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
                self.report_clock_storage_error(error.to_string());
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
            self.remember_clock_due_summary(summary);
        }

        if let Err(error) = self.persist_clock_scheduler_at(&snapshot, now) {
            self.clock_persist_pending = true;
            self.report_clock_storage_error(error);
        } else {
            self.clock_pending_due_summary = None;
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
        let ordinary_due = self.clock_pending_due_summary.clone();
        self.report_clock_storage_error_with_due(message, ordinary_due.as_ref());
    }

    pub(in crate::session) fn remember_clock_due_summary(
        &mut self,
        summary: impl Into<i18n::LocalizedText>,
    ) {
        let summary = summary.into();
        self.clock_pending_due_summary = Some(match self.clock_pending_due_summary.take() {
            None => summary,
            Some(previous) if previous == summary => previous,
            Some(_) => i18n::LocalizedText::from(i18n::msg!("shell-multiple-reminders-are-due")),
        });
    }

    pub(in crate::session) fn report_clock_storage_error_with_due(
        &mut self,
        message: impl Into<i18n::LocalizedText>,
        ordinary_due: Option<&i18n::LocalizedText>,
    ) {
        let storage_error = i18n::LocalizedText::from(i18n::msg!(
            "shell-clock-data-could-not-be-saved-arg1",
            arg1 = i18n::LocalizedText::from(message.into())
        ));
        let message = ordinary_due
            .map(|due| {
                i18n::LocalizedText::from(i18n::msg!(
                    "shell-due-storage-error",
                    due = due.clone(),
                    storage_error = storage_error.clone()
                ))
            })
            .unwrap_or(storage_error);
        self.notify_alert_with_key(
            CLOCK_STORAGE_ALERT_KEY,
            message,
            ui::NotificationTone::Error,
        );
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
                    state.clock_pending_due_summary = None;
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
        if let Some(services) = SessionServicesClient::current() {
            return self.advance_workspace_clock(services, snapshot, now) || changed;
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
            self.remember_clock_due_summary(summary);
        }
        let changed = changed || has_due || self.clock_persist_pending;
        if has_due || self.clock_persist_pending {
            match self.persist_clock_scheduler_at(snapshot, now) {
                Ok(()) => {
                    self.clock_persist_pending = false;
                    self.clock_pending_due_summary = None;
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
        let mut ordinary = None;
        for effect in new_clock().update(Event::Due(entries)) {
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
                                .with_follow_up(ShellCommand::ClockSnoozeFiveMinutes(id)),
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
        self.pages.clock.clock_create_state = Some(ClockCreateState::default());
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
        let Some(model) = self.to_clock_view_model().create_dialog else {
            return;
        };
        let mut form = model.dialog();
        let previous = form.selected;
        let result = match event {
            InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, self.touch_main()),
            event => form.handle_event(event, self.touch_main()),
        };
        if form.selected != previous {
            if form.selected < 3 {
                self.select_clock_create_field(form.selected);
            } else {
                self.set_clock_create_focus(
                    [
                        ui::ClockCreateDialogFocus::CreateAlarm,
                        ui::ClockCreateDialogFocus::CreateCountdown,
                        ui::ClockCreateDialogFocus::Cancel,
                    ][form.selected - 3],
                );
            }
        }
        if let Some(state) = &mut self.pages.clock.clock_create_state {
            state.interaction = form.interaction_state();
            for (index, field) in form.fields.iter().enumerate() {
                state.values[index] = field.value.parse().unwrap();
            }
        }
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

    pub(in crate::session) fn move_clock_create_focus(&mut self, direction: i8) {
        let Some(state) = self.pages.clock.clock_create_state.as_mut() else {
            return;
        };
        let current = match state.focus {
            ui::ClockCreateDialogFocus::Input => state.active_field,
            ui::ClockCreateDialogFocus::CreateAlarm => 3,
            ui::ClockCreateDialogFocus::CreateCountdown => 4,
            ui::ClockCreateDialogFocus::Cancel => 5,
        };
        let next = (current as isize + direction as isize).rem_euclid(6) as usize;
        match next {
            0..=2 => self.select_clock_create_field(next),
            3 => self.set_clock_create_focus(ui::ClockCreateDialogFocus::CreateAlarm),
            4 => self.set_clock_create_focus(ui::ClockCreateDialogFocus::CreateCountdown),
            _ => self.set_clock_create_focus(ui::ClockCreateDialogFocus::Cancel),
        }
    }

    pub(in crate::session) fn set_clock_create_focus(&mut self, focus: ui::ClockCreateDialogFocus) {
        let Some(state) = self.pages.clock.clock_create_state.as_mut() else {
            return;
        };
        state.focus = focus;
        state.pending_digit = false;
        state.cursor = 2;
        self.pages.common.focused_component = match focus {
            ui::ClockCreateDialogFocus::Input => ShellComponent::ClockCreateInput,
            ui::ClockCreateDialogFocus::CreateAlarm => ShellComponent::ClockCreateAlarmButton,
            ui::ClockCreateDialogFocus::CreateCountdown => {
                ShellComponent::ClockCreateCountdownButton
            }
            ui::ClockCreateDialogFocus::Cancel => ShellComponent::ClockCreateCancelButton,
        };
    }

    pub(in crate::session) fn select_clock_create_field(&mut self, field: usize) {
        if field >= 3 {
            return;
        }
        self.set_clock_create_focus(ui::ClockCreateDialogFocus::Input);
        if let Some(state) = self.pages.clock.clock_create_state.as_mut() {
            state.active_field = field;
        }
    }

    pub(in crate::session) fn adjust_clock_create_field(&mut self, field: usize, delta: i8) {
        if field >= 3 {
            return;
        }
        self.select_clock_create_field(field);
        let limit = i16::from(self.clock_app().page().field_limits[field]) + 1;
        if let Some(state) = self.pages.clock.clock_create_state.as_mut() {
            state.values[field] =
                (i16::from(state.values[field]) + i16::from(delta)).rem_euclid(limit) as u8;
            state.error = None;
        }
    }

    pub(in crate::session) fn append_clock_create_char(&mut self, character: char) {
        let limits = self.clock_app().page().field_limits;
        let Some(state) = self.pages.clock.clock_create_state.as_mut() else {
            return;
        };
        if state.focus != ui::ClockCreateDialogFocus::Input || !character.is_ascii_digit() {
            return;
        }
        let field = state.active_field;
        let digit = character as u8 - b'0';
        let limit = limits[field];
        let value = if state.cursor < 2 {
            if state.cursor == 0 {
                digit * 10 + state.values[field] % 10
            } else {
                state.values[field] / 10 * 10 + digit
            }
        } else if state.pending_digit {
            state.values[field] * 10 + digit
        } else {
            digit
        };
        if value > limit {
            return;
        }
        state.values[field] = value;
        state.error = None;
        if state.cursor < 2 {
            state.cursor += 1;
            state.pending_digit = false;
            return;
        }
        if state.pending_digit {
            state.pending_digit = false;
        } else {
            state.pending_digit = true;
        }
    }

    pub(in crate::session) fn clock_create_backspace(&mut self) {
        let Some(state) = self.pages.clock.clock_create_state.as_mut() else {
            return;
        };
        if state.focus == ui::ClockCreateDialogFocus::Input {
            if state.cursor == 0 {
                return;
            }
            state.cursor -= 1;
            if state.cursor == 0 {
                state.values[state.active_field] %= 10;
            } else {
                state.values[state.active_field] = state.values[state.active_field] / 10 * 10;
            }
            state.pending_digit = false;
            state.error = None;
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
        self.submit_clock_change(Mutation::Create(entry_kind(kind), dialog.values));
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
                let input = crate::clock_scheduler::ClockTimeInput {
                    hour,
                    minute,
                    second,
                };
                match kind {
                    Kind::Alarm => clock.add_daily_alarm(input, &snapshot),
                    Kind::Countdown => clock.add_countdown(input, &snapshot, now),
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
        let retry_event = previous
            .entries(now)
            .into_iter()
            .find(|entry| {
                entry.id == id && entry.kind == ScheduledClockEntryKind::DailyAlarm && entry.strong
            })
            .map(|entry| DueEvent {
                id: entry.id,
                kind: entry.kind,
                strong: true,
                display_time: entry.display_time,
            });
        let result = self
            .clock_scheduler
            .as_mut()
            .ok_or(ClockSchedulerError::EntryNotFound)
            .and_then(|scheduler| scheduler.snooze_five_minutes(id, &snapshot, now));
        match result {
            Ok(()) => {
                self.commit_clock_mutation(previous, &snapshot, now, move |state, result| {
                    if result.is_ok() {
                        state.notify_toast(i18n::LocalizedText::from(i18n::msg!(
                            "shell-alarm-snoozed-for-5-minutes"
                        )));
                        state.refresh_hit_map();
                    } else if let Some(event) = retry_event {
                        let _ = state.handle_clock_due_events(vec![event]);
                        state.refresh_hit_map();
                    }
                });
            }
            Err(error) => self.notify_toast(clock_scheduler_error_message(&error)),
        }
    }
}

fn clock_scheduler_error_message(error: &ClockSchedulerError) -> i18n::LocalizedText {
    use crate::clock_scheduler::ClockInputError;
    match error {
        ClockSchedulerError::InvalidInput(ClockInputError::InvalidFormat) => {
            i18n::msg!("shell-clock-input-format").into()
        }
        ClockSchedulerError::InvalidInput(ClockInputError::HourOutOfRange) => {
            i18n::msg!("app-clock-input-hour").into()
        }
        ClockSchedulerError::InvalidInput(ClockInputError::MinuteOutOfRange) => {
            i18n::msg!("app-clock-input-minute").into()
        }
        ClockSchedulerError::InvalidInput(ClockInputError::SecondOutOfRange) => {
            i18n::msg!("app-clock-input-second").into()
        }
        ClockSchedulerError::InvalidInput(ClockInputError::ZeroCountdown) => {
            i18n::msg!("app-clock-input-zero").into()
        }
        ClockSchedulerError::IdSpaceExhausted => i18n::msg!("shell-clock-input-exhausted").into(),
        ClockSchedulerError::EntryNotFound => i18n::msg!("shell-clock-input-missing").into(),
        ClockSchedulerError::SnoozeRequiresStrongAlarm => {
            i18n::msg!("shell-clock-input-snooze").into()
        }
    }
}
