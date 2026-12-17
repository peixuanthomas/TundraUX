use super::*;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

#[test]
fn launcher_ico_replaces_cached_pixels_and_scales_for_both_views_and_home() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("small.ico");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([10, 120, 200, 255]))
        .save(&path)
        .unwrap();
    let mut icons = LauncherIconRuntime::spawn(
        std::sync::Arc::new(platform::mock::UnsupportedPlatform),
        ui::EditorImagePicker::for_workspace(8, 16),
        &default_editor_watchdog().unwrap(),
    )
    .unwrap();
    let mut item =
        ui::LauncherItemViewModel::new("test", "Tool", "", "", LauncherItemStatus::Ready);
    item.custom_icon = Some("X".into());
    item.ico_path = Some(path.clone());
    let mut model = ui::LauncherViewModel::from_parts(
        vec![item],
        Some(0),
        app::launcher::LauncherViewMode::LargeIcons,
        false,
        Vec::new(),
        ui::RuntimeAsciiAssets::load_default().unwrap(),
    );
    let main = Rect::new(0, 0, 108, 20);
    let wait = |icons: &mut LauncherIconRuntime| {
        let until = Instant::now() + Duration::from_secs(5);
        while !icons.pending.is_empty() {
            icons.poll_results();
            assert!(Instant::now() < until);
            std::thread::yield_now();
        }
    };
    let size = |icons: &LauncherIconRuntime| {
        let cached = icons.external["test"].prepared.as_ref().unwrap();
        let size = cached.image.render_size();
        assert!(size.width <= cached.area.width && size.height <= cached.area.height);
        (size.width, size.height)
    };
    icons.sync(&model, &ui::launcher_layout(main, &model));
    wait(&mut icons);
    icons.sync(&model, &ui::launcher_layout(main, &model));
    assert_eq!(size(&icons), (8, 4));
    model.view_mode = app::launcher::LauncherViewMode::Details;
    icons.sync(&model, &ui::launcher_layout(main, &model));
    assert_eq!(size(&icons), (2, 1));
    let mut entry = ui::ShellEntry::new("Tool", "").with_icon_key("launcher.test");
    entry.ico_path = Some(path);
    let home = ui::HomeViewModel::user("User", "Now", vec![entry]);
    icons.sync_home(&home, &ui::home_layout(main, &home));
    assert_eq!(size(&icons), (8, 4));
    let large = root.path().join("large.ico");
    image::RgbaImage::from_pixel(256, 256, image::Rgba([200, 80, 25, 128]))
        .save(&large)
        .unwrap();
    model.view_mode = app::launcher::LauncherViewMode::LargeIcons;
    model.items[0].ico_path = Some(large);
    icons.sync(&model, &ui::launcher_layout(main, &model));
    assert!(icons.external["test"].prepared.is_none());
    wait(&mut icons);
    icons.sync(&model, &ui::launcher_layout(main, &model));
    assert_eq!(size(&icons), (8, 4));
    assert_eq!(icons.external["test"].pixels.as_ref().unwrap().width(), 256);
    model.items[0].ico_path = Some(root.path().join("missing.ico"));
    icons.sync(&model, &ui::launcher_layout(main, &model));
    wait(&mut icons);
    icons.sync(&model, &ui::launcher_layout(main, &model));
    assert!(icons.external["test"].prepared.is_none());
}

#[test]
fn undersized_runtime_keeps_the_page_draft_dialog_and_countdown() {
    let platform = platform::mock::UnsupportedPlatform;
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (116, 41),
        ShellHomeMode::User,
    );
    state.open_editor();
    state.app.dispatch_at(
        app::AppCommand::Editor(app::editor::EditorCommand::InsertText(
            "unsaved draft".into(),
        )),
        Instant::now(),
    );
    state.notify_critical_modal("Keep this dialog", "Read after resizing", vec![]);
    let page = state.active_page_id();
    let dialog = state.to_notification_view_model();
    let now = Instant::now();
    let mut clock = ClockScheduler::default();
    let id = clock
        .create_countdown("00 01 00", &state.app.snapshot().clock, now)
        .unwrap();
    state.clock_scheduler = Some(clock);
    let requirement = ShellTerminalSizeRequirement::from_assets(&state.ascii_assets);

    for size in [(107, 20), (108, 19), (80, 24)] {
        assert!(resize_runtime_session(&mut state, size, &platform));
        assert!(requirement.validate(state.terminal_size()).is_err());
        state.apply_input_with_platform(InputEvent::Tick, &platform);
    }
    assert_eq!(state.active_page_id(), page);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "unsaved draft"
    );
    assert!(state.app.editor_state().unwrap().is_dirty());
    assert_eq!(state.to_notification_view_model(), dialog);
    let countdown = &state
        .clock_scheduler
        .as_ref()
        .unwrap()
        .entries(now + Duration::from_secs(15))[0];
    assert_eq!(countdown.id, id);
    assert_eq!(countdown.display_time, "00:00:45");

    assert!(resize_runtime_session(&mut state, (108, 20), &platform));
    assert!(requirement.validate(state.terminal_size()).is_ok());
    assert_eq!(state.active_page_id(), page);
    assert_eq!(state.to_notification_view_model(), dialog);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "unsaved draft"
    );
}

#[test]
fn runtime_size_notice_renders_in_english_and_chinese_at_small_sizes() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let theme = ui::TundraTheme::default_dark();
    let requirement =
        ShellTerminalSizeRequirement::from_assets(&ui::RuntimeAsciiAssets::load_default().unwrap());
    for (language, expected) in [("en-US", "Enlarge to at least"), ("zh-CN", "请扩大到至少")]
    {
        let snapshot = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(Arc::new(snapshot));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                render_terminal_size_notice(
                    frame,
                    requirement.validate((80, 24)).unwrap_err(),
                    &theme,
                );
            })
            .unwrap();
        let mut text = String::new();
        for row in terminal.backend().buffer().content.chunks(80) {
            let mut column = 0;
            while let Some(cell) = row.get(column) {
                text.push_str(cell.symbol());
                column += ratatui::text::Span::raw(cell.symbol()).width().max(1);
            }
            text.push('\n');
        }
        assert!(text.contains("108x20"));
        assert!(text.contains(expected), "{language}: {text}");
        for size in [(1, 1), (0, 0)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(size.0, size.1)).unwrap();
            terminal
                .draw(|frame| {
                    render_terminal_size_notice(
                        frame,
                        requirement.validate(size).unwrap_err(),
                        &theme,
                    );
                })
                .unwrap();
        }
    }
}

#[test]
fn panic_details_show_location_and_handle_missing_reports_and_writer_failure() {
    let root = std::env::temp_dir().join(format!("tundra-panic-details-{}", std::process::id()));
    let (runtime, process) =
        watchdog::WatchdogRuntime::start_isolated(watchdog::WatchdogConfig::new(
            root.join("reports"),
            root.join("fallback"),
            root.join("data"),
            "test",
            "test",
        ))
        .unwrap();
    let app = process.register_app(shell_watchdog_descriptor()).unwrap();
    let caught = app
        .run_boundary(
            BoundarySpec::new("test-ui", BoundaryKind::UiSession),
            || panic!("example failure"),
        )
        .unwrap_err();
    let mut receipt = caught
        .finalize(RecoveryOutcome::Unrecoverable("stopped".into()))
        .unwrap();
    receipt.source_location = Some("third_party/vt100/src/row.rs:99:28".into());
    receipt.task_id = Some(watchdog::TaskId::from_static("pty-reader-1"));
    let details = panic_incident_message(&receipt);
    assert!(details.contains("Location: third_party/vt100/src/row.rs:99:28"));
    assert!(details.contains("Task: pty-reader-1"));
    assert!(details.contains(receipt.text_report_path.as_ref().unwrap().to_str().unwrap()));
    receipt.text_report_path = None;
    let details = panic_incident_message(&receipt);
    assert!(details.contains(receipt.json_report_path.as_ref().unwrap().to_str().unwrap()));
    receipt.json_report_path = None;
    assert!(panic_incident_message(&receipt).contains("Full report: unavailable"));
    assert!(!details.contains("Backtrace"));

    let caught = app
        .run_boundary(
            BoundarySpec::new("test-ui", BoundaryKind::UiSession),
            || panic!("original failure"),
        )
        .unwrap_err();
    runtime.shutdown().unwrap();
    let details = finalize_session_panic(caught, "Shell UI");
    assert!(details.contains("Reason: Shell UI: original failure"));
    assert!(details.contains("Full report: unavailable"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn cleanup_error_prevents_a_successful_session_outcome() {
    let result = finish_session_execution(
        Ok(Ok(FullscreenShellSessionOutcome::RestartRequested)),
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "terminal child could not be stopped",
        )),
    );
    let error = result.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "terminal child could not be stopped");
}

#[test]
fn session_failure_waits_for_the_aa_worker_before_returning_or_resuming_panic() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use watchdog::{WatchdogConfig, WatchdogRuntime};

    for panic_requested in [false, true] {
        let root = std::env::temp_dir().join(format!(
            "tundra-session-cleanup-{}-{}-{}",
            std::process::id(),
            PageInstanceId::new().get(),
            panic_requested
        ));
        let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
            root.join("reports"),
            root.join("fallback"),
            root.join("data"),
            "session-cleanup-test",
            "test",
        ))
        .unwrap();
        let watchdog = process.register_app(shell_watchdog_descriptor()).unwrap();
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
        let (responses, inputs) = mpsc::channel();
        let job = state
            .begin_auto_admin("Cleanup test".into(), false, responses)
            .unwrap();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stopped = stopped.clone();
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let group = watchdog
            .child_component(ComponentId::from_static("cleanup-test"))
            .task_group("operation");
        let worker = ::auto_admin::spawn_task(
            &group,
            TaskId::from_static("wait-for-cancel"),
            state.language.clone(),
            Some(&job),
            move || {
                started_sender.send(()).unwrap();
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    match inputs
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .expect("the session must cancel its running AA task")
                    {
                        // Opening AA sizes its terminal before cancellation is sent.
                        platform::management::OperationInput::Resize { .. } => {}
                        platform::management::OperationInput::Cancel => break,
                        _ => panic!("unexpected input in the AA cleanup test"),
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
                worker_stopped.store(true, Ordering::Release);
            },
        )
        .unwrap();
        job.retain_worker(worker);
        started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the worker must be running before cleanup starts");
        assert!(state.tasks.has_running());
        let mut hosts = CommandLineHosts::new(watchdog.clone());
        let execution = std::panic::catch_unwind(AssertUnwindSafe(|| -> io::Result<()> {
            if panic_requested {
                std::panic::panic_any("original session panic");
            }
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "terminal write"))
        }));
        let cleanup = stop_fullscreen_session_tasks(
            &mut state,
            &mut hosts,
            platform::native_platform().as_ref(),
            &watchdog,
            false,
        );
        assert!(stopped.load(Ordering::Acquire));
        assert!(job.task_finished());
        assert!(!state.tasks.has_running());
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
            finish_session_execution(execution, cleanup)
        }));
        if panic_requested {
            assert_eq!(
                outcome.unwrap_err().downcast_ref::<&str>(),
                Some(&"original session panic")
            );
        } else {
            assert_eq!(
                outcome.unwrap().unwrap_err().kind(),
                io::ErrorKind::BrokenPipe
            );
        }
        runtime.shutdown().unwrap();
        platform::cleanup_temp_path(&root).unwrap();
    }
}

#[test]
fn panic_screen_waits_for_explicit_restart_or_exit() {
    let mut screen = ui::PanicScreen::new("test error");
    for event in [
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Event::Resize(10, 4),
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::Char('r'),
            KeyModifiers::NONE,
            event::KeyEventKind::Release,
        )),
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::Char('r'),
            KeyModifiers::NONE,
            event::KeyEventKind::Repeat,
        )),
    ] {
        assert_eq!(apply_panic_screen_event(&mut screen, event), None);
    }
    for (code, modifiers, outcome) in [
        (
            KeyCode::Char('r'),
            KeyModifiers::NONE,
            ShellRunOutcome::RestartRequested,
        ),
        (
            KeyCode::Char('q'),
            KeyModifiers::NONE,
            ShellRunOutcome::Exit,
        ),
        (KeyCode::Esc, KeyModifiers::NONE, ShellRunOutcome::Exit),
        (
            KeyCode::Char('c'),
            KeyModifiers::CONTROL,
            ShellRunOutcome::Exit,
        ),
    ] {
        assert_eq!(
            apply_panic_screen_event(&mut screen, Event::Key(KeyEvent::new(code, modifiers))),
            Some(outcome)
        );
    }
}

#[test]
fn idle_has_no_background_poll_deadline_but_active_work_does() {
    assert_eq!(
        background_poll_timeout(false, Duration::ZERO),
        Duration::MAX
    );
    assert_eq!(
        background_poll_timeout(true, Duration::ZERO),
        BACKGROUND_POLL_INTERVAL
    );
    assert_eq!(
        background_poll_timeout(true, Duration::from_millis(249)),
        Duration::from_millis(1)
    );
}

#[test]
fn idle_time_sync_wait_has_no_periodic_wakeup() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");
    let (control_sender, mut control_receiver) = tokio::sync::mpsc::unbounded_channel();
    let snapshot = || {
        let observed_at = Utc::now();
        system_services::SystemSnapshot {
            revision: 0,
            observed_at,
            weather: system_services::WeatherState::Loading,
            time: system_services::TimeState::Local {
                local_time: observed_at.fixed_offset(),
            },
            storage: system_services::StorageState::Loading,
            network: system_services::NetworkState::Loading,
            metrics: system_services::SystemMetricsSnapshot::loading(),
        }
    };
    let (snapshot_sender, mut snapshots) = tokio::sync::watch::channel(snapshot());

    runtime.block_on(async {
        assert!(
            tokio::time::timeout(
                Duration::from_millis(25),
                next_time_sync_wakeup(&mut control_receiver, &mut snapshots),
            )
            .await
            .is_err(),
            "an unchanged idle worker must remain asleep"
        );

        control_sender
            .send(TimeSyncControl::Refresh)
            .expect("refresh control");
        assert_eq!(
            next_time_sync_wakeup(&mut control_receiver, &mut snapshots).await,
            TimeSyncWakeup::Control(TimeSyncControl::Refresh)
        );

        snapshot_sender.send_replace(snapshot());
        assert_eq!(
            next_time_sync_wakeup(&mut control_receiver, &mut snapshots).await,
            TimeSyncWakeup::SnapshotChanged
        );
    });
}

#[test]
fn keyboard_to_hover_updates_feedback_without_rebuilding_hit_regions() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 36),
        ShellHomeMode::User,
    );
    let now = Instant::now();
    let identity_before = RedrawIdentity::from_session(&state);
    let mut redraw = RedrawScheduler::new(now, identity_before.clone(), false);
    redraw.did_draw(now);
    let generation = state.hit_map_generation();

    assert!(state.interaction.keyboard_focus_visible());
    let point = (20, 10);
    state.update_button_input_mode(&InputEvent::mouse_moved(point));
    synchronize_motion_hit_map_after_input(&mut state, &mut redraw, identity_before, now);

    assert_eq!(state.interaction.hover_position(), Some(point));
    assert!(redraw.is_due(now));
    assert_eq!(state.hit_map_generation(), generation);
}

#[test]
fn batched_input_installs_settled_hit_map_before_the_next_event() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let origin = Instant::now();
    let mut redraw = RedrawScheduler::new(origin, RedrawIdentity::from_session(&state), false);
    redraw.did_draw(origin);
    let identity_before = RedrawIdentity::from_session(&state);

    state.apply_input(InputEvent::from_key_label("Esc"));
    assert!(
        state
            .hit_map()
            .regions()
            .iter()
            .any(|region| region.component == ShellComponent::ExitDialog),
        "the controller's immediate map is settled until motion is synchronized"
    );
    synchronize_motion_hit_map_after_input(&mut state, &mut redraw, identity_before, origin);
    assert!(
        state
            .hit_map()
            .regions()
            .iter()
            .any(|region| region.component == ShellComponent::ExitDialog),
        "the next batched event must see the immediately rendered dialog"
    );
    state.apply_input(InputEvent::from_key_label("y"));
    assert!(state.shutdown_requested());
    assert_eq!(state.last_command(), Some(&ShellCommand::ConfirmExit));
}

#[test]
fn deferred_alert_toast_reentry_resumes_without_replaying_or_jumping() {
    let frame = |millis| ui::MotionFrame {
        now: Duration::from_millis(millis),
        delta: Duration::ZERO,
        reduced_motion: false,
        animation_speed_percent: 100,
    };
    let mut toast = None;
    sync_shell_toast(&mut toast, Some("Saved"), frame(0));
    sync_shell_toast(&mut toast, None, frame(200));
    let exiting = toast
        .as_ref()
        .expect("exiting toast")
        .visible_progress(frame(250));
    sync_shell_toast(&mut toast, Some("Saved"), frame(250));
    let resumed = toast.as_ref().expect("resumed toast");
    assert_eq!(resumed.visible_progress(frame(250)), exiting);

    let shown_at = resumed.shown_at;
    sync_shell_toast(&mut toast, Some("Saved"), frame(500));
    assert_eq!(toast.as_ref().expect("renewed toast").shown_at, shown_at);

    sync_shell_toast(&mut toast, Some("Different"), frame(600));
    let replacement = toast.as_ref().expect("replacement toast");
    assert_eq!(replacement.message, "Different");
    assert_eq!(replacement.visible_progress(frame(600)), 0);
}

fn recovery_asset_root(case: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "tundra-startup-asset-recovery-{}-{}-{case}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

#[test]
fn startup_automatically_repairs_without_interactive_input() {
    let root = recovery_asset_root("auto");
    let (store, report) = ui::AsciiAssetStore::load_default_with_root_and_recovery(&root)
        .expect("automatic startup recovery");
    assert!(!report.repaired.is_empty());
    assert!(report.fallback.is_empty());
    assert!(ui::check_default_theme(&root).is_ok());
    assert!(store.app_icon_image_bytes("explorer").is_some());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn startup_uses_memory_when_asset_root_is_not_writable() {
    let root = recovery_asset_root("blocked");
    std::fs::write(&root, b"not a directory").unwrap();
    let (store, report) =
        ui::AsciiAssetStore::load_default_with_root_and_recovery(&root).expect("embedded recovery");
    assert!(!report.fallback.is_empty());
    assert!(store.app_icon_image_bytes("explorer").is_some());
    assert_eq!(std::fs::read(&root).unwrap(), b"not a directory");
    std::fs::remove_file(root).unwrap();
}

#[test]
fn idle_background_poll_keeps_hit_map_and_does_not_request_a_frame() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
    let platform = platform::mock::UnsupportedPlatform;
    let generation = state.hit_map().generation();
    for _ in 0..3 {
        let (action, changed) = state.poll_background_at(&platform, Instant::now());
        assert_eq!(action, ShellAction::Redraw);
        assert!(!changed);
        assert_eq!(state.hit_map().generation(), generation);
    }
}

#[test]
fn toast_expiration_requests_one_background_frame_at_its_deadline() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
    let platform = platform::mock::UnsupportedPlatform;
    state.notify_toast("temporary background result");
    let deadline = state.app.notification_center().poll_deadline().unwrap();
    assert!(
        !state
            .poll_background_at(&platform, deadline - Duration::from_nanos(1))
            .1
    );
    assert!(state.poll_background_at(&platform, deadline).1);
    assert!(!state.poll_background_at(&platform, deadline).1);
}

#[test]
fn command_line_uses_a_low_latency_refresh_without_advancing_state_ticks() {
    assert_eq!(
        command_line_poll_timeout(true, Duration::from_millis(250)),
        (COMMAND_LINE_REFRESH_INTERVAL, false)
    );
    assert_eq!(
        command_line_poll_timeout(true, Duration::from_millis(5)),
        (Duration::from_millis(5), true)
    );
    assert_eq!(
        command_line_poll_timeout(false, Duration::from_millis(250)),
        (Duration::from_millis(250), true)
    );
}

#[test]
fn command_line_runtime_leaves_shell_chrome_mouse_input_for_the_shell() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::CommandLine]);
    state.refresh_hit_map();

    let title_area = state
        .hit_map()
        .regions()
        .iter()
        .find(|region| region.component == ShellComponent::TopBar)
        .unwrap()
        .area;
    let title_input = state.normalize_shell_navigation_input(InputEvent::mouse_down(
        ui::MouseButton::Left,
        (title_area.x, title_area.y),
    ));
    assert!(matches!(title_input, InputEvent::Mouse(_)));
    assert!(!command_line_captures_input(&state, &title_input));

    let clock_area = state
        .hit_map()
        .regions()
        .iter()
        .find(|region| region.component == ShellComponent::ClockButton)
        .expect("Command Line must expose the Shell clock button")
        .area;
    let clock_input = InputEvent::mouse_down(ui::MouseButton::Left, (clock_area.x, clock_area.y));
    assert!(!command_line_captures_input(&state, &clock_input));
    for button in [
        ui::MouseButton::Left,
        ui::MouseButton::Middle,
        ui::MouseButton::Right,
    ] {
        for input in [
            InputEvent::mouse_drag(button, (clock_area.x, clock_area.y)),
            InputEvent::mouse_up(button, (clock_area.x, clock_area.y)),
        ] {
            assert!(command_line_captures_input(&state, &input));
        }
    }

    let terminal_area = ui::command_line_terminal_area(Rect::new(0, 0, 120, 40)).unwrap();
    let terminal_input = InputEvent::mouse_moved((terminal_area.x, terminal_area.y));
    assert!(command_line_captures_input(&state, &terminal_input));
    assert!(command_line_captures_input(
        &state,
        &InputEvent::key(ui::Key::Char('a'))
    ));
    assert!(command_line_captures_input(
        &state,
        &InputEvent::paste("command")
    ));
}

#[test]
fn command_line_runtime_keeps_notification_keys_and_mouse_out_of_the_child() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::CommandLine]);
    state.refresh_hit_map();
    state.open_status_details();
    for input in [
        InputEvent::key(InputKey::Escape),
        InputEvent::key(InputKey::Char('x')),
        InputEvent::paste("child input"),
        InputEvent::mouse_down(PointerButton::Left, (50, 20)),
        InputEvent::mouse_up(PointerButton::Left, (50, 20)),
    ] {
        assert!(!command_line_captures_input(&state, &input));
    }
    state.notify_critical_modal("Critical", "Read this first", vec![]);
    assert!(!command_line_captures_input(
        &state,
        &InputEvent::key(InputKey::Enter)
    ));
}

#[test]
fn command_line_runtime_yields_to_time_sync_dialog_but_not_to_toasts() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 40));
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::CommandLine]);
    state.notify_toast("Terminal still accepts input");
    assert!(command_line_captures_input(
        &state,
        &InputEvent::key(InputKey::Escape)
    ));
    state.time_sync_dialog_visible = true;
    for input in [
        InputEvent::key(InputKey::Escape),
        InputEvent::paste("keep this out of the terminal"),
        InputEvent::mouse_down(PointerButton::Left, (50, 20)),
    ] {
        assert!(!command_line_captures_input(&state, &input));
    }
}

#[test]
fn configured_operating_system_time_uses_platform_boundary() {
    let root = std::env::temp_dir().join(format!(
        "tundra-runtime-system-time-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let app_paths = platform::build_windows_app_paths(
        root.join("roaming"),
        root.join("local"),
        root.join("temp"),
    )
    .expect("test app paths");
    let user_dirs = platform::UserDirs::new(
        root.join("desktop"),
        root.join("documents"),
        root.join("downloads"),
        root.join("pictures"),
        root.join("videos"),
        root.join("music"),
        root.join("roaming"),
    )
    .expect("test user dirs");
    let platform = platform::mock::MockPlatform::new(user_dirs, app_paths);
    let system_time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    platform.set_system_time_result(Ok(system_time));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");

    let result = runtime
        .block_on(synchronize_configured_time(
            &storage::TimeSyncConfig {
                source: storage::TimeSyncSource::OperatingSystem,
                server_url: Some("https://ignored.example.test/".to_string()),
            },
            &platform,
        ))
        .expect("system time sync");

    assert_eq!(result, DateTime::<Utc>::from(system_time));
    assert!(
        platform
            .calls()
            .iter()
            .any(|call| { matches!(call, platform::mock::MockCall::SystemTime) })
    );
}

#[test]
fn failed_terminal_preflight_writes_no_banner_or_fullscreen_sequence() {
    let fail = || Err(io::Error::other("terminal is too small"));

    let mut static_output = Vec::new();
    assert!(run_not_fullscreen_without_animation_with_loader(&mut static_output, fail).is_err());
    assert!(static_output.is_empty());

    let mut animated_output = Vec::new();
    assert!(run_not_fullscreen_with_loader(&mut animated_output, fail).is_err());
    assert!(animated_output.is_empty());

    let mut fullscreen_output = Vec::new();
    assert!(
        run_fullscreen_once_without_animation_with_loader(&mut fullscreen_output, fail).is_err()
    );
    assert!(fullscreen_output.is_empty());
}

#[test]
fn theme_reloader_applies_active_user_changes_and_recovers_from_invalid_profiles() {
    let root = std::env::temp_dir().join(format!(
        "tundra-theme-reload-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let app_paths = platform::build_windows_app_paths(
        root.join("roaming"),
        root.join("local"),
        root.join("temp"),
    )
    .expect("test paths");
    let storage = StorageManager::open(app_paths.clone())
        .expect("test storage")
        .manager;
    let started_at = Instant::now();
    let appearance = storage::AppearanceConfig {
        border_shape: storage::BorderShape::Square,
        border_color: storage::BorderColor::Rgb(0x38, 0xBD, 0xF8),
        accent_color: storage::BorderColor::LightMagenta,
        icon_display_mode: storage::IconDisplayMode::Image,
        ..storage::AppearanceConfig::default()
    };
    let session = seed_system_profile(&storage, "AdminUser", appearance.clone());
    let mut reloader = UserThemeReloader::new(Some(storage.clone()), started_at);
    let mut theme = ui::TundraTheme::default_dark();
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.storage_manager = Some(storage.clone());
    state.set_terminal_image_support(true);
    state.attach_system_session(session);

    reloader.last_observed = None;
    reloader.next_check = started_at;
    reloader.poll_at(started_at, &mut theme, &mut state);
    assert_eq!(theme.border_shape, ui::BorderShape::Square);
    assert_eq!(
        theme.border_color,
        ratatui::style::Color::Rgb(0x38, 0xBD, 0xF8)
    );
    assert_eq!(theme.accent_color, ratatui::style::Color::LightMagenta);
    assert_eq!(state.app.active_appearance(), Some(&appearance));

    std::fs::write(&storage.layout().profiles_path, "{ not valid json")
        .expect("corrupt users fixture");
    let failure_at = started_at + THEME_RELOAD_INTERVAL;
    reloader.last_observed = None;
    reloader.next_check = failure_at;
    reloader.poll_at(failure_at, &mut theme, &mut state);
    assert_eq!(
        theme.border_color,
        ratatui::style::Color::Rgb(0x38, 0xBD, 0xF8)
    );
    assert_eq!(theme.accent_color, ratatui::style::Color::LightMagenta);
    assert_eq!(
        state
            .to_notification_view_model()
            .expect("reload failure modal")
            .title,
        "Theme reload failed"
    );

    std::fs::remove_file(&storage.layout().profiles_path).expect("remove corrupt users");
    let storage = StorageManager::open(app_paths).unwrap().manager;
    storage
        .update_profile("AdminUser", |profile| profile.appearance = appearance)
        .unwrap();
    storage
        .update_profile("AdminUser", |profile| {
            profile.appearance.color_scheme = Some("matcha-latte".into())
        })
        .unwrap();
    let recovery_at = failure_at + THEME_RELOAD_INTERVAL;
    reloader.last_observed = None;
    reloader.next_check = recovery_at;
    reloader.poll_at(recovery_at, &mut theme, &mut state);
    let expected =
        ui::TundraTheme::from_color_scheme(ascii_assets::color_scheme("matcha-latte").unwrap());
    assert_eq!(theme.background, expected.background);
    assert_eq!(theme.tokens().surface, expected.tokens().surface);
    assert_eq!(theme.accent_color, expected.accent_color);
    assert!(state.to_notification_view_model().is_none());

    platform::cleanup_temp_path(&root).expect("clean test root");
}

#[test]
fn theme_reloader_switches_from_custom_admin_theme_to_managed_user_defaults() {
    let root = std::env::temp_dir().join(format!(
        "tundra-user-theme-switch-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let app_paths = platform::build_windows_app_paths(
        root.join("roaming"),
        root.join("local"),
        root.join("temp"),
    )
    .expect("test paths");
    let storage = StorageManager::open(app_paths)
        .expect("test storage")
        .manager;
    let custom = storage::AppearanceConfig {
        border_shape: storage::BorderShape::Square,
        border_color: storage::BorderColor::LightGreen,
        accent_color: storage::BorderColor::LightMagenta,
        icon_display_mode: storage::IconDisplayMode::Image,
        ..storage::AppearanceConfig::default()
    };
    let first_session = seed_system_profile(&storage, "AdminUser", custom);
    let second_session = seed_system_profile(
        &storage,
        "ManagedUser",
        storage::AppearanceConfig::default(),
    );
    let started_at = Instant::now();
    let mut reloader = UserThemeReloader::new(Some(storage.clone()), started_at);
    let mut theme = ui::TundraTheme::default_dark();
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.storage_manager = Some(storage);
    state.attach_system_session(first_session);
    reloader.poll_at(started_at, &mut theme, &mut state);
    assert_eq!(theme.border_shape, ui::BorderShape::Square);
    assert_eq!(theme.border_color, ratatui::style::Color::LightGreen);
    assert_eq!(theme.accent_color, ratatui::style::Color::LightMagenta);

    state.attach_system_session(second_session);
    reloader.poll_at(started_at, &mut theme, &mut state);
    assert_eq!(theme.border_shape, ui::BorderShape::Rounded);
    assert_eq!(
        theme.border_color,
        ratatui::style::Color::Rgb(0x29, 0x43, 0x4E)
    );
    assert_eq!(
        theme.accent_color,
        ratatui::style::Color::Rgb(0x63, 0xD3, 0xE5)
    );

    platform::cleanup_temp_path(&root).expect("clean test root");
}
