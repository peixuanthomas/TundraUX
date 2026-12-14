use super::*;

fn session() -> ShellSession {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (108, 20),
        ShellHomeMode::User,
    );
    while state.notification_dismiss_active_modal_without_response() {}
    state.set_navigation_path(vec![ShellScreen::Home]);
    state.refresh_hit_map();
    state
}

fn click_status(state: &mut ShellSession) {
    let area = state.frame_layout.unwrap().status_message.unwrap();
    let point = (area.x + 1, area.y);
    assert_eq!(
        state.hit_map().target_at(point),
        Some(ShellComponent::StatusBar)
    );
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(
        !state.status_details_visible(),
        "press must wait for release"
    );
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
}

#[test]
fn status_details_follow_alerts_toasts_and_the_underlying_status() {
    for alert in [false, true] {
        let mut state = session();
        state.notify_status("Base status");
        state.notify_toast("Saved 中文\nsecond line 👩‍💻".repeat(40));
        if alert {
            state.notify_alert_with_tone(
                "Failure details\n原文".repeat(40),
                ui::NotificationTone::Error,
            );
        }
        let expected = state.to_shell_chrome_view_model().status.full_message();
        click_status(&mut state);
        assert!(state.status_details_visible());
        assert_eq!(
            state.to_notification_view_model().unwrap().message,
            expected
        );
        state.notify_toast("A later toast");
        state.notify_status("A later status");
        if alert {
            assert_eq!(
                state.to_notification_view_model().unwrap().message,
                expected
            );
        }
        state.clear_notification_alert();
        assert_eq!(
            state.to_notification_view_model().unwrap().message,
            "A later toast"
        );
        state.notification_expire(state.app.notification_center().poll_deadline().unwrap());
        assert_eq!(
            state.to_notification_view_model().unwrap().message,
            "A later status"
        );
        state.apply_input(InputEvent::key(InputKey::Escape));
        assert!(!state.notification_has_active_modal());
        assert_eq!(state.pages.common.focused_component, ShellComponent::Home);
    }
}

#[test]
fn status_details_scroll_wrapped_unicode_and_close_from_the_shared_button() {
    let mut state = session();
    let text = "中文状态👩‍💻 ".repeat(500);
    state.notify_status(text.clone());
    click_status(&mut state);
    let model = state.to_notification_view_model().unwrap();
    assert_eq!(model.message, text);
    let ui::NotificationLayout::Panel(layout) =
        ui::notification_layout(state.shell_modal_area(), &model)
    else {
        panic!("status details should fit");
    };
    assert!(layout.scrollbar.is_some());
    assert!(
        (layout.line_count() - usize::from(layout.body.height)) > usize::from(layout.body.height)
    );
    state.apply_input(InputEvent::key(InputKey::Down));
    assert_eq!(state.to_notification_view_model().unwrap().scroll_offset, 1);
    state.apply_input(InputEvent::key(InputKey::PageDown));
    assert_eq!(
        state.to_notification_view_model().unwrap().scroll_offset,
        1 + usize::from(layout.body.height)
    );
    state.apply_input(InputEvent::key(InputKey::End));
    assert_eq!(
        state.to_notification_view_model().unwrap().scroll_offset,
        (layout.line_count() - usize::from(layout.body.height))
    );
    state.apply_input(InputEvent::key(InputKey::Home));
    assert_eq!(state.to_notification_view_model().unwrap().scroll_offset, 0);
    state.apply_input(InputEvent::mouse_scroll(
        ScrollDirection::Down,
        (layout.body.x, layout.body.y),
    ));
    assert_eq!(state.to_notification_view_model().unwrap().scroll_offset, 1);
    let close = layout
        .action_area(ui::NotificationPanelAction::Close)
        .unwrap();
    let point = (close.x, close.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.status_details_visible());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(!state.notification_has_active_modal());
}

#[test]
fn status_click_cancels_after_drag_focus_loss_and_resize() {
    for cancellation in [
        InputEvent::mouse_drag(PointerButton::Left, (0, 0)),
        InputEvent::FocusLost,
        InputEvent::Resize {
            width: 80,
            height: 24,
        },
    ] {
        let mut state = session();
        let area = state.frame_layout.unwrap().status_message.unwrap();
        let point = (area.x + 1, area.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(cancellation);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(!state.notification_has_active_modal());
    }
}

#[test]
fn status_details_do_not_bypass_existing_or_new_critical_modals() {
    let mut state = session();
    state.notify_critical_modal("Critical", "Review this first", vec![]);
    let critical = state.notification_active_modal_id();
    state.open_status_details();
    assert_eq!(state.notification_active_modal_id(), critical);
    assert!(!state.status_details_visible());
    while state.notification_dismiss_active_modal_without_response() {}
    state.finish_modal_focus_transition();
    state.open_status_details();
    let details = state.notification_active_modal_id();
    state.notify_critical_modal("Critical", "Interrupt reading", vec![]);
    assert_ne!(state.notification_active_modal_id(), details);
    assert_eq!(
        state.to_notification_view_model().unwrap().tone,
        ui::NotificationTone::Critical
    );
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::CommandLine]);
    state.refresh_hit_map();
    assert!(matches!(
        state.route_key_input(&KeyInput::new(InputKey::Enter)).1,
        ShellCommand::NotificationActivateSelected
    ));
}

#[test]
fn status_details_capture_command_line_keys_paste_and_the_back_button() {
    let mut state = session();
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::CommandLine]);
    state.refresh_hit_map();
    state.notify_status("Child command output status");
    click_status(&mut state);
    assert!(state.status_details_visible());
    assert!(matches!(
        state.route_key_input(&KeyInput::new(InputKey::Char('x'))).1,
        ShellCommand::CaptureOverlayInput
    ));
    let routed = state.route_input_at(InputEvent::paste("dangerous child input"), Instant::now());
    assert_eq!(routed.command, ShellCommand::CaptureOverlayInput);
    let back = state.frame_layout.unwrap().back_button.unwrap();
    assert_eq!(
        state.route_input_at(
            InputEvent::mouse_down(PointerButton::Left, (back.x, back.y)),
            Instant::now()
        ),
        state.route_input_at(InputEvent::key(InputKey::Escape), Instant::now())
    );
    state.apply_input(InputEvent::key(InputKey::Escape));
    assert!(!state.notification_has_active_modal());
    assert_eq!(state.active_screen(), ShellScreen::CommandLine);
}

#[test]
fn mini_player_seeks_on_release_and_drops_stale_gestures() {
    use ui::NotificationPanelAction as Action;
    use workspace_protocol::{MusicCommand, MusicPlayback, SessionId};

    let mut state = session();
    let window = SessionId(7);
    let mut playback = MusicPlayback {
        track: 0,
        title: "月光".into(),
        paused: true,
        position: Duration::from_secs(12),
        duration: Some(Duration::from_secs(180)),
    };
    state
        .notification_history
        .update_music(window, Some(playback.clone()));
    click_status(&mut state);
    let model = state.to_notification_view_model().unwrap();
    let ui::NotificationLayout::Panel(layout) =
        ui::notification_layout(state.shell_modal_area(), &model)
    else {
        panic!()
    };
    let track = layout.action_area(Action::MusicSeek).unwrap();
    let start = (track.x, track.y);
    let end = (track.right() - 1, track.y);
    state.apply_input(InputEvent::key(InputKey::Tab));
    assert_eq!(state.notification_history.focus, Some(Action::MusicSeek));
    state.apply_input(InputEvent::key(InputKey::Right));
    let seek = |seconds| WindowRequest::ControlMusic {
        window,
        command: MusicCommand::Seek(Duration::from_secs(seconds)),
    };
    assert_eq!(state.window_launches.pop_front(), Some(seek(17)));
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, start));
    state.apply_input(InputEvent::mouse_drag(PointerButton::Left, end));
    assert!(state.window_launches.is_empty());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, end));
    assert_eq!(state.window_launches.pop_front(), Some(seek(180)));

    for cancel in [
        InputEvent::FocusLost,
        InputEvent::mouse_drag(PointerButton::Left, (0, 0)),
    ] {
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, start));
        state.apply_input(cancel);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, end));
        assert!(state.window_launches.is_empty());
    }
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, start));
    playback.track += 1;
    state
        .notification_history
        .update_music(window, Some(playback.clone()));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, end));
    assert!(state.window_launches.is_empty());
    playback.duration = None;
    state
        .notification_history
        .update_music(window, Some(playback));
    assert_eq!(state.notification_history.focus, None);
    state.apply_input(InputEvent::key(InputKey::Tab));
    assert_eq!(
        state.notification_history.focus,
        Some(Action::MusicPrevious)
    );
    state.notification_history.update_music(window, None);
    assert_eq!(state.notification_history.focus, None);
    assert!(state.notification_history.panel(false).music.is_none());
    assert!(state.status_details_visible());
}

#[test]
fn notification_panel_keeps_reports_after_recovery_and_clears_the_clicked_occurrence() {
    use ui::NotificationPanelAction as Action;
    let mut state = session();
    state.notify_alert_with_tone("Original", ui::NotificationTone::Warning);
    let first = state.notification_history.panel(false).cards[0].id;
    state.clear_notification_alert();
    click_status(&mut state);
    state.apply_input(InputEvent::key(InputKey::Tab));
    assert_eq!(
        state.notification_history.focus,
        Some(Action::Dismiss(first))
    );
    let model = state.to_notification_view_model().unwrap();
    let ui::NotificationLayout::Panel(layout) =
        ui::notification_layout(state.shell_modal_area(), &model)
    else {
        panic!()
    };
    let x = layout.action_area(Action::Dismiss(first)).unwrap();
    let point = (x.x + 1, x.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    state.notify_alert_with_tone("New report", ui::NotificationTone::Warning);
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(state.notification_history.panel(false).cards.len(), 2);
    state.activate_panel_action(Action::Dismiss(first));
    assert_eq!(
        state.app.notification_center().alert(),
        Some(&"New report".into())
    );
    let new = state.notification_history.panel(false).cards[0].id;
    state.apply_input(InputEvent::key(InputKey::Tab));
    assert_eq!(state.notification_history.focus, Some(Action::Dismiss(new)));
    state.apply_input(InputEvent::key(InputKey::Enter));
    assert!(state.notification_history.panel(false).cards.is_empty());
    assert!(state.app.notification_center().alert().is_none());
    state.notify_alert_with_tone("New report", ui::NotificationTone::Warning);
    assert_ne!(state.notification_history.panel(false).cards[0].id, new);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, (1, 5)));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, (1, 5)));
    assert!(!state.status_details_visible());
    assert_eq!(state.focused_component(), ShellComponent::Home);
}
