use chrono::{TimeZone, Timelike, Utc};

use super::*;

#[test]
fn dispatch_without_open_apps_is_a_safe_noop() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    let root = std::env::temp_dir().join(format!(
        "tundra-app-state-empty-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Documents")).expect("test documents directory");
    let app_paths = platform::build_windows_app_paths(
        root.join("Roaming"),
        root.join("Local"),
        root.join("Temp"),
    )
    .expect("test paths");
    let user_dirs = platform::UserDirs::new(
        root.join("Desktop"),
        root.join("Documents"),
        root.join("Downloads"),
        root.join("Pictures"),
        root.join("Videos"),
        root.join("Music"),
        root.join("Roaming"),
    )
    .expect("test user directories");
    let platform = platform::mock::MockPlatform::new(user_dirs, app_paths.clone());
    let storage = storage::StorageManager::open(app_paths)
        .expect("test storage")
        .manager;
    let mut state = SessionState::default();

    assert_eq!(
        state.dispatch_explorer_at(
            ExplorerCommand::Refresh,
            &platform,
            &storage,
            Instant::now()
        ),
        (SessionAction::Redraw, ExplorerEffect::None)
    );
    assert_eq!(
        state.dispatch_launcher_at(
            &LauncherController::new(Default::default(), |_| unreachable!()),
            LauncherCommand::Refresh,
            &platform,
            &storage,
            Instant::now()
        ),
        (SessionAction::Redraw, LauncherEffect::None)
    );
    let _ = platform::cleanup_temp_path(&root);
}

#[test]
fn editor_viewport_is_applied_when_an_editor_is_open_and_is_safe_otherwise() {
    let mut state = SessionState::default();
    let viewport = EditorViewport {
        top_line: 12,
        left_column: 4,
    };
    let now = Instant::now();

    assert_eq!(
        state.dispatch_at(SessionCommand::SetEditorViewport(viewport), now),
        SessionAction::Redraw
    );
    assert!(state.editor_state().is_none());

    state.dispatch_at(
        SessionCommand::SetEditorState(Some(EditorState::new())),
        now,
    );
    assert_eq!(
        state.dispatch_at(SessionCommand::SetEditorViewport(viewport), now),
        SessionAction::Redraw
    );
    assert_eq!(
        state.editor_state().map(|editor| editor.viewport),
        Some(viewport)
    );
}

#[test]
fn editor_commands_preserve_graphemes_and_queue_effects_in_order() {
    let mut state = SessionState::default();
    let now = Instant::now();

    assert_eq!(
        state.dispatch_at(
            SessionCommand::SetEditorState(Some(EditorState::new())),
            now
        ),
        SessionAction::Redraw
    );
    assert_eq!(
        state.dispatch_at(
            SessionCommand::Editor(EditorCommand::InsertText("A好e\u{301}🙂".to_string())),
            now,
        ),
        SessionAction::Redraw
    );
    assert_eq!(
        state
            .snapshot()
            .editor
            .map(EditorState::export_text)
            .as_deref(),
        Some("A好e\u{301}🙂")
    );

    let snapshot = state.prepare_editor_save().unwrap();
    assert!(state.editor_state().unwrap().is_dirty());
    assert_eq!(snapshot.to_bytes().unwrap(), "A好e\u{301}🙂".as_bytes());
    state.dispatch_at(SessionCommand::Editor(EditorCommand::FormatJson), now);
    assert!(matches!(
        state.take_editor_effects().as_slice(),
        [EditorEffect::Message(_)]
    ));
}

#[test]
fn replacing_or_clearing_editor_state_discards_pending_effects() {
    let mut state = SessionState::default();
    let now = Instant::now();
    state.dispatch_at(
        SessionCommand::SetEditorState(Some(EditorState::new())),
        now,
    );
    state.dispatch_at(SessionCommand::Editor(EditorCommand::FormatJson), now);

    state.dispatch_at(
        SessionCommand::SetEditorState(Some(EditorState::new())),
        now,
    );
    assert!(state.take_editor_effects().is_empty());
    assert!(state.snapshot().editor.is_some());

    state.dispatch_at(SessionCommand::Editor(EditorCommand::FormatJson), now);
    state.dispatch_at(SessionCommand::SetEditorState(None), now);
    assert!(state.take_editor_effects().is_empty());
    assert!(state.editor_state().is_none());
    assert!(state.snapshot().editor.is_none());
}

#[test]
fn commands_request_the_expected_runtime_actions() {
    let mut state = SessionState::default();
    let now = Instant::now();
    let synced_utc = Utc
        .with_ymd_and_hms(2026, 7, 22, 12, 0, 0)
        .single()
        .unwrap();

    assert_eq!(
        state.dispatch_at(SessionCommand::Tick, now),
        SessionAction::Redraw
    );
    assert_eq!(
        state.dispatch_at(SessionCommand::ApplyTimeSync(Ok(synced_utc)), now),
        SessionAction::Redraw
    );
    assert_eq!(
        state.dispatch_at(SessionCommand::RequestExit, now),
        SessionAction::Redraw
    );
    assert_eq!(
        state.dispatch_at(SessionCommand::ConfirmExit, now),
        SessionAction::Exit
    );
    assert_eq!(
        state.dispatch_at(SessionCommand::RequestPowerOff, now),
        SessionAction::PowerOff
    );
}

#[test]
fn cancelling_exit_hides_the_confirmation() {
    let mut state = SessionState::default();
    let now = Instant::now();

    state.dispatch_at(SessionCommand::RequestExit, now);
    assert!(state.snapshot().exit_confirmation_requested);

    assert_eq!(
        state.dispatch_at(SessionCommand::CancelExit, now),
        SessionAction::Redraw
    );
    assert!(!state.snapshot().exit_confirmation_requested);
}

#[test]
fn system_clock_ignores_saved_timezone_and_synchronized_anchors() {
    let mut state = SessionState::new(Some("Asia/Shanghai".into()));
    let old_utc = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
    state.dispatch_at(
        SessionCommand::SetClockTimezone {
            timezone_id: None,
            synchronized_utc: Some(old_utc),
        },
        Instant::now(),
    );
    assert_eq!(state.snapshot().clock_timezone_id, None);

    let mut config = state.storage_config().clone();
    config.timezone = "America/New_York".into();
    state.dispatch_at(
        SessionCommand::SetStorageConfig {
            config,
            synchronized_utc: Some(old_utc),
        },
        Instant::now(),
    );
    state.dispatch_at(SessionCommand::ApplyTimeSync(Ok(old_utc)), Instant::now());
    let before = Utc::now();
    let snapshot = state.snapshot();
    let after = Utc::now();
    assert_eq!(snapshot.clock_timezone_id, None);
    assert!(snapshot.clock.utc >= before && snapshot.clock.utc <= after);
    let local = snapshot.clock.utc.with_timezone(&chrono::Local);
    assert_eq!(snapshot.clock.date, local.date_naive());
    assert_eq!(snapshot.clock.time, local.time());
    assert!(snapshot.clock.warning.is_none());
}

#[test]
fn snapshot_keeps_timezone_identity_and_dst_projection_together() {
    let mut state = SessionState::new(Some("America/New_York".to_string()));
    let now = Instant::now();
    let dst_boundary_utc = Utc.with_ymd_and_hms(2026, 3, 8, 6, 30, 0).single().unwrap();

    state.dispatch_at(SessionCommand::ApplyTimeSync(Ok(dst_boundary_utc)), now);
    let snapshot = state.snapshot();
    let timezone = snapshot.clock.timezone.expect("known timezone is resolved");
    let projected = snapshot.clock.utc.with_timezone(&timezone);

    assert_eq!(snapshot.clock_timezone_id, Some("America/New_York"));
    assert_eq!(snapshot.clock.date, projected.date_naive());
    assert_eq!(snapshot.clock.time, projected.time());
    assert_eq!(snapshot.clock.time.hour(), 1);
    assert!(snapshot.clock.warning.is_none());
}

#[test]
fn resetting_timezone_handles_invalid_ids_and_installs_a_sync_anchor() {
    let mut state = SessionState::new(Some("Asia/Shanghai".to_string()));
    let now = Instant::now();
    let synchronized_utc = Utc
        .with_ymd_and_hms(2026, 7, 22, 12, 0, 0)
        .single()
        .unwrap();

    assert_eq!(
        state.dispatch_at(
            SessionCommand::SetClockTimezone {
                timezone_id: Some("Not/AZone".to_string()),
                synchronized_utc: None,
            },
            now,
        ),
        SessionAction::Redraw
    );
    let invalid_snapshot = state.snapshot();
    assert_eq!(invalid_snapshot.clock_timezone_id, Some("Not/AZone"));
    assert!(invalid_snapshot.clock.timezone.is_none());
    assert!(
        invalid_snapshot
            .clock
            .warning
            .as_deref()
            .is_some_and(|warning| warning.contains("Invalid timezone Not/AZone"))
    );

    assert_eq!(
        state.dispatch_at(
            SessionCommand::SetClockTimezone {
                timezone_id: Some("UTC".to_string()),
                synchronized_utc: Some(synchronized_utc),
            },
            now,
        ),
        SessionAction::Redraw
    );
    let utc_snapshot = state.snapshot();
    assert_eq!(utc_snapshot.clock_timezone_id, Some("UTC"));
    assert_eq!(
        utc_snapshot
            .clock
            .timezone
            .map(|timezone| timezone.to_string()),
        Some("UTC".to_string())
    );
    assert_eq!(
        utc_snapshot.clock.utc.date_naive(),
        synchronized_utc.date_naive()
    );
    assert_eq!(utc_snapshot.clock.utc.hour(), synchronized_utc.hour());
    assert_eq!(utc_snapshot.clock.utc.minute(), synchronized_utc.minute());
    assert!(utc_snapshot.clock.warning.is_none());
}

#[test]
fn storage_config_and_active_appearance_are_canonical_app_state() {
    let config = storage::StorageConfig {
        timezone: "Asia/Shanghai".to_string(),
        language: "en-US".to_string(),
        ..storage::StorageConfig::default()
    };
    let mut state = SessionState::with_storage_config(config.clone());
    let appearance = storage::AppearanceConfig {
        border_shape: storage::BorderShape::Square,
        ..storage::AppearanceConfig::default()
    };

    assert_eq!(state.storage_config(), &config);
    assert_eq!(state.snapshot().storage_config, &config);
    assert_eq!(state.snapshot().clock_timezone_id, Some("Asia/Shanghai"));
    assert!(state.active_appearance().is_none());

    state.dispatch_at(
        SessionCommand::SetActiveAppearance(Some(appearance.clone())),
        Instant::now(),
    );
    assert_eq!(state.active_appearance(), Some(&appearance));
    assert_eq!(state.snapshot().active_appearance, Some(&appearance));

    state.dispatch_at(SessionCommand::SetActiveAppearance(None), Instant::now());
    assert!(state.active_appearance().is_none());
}

#[test]
fn replacing_non_timezone_config_preserves_clock_anchor() {
    let mut config = storage::StorageConfig {
        timezone: "UTC".to_string(),
        ..storage::StorageConfig::default()
    };
    let mut state = SessionState::with_storage_config(config.clone());
    let synchronized_utc = Utc
        .with_ymd_and_hms(2026, 7, 22, 12, 0, 0)
        .single()
        .unwrap();
    state.dispatch_at(
        SessionCommand::ApplyTimeSync(Ok(synchronized_utc)),
        Instant::now(),
    );

    config.weather_location = Some("Pudong, Shanghai, China".to_string());
    state.dispatch_at(
        SessionCommand::SetStorageConfig {
            config: config.clone(),
            synchronized_utc: None,
        },
        Instant::now(),
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.storage_config, &config);
    assert_eq!(snapshot.clock_timezone_id, Some("UTC"));
    assert_eq!(
        snapshot.clock.utc.date_naive(),
        synchronized_utc.date_naive()
    );
    assert_eq!(snapshot.clock.utc.hour(), synchronized_utc.hour());
    assert_eq!(snapshot.clock.utc.minute(), synchronized_utc.minute());
}

#[test]
fn replacing_timezone_updates_config_and_clock_together() {
    let mut state = SessionState::default();
    let mut config = state.storage_config().clone();
    config.timezone = "America/New_York".to_string();
    let synchronized_utc = Utc
        .with_ymd_and_hms(2026, 7, 22, 12, 0, 0)
        .single()
        .unwrap();

    state.dispatch_at(
        SessionCommand::SetStorageConfig {
            config: config.clone(),
            synchronized_utc: Some(synchronized_utc),
        },
        Instant::now(),
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.storage_config, &config);
    assert_eq!(snapshot.clock_timezone_id, Some("America/New_York"));
    assert_eq!(
        snapshot.clock.utc.date_naive(),
        synchronized_utc.date_naive()
    );
    assert_eq!(snapshot.clock.utc.hour(), synchronized_utc.hour());
}
#[test]
fn notifications_are_owned_dispatched_and_snapshotted_by_app_state() {
    let started_at = Instant::now();
    let mut state = SessionState::default();
    assert_eq!(
        state.snapshot().notifications.status().render_current(),
        "Ready"
    );

    state.dispatch_at(
        SessionCommand::Notification(NotificationCommand::ShowToast("Saved".into())),
        started_at,
    );
    assert_eq!(
        state
            .notification_center()
            .toast()
            .map(i18n::LocalizedText::render_current)
            .as_deref(),
        Some("Saved")
    );

    state.dispatch_at(
        SessionCommand::Tick,
        started_at + session_core::DEFAULT_TOAST_DURATION,
    );
    assert_eq!(state.notification_center().toast(), None);
}

#[test]
fn notification_modal_response_stays_in_the_app_domain_queue() {
    let mut state = SessionState::default();
    let id = state.push_notification_modal(Notification::modal(
        "Confirm",
        "Continue?",
        session_core::NotificationTone::Warning,
        vec![session_core::NotificationAction::new(
            "continue", "Continue",
        )],
    ));

    let activated = state.activate_selected_notification_action().unwrap();
    assert_eq!(activated.notification_id, id);
    assert_eq!(activated.action_id, "continue");
    assert_eq!(state.take_notification_response(), Some(activated));
}

#[test]
fn configuration_revision_changes_only_when_effective_configuration_changes() {
    let mut state = SessionState::default();
    let revision = state.storage_config_revision();
    let mut config = state.storage_config().clone();
    state.dispatch_at(
        SessionCommand::SetStorageConfig {
            config: config.clone(),
            synchronized_utc: None,
        },
        Instant::now(),
    );
    assert_eq!(state.storage_config_revision(), revision);
    config.screen_timeout_seconds += 1;
    state.dispatch_at(
        SessionCommand::SetStorageConfig {
            config,
            synchronized_utc: None,
        },
        Instant::now(),
    );
    assert_eq!(state.storage_config_revision(), revision + 1);
    state.dispatch_at(SessionCommand::Tick, Instant::now());
    assert_eq!(state.storage_config_revision(), revision + 1);
}
