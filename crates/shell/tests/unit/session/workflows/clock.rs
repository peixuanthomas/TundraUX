use super::*;

#[test]
fn only_the_clock_component_can_change_the_shared_scheduler() {
    use crate::session::window_launch::{WindowApplication, WindowOwner};
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 36),
        ShellHomeMode::User,
    );
    set_test_auth_role(&mut state, UserRole::User);
    state.window_owner = WindowOwner::View(WindowApplication::Clock);
    state.clock_scheduler = Some(ClockScheduler::default());
    state.open_clock();
    state.open_clock_create_dialog();
    assert!(state.pages.clock.clock_create_state.is_some());
    state.window_owner = WindowOwner::View(WindowApplication::Editor);
    state.create_clock_entry(ScheduledClockEntryKind::DailyAlarm);
    assert!(
        state
            .clock_scheduler
            .as_ref()
            .unwrap()
            .entries(Instant::now())
            .is_empty()
    );
    state.close_clock_create_dialog();
    state.open_clock_create_dialog();
    assert!(state.pages.clock.clock_create_state.is_none());
}

#[test]
fn clock_window_leaves_due_reminders_for_the_desktop() {
    use crate::session::window_launch::{WindowApplication, WindowOwner};
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 36),
        ShellHomeMode::User,
    );
    set_test_auth_role(&mut state, UserRole::User);
    while state.notification_dismiss_active_modal_without_response() {}
    let now = Instant::now();
    let snapshot = state.app.clock_snapshot();
    let mut scheduler = ClockScheduler::default();
    let timer = scheduler
        .add_countdown(Duration::from_secs(1), now)
        .unwrap();
    assert_eq!(scheduler.toggle_strong(timer), Some(true));
    state.clock_scheduler = Some(scheduler);
    state.window_owner = WindowOwner::View(WindowApplication::Clock);
    state.advance_clock_background_at(&snapshot, now + Duration::from_secs(2));
    assert!(state.to_notification_view_model().is_none());
    state.window_owner = WindowOwner::Shell;
    state.advance_clock_background_at(&snapshot, now + Duration::from_secs(2));
    assert!(state.to_notification_view_model().is_some());
}

#[test]
fn clock_management_enter_cancels_without_deleting_or_changing_entries() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let now = Instant::now();
    let mut clock = ClockScheduler::default();
    let alarm = clock
        .add_daily_alarm(
            chrono::NaiveTime::from_hms_opt(7, 30, 0).unwrap(),
            &state.app.snapshot().clock,
        )
        .unwrap();
    let countdown = clock.add_countdown(Duration::from_secs(60), now).unwrap();
    state.clock_scheduler = Some(clock);
    let before = state.clock_scheduler.as_ref().unwrap().entries(now);
    for id in [alarm, countdown] {
        state.show_clock_manage_dialog(id);
        let modal = state.to_notification_view_model().unwrap();
        assert_eq!(
            modal
                .actions
                .iter()
                .find(|action| action.selected)
                .unwrap()
                .id,
            "cancel"
        );
        state.apply_input(InputEvent::key(InputKey::Enter));
        assert!(state.to_notification_view_model().is_none());
        assert_eq!(state.clock_scheduler.as_ref().unwrap().entries(now), before);
        state.apply_input(InputEvent::key(InputKey::Down));
    }
}

#[test]
fn strong_clock_due_events_keep_reminder_semantics_and_dismiss_actions() {
    for (kind, title) in [
        (ScheduledClockEntryKind::DailyAlarm, "Alarm reminder"),
        (ScheduledClockEntryKind::Countdown, "Countdown reminder"),
    ] {
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (116, 41));
        set_test_auth_role(&mut state, UserRole::User);
        while state.notification_dismiss_active_modal_without_response() {}
        let ordinary = state.handle_clock_due_events(vec![DueEvent {
            id: 1,
            kind,
            strong: true,
            display_time: "07:34:56".into(),
        }]);
        assert!(ordinary.is_none());
        let model = state.to_notification_view_model().unwrap();
        assert_eq!(model.tone, ui::NotificationTone::Info);
        assert_eq!(model.title, title);
        assert!(model.actions.iter().any(|action| action.id == "dismiss"));
        state.apply_input(InputEvent::from_key_label("Esc"));
        assert!(state.to_notification_view_model().is_none());
    }
}

#[test]
fn clock_storage_retry_keeps_the_due_summary_visible() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (80, 24));
    state.update_clock_reminders(tundra_sdk::clock::Event::RememberReminder(
        "Countdown finished".into(),
    ));

    state.report_clock_storage_error("first failure");
    state.report_clock_storage_error("retry failure");

    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .error
            .as_deref()
            .is_some_and(|message| {
                message.contains("Countdown finished") && message.contains("retry failure")
            })
    );
}

#[test]
fn clock_cancel_is_reachable_by_keyboard_and_accepts_enter_space_or_escape() {
    for key in ["Enter", " ", "Esc"] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        state.set_navigation_path(vec![ShellScreen::Clock]);
        state.pages.clock.clock_create_state = Some(ClockCreateState::default());
        state.refresh_hit_map();
        state.apply_input(InputEvent::from_key_label("Shift+Tab"));
        assert_eq!(
            state.pages.common.focused_component,
            ShellComponent::ClockCreateCancelButton
        );
        state.apply_input(InputEvent::from_key_label(key));
        assert!(state.pages.clock.clock_create_state.is_none(), "{key}");
    }
}

#[test]
fn clock_shortcuts_only_submit_the_active_form_once() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (100, 30),
        ShellHomeMode::User,
    );
    state.set_navigation_path(vec![ShellScreen::Clock]);
    state.pages.clock.clock_create_state = Some(ClockCreateState::default());
    for (label, expected) in [
        ("F3", ShellCommand::ClockCreateAlarm),
        ("F4", ShellCommand::ClockCreateCountdown),
    ] {
        let mut key = KeyInput::from_label(label);
        assert_eq!(state.route_clock_key(&key).1, expected);
        key.phase = InputPhase::Repeat;
        assert_eq!(state.route_clock_key(&key).1, ShellCommand::RecordInput);
        key.phase = InputPhase::Release;
        assert_eq!(state.route_clock_key(&key).1, ShellCommand::Noop);
    }
}

#[test]
fn clock_create_keyboard_edits_three_fields_and_cycles_actions() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (100, 30),
        ShellHomeMode::User,
    );
    state.set_navigation_path(vec![ShellScreen::Clock]);
    state.pages.clock.clock_create_state = Some(ClockCreateState::default());
    state.refresh_hit_map();
    for key in ["2", "3", "Down", "5", "9", "Down", "5", "9"] {
        state.apply_input(InputEvent::from_key_label(key));
    }
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values,
        [23, 59, 59]
    );
    state.apply_input(InputEvent::from_key_label("Up"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values,
        [23, 59, 59]
    );
    state.apply_input(InputEvent::from_key_label("Down"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values,
        [23, 59, 59]
    );
    state.apply_input(InputEvent::from_key_label("Left"));
    state.apply_input(InputEvent::from_key_label("Backspace"));
    state.apply_input(InputEvent::from_key_label("4"));
    state.apply_input(InputEvent::from_key_label("Tab"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values,
        [23, 59, 49]
    );
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::ClockCreateAlarmButton
    );
    state.apply_input(InputEvent::from_key_label("Tab"));
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::ClockCreateCountdownButton
    );
    state.apply_input(InputEvent::from_key_label("Tab"));
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::ClockCreateCancelButton
    );
    state.apply_input(InputEvent::from_key_label("Tab"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .active_field,
        0
    );
    state.apply_input(InputEvent::from_key_label("2"));
    state.apply_input(InputEvent::from_key_label("9"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values[0],
        2
    );
    state.apply_input(InputEvent::from_key_label("3"));
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values[0],
        23
    );
    state.apply_input(InputEvent::from_key_label("Esc"));
    assert!(state.pages.clock.clock_create_state.is_none());
}

#[test]
fn clock_keyboard_adjustments_wrap_like_the_arrow_buttons() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (100, 30),
        ShellHomeMode::User,
    );
    state.set_navigation_path(vec![ShellScreen::Clock]);
    state.pages.clock.clock_create_state = Some(ClockCreateState::default());
    state.refresh_hit_map();
    for (field, limit) in [23, 59, 59].into_iter().enumerate() {
        for (key, expected) in [('-', limit), ('+', 0), ('-', limit), ('=', 0)] {
            state.apply_input(InputEvent::key(InputKey::Char(key)));
            let create = state.pages.clock.clock_create_state.as_ref().unwrap();
            assert_eq!(create.active_field, field);
            assert_eq!(create.input.values[field], expected);
        }
        state.apply_input(InputEvent::key(InputKey::Tab));
    }
}

#[test]
fn clock_create_arrows_are_clickable_once_and_fields_accept_replacement_digits() {
    for size in [(100, 30), (50, 12)] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            size,
            ShellHomeMode::User,
        );
        state.set_navigation_path(vec![ShellScreen::Clock]);
        state.pages.clock.clock_create_state = Some(ClockCreateState::default());
        state.refresh_hit_map();
        let ui::ShellLayout::Full { main, .. } =
            state.shell_layout_for(Rect::new(0, 0, size.0, size.1))
        else {
            panic!("full layout");
        };
        let layout = ui::clock_page_layout(main, &state.to_clock_view_model())
            .create_dialog
            .unwrap();
        for field in 0..3 {
            for (area, expected) in [
                (layout.decrements[field], if field == 0 { 23 } else { 59 }),
                (layout.increments[field], 0),
            ] {
                assert_eq!(area.height, 1);
                let point = (area.x + area.width / 2, area.y);
                state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
                state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
                let create = state.pages.clock.clock_create_state.as_ref().unwrap();
                assert_eq!(create.input.values[field], expected);
                assert_eq!(create.active_field, field);
            }
            let area = layout.values[field];
            let point = (area.x + area.width / 2, area.y);
            state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
            state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
            for digit in ['1', '2'] {
                state.apply_input(InputEvent::key(InputKey::Char(digit)));
            }
            assert_eq!(
                state
                    .pages
                    .clock
                    .clock_create_state
                    .as_ref()
                    .unwrap()
                    .input
                    .values[field],
                12
            );
        }
    }
}

#[test]
fn clock_paging_and_resize_keep_the_selected_alarm_in_view() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 36),
        ShellHomeMode::User,
    );
    let mut clock = ClockScheduler::default();
    let snapshot = state.app.snapshot().clock;
    for minute in 0..40 {
        clock
            .add_daily_alarm(
                chrono::NaiveTime::from_hms_opt(7, minute, 0).unwrap(),
                &snapshot,
            )
            .unwrap();
    }
    state.clock_scheduler = Some(clock);
    state.open_clock();
    state.pages.common.focused_component = ShellComponent::ClockEntryList;
    let now = Instant::now();
    let (model, layout) = state.clock_layout_at(now);
    state.apply_input(InputEvent::key(InputKey::Home));
    state.apply_input(InputEvent::key(InputKey::PageDown));
    let id = model.alarms[layout.entry_capacity].id;
    assert_eq!(state.clock_selected_entry_id(), Some(id));
    for (width, height) in [(108, 20), (180, 50), (120, 36)] {
        state.apply_input(InputEvent::Resize { width, height });
        assert_eq!(state.clock_selected_entry_id(), Some(id));
        let (_, layout) = state.clock_layout_at(now);
        assert!(layout.entry_rows.iter().any(|row| row.id == id));
    }
}

#[test]
fn compact_clock_keeps_visible_controls_and_keyboard_access() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (49, 11));
    state.set_navigation_path(vec![ShellScreen::Clock]);
    set_test_auth_role(&mut state, UserRole::User);

    assert_eq!(
        state.route_clock_key(&KeyInput::from_label("n")).1,
        ShellCommand::ClockOpenCreate
    );
    assert_eq!(state.focus_order(), vec![ShellComponent::ClockNewButton]);

    state.pages.clock.clock_create_state = Some(ClockCreateState::default());
    assert_eq!(
        state.route_clock_key(&KeyInput::from_label("Esc")).1,
        ShellCommand::ClockCreateFormInput(InputEvent::from_key_label("Esc"))
    );
}

#[test]
fn cached_time_sync_replays_into_recreated_shell_state() {
    let received_at = Instant::now();
    let consumed_at = received_at + Duration::from_secs(3);
    let replayed_at = received_at + Duration::from_secs(5);
    let utc = Utc::now();
    let mut cached = None;
    let mut original_state = ShellSession::new(ShellLaunchConfig::default(), (80, 24));

    apply_timed_time_sync_result_at(
        &mut original_state,
        &mut cached,
        TimedTimeSyncResult {
            result: Ok(utc),
            received_at,
        },
        consumed_at,
    );

    assert_eq!(
        original_state.last_time_sync_utc,
        Some(utc + Duration::from_secs(3))
    );

    let mut recreated_state = ShellSession::new(ShellLaunchConfig::default(), (80, 24));
    cached
        .as_ref()
        .expect("successful sync should be cached")
        .apply_to_state_at(&mut recreated_state, replayed_at);

    assert!(recreated_state.time_sync_attempted);
    assert_eq!(
        recreated_state.last_time_sync_utc,
        Some(utc + Duration::from_secs(5))
    );

    let mut failed_state = ShellSession::new(ShellLaunchConfig::default(), (80, 24));
    CachedTimeSyncResult::Failure.apply_to_state_at(&mut failed_state, replayed_at);
    assert!(failed_state.time_sync_attempted);
    assert!(!failed_state.time_sync_failure_dialog_visible());
    assert!(failed_state.status().contains("system clock"));
}

#[test]
fn clock_button_routes_before_explorer_popup_and_app_forms() {
    let mut explorer = explorer_routing_test_state();
    explorer.pages.common.active_popup = Some(ShellPopup {
        owner: Some(ShellComponent::Explorer),
        anchor: (10, 10),
    });
    explorer.pages.explorer.explorer_overlay_mode =
        Some(ExplorerOverlayMode::ContextMenu { anchor: (10, 10) });
    explorer.refresh_hit_map();
    let clock = hit_region_center(&explorer, ShellComponent::ClockButton);

    let routed = explorer.route_input_at(
        InputEvent::mouse_down(PointerButton::Left, clock),
        Instant::now(),
    );
    assert_eq!(
        routed.target,
        RoutedTarget::Component(ShellComponent::ClockButton)
    );
    assert_eq!(routed.command, ShellCommand::OpenClock);

    explorer.pages.common.active_popup = None;
    explorer.pages.explorer.explorer_overlay_mode = None;
    explorer.pages.explorer.explorer_input_mode = ExplorerInputMode::NewFolder;
    explorer.refresh_hit_map();
    let clock = hit_region_center(&explorer, ShellComponent::ClockButton);
    let routed = explorer.route_input_at(
        InputEvent::mouse_down(PointerButton::Left, clock),
        Instant::now(),
    );
    assert_eq!(routed.command, ShellCommand::OpenClock);
}

#[test]
fn clock_button_routes_outside_shell_modal_while_modal_region_stays_highest() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.notify_modal(
        "Confirm",
        "Keep the clock available",
        ui::NotificationTone::Info,
        vec![ShellNotificationAction::new("ok", "OK")],
    );
    let clock = hit_region_center(&state, ShellComponent::ClockButton);
    let dialog = hit_region_center(&state, ShellComponent::NotificationDialog);

    assert_eq!(
        state.hit_map.layer_at(clock),
        Some(ShellHitLayer::ShellChrome)
    );
    assert_eq!(
        state.hit_map.layer_at(dialog),
        Some(ShellHitLayer::ShellModal)
    );

    let routed = state.route_input_at(
        InputEvent::mouse_down(PointerButton::Left, clock),
        Instant::now(),
    );
    assert_eq!(routed.command, ShellCommand::OpenClock);
}

#[test]
fn closing_clock_keeps_the_session_scheduler_and_delivers_each_reminder_once() {
    for (kind, expected) in [
        (ScheduledClockEntryKind::DailyAlarm, "Alarm reminder"),
        (ScheduledClockEntryKind::Countdown, "Countdown reminder"),
    ] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        set_test_auth_role(&mut state, UserRole::User);
        while state.notification_dismiss_active_modal_without_response() {}
        let now = Instant::now();
        let mut snapshot = state.app.clock_snapshot();
        snapshot.timezone = Some(chrono_tz::UTC);
        snapshot.time = chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        snapshot.utc = snapshot.date.and_time(snapshot.time).and_utc();
        let mut scheduler = ClockScheduler::default();
        let id = match kind {
            ScheduledClockEntryKind::DailyAlarm => scheduler
                .add_daily_alarm(chrono::NaiveTime::from_hms_opt(8, 0, 1).unwrap(), &snapshot)
                .unwrap(),
            ScheduledClockEntryKind::Countdown => scheduler
                .add_countdown(Duration::from_secs(1), now)
                .unwrap(),
        };
        assert_eq!(scheduler.toggle_strong(id), Some(true));
        state.clock_scheduler = Some(scheduler);
        state.open_clock();
        assert_eq!(state.clock_selected_entry_id(), Some(id));
        state.close_clock();
        assert_ne!(state.active_screen(), ShellScreen::Clock);
        snapshot.time = chrono::NaiveTime::from_hms_opt(8, 0, 2).unwrap();
        snapshot.utc = snapshot.date.and_time(snapshot.time).and_utc();
        assert!(state.advance_clock_background_at(&snapshot, now + Duration::from_secs(2)));
        let modal = state.to_notification_view_model().unwrap();
        assert_eq!(modal.title, expected);
        assert_eq!(
            modal.actions.iter().any(|action| action.id == "snooze"),
            kind == ScheduledClockEntryKind::DailyAlarm
        );
        state.notification_dismiss_active_modal_without_response();
        state.advance_clock_background_at(&snapshot, now + Duration::from_secs(3));
        assert!(state.to_notification_view_model().is_none());
    }
}

#[test]
fn clock_service_updates_hidden_pages_without_changing_the_active_window() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    set_test_auth_role(&mut state, UserRole::User);
    let snapshot = state.app.clock_snapshot();
    let now = Instant::now();
    let mut scheduler = ClockScheduler::default();
    let alarm = scheduler
        .add_daily_alarm(
            chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            &snapshot,
        )
        .unwrap();
    let timer = scheduler
        .add_countdown(Duration::from_secs(120), now)
        .unwrap();
    state.clock_scheduler = Some(scheduler);
    state.open_clock();
    let first = state.active_page_id();
    state.select_clock_entry(timer);
    state.open_clock();
    let second = state.active_page_id();
    assert_ne!(first, second);
    assert_eq!(state.clock_selected_entry_id(), Some(alarm));
    assert_eq!(
        state.with_page_context(first, |page| page.clock_selected_entry_id()),
        Some(Some(timer))
    );
    assert!(state.clock_scheduler.as_mut().unwrap().delete(timer));
    state.sync_clock_selection_at(now);
    assert_eq!(state.active_page_id(), second);
    assert_eq!(
        state.with_page_context(first, |page| page.clock_selected_entry_id()),
        Some(Some(alarm))
    );
    assert_eq!(state.active_page_id(), second);
}

#[test]
fn background_time_samples_redraw_only_a_changed_header() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.window_owner = crate::session::window_launch::WindowOwner::Shell;
    state.reset_navigation(ShellScreen::Home);
    // The Linux system-clock policy ignores injected timestamps.
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetClockTimezone {
            timezone_id: Some("UTC".into()),
            synchronized_utc: None,
        },
        Instant::now(),
    );
    assert!(state.status_time_button_visible());
    let mut cached = None;
    let (tx, rx) = std::sync::mpsc::channel();
    let utc = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    for (seconds, expected) in [(0, true), (1, false), (62, true)] {
        tx.send(TimedTimeSyncResult {
            result: Ok(utc + Duration::from_secs(seconds)),
            received_at: Instant::now(),
        })
        .unwrap();
        assert_eq!(
            crate::session::runtime::drain_time_sync_results(&mut state, &rx, &mut cached),
            expected
        );
    }
}
