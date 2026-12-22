use super::*;

struct TestEditorTaskDriver;

impl TestEditorTaskDriver {
    fn install(state: &mut ShellSession) -> Self {
        state.editor_task_runtime = ShellEditorTaskRuntime::new();
        Self
    }

    fn complete_next_load(&self, state: &mut ShellSession) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
            let Some(load) = state.pages.editor.editor_load_state.as_ref() else {
                return;
            };
            assert!(
                Instant::now() < deadline,
                "Editor load task did not finish: stage={:?}, completed_bytes={}, total_bytes={:?}",
                load.stage,
                load.completed_bytes,
                load.total_bytes
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn temporary_document(name: &str, contents: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "tundra-shell-diagnostics-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let directory = std::fs::canonicalize(directory).unwrap();
    let path = directory.join(name);
    std::fs::write(&path, contents).unwrap();
    (directory, path)
}

fn log_file(
    path: std::path::PathBuf,
    relative_path: &str,
) -> diagnostic_service::DiagnosticLogFile {
    let size_bytes = std::fs::metadata(&path)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    diagnostic_service::DiagnosticLogFile {
        path,
        relative_path: std::path::PathBuf::from(relative_path),
        modified_at: Utc::now(),
        size_bytes,
    }
}

fn session(role: UserRole) -> AuthSession {
    AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: format!("{}-session", role.as_str()),
        user_id: format!("{}-id", role.as_str()),
        username: role.as_str().to_ascii_lowercase(),
        role,
        started_at_epoch_ms: 1,
    }
}

fn snapshot() -> diagnostic_service::DiagnosticsSnapshot {
    diagnostic_service::DiagnosticsSnapshot {
        scanned_at: Utc::now(),
        checks: vec![diagnostic_service::DiagnosticCheck {
            id: "path.data".to_string(),
            category: diagnostic_service::DiagnosticCategory::Paths,
            label: "Data path".to_string(),
            status: diagnostic_service::DiagnosticStatus::Warning,
            summary: "Directory is missing".to_string(),
            detail: "/private/example/data is missing".to_string(),
            remediation: Some("Create the missing directory".to_string()),
            repair: Some(
                diagnostic_service::DiagnosticsRepairAction::CreateDirectory {
                    label: "Data path".to_string(),
                    path: std::path::PathBuf::from("/private/example/data"),
                },
            ),
        }],
        incidents: Vec::new(),
        logs: Vec::new(),
        warnings: Vec::new(),
    }
}

fn terminal_snapshot(
    status: diagnostic_service::DiagnosticStatus,
) -> diagnostic_service::DiagnosticsSnapshot {
    let mut snapshot = snapshot();
    snapshot.checks = vec![diagnostic_service::DiagnosticCheck {
        id: "environment.terminal".to_string(),
        category: diagnostic_service::DiagnosticCategory::Environment,
        label: "Terminal".to_string(),
        status,
        summary: "legacy terminal result".to_string(),
        detail: "legacy terminal result".to_string(),
        remediation: None,
        repair: None,
    }];
    snapshot
}

fn state(role: UserRole) -> ShellSession {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 30));
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(Some(session(role))),
        Instant::now(),
    );
    state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::SystemStatus]);
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetDiagnosticsSnapshot(Some(snapshot())),
        Instant::now(),
    );
    state.pages.common.focused_component = ShellComponent::SystemStatus;
    state
}

fn update_diagnostics_snapshot(
    state: &mut ShellSession,
    update: impl FnOnce(&mut diagnostic_service::DiagnosticsSnapshot),
) {
    let mut snapshot = state.app.diagnostics_snapshot().cloned().unwrap();
    update(&mut snapshot);
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetDiagnosticsSnapshot(Some(snapshot)),
        Instant::now(),
    );
}

#[test]
fn diagnostics_toolbar_shortcuts_match_in_both_hosts_and_keep_disabled_actions_inert() {
    for standalone in [true, false] {
        let mut state = state(UserRole::Admin);
        state.pages.diagnostics.diagnostics_tab = ui::DiagnosticsTab::Logs;
        state.pages.system_status.system_status_route =
            ui::SystemStatusRoute::Detail(ui::SystemStatusDetail::Diagnostics);
        if standalone {
            let snapshot = state.app.diagnostics_snapshot().cloned();
            state.enter_screen(ShellScreen::Diagnostics);
            state.app.dispatch_at(
                crate::host_state::SessionCommand::SetDiagnosticsSnapshot(snapshot),
                Instant::now(),
            );
            state.pages.diagnostics.diagnostics_tab = ui::DiagnosticsTab::Logs;
        }
        let route = |state: &ShellSession, key: &KeyInput| {
            if standalone {
                state.route_diagnostics_key(key).1
            } else {
                state.route_system_status_key(key).1
            }
        };
        for (label, expected) in [
            ("R", ShellCommand::DiagnosticsRescan),
            ("F5", ShellCommand::DiagnosticsRescan),
            ("Enter", ShellCommand::DiagnosticsOpenReport),
            ("O", ShellCommand::DiagnosticsOpenReport),
            ("E", ShellCommand::DiagnosticsOpenLogsInExplorer),
        ] {
            assert_eq!(route(&state, &KeyInput::from_label(label)), expected);
            let key = KeyInput::from_label(label).key;
            for phase in [InputPhase::Release, InputPhase::Repeat] {
                assert_eq!(
                    route(
                        &state,
                        &KeyInput::with_phase(key.clone(), InputModifiers::none(), phase)
                    ),
                    ShellCommand::Noop,
                );
            }
        }
        assert_eq!(
            route(
                &state,
                &KeyInput::with_modifiers(InputKey::Char('r'), InputModifiers::CTRL)
            ),
            ShellCommand::Noop
        );
        state.pages.diagnostics.jobs.scanning();
        for label in ["R", "F5", "C", "Enter", "O", "E", "X"] {
            assert_eq!(
                route(&state, &KeyInput::from_label(label)),
                ShellCommand::Noop
            );
        }
        assert_eq!(
            route(&state, &KeyInput::from_label("Down")),
            ShellCommand::DiagnosticsNext
        );
    }
}

#[test]
fn system_status_f4_matches_the_size_button_and_repair_requires_confirmation() {
    let mut state = state(UserRole::Admin);
    state.begin_system_status_dashboard_edit();
    let (model, layout) = state.system_status_layout().expect("dashboard layout");
    assert!(!model.dashboard.actions.size_disabled);
    assert_eq!(
        state.route_system_status_key(&KeyInput::from_label("F4")).1,
        ShellCommand::SystemStatusOpenSizePicker,
    );
    assert_eq!(
        state
            .route_system_status_mouse(
                MouseInput::down(
                    layout.size_button.x,
                    layout.size_button.y,
                    PointerButton::Left
                ),
                Some(ShellComponent::SystemStatus),
                Instant::now(),
            )
            .1,
        ShellCommand::SystemStatusOpenSizePicker,
    );
    state.pages.system_status.system_status_selected_widget = None;
    assert_eq!(
        state.route_system_status_key(&KeyInput::from_label("F4")).1,
        ShellCommand::Noop
    );
    let save = KeyInput::with_modifiers(InputKey::Char('s'), InputModifiers::CTRL);
    assert_eq!(state.route_system_status_key(&save).1, ShellCommand::Noop);
    state.dashboard_update(tundra_sdk::dashboard::Event::Exclude(
        storage::SystemStatusWidgetKind::Cpu,
    ));
    assert!(state.dashboard_model().dirty);
    assert_eq!(
        state.route_system_status_key(&save).1,
        ShellCommand::SystemStatusSaveDashboard
    );
    state.finish_cancel_system_status_dashboard_edit();
    state.open_diagnostics();
    state.preview_selected_diagnostics_repair();
    assert_eq!(state.pages.diagnostics.diagnostics_repair_preview.len(), 1);
    let release =
        KeyInput::with_phase(InputKey::Enter, InputModifiers::none(), InputPhase::Release);
    assert_eq!(
        state.route_system_status_key(&release).1,
        ShellCommand::Noop
    );
    assert_eq!(
        state
            .route_system_status_key(&KeyInput::from_label("Enter"))
            .1,
        ShellCommand::DiagnosticsConfirmRepair
    );
    assert_eq!(
        state.pages.diagnostics.diagnostics_repair_preview.len(),
        1,
        "routing a key only proposes the confirmed action"
    );
    state.pages.diagnostics.diagnostics_repair_confirm_selected = false;
    assert_eq!(
        state
            .route_system_status_key(&KeyInput::from_label("Enter"))
            .1,
        ShellCommand::DiagnosticsCancelRepair
    );
    assert_eq!(
        state.route_system_status_key(&KeyInput::from_label("Y")).1,
        ShellCommand::DiagnosticsConfirmRepair
    );
    assert_eq!(
        state
            .route_system_status_key(&KeyInput::from_label("Esc"))
            .1,
        ShellCommand::DiagnosticsCancelRepair
    );
}

#[test]
fn dashboard_discard_shortcut_is_explicit_when_cancel_is_selected() {
    let mut state = state(UserRole::Admin);
    state.begin_system_status_dashboard_edit();
    state.dashboard_update(tundra_sdk::dashboard::Event::Exclude(
        storage::SystemStatusWidgetKind::Cpu,
    ));
    state.request_cancel_system_status_dashboard_edit();
    assert!(state.dashboard_model().confirm_discard);
    state
        .pages
        .system_status
        .system_status_discard_confirm_selected = false;
    assert_eq!(
        state
            .route_system_status_key(&KeyInput::from_label("Enter"))
            .1,
        ShellCommand::SystemStatusContinueEdit
    );
    assert_eq!(
        state.route_system_status_key(&KeyInput::from_label("Y")).1,
        ShellCommand::SystemStatusDiscardEdit
    );
    assert_eq!(
        state
            .route_system_status_key(&KeyInput::from_label("Esc"))
            .1,
        ShellCommand::SystemStatusContinueEdit
    );
    let release = KeyInput::with_phase(
        InputKey::Char('y'),
        InputModifiers::none(),
        InputPhase::Release,
    );
    assert_eq!(
        state.route_system_status_key(&release).1,
        ShellCommand::Noop
    );
}

#[test]
fn system_status_refresh_aliases_respect_the_busy_state_in_dashboard_and_details() {
    let mut state = state(UserRole::Admin);
    for route in [
        ui::SystemStatusRoute::Dashboard,
        ui::SystemStatusRoute::Detail(ui::SystemStatusDetail::Cpu),
    ] {
        state.pages.system_status.system_status_route = route;
        for label in ["R", "F5"] {
            assert_eq!(
                state
                    .route_system_status_key(&KeyInput::from_label(label))
                    .1,
                ShellCommand::SystemStatusRefresh
            );
        }
        state.dashboard_update(tundra_sdk::dashboard::Event::Refresh(0));
        for label in ["R", "F5"] {
            assert_eq!(
                state
                    .route_system_status_key(&KeyInput::from_label(label))
                    .1,
                ShellCommand::Noop
            );
        }
        state.dashboard_update(tundra_sdk::dashboard::Event::RefreshFailed);
    }
}

#[test]
fn diagnostics_detail_drag_reaches_last_line_without_changing_selection() {
    let mut state = state(UserRole::Admin);
    let _language = i18n::enter_snapshot(state.language_snapshot());
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.checks[0].detail = (0..80)
            .map(|i| format!("Detail {i}"))
            .collect::<Vec<_>>()
            .join("\n");
    });
    state.open_diagnostics();
    let area = Rect::new(0, 0, state.terminal_size.0, state.terminal_size.1);
    let ui::ShellLayout::Full { main, .. } = state.shell_layout_for(area) else {
        panic!("full layout");
    };
    let layout = ui::system_status_layout(main, &state.to_system_status_view_model().unwrap());
    let panel = layout.diagnostics_content.unwrap().detail_panel;
    let model = state.to_diagnostics_view_model();
    assert!(model.can_view_details);
    assert!(model.selected_check().unwrap().detail.contains("Detail 79"));
    let (track, count, viewport) = ui::diagnostics_detail_scroll_metrics(panel, &model);
    assert!(
        count > viewport,
        "panel={panel:?} lines={count} viewport={viewport}"
    );
    state.apply_input(InputEvent::mouse_down(
        PointerButton::Left,
        (track.x, track.y),
    ));
    state.apply_input(InputEvent::mouse_drag(
        PointerButton::Left,
        (track.x + 2, track.bottom() + 2),
    ));
    state.apply_input(InputEvent::mouse_up(
        PointerButton::Left,
        (track.x + 2, track.bottom() + 2),
    ));
    assert_eq!(
        state.pages.diagnostics.diagnostics_detail_scroll,
        count - viewport
    );
    assert!(state.pages.diagnostics.diagnostics_detail_drag.is_none());
    assert_eq!(state.to_diagnostics_view_model().selected_check, 0);
    state.select_diagnostics_index(0);
    assert_eq!(state.pages.diagnostics.diagnostics_detail_scroll, 0);
}

#[test]
fn diagnostics_repair_toolbar_opens_preview_only_after_matching_release() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut state = state(UserRole::Admin);
    state.open_diagnostics();
    let theme = ui::TundraTheme::default_dark();
    let buttons = ui::components::ButtonFrame::new(None, None, &theme);
    let mut context = ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
    context.buttons = Some(buttons.clone());
    let area = Rect::new(0, 0, state.terminal_size.0, state.terminal_size.1);
    let ui::ShellLayout::Full { main, .. } = state.shell_layout_for(area) else {
        panic!("full layout");
    };
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal
        .draw(|frame| {
            ui::render_system_status_content(
                frame,
                main,
                &state.to_system_status_view_model().unwrap(),
                &context,
            )
        })
        .unwrap();
    state.button_regions = buttons.regions();
    let region = state
        .button_regions
        .iter()
        .find(|region| region.id.as_str() == "diagnostics.toolbar.102")
        .unwrap();
    let point = (region.area.x, region.area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(
        state
            .pages
            .diagnostics
            .diagnostics_repair_preview
            .is_empty()
    );
    state.apply_input(InputEvent::mouse_drag(PointerButton::Left, (0, 0)));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(
        state
            .pages
            .diagnostics
            .diagnostics_repair_preview
            .is_empty()
    );
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(state.pages.diagnostics.diagnostics_repair_preview.len(), 1);
}

#[test]
fn background_diagnostics_button_cannot_become_a_modal_shortcut() {
    let mut state = state(UserRole::Admin);
    state.open_diagnostics();
    state.button_regions.push(ui::components::ButtonRegion {
        id: "diagnostics.toolbar.114".into(),
        area: Rect::new(10, 25, 12, 1),
        disabled: false,
    });
    state.notify_modal(
        "Confirm",
        "Choose an action",
        ui::NotificationTone::Warning,
        vec![ShellNotificationAction::new("respond", "Respond").with_shortcut(InputKey::Char('r'))],
    );
    let press = InputEvent::mouse_down(PointerButton::Left, (11, 25));
    assert_eq!(state.normalize_shell_navigation_input(press.clone()), press);
    assert!(state.notification_has_active_modal());
}

#[test]
fn probed_graphics_protocol_controls_terminal_diagnostic_status() {
    let mut snapshot = terminal_snapshot(diagnostic_service::DiagnosticStatus::Pass);
    apply_terminal_graphics_check(
        &mut snapshot,
        Some(&ui::TerminalGraphicsProbeStatus::Unsupported),
    );
    let check = &snapshot.checks[0];
    assert_eq!(
        check.status,
        diagnostic_service::DiagnosticStatus::Unsupported
    );
    assert!(check.summary.contains("Unsupported"));
    assert!(check.remediation.is_none());

    apply_terminal_graphics_check(
        &mut snapshot,
        Some(&ui::TerminalGraphicsProbeStatus::NoResponse {
            reason: "query timeout".to_string(),
        }),
    );
    let check = &snapshot.checks[0];
    assert_eq!(check.status, diagnostic_service::DiagnosticStatus::Warning);
    assert!(check.summary.contains("no response"));
    assert!(check.remediation.is_some());

    apply_terminal_graphics_check(
        &mut snapshot,
        Some(&ui::TerminalGraphicsProbeStatus::Verified(
            ui::EditorGraphicsProtocol::Sixel,
        )),
    );
    let check = &snapshot.checks[0];
    assert_eq!(check.status, diagnostic_service::DiagnosticStatus::Pass);
    assert!(check.summary.contains("Sixel graphics protocol verified"));
    assert!(check.remediation.is_none());
}

#[test]
fn startup_graphics_policy_only_warns_for_unverified_protocols() {
    let new_state = || {
        ShellSession::new_with_startup(
            ShellLaunchConfig::default(),
            (120, 30),
            ShellStartupState::clean(
                PlatformKind::Windows,
                PlatformCapabilities::native_supported(),
            ),
        )
    };
    let mut unsupported = new_state();
    unsupported.terminal_capabilities.color = ui::ColorCapability::Ansi;
    unsupported
        .apply_terminal_graphics_startup_policy(&ui::TerminalGraphicsProbeStatus::Unsupported);
    unsupported.warn_if_full_color_unavailable();
    assert_eq!(
        unsupported
            .to_notification_view_model()
            .expect("unsupported notification")
            .title,
        "Terminal graphics unsupported"
    );
    unsupported.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(
        unsupported.to_notification_view_model().unwrap().title,
        "Full color unavailable"
    );
    unsupported.apply_input(InputEvent::from_key_label("Enter"));
    assert!(unsupported.to_notification_view_model().is_none());

    let mut no_response = new_state();
    no_response.apply_terminal_graphics_startup_policy(
        &ui::TerminalGraphicsProbeStatus::NoResponse {
            reason: "query timeout".to_string(),
        },
    );
    let notice = no_response
        .to_notification_view_model()
        .expect("no-response notification");
    assert_eq!(notice.title, "No terminal graphics response");
    assert!(notice.message.contains("Continuing with the current theme"));

    let mut verified = new_state();
    verified.apply_terminal_graphics_startup_policy(&ui::TerminalGraphicsProbeStatus::Verified(
        ui::EditorGraphicsProtocol::Kitty,
    ));
    assert!(verified.to_notification_view_model().is_none());
}

#[test]
fn unsupported_custom_theme_warns_and_keeps_the_theme() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tundra-terminal-custom-theme-{}-{nonce}",
        std::process::id()
    ));
    ui::restore_default_theme(&root).expect("restore theme fixture");
    std::fs::rename(
        root.join("themes").join(ui::DEFAULT_THEME_ID),
        root.join("themes").join("custom"),
    )
    .expect("rename theme fixture");
    let custom_assets =
        ui::RuntimeAsciiAssets::load_with_root(&root, "custom").expect("load custom theme");
    let startup = ShellStartupState::clean(
        platform::PlatformKind::Windows,
        platform::PlatformCapabilities::native_supported(),
    );
    let mut state = ShellSession::new_with_startup_and_assets(
        ShellLaunchConfig::default(),
        (120, 30),
        startup,
        custom_assets,
    );

    // This theme-only fixture intentionally omits locale files. Acknowledge their
    // startup recovery before checking the separate terminal graphics warning.
    state.notification_dismiss_modal_by_key("shell.resource-recovery");
    state.apply_terminal_graphics_startup_policy(&ui::TerminalGraphicsProbeStatus::Unsupported);

    let notice = state
        .to_notification_view_model()
        .expect("custom theme warning");
    assert!(notice.message.contains("Continuing with the current theme"));
    platform::cleanup_temp_path(&root).expect("clean fixture");
}

#[test]
fn unsupported_default_image_mode_is_persisted_as_ascii_at_startup() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tundra-terminal-icon-fallback-{}-{nonce}",
        std::process::id()
    ));
    let paths = platform::build_windows_app_paths(
        root.join("roaming"),
        root.join("local"),
        root.join("temp"),
    )
    .expect("test app paths");
    let storage = StorageManager::open(paths).expect("test storage").manager;
    let session = seed_system_profile(
        &storage,
        "AdminUser",
        storage::AppearanceConfig {
            icon_display_mode: storage::IconDisplayMode::Image,
            ..Default::default()
        },
    );
    let mut state = ShellSession::new_with_startup(
        ShellLaunchConfig::default(),
        (120, 30),
        ShellStartupState::clean(
            PlatformKind::Macos,
            PlatformCapabilities::native_supported(),
        ),
    );
    state.storage_manager = Some(storage.clone());
    state.attach_system_session(session.clone());
    state.apply_terminal_graphics_startup_policy(&ui::TerminalGraphicsProbeStatus::Unsupported);

    let user = storage.load_profile("AdminUser").unwrap().unwrap();
    assert_eq!(
        user.appearance.icon_display_mode,
        storage::IconDisplayMode::Ascii
    );
    assert_eq!(
        state
            .app
            .active_appearance()
            .expect("active appearance")
            .icon_display_mode,
        storage::IconDisplayMode::Ascii
    );

    for probe in [
        ui::TerminalGraphicsProbeStatus::Unsupported,
        ui::TerminalGraphicsProbeStatus::NoResponse {
            reason: "timeout".into(),
        },
    ] {
        let mut restarted = ShellSession::new(ShellLaunchConfig::default(), (120, 30));
        restarted.storage_manager = Some(storage.clone());
        restarted.attach_system_session(session.clone());
        restarted.apply_terminal_graphics_startup_policy(&probe);
        assert!(restarted.to_notification_view_model().is_none());
    }

    platform::cleanup_temp_path(&root).expect("clean fixture");
}

#[test]
fn first_setup_keeps_all_steps_free_of_graphics_dialogs() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (120, 30));
    state.set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    for step in [
        ui::SetupStep::LanguageTime,
        ui::SetupStep::ThemeFrame,
        ui::SetupStep::IconsMotion,
    ] {
        state.pages.setup.set_step(step);
        state.apply_terminal_graphics_startup_policy(&ui::TerminalGraphicsProbeStatus::Unsupported);
        assert!(state.to_notification_view_model().is_none());
    }
}

fn install_temporary_storage(state: &mut ShellSession) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tundra-shell-diagnostics-storage-{}-{nonce}",
        std::process::id()
    ));
    let app_paths = platform::AppPaths::from_parts(
        root.join("config.toml"),
        root.join("state"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
    .unwrap();
    state.storage_manager = Some(StorageManager::open(app_paths).unwrap().manager);
    root
}

#[test]
fn copied_report_uses_only_authorized_diagnostic_details() {
    for role in [UserRole::Guest, UserRole::User, UserRole::Admin] {
        let mut state = state(role);
        let _language = i18n::enter_snapshot(state.language_snapshot());
        state.copy_diagnostics_summary();
        let copied = state.text_clipboard().read().unwrap();
        assert!(copied.contains("Data path"));
        assert_eq!(
            copied.contains("/private/example/data"),
            role != UserRole::Guest
        );
        assert_eq!(
            copied.contains("Application path needs attention"),
            role == UserRole::Guest
        );
    }
}

#[test]
fn system_users_can_read_and_repair_application_diagnostics() {
    let mut user_state = state(UserRole::User);
    let (private_log_directory, private_log_path) = temporary_document("private.log", b"private");
    update_diagnostics_snapshot(&mut user_state, |snapshot| {
        snapshot
            .logs
            .push(log_file(private_log_path, "private.log"));
        snapshot.checks[0].summary = "/private/example/data cannot be opened".to_string();
    });
    let user = user_state.to_diagnostics_view_model();
    assert!(user.can_view_details);
    assert!(user.can_repair);
    assert!(user.checks[0].summary.contains("/private/example/data"));
    assert!(user.checks[0].detail.contains("/private/example/data"));
    assert_eq!(user.logs[0].relative_path, "private.log");

    let mut admin_state = state(UserRole::Admin);
    let user_logs = user_state.app.diagnostics_snapshot().unwrap().logs.clone();
    update_diagnostics_snapshot(&mut admin_state, |snapshot| {
        snapshot.logs = user_logs;
    });
    let admin = admin_state.to_diagnostics_view_model();
    assert!(admin.can_view_details);
    assert!(admin.can_repair);
    assert!(admin.checks[0].detail.contains("/private/example/data"));
    assert_eq!(admin.logs[0].relative_path, "private.log");
    std::fs::remove_dir_all(private_log_directory).unwrap();
}

#[test]
fn diagnostics_log_opens_read_only_in_editor_and_returns_to_logs() {
    let (directory, path) = temporary_document("application.log", b"first\nsecond\n");
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot
            .logs
            .push(log_file(path.clone(), "application.log"));
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    let editor_tasks = TestEditorTaskDriver::install(&mut state);

    let platform = platform::mock::UnsupportedPlatform;
    state.open_selected_diagnostics_report(&platform);
    editor_tasks.complete_next_load(&mut state);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    let editor = state.app.editor_state().unwrap();
    assert!(editor.is_read_only());
    assert_eq!(editor.source_buffer().as_deref(), Some("first\nsecond\n"));
    assert!(state.pages.editor.editor_read_session.is_some());

    state.handle_editor_paste("mutating paste".to_string());
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("first\nsecond\n")
    );
    assert!(!state.app.editor_state().unwrap().is_dirty());
    let log_page = state.active_page_id();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('n'),
            InputModifiers {
                control: true,
                ..InputModifiers::none()
            },
            InputPhase::Press,
        ),
        &platform,
    );
    assert_ne!(state.active_page_id(), log_page);
    state.handle_editor_paste("new document".into());
    assert_eq!(state.app.editor_state().unwrap().source(), "new document");
    state.finish_editor_close(true);
    assert_eq!(state.active_page_id(), log_page);
    assert_eq!(
        state.app.editor_state().unwrap().source(),
        "first\nsecond\n"
    );

    state.request_editor_close(&platform);
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(state.to_logs_view_model().category, ui::LogsCategory::Ux);
    assert_eq!(
        state.pages.diagnostics.diagnostics_tab,
        ui::DiagnosticsTab::Logs
    );
    assert!(state.app.editor_state().is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_log_reload_replaces_only_after_a_successful_read() {
    let (directory, path) = temporary_document("reload.log", b"before\n");
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.logs.push(log_file(path.clone(), "reload.log"));
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    let editor_tasks = TestEditorTaskDriver::install(&mut state);
    state.open_selected_diagnostics_report(&platform::mock::UnsupportedPlatform);
    editor_tasks.complete_next_load(&mut state);

    std::fs::write(&path, b"before\nafter\n").unwrap();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('r'),
            InputModifiers::none(),
            InputPhase::Press,
        ),
        &platform::mock::UnsupportedPlatform,
    );
    editor_tasks.complete_next_load(&mut state);
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("before\nafter\n")
    );

    std::fs::remove_file(&path).unwrap();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('r'),
            InputModifiers::none(),
            InputPhase::Press,
        ),
        &platform::mock::UnsupportedPlatform,
    );
    editor_tasks.complete_next_load(&mut state);
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("before\nafter\n")
    );
    assert!(
        state
            .pages
            .common
            .error_message
            .as_ref()
            .unwrap()
            .render_current()
            .contains("Could not reload")
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_log_reload_preserves_bottom_or_clamps_the_previous_scroll() {
    let before = (0..100)
        .map(|index| format!("before-{index}\n"))
        .collect::<String>();
    let (directory, path) = temporary_document("scroll.log", before.as_bytes());
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.logs.push(log_file(path.clone(), "scroll.log"));
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    let platform = platform::mock::UnsupportedPlatform;
    let editor_tasks = TestEditorTaskDriver::install(&mut state);
    state.open_selected_diagnostics_report(&platform);
    editor_tasks.complete_next_load(&mut state);

    let editor_layout = |state: &ShellSession| {
        let area = Rect::new(0, 0, state.terminal_size.0, state.terminal_size.1);
        let editor_area = match ui::compute_shell_layout(area) {
            ui::ShellLayout::Compact(compact) => compact,
            ui::ShellLayout::Full { main, .. } => main,
        };
        ui::editor_layout(editor_area, &state.to_editor_view_model())
    };
    let layout = editor_layout(&state);
    assert_eq!(
        layout.visible_start,
        layout
            .document_line_count
            .saturating_sub(layout.visible_capacity)
    );

    state.app.dispatch_at(
        crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::SelectAll),
        Instant::now(),
    );
    let _ = state.app.take_editor_effects();
    let appended = format!("{before}after-100\nafter-101\n");
    std::fs::write(&path, appended).unwrap();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('r'),
            InputModifiers::none(),
            InputPhase::Press,
        ),
        &platform,
    );
    editor_tasks.complete_next_load(&mut state);
    let layout = editor_layout(&state);
    assert_eq!(
        layout.visible_start,
        layout
            .document_line_count
            .saturating_sub(layout.visible_capacity)
    );
    assert!(state.app.editor_state().unwrap().selection.is_none());

    let mut viewport = state.app.editor_state().unwrap().viewport;
    viewport.top_line = 2;
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetEditorViewport(viewport),
        Instant::now(),
    );
    std::fs::write(&path, before).unwrap();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('r'),
            InputModifiers::none(),
            InputPhase::Press,
        ),
        &platform,
    );
    editor_tasks.complete_next_load(&mut state);
    assert_eq!(state.app.editor_state().unwrap().viewport.top_line, 2);
    state.request_editor_close(&platform);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_log_editor_loads_a_single_long_line_in_full() {
    let contents = vec![b'x'; 5 * 1024 * 1024 + 137];
    let (directory, path) = temporary_document("large.log", &contents);
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.logs.push(log_file(path, "large.log"));
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    let editor_tasks = TestEditorTaskDriver::install(&mut state);

    state.open_selected_diagnostics_report(&platform::mock::UnsupportedPlatform);
    editor_tasks.complete_next_load(&mut state);

    let source = state.app.editor_state().unwrap().source_buffer().unwrap();
    assert_eq!(source.len(), contents.len());
    assert_eq!(source.as_bytes(), contents);
    let session = state.pages.editor.editor_read_session.as_ref().unwrap();
    assert_eq!(session.total_bytes, contents.len() as u64);
    state.request_editor_close(&platform::mock::UnsupportedPlatform);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_viewer_never_replaces_an_existing_unsaved_editor_document() {
    let (directory, path) = temporary_document("blocked.log", b"diagnostic\n");
    let mut state = state(UserRole::Admin);
    state.enter_screen(ShellScreen::Editor);
    let original = state.active_page_id();
    let mut editor = EditorState::new();
    editor.apply(document_engine::EditorCommand::InsertText(
        "unsaved".to_string(),
    ));
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetEditorState(Some(editor)),
        Instant::now(),
    );
    state.enter_screen(ShellScreen::SystemStatus);
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetDiagnosticsSnapshot(Some(snapshot())),
        Instant::now(),
    );
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.logs.push(log_file(path, "blocked.log"));
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    let driver = TestEditorTaskDriver::install(&mut state);
    state.open_selected_diagnostics_report(&platform::mock::UnsupportedPlatform);
    driver.complete_next_load(&mut state);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_ne!(state.active_page_id(), original);
    assert!(state.pages.editor.editor_read_session.is_some());
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "diagnostic\n"
    );
    state
        .with_page_context(original, |state| {
            let editor = state.app.editor_state().unwrap();
            assert!(editor.is_dirty());
            assert_eq!(editor.export_text(), "unsaved");
            assert!(state.pages.editor.editor_read_session.is_none());
        })
        .expect("original editor stays open");
    state.request_editor_close(&platform::mock::UnsupportedPlatform);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn incident_prefers_text_report_and_falls_back_to_json_in_read_only_editor() {
    let (directory, text_path) = temporary_document("incident.txt", b"text report\n");
    let json_path = directory.join("incident.json");
    std::fs::write(&json_path, b"{\"source\":\"json\"}\n").unwrap();
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.incidents.push(watchdog::IncidentReportSummary {
            incident_id: "incident-1".to_string(),
            occurred_at: Utc::now(),
            kind: watchdog::IncidentKind::Error,
            severity: watchdog::IncidentSeverity::Error,
            app: None,
            component: Some("test".to_string()),
            boundary: "test".to_string(),
            summary: "test incident".to_string(),
            recovery: watchdog::RecoveryOutcome::Pending,
            json_report_path: json_path.clone(),
            text_report_path: Some(text_path.clone()),
        })
    });
    state.open_diagnostics();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Incidents);
    let platform = platform::mock::UnsupportedPlatform;
    let editor_tasks = TestEditorTaskDriver::install(&mut state);

    state.open_selected_diagnostics_report(&platform);
    editor_tasks.complete_next_load(&mut state);
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("text report\n")
    );
    assert!(state.app.editor_state().unwrap().is_read_only());
    assert_eq!(state.app.editor_state().unwrap().viewport.top_line, 0);
    std::fs::write(&text_path, b"updated text report\n").unwrap();
    state.handle_editor_key(
        KeyInput::with_phase(
            InputKey::Char('r'),
            InputModifiers::none(),
            InputPhase::Press,
        ),
        &platform,
    );
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("text report\n")
    );
    state.request_editor_close(&platform);

    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.incidents[0].text_report_path = None;
    });
    state.open_selected_diagnostics_report(&platform);
    editor_tasks.complete_next_load(&mut state);
    assert!(
        state.app.editor_state().is_some(),
        "JSON incident should load: {:?}",
        state.pages.common.error_message
    );
    assert_eq!(
        state.app.editor_state().unwrap().source_buffer().as_deref(),
        Some("{\"source\":\"json\"}\n")
    );
    state.request_editor_close(&platform);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_rescan_preserves_log_selection_by_relative_path() {
    let (directory, first_path) = temporary_document("first.log", b"first\n");
    let second_path = directory.join("second.log");
    std::fs::write(&second_path, b"second\n").unwrap();
    let first = log_file(first_path, "first.log");
    let second = log_file(second_path, "nested/second.log");
    let mut state = state(UserRole::Admin);
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.logs = vec![first.clone(), second.clone()];
    });
    state.pages.diagnostics.diagnostics_selected_log = 1;

    let mut replacement = snapshot();
    replacement.logs = vec![second, first];
    state.install_diagnostics_snapshot(replacement);

    assert_eq!(state.pages.diagnostics.diagnostics_selected_log, 0);
    assert_eq!(
        state.app.diagnostics_snapshot().unwrap().logs[0].relative_path,
        std::path::PathBuf::from("nested/second.log")
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn diagnostics_navigation_only_exposes_health() {
    let mut state = state(UserRole::User);
    state.open_diagnostics();
    for key in ["Tab", "Right", "Left"] {
        assert_eq!(
            state.route_diagnostics_key(&KeyInput::from_label(key)).1,
            ShellCommand::Noop
        );
    }
    assert_eq!(
        state.route_diagnostics_key(&KeyInput::from_label("e")).1,
        ShellCommand::RecordInput
    );
    state.set_diagnostics_tab(ui::DiagnosticsTab::Logs);
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(state.to_logs_view_model().category, ui::LogsCategory::Ux);
}

#[test]
fn diagnostics_opens_log_directory_in_explorer_and_returns_on_close() {
    let mut state = state(UserRole::Admin);
    let root = install_temporary_storage(&mut state);
    let logs_path = state
        .storage_manager
        .as_ref()
        .unwrap()
        .layout()
        .logs_path
        .clone();
    std::fs::write(logs_path.join("application.log"), b"application\n").unwrap();
    state.open_diagnostics();

    state.open_diagnostics_logs_in_explorer(&platform::mock::UnsupportedPlatform);

    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(
        state.pages.explorer.explorer_purpose,
        ExplorerPurpose::DiagnosticsLogs
    );
    assert_eq!(state.app.explorer_state().unwrap().current_path, logs_path);
    assert!(
        state
            .app
            .explorer_state()
            .unwrap()
            .entries
            .iter()
            .any(|entry| entry.name == "application.log")
    );

    state.close_explorer();

    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::SystemStatus
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn diagnostics_log_directory_explorer_requires_detail_permission() {
    let mut state = state(UserRole::User);
    state.open_diagnostics();

    state.open_diagnostics_logs_in_explorer(&platform::mock::UnsupportedPlatform);

    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
    assert!(
        state
            .app
            .notification_center()
            .alert()
            .is_some_and(|message| message.render_current().contains("Only administrators"))
    );
}

#[test]
fn diagnostics_navigation_and_repair_preview_are_modal() {
    let mut state = state(UserRole::Admin);
    state.open_diagnostics();
    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
    assert_eq!(
        state.pages.system_status.system_status_tab,
        ui::SystemStatusTab::Health
    );

    state.preview_selected_diagnostics_repair();
    assert_eq!(state.pages.diagnostics.diagnostics_repair_preview.len(), 1);
    assert_eq!(
        state.focus_order(),
        vec![ShellComponent::DiagnosticsRepairDialog]
    );

    state.cancel_diagnostics_repair_preview();
    state.set_diagnostics_tab(ui::DiagnosticsTab::Incidents);
    assert_eq!(
        state.pages.diagnostics.diagnostics_tab,
        ui::DiagnosticsTab::Incidents
    );
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(
        state.to_logs_view_model().level_filter,
        i18n::tr!("ui-logs-level-critical")
    );
    state.handle_logs_key(&KeyInput::from_label("Esc"));
    state.close_diagnostics();
    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
    assert_eq!(
        state.pages.system_status.system_status_tab,
        ui::SystemStatusTab::Overview
    );
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::SystemStatus
    );
}

#[test]
fn diagnostics_close_returns_to_its_actual_parent() {
    let mut state = state(UserRole::Admin);
    state.set_navigation_path(vec![ShellScreen::Settings, ShellScreen::Diagnostics]);
    state.pages.common.focused_component = ShellComponent::Diagnostics;

    state.close_diagnostics();

    assert_eq!(state.active_screen(), ShellScreen::Settings);
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::Settings
    );
}

#[test]
fn diagnostics_repair_preview_and_restart_required_view_offer_restart() {
    let mut state = state(UserRole::Admin);
    state.open_diagnostics();
    state.preview_selected_diagnostics_repair();

    let (_, preview_command) = state.route_key_input(&KeyInput::from_label("r"));
    assert_eq!(preview_command, ShellCommand::Restart);

    let area = Rect::new(0, 0, state.terminal_size.0, state.terminal_size.1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Diagnostics restart test requires a full layout");
    };
    let model = state.to_diagnostics_view_model();
    let layout = ui::diagnostics_layout(main, &model);
    let restart = layout.repair_dialog.expect("repair preview").restart;
    let (_, mouse_command) = state.route_diagnostics_mouse(
        MouseInput::down(restart.x, restart.y, PointerButton::Left),
        Some(ShellComponent::DiagnosticsRepairDialog),
    );
    assert_eq!(mouse_command, ShellCommand::Restart);

    state.cancel_diagnostics_repair_preview();
    state.diagnostics_restart_required = true;
    let (_, required_command) = state.route_key_input(&KeyInput::from_label("Enter"));
    assert_eq!(required_command, ShellCommand::Restart);
}

#[test]
fn diagnostics_scrollbar_thumb_drags_to_the_end_without_moving_selection() {
    let mut state = state(UserRole::Admin);
    let template = state.app.diagnostics_snapshot().unwrap().checks[0].clone();
    update_diagnostics_snapshot(&mut state, |snapshot| {
        snapshot.checks = (0..40)
            .map(|index| {
                let mut check = template.clone();
                check.id = format!("check-{index}");
                check.label = format!("Check {index}");
                check
            })
            .collect();
    });
    state.open_diagnostics();

    let area = Rect::new(0, 0, state.terminal_size.0, state.terminal_size.1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Diagnostics scrollbar test requires a full layout");
    };
    let layout = ui::system_status_layout(
        main,
        &state
            .to_system_status_view_model()
            .expect("system status model"),
    );
    let scrollbar = layout
        .diagnostics_content
        .expect("integrated diagnostics content")
        .list_scrollbar
        .expect("overflowing Diagnostics scrollbar");
    let grab = (
        scrollbar.thumb.x,
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let bottom = (
        scrollbar.track.x,
        scrollbar.track.bottom().saturating_sub(1),
    );
    let platform = platform::mock::UnsupportedPlatform;

    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, bottom),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, bottom), &platform);

    let model = state.to_diagnostics_view_model();
    let final_layout = ui::system_status_layout(
        main,
        &state
            .to_system_status_view_model()
            .expect("system status model"),
    )
    .diagnostics_content
    .expect("integrated diagnostics content");
    assert_eq!(model.selected_check, 0);
    assert!(model.list_window_is_explicit);
    assert_eq!(
        final_layout.visible_start,
        model
            .item_count()
            .saturating_sub(final_layout.visible_capacity)
    );

    let scrollbar = final_layout
        .list_scrollbar
        .expect("Diagnostics scrollbar after dragging down");
    let grab = (
        scrollbar.thumb.x,
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let top = (scrollbar.track.x, scrollbar.track.y);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(InputEvent::mouse_drag(PointerButton::Left, top), &platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, top), &platform);

    let model = state.to_diagnostics_view_model();
    assert_eq!(model.selected_check, 0);
    assert!(model.list_window_is_explicit);
    assert_eq!(ui::diagnostics_layout(main, &model).visible_start, 0);
}

#[test]
fn restart_requirement_disables_follow_up_repairs() {
    let mut state = state(UserRole::Admin);
    state.diagnostics_restart_required = true;

    let model = state.to_diagnostics_view_model();
    assert!(model.restart_required);
    assert!(!model.can_repair);

    assert!(state.diagnostics_restart_required);
    assert!(state.auth_session().is_some());
}

#[test]
fn notification_panel_opens_the_recorded_report_read_only_and_preserves_it_on_clear() {
    use ui::NotificationPanelAction as Action;
    let (directory, path) = temporary_document("previous.txt", b"previous session\n");
    for role in [UserRole::Guest, UserRole::Admin] {
        let mut state = state(role);
        while state.notification_dismiss_active_modal_without_response() {}
        state.latest_watchdog_report = Some(directory.join("different.txt"));
        state.previous_session_report(true, Some(path.clone()));
        assert!(!state.notification_has_active_modal());
        state.open_status_details();
        let card = state
            .to_notification_view_model()
            .unwrap()
            .panel
            .unwrap()
            .cards
            .remove(0);
        assert_eq!(card.open_log, state.diagnostics_can_view_details());
        let driver = TestEditorTaskDriver::install(&mut state);
        state.activate_panel_action(Action::Open(card.id));
        if card.open_log {
            driver.complete_next_load(&mut state);
            let doc = state.app.editor_state().unwrap();
            assert!(doc.is_read_only());
            assert_eq!(doc.export_text(), "previous session\n");
            state.open_status_details();
        } else {
            assert!(state.status_details_visible());
            assert!(state.app.editor_state().is_none());
        }
        state.activate_panel_action(Action::Clear(card.id));
        assert!(state.notification_history.panel(true).cards.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous session\n");
    }
    std::fs::remove_dir_all(directory).unwrap();
}
