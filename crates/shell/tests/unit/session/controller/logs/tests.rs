use super::*;
use tundra_sdk::logs::Filters;

#[test]
fn opening_a_managed_log_document_keeps_the_logs_page_and_its_filters() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.window_owner = window_launch::WindowOwner::View(WindowApplication::Logs);
    let owner = state.active_page_id();
    state.pages.logs.logs_state.selected = 2;
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        module: Some("testing".into()),
        ..Default::default()
    }));
    state.pages.logs.app_mut().update(Event::NextTime);
    state.pages.logs.logs_state.last_document = Some(LogDocumentSelection::Events);

    state.show_logs_document(PathBuf::from("filtered.jsonl"));

    assert_eq!(state.active_page_id(), owner);
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(state.pages.logs.logs_state.selected, 2);
    let Some(WindowRequest::Open {
        launch:
            WindowLaunch::EditorReport {
                log: true,
                source: Some(source),
                ..
            },
        ..
    }) = state.window_launches.pop_front()
    else {
        panic!("the Logs page should request an Editor window");
    };
    assert_eq!(source.query.module.as_deref(), Some("testing"));
    assert_eq!(source.hours, Some(1));
    assert_eq!(source.selection, Some(LogDocumentSelection::Events));
}

#[test]
fn compact_log_times_use_the_configured_timezone_and_keep_full_source_timestamps() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetClockTimezone {
            timezone_id: Some("Asia/Shanghai".into()),
            synchronized_utc: None,
        },
        Instant::now(),
    );
    let mut event = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Info,
        runtime_log::LogPhase::Observed,
        "read complete",
    );
    event.timestamp = chrono::DateTime::parse_from_rfc3339("2026-10-19T07:34:56Z")
        .unwrap()
        .with_timezone(&Utc);
    state.pages.logs.logs_state.snapshot.result.events = vec![event];
    state.update_log_records(0);
    let model = state.to_logs_view_model();
    assert_eq!(model.events[0].time_label, "15:34:56");
    assert!(model.events[0].timestamp.starts_with("2026-10-19T07:34:56"));
}

#[test]
fn log_details_use_the_selected_language_and_keep_native_values() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let mut event = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext {
            run_id: Some("session-42".into()),
            operation_id: Some("op-5".into()),
            task_id: Some("task-1".into()),
            ..Default::default()
        },
        LogLevel::Error,
        runtime_log::LogPhase::Failed,
        "open",
    );
    event.error_code = Some("EACCES".into());
    event.os_error_code = Some(13);
    event.error_chain = vec!["open".into(), "denied".into()];
    event.source_path = Some("文档/a".into());
    event.target_path = Some("文档/b".into());
    event.timestamp_note = Some("UTC+8".into());
    state.pages.logs.logs_state.snapshot.result.events = vec![event];
    state.update_log_records(0);
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for (language, phase, note) in [
        ("en-US", "Phase: Failed", "Time note: UTC+8"),
        ("zh-CN", "阶段：失败", "时间说明：UTC+8"),
    ] {
        state.language =
            crate::session::localization::PreparedLanguage::load(&assets, language).snapshot;
        let detail = &state.to_logs_display_model().events[0].detail;
        for expected in [
            phase,
            note,
            "session-42",
            "op-5",
            "task-1",
            "EACCES",
            "13",
            "open → denied",
            "文档/a",
            "文档/b",
        ] {
            assert!(detail.contains(expected), "{expected} in {detail}");
        }
        assert!(!detail.contains("Some("));
    }
}

#[test]
fn log_display_model_prepares_details_only_for_the_selected_event() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let logs = &mut state.pages.logs.logs_state;
    logs.snapshot.result.events = (0..1_000)
        .map(|index| {
            let context = runtime_log::LogContext {
                operation_id: Some(format!("operation-{index}")),
                ..Default::default()
            };
            runtime_log::RuntimeLogEvent::new(
                context,
                LogLevel::Info,
                runtime_log::LogPhase::Observed,
                "read complete",
            )
        })
        .collect();
    logs.selected = 500;
    state.update_log_records(0);
    let display = state.to_logs_display_model();
    assert_eq!(display.events.len(), 1_000);
    assert_eq!(
        display
            .events
            .iter()
            .filter(|event| !event.detail.is_empty())
            .count(),
        1
    );
    assert!(display.events[500].detail.contains("operation-500"));
    let complete = state.to_logs_view_model();
    assert_eq!(display.events[500], complete.events[500]);
    assert!(complete.events[499].detail.contains("operation-499"));
}

fn pending_snapshot(state: &mut ShellSession, text: &str) -> LogsJob {
    let mut snapshot = LogsSnapshot::default();
    snapshot
        .result
        .events
        .push(runtime_log::RuntimeLogEvent::new(
            runtime_log::LogContext::default(),
            LogLevel::Info,
            runtime_log::LogPhase::Observed,
            text,
        ));
    let job = LogsJob(Arc::new(LogsJobShared {
        id: PageInstanceId::new().get(),
        cancelled: Arc::new(AtomicBool::new(false)),
        result: Mutex::new(Some(LogsJobResult::Snapshot(snapshot))),
        worker: Mutex::new(None),
        background: state.pages.logs.logs_state.background_refresh,
    }));
    state.register_logs_job(&job);
    state.pages.logs.logs_state.job = Some(job.clone());
    job
}

#[test]
fn successful_log_refreshes_keep_the_content_geometry_stable_without_idle_feedback() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.notify_status(i18n::msg!("shell-logs"));
    let area = Rect::new(0, 0, 120, 40);
    for background in [false, true, true] {
        state.pages.logs.logs_state.background_refresh = background;
        pending_snapshot(&mut state, "read complete");
        let before = ui::logs_layout(area, &state.to_logs_view_model());
        state.poll_logs_tasks();
        let model = state.to_logs_view_model();
        let after = ui::logs_layout(area, &model);
        assert_eq!(before.content.list_panel, after.content.list_panel);
        assert_eq!(before.content.detail_panel, after.content.detail_panel);
        assert!(state.to_shell_chrome_view_model().status.error.is_none());
    }
}

#[test]
fn repeated_background_log_errors_are_reported_once_until_recovery() {
    use runtime_log::LogSourceState;
    let mut state = state(UserRole::User);
    state.enter_new_page(ShellScreen::Logs);
    state.pages.logs.logs_state.background_refresh = true;
    for (source, count) in [
        (LogSourceState::Unavailable, 1),
        (LogSourceState::Unavailable, 1),
        (LogSourceState::Ready, 1),
        (LogSourceState::Unavailable, 2),
    ] {
        let job = pending_snapshot(&mut state, "refresh");
        if let Some(LogsJobResult::Snapshot(snapshot)) = job.0.result.lock().unwrap().as_mut() {
            snapshot.result.state = source;
        }
        state.poll_logs_tasks();
        assert_eq!(state.notification_history.panel(false).cards.len(), count);
        assert_eq!(
            state.to_shell_chrome_view_model().status.error.is_some(),
            source != LogSourceState::Ready
        );
    }
}

#[test]
fn log_refresh_feedback_keeps_notices_and_non_ready_source_states() {
    use runtime_log::LogSourceState;

    let mut state = state(UserRole::User);
    let _language = i18n::enter_snapshot(state.language.clone());
    state.open_logs();
    let notice = "Showing a bounded tail of the file. Earlier records remain in the log file.";
    for source_state in [
        LogSourceState::Ready,
        LogSourceState::Partial,
        LogSourceState::PermissionDenied,
        LogSourceState::Unavailable,
        LogSourceState::Unsupported,
        LogSourceState::Cancelled,
    ] {
        let job = pending_snapshot(&mut state, "read complete");
        if let Some(LogsJobResult::Snapshot(snapshot)) = job.0.result.lock().unwrap().as_mut() {
            snapshot.result.state = source_state;
            snapshot.result.notices = vec![notice.into()];
        }
        state.poll_logs_tasks();
        let header = state.to_shell_chrome_view_model().status;
        let feedback = header.error.unwrap_or(header.status);
        let notice_label = i18n::tr!("app-logs-file-tail");
        if source_state == LogSourceState::Ready {
            assert_eq!(feedback, notice_label);
        } else {
            let label = i18n::tr!(match source_state {
                LogSourceState::Partial => "app-logs-state-partial",
                LogSourceState::PermissionDenied => "app-logs-state-permission",
                LogSourceState::Unavailable => "app-logs-state-unavailable",
                LogSourceState::Unsupported => "app-logs-state-unsupported",
                LogSourceState::Cancelled => "app-logs-state-cancelled",
                LogSourceState::Ready => unreachable!(),
            });
            assert_eq!(feedback, format!("{label} — {notice_label}"));
        }
    }
}

#[test]
fn covered_log_queries_preserve_each_pages_filter_and_result() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let first = state.active_page_id();
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        module: Some("first module".into()),
        ..Default::default()
    }));
    pending_snapshot(&mut state, "first result");
    state.open_logs();
    let second = state.active_page_id();
    assert_ne!(first, second);
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        module: Some("second module".into()),
        ..Default::default()
    }));
    pending_snapshot(&mut state, "second result");
    state.poll_logs_tasks();
    assert_eq!(state.active_page_id(), second);
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[0].message,
        "second result"
    );
    let hidden = &state.pages.logs.get(first).unwrap().logs_state;
    assert_eq!(hidden.snapshot.result.events[0].message, "first result");
    assert_eq!(
        state
            .pages
            .logs
            .get(first)
            .unwrap()
            .model()
            .filters
            .module
            .as_deref(),
        Some("first module")
    );
    state.close_page_instance(second);
    assert_eq!(
        state.logs_document_source().query.module.as_deref(),
        Some("first module")
    );
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[0].message,
        "first result"
    );
}

#[test]
fn closing_a_log_page_cancels_its_query_and_rejects_late_result() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let first = state.active_page_id();
    let job = pending_snapshot(&mut state, "late result");
    state.close_page_instance(first);
    assert!(job.0.cancelled.load(AtomicOrdering::Relaxed));
    state.open_logs();
    state.poll_logs_tasks();
    assert!(
        state
            .pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .is_empty()
    );
    assert_eq!(state.tasks.owner(TaskDomain::Logs, job.0.id), None);
}

#[test]
fn global_notification_releases_log_detail_scroll_capture() {
    let mut state = state(UserRole::User);
    state.pages.logs.logs_state.detail_scrollbar_grab = Some(0);
    state.notify_modal(
        "Notice",
        "Stop dragging",
        ui::NotificationTone::Info,
        vec![],
    );
    assert!(state.pages.logs.logs_state.detail_scrollbar_grab.is_none());
}

#[test]
fn paused_live_capture_keeps_the_view_and_counts_new_records() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    let old = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Info,
        runtime_log::LogPhase::Observed,
        "old",
    );
    state.pages.logs.logs_state.snapshot.result.events = vec![old.clone()];
    state.update_log_records(0);
    state.pause_log_following();
    state.pages.logs.logs_state.explicit_scroll = true;
    let new = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Info,
        runtime_log::LogPhase::Observed,
        "new",
    );
    let mut snapshot = LogsSnapshot::default();
    snapshot.result.events = vec![new, old];
    state.pages.logs.logs_state.job = Some(LogsJob(Arc::new(LogsJobShared {
        id: PageInstanceId::new().get(),
        cancelled: Arc::new(AtomicBool::new(false)),
        result: Mutex::new(Some(LogsJobResult::Snapshot(snapshot))),
        worker: Mutex::new(None),
        background: true,
    })));
    state.register_logs_job(&state.pages.logs.logs_state.job.clone().unwrap());
    state.poll_logs_tasks();
    assert_eq!(state.pages.logs.model().unread, 1);
    assert_eq!(state.pages.logs.logs_state.selected, 1);
    assert_eq!(state.pages.logs.logs_state.scroll, 1);
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[1].message,
        "old"
    );
    state.logs_follow_control();
    assert!(state.pages.logs.model().following);
    assert_eq!(
        (
            state.pages.logs.logs_state.selected,
            state.pages.logs.logs_state.scroll,
            state.pages.logs.model().unread
        ),
        (0, 0, 0)
    );
}

#[test]
fn logs_filter_uses_the_screen_keyboard_for_text_and_search() {
    use ui::ScreenKeyboardAction as Action;

    let tap = |state: &mut ShellSession, area: Rect| {
        assert!(!area.is_empty());
        let point = (area.x + area.width / 2, area.y + area.height / 2);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    };
    let tap_key = |state: &mut ShellSession, action: Action| {
        let button = state
            .input_keyboard_layout()
            .buttons
            .into_iter()
            .find(|button| button.action == action)
            .unwrap();
        tap(state, button.area);
    };
    let paste = |state: &mut ShellSession, value: &str| {
        state.text_clipboard().write(value.into()).unwrap();
        tap_key(state, Action::Paste);
        assert_eq!(
            state.last_command(),
            Some(&ShellCommand::LogsFormInput(InputEvent::Paste(
                value.into()
            )))
        );
    };

    let mut state = state(UserRole::Admin);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    assert!(state.keyboard_launcher_area().is_none());
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let filters = layout
        .controls
        .iter()
        .find(|control| control.target == ui::LogsHitTarget::Filters)
        .unwrap()
        .area;
    tap(&mut state, filters);

    let launcher = state
        .keyboard_launcher_area()
        .expect("the Unit field accepts text");
    tap(&mut state, launcher);
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    state.refresh_hit_map();
    assert!(state.input_keyboard_open());

    tap_key(&mut state, Action::Letter('s'));
    paste(&mut state, "shd.\nservice");
    let form = state.pages.logs.logs_state.filter_form.as_ref().unwrap();
    assert_eq!(form.fields[form.selected].id, "unit");
    assert_eq!(form.fields[form.selected].value, "sshd.service");

    let scope = form
        .fields
        .iter()
        .position(|field| field.id == "scope")
        .unwrap();
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let scope_area = layout
        .filter_form
        .unwrap()
        .fields
        .into_iter()
        .find(|(index, _)| *index == scope)
        .unwrap()
        .1;
    tap(&mut state, scope_area);
    assert!(state.input_keyboard_open());

    paste(&mut state, "user");
    let form = state.pages.logs.logs_state.filter_form.as_ref().unwrap();
    let choice = form.choice.as_ref().unwrap();
    assert_eq!(choice.field, scope);
    assert_eq!(choice.search, "user");
    tap_key(&mut state, Action::Enter);

    let form = state.pages.logs.logs_state.filter_form.as_ref().unwrap();
    assert!(form.choice.is_none());
    assert_eq!(form.fields[scope].value, "user");
    assert!(state.keyboard_launcher_area().is_none());
}

#[test]
fn visible_filters_button_applies_service_boot_and_file_choices() {
    let mut state = state(UserRole::Admin);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    press_log_control(&mut state, ui::LogsHitTarget::Filters);
    assert!(state.pages.logs.logs_state.filter_form.is_some());
    let form = state.pages.logs.logs_state.filter_form.as_mut().unwrap();
    form.fields
        .iter_mut()
        .find(|field| field.id == "unit")
        .unwrap()
        .value = "sshd.service".into();
    form.fields
        .iter_mut()
        .find(|field| field.id == "boot")
        .unwrap()
        .value = "-1".into();
    state.logs_apply_filter_form();
    assert_eq!(
        state.logs_document_source().query.systemd_unit.as_deref(),
        Some("sshd.service")
    );
    assert_eq!(
        state.logs_document_source().query.systemd_boot.as_deref(),
        Some("-1")
    );
    state.pages.logs.logs_state.job = None;
    state.logs_open_filter_form();
    let path = std::env::temp_dir().join("selected-system.log");
    state
        .pages
        .logs
        .logs_state
        .filter_form
        .as_mut()
        .unwrap()
        .fields
        .iter_mut()
        .find(|field| field.id == "file")
        .unwrap()
        .value = path.display().to_string();
    state.logs_apply_filter_form();
    assert_eq!(state.logs_document_source().query.file_path, Some(path));
    assert!(state.logs_document_source().query.systemd_unit.is_none());
    assert!(state.logs_document_source().query.systemd_boot.is_none());
}

#[test]
fn more_dialog_navigation_skips_disabled_actions_and_space_closes() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    key(&mut state, "F10");
    state.pages.logs.logs_state.more_selected = Some(3);
    key(&mut state, "Down");
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(6));
    key(&mut state, "Home");
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(0));
    key(&mut state, "End");
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(6));
    key(&mut state, "Tab");
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(0));
    state.pages.logs.logs_state.more_selected = Some(4);
    key(&mut state, "Enter");
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(4));
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);
    key(&mut state, "End");
    state.handle_logs_key(&KeyInput::new(InputKey::Space));
    assert!(state.pages.logs.logs_state.more_selected.is_none());
    assert_eq!(state.active_screen(), ShellScreen::Logs);
}

#[test]
fn more_dialog_blocks_stale_background_buttons_before_its_first_redraw() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let control = layout
        .controls
        .iter()
        .find(|control| control.target == ui::LogsHitTarget::Refresh)
        .unwrap();
    let region = state
        .logs_button_at((control.area.x, control.area.y))
        .unwrap();
    state.button_regions.push(region.clone());
    key(&mut state, "F10");
    assert!(state.button_at((region.area.x, region.area.y)).is_none());
    state.handle_logs_pointer(MouseInput::down(
        region.area.x,
        region.area.y,
        PointerButton::Left,
    ));
    assert!(state.pages.logs.logs_state.more_selected.is_none());
    assert!(
        state.pages.logs.logs_state.job.is_none(),
        "outside dismissal must not refresh the covered page"
    );
    key(&mut state, "F");
    assert!(state.pages.logs.logs_state.filter_form.is_some());
    assert!(state.button_at((region.area.x, region.area.y)).is_none());
}

#[test]
fn more_dialog_waits_for_release_and_cancels_press_on_drag_resize_or_focus_loss() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    key(&mut state, "F10");
    let main = state.logs_main_area().unwrap();
    let layout = ui::logs_layout(main, &state.to_logs_view_model());
    let control = layout
        .menu_controls
        .iter()
        .find(|control| control.target == ui::LogsHitTarget::FilterLevel)
        .unwrap();
    let point = (control.area.x, control.area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert_eq!(state.logs_document_source().query.min_level, None);
    assert!(state.pages.logs.logs_state.more_selected.is_some());
    state.apply_input(InputEvent::mouse_drag(
        PointerButton::Left,
        (layout.menu.x, layout.menu.y),
    ));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(state.logs_document_source().query.min_level, None);
    assert!(state.pages.logs.logs_state.more_selected.is_some());
    for cancelled in [
        InputEvent::FocusLost,
        InputEvent::Resize {
            width: 120,
            height: 40,
        },
    ] {
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(cancelled);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(state.logs_document_source().query.min_level, None);
        assert!(state.pages.logs.logs_state.more_selected.is_some());
    }
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(
        state.logs_document_source().query.min_level,
        Some(LogLevel::Trace)
    );
    assert!(state.pages.logs.logs_state.more_selected.is_none());
}

#[test]
fn more_dialog_padding_and_outside_wheel_do_not_change_or_dismiss_the_selection() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    key(&mut state, "F10");
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let padding = (layout.menu.x + 1, layout.menu.y + 1);
    state.handle_logs_pointer(MouseInput::down(padding.0, padding.1, PointerButton::Left));
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(0));
    state.apply_input(InputEvent::mouse_scroll(ScrollDirection::Down, (0, 1)));
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(0));
    assert_eq!(state.pages.logs.logs_state.scroll, 0);
    state.apply_input(InputEvent::mouse_scroll(ScrollDirection::Down, padding));
    assert_eq!(state.pages.logs.logs_state.more_selected, Some(1));
    state.pages.logs.logs_state.more_selected = Some(0);
    state.apply_input(InputEvent::mouse_scroll(ScrollDirection::Up, padding));
    assert_eq!(
        state.pages.logs.logs_state.more_selected,
        Some(0),
        "scrolling stops at the first option"
    );
    let close = layout
        .menu_controls
        .iter()
        .find(|control| control.target == ui::LogsHitTarget::CloseMore)
        .unwrap();
    let point = (close.area.x, close.area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.pages.logs.logs_state.more_selected.is_some());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(state.pages.logs.logs_state.more_selected.is_none());
}

#[test]
fn compact_more_dialog_scrollbar_drags_within_the_dialog_and_cancels_on_focus_loss() {
    let mut state = state(UserRole::User);
    state.terminal_size = (49, 11);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    key(&mut state, "F10");
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let bar = layout.menu_scrollbar.unwrap();
    state.apply_input(InputEvent::mouse_down(
        PointerButton::Left,
        (bar.thumb.x - 1, bar.thumb.y),
    ));
    assert!(state.logs_pointer_drag_active());
    state.apply_input(InputEvent::mouse_drag(
        PointerButton::Left,
        (bar.track.x, bar.track.bottom()),
    ));
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    assert_eq!(
        layout.menu_scrollbar.unwrap().offset,
        bar.content_len - bar.viewport_len
    );
    assert_eq!(state.pages.logs.logs_state.scroll, 0);
    state.apply_input(InputEvent::FocusLost);
    assert!(!state.logs_pointer_drag_active());
    assert!(state.pages.logs.logs_state.more_selected.is_some());
}

#[test]
fn live_buffer_is_bounded_without_duplicate_events() {
    let mut old = LogsSnapshot::default();
    old.result.events = (0..1200)
        .map(|index| {
            let mut event = runtime_log::RuntimeLogEvent::new(
                runtime_log::LogContext::default(),
                LogLevel::Info,
                runtime_log::LogPhase::Observed,
                "entry",
            );
            event.event_id = format!("entry-{index}");
            event
        })
        .collect();
    let mut next = LogsSnapshot::default();
    next.result.events = old.result.events[..200].to_vec();
    assert_eq!(merge_live_events(&mut next, &mut old), 0);
    assert_eq!(next.result.events.len(), 1000);
    assert!(next.result.truncated);
}
fn state(role: UserRole) -> ShellSession {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
            source: identity::IdentitySource::SystemCurrentProcess,
            session_id: "logs-session".into(),
            user_id: "alice".into(),
            username: "alice".into(),
            role,
            started_at_epoch_ms: 1,
        })),
        Instant::now(),
    );
    state
}
fn key(state: &mut ShellSession, value: &str) {
    state.apply_input(InputEvent::from_key_label(value));
}

fn press_log_control(state: &mut ShellSession, target: ui::LogsHitTarget) {
    if !matches!(
        target,
        ui::LogsHitTarget::Refresh
            | ui::LogsHitTarget::Open
            | ui::LogsHitTarget::Follow
            | ui::LogsHitTarget::Filters
            | ui::LogsHitTarget::More
            | ui::LogsHitTarget::FilterLevel
            | ui::LogsHitTarget::OpenFolder
    ) {
        state.pages.logs.logs_state.more_selected = Some(0);
    }
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let area = layout
        .controls
        .iter()
        .chain(layout.menu_controls.iter())
        .find(|control| control.target == target)
        .unwrap()
        .area;
    state.handle_logs_pointer(MouseInput::down(area.x, area.y, PointerButton::Left));
}

#[test]
fn log_action_shortcuts_ignore_modifiers_release_and_repeated_presses() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Warning),
        ..Default::default()
    }));
    let before = state.pages.logs.logs_state.clone();
    for phase in [InputPhase::Release, InputPhase::Repeat] {
        for key in [
            InputKey::Char('c'),
            InputKey::Char('l'),
            InputKey::Enter,
            InputKey::F(5),
        ] {
            state.handle_logs_key(&KeyInput::with_phase(key, InputModifiers::none(), phase));
            assert_eq!(state.pages.logs.logs_state, before);
        }
    }
    state.handle_logs_key(&KeyInput::from_label("Ctrl+C"));
    assert_eq!(state.pages.logs.logs_state, before);
    state.handle_logs_key(&KeyInput::from_label("C"));
    assert_eq!(state.logs_document_source().query.min_level, None);
}

#[test]
fn double_clicking_a_log_row_respects_the_open_button_during_refresh() {
    let mut state = state(UserRole::User);
    state.open_logs();
    pending_snapshot(&mut state, "before");
    state.poll_logs_tasks();
    let refresh = pending_snapshot(&mut state, "after");
    let double_click = |state: &mut ShellSession| {
        let layout = ui::logs_layout(
            state.logs_main_area().unwrap(),
            &state.to_logs_display_model(),
        );
        let row = layout.content.rows[0].area;
        let point = (row.x, row.y);
        state.handle_logs_pointer(MouseInput::down(row.x, row.y, PointerButton::Left));
        state.update_click_record(
            &InputEvent::mouse_up(PointerButton::Left, point),
            Instant::now(),
        );
        state.handle_logs_pointer(MouseInput::down(row.x, row.y, PointerButton::Left));
        assert!(state.last_click.is_none());
    };
    double_click(&mut state);
    assert!(state.pages.logs.logs_state.last_document.is_none());
    assert!(!refresh.0.cancelled.load(AtomicOrdering::Relaxed));

    state.poll_logs_tasks();
    double_click(&mut state);
    assert_eq!(
        state.pages.logs.logs_state.last_document,
        Some(LogDocumentSelection::Events)
    );
}

#[test]
fn disabled_log_controls_cannot_be_activated_by_shortcuts() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.handle_logs_key(&KeyInput::from_label("Enter"));
    assert!(
        state.pages.logs.logs_state.last_document.is_none(),
        "an empty list cannot be opened"
    );
    state.handle_logs_key(&KeyInput::from_label("I"));
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);

    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Warning),
        ..Default::default()
    }));
    state.pages.logs.logs_state.job = Some(LogsJob(Arc::new(LogsJobShared {
        id: PageInstanceId::new().get(),
        cancelled: Arc::new(AtomicBool::new(false)),
        result: Mutex::new(None),
        worker: Mutex::new(None),
        background: false,
    })));
    state.register_logs_job(&state.pages.logs.logs_state.job.clone().unwrap());
    let before = state.pages.logs.logs_state.clone();
    for label in ["R", "F5", "L", "M", "T", "C", "I", "E", "Enter"] {
        state.handle_logs_key(&KeyInput::from_label(label));
        assert_eq!(
            state.pages.logs.logs_state, before,
            "{label} must respect the loading state"
        );
    }
    state.pages.logs.logs_state.job = None;
    state
        .pages
        .logs
        .app_mut()
        .update(Event::Source(Source::Linux));
    let before = state.pages.logs.logs_state.clone();
    for label in ["C", "L", "F5", "Enter"] {
        state.handle_logs_key(&KeyInput::from_label(label));
        assert_eq!(
            state.pages.logs.logs_state, before,
            "{label} must respect Linux log permissions"
        );
    }
}

#[test]
fn f5_refresh_and_clear_filters_match_their_log_buttons() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.notify_status(i18n::msg!("shell-logs"));
    state.handle_logs_key(&KeyInput::from_label("F5"));
    let feedback = state.to_shell_chrome_view_model().status.error;
    assert!(
        feedback.is_some(),
        "the fixture has no storage, so a real refresh reports that prerequisite"
    );
    state.notify_status(i18n::msg!("shell-logs"));
    press_log_control(&mut state, ui::LogsHitTarget::Refresh);
    assert_eq!(state.to_shell_chrome_view_model().status.error, feedback);
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Warning),
        ..Default::default()
    }));
    press_log_control(&mut state, ui::LogsHitTarget::ClearFilters);
    assert_eq!(state.logs_document_source().query.min_level, None);
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Warning),
        ..Default::default()
    }));
    state.handle_logs_key(&KeyInput::from_label("C"));
    assert_eq!(state.logs_document_source().query.min_level, None);
}

#[test]
fn logs_home_entry_and_direct_route_enforce_guest_gate() {
    for role in [UserRole::Admin, UserRole::User, UserRole::Guest] {
        let mut state = state(role);
        state.set_home_shortcut("logs".into(), true);
        assert_eq!(
            state.user_home_entries().iter().any(|e| e.label == "Logs"),
            role != UserRole::Guest
        );
        assert!(
            state
                .to_launcher_view_model()
                .items
                .iter()
                .any(|entry| entry.id == "builtin.logs")
        );
        state.open_logs();
        assert_eq!(
            state.active_screen() == ShellScreen::Logs,
            role != UserRole::Guest
        );
        assert_eq!(
            state.to_logs_view_model().can_view_system,
            role == UserRole::Admin
        );
    }
}
#[test]
fn logs_navigation_restores_covered_filters_and_new_pages_start_clean() {
    let mut state = state(UserRole::User);
    state.open_logs();
    key(&mut state, "L");
    key(&mut state, "Tab");
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);
    assert_eq!(
        state.logs_document_source().query.min_level,
        Some(LogLevel::Trace)
    );
    let first = state.active_page_id();
    state.open_logs();
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);
    assert_eq!(state.logs_document_source().query.min_level, None);
    key(&mut state, "Esc");
    assert_eq!(state.active_page_id(), first);
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);
    assert_eq!(
        state.logs_document_source().query.min_level,
        Some(LogLevel::Trace)
    );
    key(&mut state, "Right");
    assert_eq!(state.logs_category(), ui::LogsCategory::Linux);
    assert_eq!(state.logs_document_source().query.min_level, None);
    assert_eq!(
        state.to_logs_view_model().linux_available,
        cfg!(target_os = "linux")
    );
    key(&mut state, "Esc");
    assert_eq!(state.active_page_id(), first);
    assert!(state.back_action().is_none());
    state.return_from_screen(ShellScreen::Logs);
    state.open_logs();
    assert_eq!(state.logs_category(), ui::LogsCategory::Ux);
    assert_eq!(state.logs_document_source().query.min_level, None);
}

#[test]
fn level_filter_is_visible_defaults_to_all_and_tab_does_not_switch_views() {
    let mut state = state(UserRole::User);
    let _language = i18n::enter_snapshot(state.language.clone());
    state.open_logs();
    assert_eq!(state.logs_document_source().query.min_level, None);
    assert_eq!(
        state.to_logs_view_model().level_filter,
        i18n::tr!("shell-all")
    );
    for (level, label) in [
        (LogLevel::Trace, i18n::tr!("app-logs-level-trace")),
        (LogLevel::Debug, i18n::tr!("app-logs-level-debug")),
        (LogLevel::Info, i18n::tr!("app-logs-level-info")),
        (LogLevel::Warning, i18n::tr!("app-logs-level-warning")),
        (LogLevel::Error, i18n::tr!("app-logs-level-error")),
        (LogLevel::Critical, i18n::tr!("app-logs-level-critical")),
    ] {
        state.pages.logs.logs_state.job = None;
        let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
        let control = layout
            .controls
            .iter()
            .find(|control| control.target == ui::LogsHitTarget::FilterLevel)
            .unwrap();
        let point = (control.area.x, control.area.y);
        let before = state.logs_document_source().query.min_level;
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert_eq!(state.logs_document_source().query.min_level, before);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(state.logs_document_source().query.min_level, Some(level));
        let model = state.to_logs_view_model();
        assert!(model.level_filter.contains(&label));
        if level != LogLevel::Critical {
            assert_eq!(
                model.level_filter,
                i18n::tr!("app-logs-level-or-higher", level = label)
            );
        }
        for key in ["Tab", "Shift+Tab"] {
            state.handle_logs_key(&KeyInput::from_label(key));
            assert_eq!(state.to_logs_view_model(), model);
        }
    }
    key(&mut state, "L");
    assert_eq!(state.logs_document_source().query.min_level, None);
}

#[test]
fn open_folder_button_and_shortcut_use_the_ux_root_and_restore_the_log_page() {
    let root = std::env::temp_dir().join(format!(
        "tundra-logs-explorer-{}-{}",
        std::process::id(),
        PageInstanceId::new().get()
    ));
    let paths = platform::AppPaths::from_parts(
        root.join("config.toml"),
        root.join("state"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
    .unwrap();
    let storage = StorageManager::open(paths).unwrap().manager;
    let logs_path = storage.layout().logs_path.clone();
    for name in ["runtime", "crashes"] {
        std::fs::create_dir_all(logs_path.join(name)).unwrap();
    }
    let mut state = state(UserRole::Admin);
    state.open_logs();
    state.storage_manager = Some(storage);
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Warning),
        ..Default::default()
    }));
    state.pages.logs.logs_state.snapshot.result.events = (0..3)
        .map(|_| {
            runtime_log::RuntimeLogEvent::new(
                runtime_log::LogContext::default(),
                LogLevel::Warning,
                runtime_log::LogPhase::Observed,
                "entry",
            )
        })
        .collect();
    state.update_log_records(0);
    state.pages.logs.logs_state.selected = 2;
    let page = state.active_page_id();
    for pointer in [true, false] {
        if pointer {
            let layout =
                ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
            let control = layout
                .controls
                .iter()
                .find(|control| control.target == ui::LogsHitTarget::OpenFolder)
                .unwrap();
            let point = (control.area.x, control.area.y);
            state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
            assert_eq!(state.active_screen(), ShellScreen::Logs);
            state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        } else {
            key(&mut state, "G");
        }
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert_eq!(
            state.pages.explorer.explorer_purpose,
            ExplorerPurpose::DiagnosticsLogs
        );
        let explorer = state.app.explorer_state().unwrap();
        assert_eq!(explorer.current_path, logs_path);
        for name in ["runtime", "crashes"] {
            assert!(explorer.entries.iter().any(|entry| entry.name == name));
        }
        state.close_explorer();
        assert_eq!(state.active_page_id(), page);
        assert_eq!(state.active_screen(), ShellScreen::Logs);
        assert_eq!(
            state.logs_document_source().query.min_level,
            Some(LogLevel::Warning)
        );
        assert_eq!(state.pages.logs.logs_state.selected, 2);
    }
    drop(state);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn user_log_access_does_not_grant_access_to_the_global_log_folder() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let model = state.to_logs_view_model();
    assert!(!ui::logs_control_enabled(
        &model,
        ui::LogsHitTarget::OpenFolder
    ));
    key(&mut state, "G");
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(state.to_logs_view_model(), model);
}

#[test]
fn opening_an_incident_log_keeps_the_query_readable_without_its_report() {
    let mut state = state(UserRole::Admin);
    state.open_logs();
    let mut event = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Critical,
        runtime_log::LogPhase::Incident,
        "incident retained in runtime log",
    );
    event.incident_id = Some("removed-report".into());
    state
        .pages
        .logs
        .logs_state
        .snapshot
        .result
        .events
        .push(event);
    state.update_log_records(0);
    key(&mut state, "Enter");
    assert_eq!(
        state.pages.logs.logs_state.last_document,
        Some(LogDocumentSelection::Events)
    );
}

#[test]
fn log_levels_sort_by_severity_and_keep_the_selected_record() {
    let mut state = state(UserRole::User);
    let _language = i18n::enter_snapshot(state.language.clone());
    state.open_logs();
    state.pages.logs.logs_state.snapshot.result.events = [
        LogLevel::Warning,
        LogLevel::Trace,
        LogLevel::Critical,
        LogLevel::Info,
        LogLevel::Error,
        LogLevel::Debug,
    ]
    .into_iter()
    .map(|level| {
        runtime_log::RuntimeLogEvent::new(
            runtime_log::LogContext::default(),
            level,
            runtime_log::LogPhase::Observed,
            "entry",
        )
    })
    .collect();
    state.update_log_records(0);
    let selected_id = state.logs_id_at(state.pages.logs.logs_state.selected);
    let sort_key = state.logs_sort_key();
    state.pages.common.table_sorts.insert(
        sort_key,
        ui::TableSort {
            column: 1,
            descending: true,
        },
    );
    state.apply_logs_sort();
    assert_eq!(
        state
            .pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .iter()
            .map(|event| event.level)
            .collect::<Vec<_>>(),
        [
            LogLevel::Critical,
            LogLevel::Error,
            LogLevel::Warning,
            LogLevel::Info,
            LogLevel::Debug,
            LogLevel::Trace,
        ]
    );
    assert_eq!(
        state.logs_id_at(state.pages.logs.logs_state.selected),
        selected_id
    );
    let model = state.to_logs_view_model();
    assert_eq!(model.events[0].level, i18n::tr!("app-logs-level-critical"));
    assert_eq!(model.events[0].status, ui::DiagnosticsStatus::Fail);
    assert_eq!(model.events[2].status, ui::DiagnosticsStatus::Warning);
}
#[test]
fn diagnostics_incidents_tab_opens_logs_with_critical_filter() {
    let mut state = state(UserRole::Admin);
    state.enter_screen(ShellScreen::SystemStatus);
    state.set_diagnostics_tab(ui::DiagnosticsTab::Incidents);
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(
        state.logs_document_source().query.min_level,
        Some(LogLevel::Critical)
    );
    key(&mut state, "Esc");
    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
}
#[test]
fn refresh_preserves_selected_event_and_scroll() {
    let mut state = state(UserRole::User);
    state.open_logs();
    let event = runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Info,
        runtime_log::LogPhase::Succeeded,
        "finished",
    );
    state
        .pages
        .logs
        .logs_state
        .snapshot
        .result
        .events
        .push(event.clone());
    state.update_log_records(0);
    state.pages.logs.logs_state.scroll = 4;
    state.pages.logs.logs_state.explicit_scroll = true;
    let mut snapshot = LogsSnapshot::default();
    let mut newer = event.clone();
    newer.event_id = "newer".into();
    snapshot.result.events = vec![newer, event];
    state.pages.logs.logs_state.job = Some(LogsJob(Arc::new(LogsJobShared {
        id: PageInstanceId::new().get(),
        cancelled: Arc::new(AtomicBool::new(false)),
        result: Mutex::new(Some(LogsJobResult::Snapshot(snapshot))),
        worker: Mutex::new(None),
        background: false,
    })));
    state.register_logs_job(&state.pages.logs.logs_state.job.clone().unwrap());
    state.poll_logs_tasks();
    assert_eq!(state.pages.logs.logs_state.selected, 1);
    assert_eq!(state.pages.logs.logs_state.scroll, 4);
    assert!(state.pages.logs.logs_state.explicit_scroll);
}

#[test]
fn service_logs_open_exact_linux_filter_and_return_to_the_previous_screen() {
    let mut state = state(UserRole::Admin);
    state.enter_screen(ShellScreen::SystemStatus);
    state.pages.common.focused_component = ShellComponent::SystemStatus;
    state.pages.logs.app_mut().update(Event::Apply(Filters {
        minimum: Some(Level::Error),
        ..Default::default()
    }));
    state.open_service_logs("example.service", "user");
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    assert_eq!(state.logs_category(), ui::LogsCategory::Linux);
    assert_eq!(state.logs_document_source().query.source, LogSource::Linux);
    assert_eq!(
        state.logs_document_source().query.systemd_unit.as_deref(),
        Some("example.service")
    );
    assert_eq!(
        state.logs_document_source().query.systemd_scope.as_deref(),
        Some("user")
    );
    assert_eq!(state.logs_document_source().query.min_level, None);
    assert!(
        state
            .to_logs_view_model()
            .filter_summary
            .contains("example.service")
    );
    key(&mut state, "Esc");
    assert_eq!(state.active_screen(), ShellScreen::SystemStatus);
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::SystemStatus
    );
}

#[test]
fn a_service_link_preserves_the_window_payload_and_query_across_hosts() {
    let payload = serde_json::json!({"ServiceLogs": {
        "unit":"example.service","scope":"user","boot_id":"-1",
        "invocation_id":null,"since_usec":24
    }});
    let launch: WindowLaunch = serde_json::from_value(payload.clone()).unwrap();
    assert_eq!(serde_json::to_value(&launch).unwrap(), payload);
    let WindowLaunch::ServiceLogs(link) = launch else {
        panic!()
    };
    let mut state = state(UserRole::Admin);
    state.open_related_logs(link);
    let filters = state.pages.logs.app_mut().page().filters;
    assert_eq!(filters.boot.as_deref(), Some("-1"));
    assert_eq!(filters.since_usec, Some(24));
}

#[test]
fn guest_and_invalid_service_log_requests_do_not_change_navigation() {
    let mut guest = state(UserRole::Guest);
    guest.open_service_logs("example.service", "system");
    assert_eq!(guest.active_screen(), ShellScreen::Home);
    let mut state = state(UserRole::Admin);
    for (unit, scope) in [
        ("*.service", "system"),
        ("example.service", "other-user"),
        ("../example.service", "user"),
    ] {
        state.open_service_logs(unit, scope);
        assert_eq!(state.active_screen(), ShellScreen::Home);
    }
}

#[test]
fn logs_detail_drag_and_cancel_do_not_move_the_event_selection() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    state.pages.logs.logs_state.snapshot.result.events = vec![runtime_log::RuntimeLogEvent::new(
        runtime_log::LogContext::default(),
        LogLevel::Info,
        runtime_log::LogPhase::Succeeded,
        "description\n".repeat(100),
    )];
    state.update_log_records(0);
    for (width, height) in [(108, 20), (120, 40)] {
        state.apply_input(InputEvent::Resize { width, height });
        let layout = ui::logs_layout(
            state.logs_main_area().unwrap(),
            &state.to_logs_display_model(),
        );
        let bar = layout.detail_scrollbar.unwrap();
        state.handle_logs_key(&KeyInput::with_modifiers(
            InputKey::PageDown,
            ui::KeyModifiers::SHIFT,
        ));
        assert_eq!(
            state.pages.logs.logs_state.detail_scroll,
            bar.viewport_len.min(bar.content_len - bar.viewport_len)
        );
        assert_eq!(state.pages.logs.logs_state.selected, 0);
        state.handle_logs_key(&KeyInput::with_modifiers(
            InputKey::PageUp,
            ui::KeyModifiers::CTRL,
        ));
        assert_eq!(state.pages.logs.logs_state.detail_scroll, 0);
    }
    let layout = ui::logs_layout(
        state.logs_main_area().unwrap(),
        &state.to_logs_display_model(),
    );
    let bar = layout.detail_scrollbar.unwrap();
    let pointer = |position: (u16, u16), kind| MouseInput {
        position: ui::Point::new(position.0, position.1),
        kind,
        modifiers: ui::KeyModifiers::NONE,
    };
    state.handle_logs_pointer(pointer(
        (bar.thumb.x, bar.thumb.y),
        ui::MouseEventKind::Down(PointerButton::Left),
    ));
    state.handle_logs_pointer(pointer(
        (bar.track.x, bar.track.bottom()),
        ui::MouseEventKind::Drag(PointerButton::Left),
    ));
    assert_eq!(
        state.pages.logs.logs_state.detail_scroll,
        bar.content_len - bar.viewport_len
    );
    assert_eq!(state.pages.logs.logs_state.selected, 0);
    state.cancel_logs_pointer_gesture();
    assert!(!state.logs_pointer_drag_active());
}

#[test]
fn escape_returns_logs_to_launcher_and_global_overlays_hide_background_buttons() {
    let mut state = state(UserRole::User);
    state.enter_screen(ShellScreen::Launcher);
    state.pages.common.focused_component = ShellComponent::Launcher;
    state.open_logs();
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let area = layout
        .controls
        .iter()
        .find(|control| control.target == ui::LogsHitTarget::Refresh)
        .unwrap()
        .area;
    let point = (area.x, area.y);
    assert!(state.logs_button_at(point).is_some());
    state.time_sync_dialog_visible = true;
    assert!(state.logs_button_at(point).is_none());
    state.time_sync_dialog_visible = false;
    state.pages.common.active_popup = Some(ShellPopup {
        owner: Some(ShellComponent::Logs),
        anchor: point,
    });
    assert!(state.logs_button_at(point).is_none());
    state.pages.common.active_popup = None;
    state.handle_logs_key(&KeyInput::new(InputKey::Escape));
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert_eq!(
        state.pages.common.focused_component,
        ShellComponent::Launcher
    );
}

#[test]
fn compact_logs_uses_the_reserved_shell_content_area() {
    let mut state = state(UserRole::User);
    state.terminal_size = (49, 11);
    state.open_logs();
    assert_eq!(state.logs_main_area(), Some(Rect::new(0, 1, 49, 10)));
    assert!(state.logs_button_at((48, 0)).is_none());
}

#[test]
fn sorting_log_headers_waits_for_release_and_refresh_preserves_selected_event() {
    let mut state = state(UserRole::User);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    let event = |message: &str| {
        runtime_log::RuntimeLogEvent::new(
            runtime_log::LogContext::default(),
            LogLevel::Info,
            runtime_log::LogPhase::Observed,
            message,
        )
    };
    let zulu = event("Zulu");
    let selected_id = zulu.event_id.clone();
    let alpha = event("alpha");
    state.pages.logs.logs_state.snapshot.result.events = vec![zulu.clone(), alpha.clone()];
    state.update_log_records(0);
    let layout = ui::logs_layout(state.logs_main_area().unwrap(), &state.to_logs_view_model());
    let header = layout
        .content
        .headers
        .iter()
        .find(|(col, _)| *col == 4)
        .unwrap()
        .1;
    let now = Instant::now();
    state.apply_input_at(
        InputEvent::mouse_down(PointerButton::Left, (header.x, header.y)),
        now,
    );
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[0].message,
        "Zulu"
    );
    state.apply_input_at(
        InputEvent::mouse_up(PointerButton::Left, (header.x, header.y)),
        now + Duration::from_millis(20),
    );
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[0].message,
        "alpha"
    );
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[state.pages.logs.logs_state.selected]
            .event_id,
        selected_id
    );
    let mut snapshot = LogsSnapshot::default();
    snapshot.result.events = vec![event("Beta"), zulu, alpha];
    state.pages.logs.logs_state.job = Some(LogsJob(Arc::new(LogsJobShared {
        id: PageInstanceId::new().get(),
        cancelled: Arc::new(AtomicBool::new(false)),
        result: Mutex::new(Some(LogsJobResult::Snapshot(snapshot))),
        worker: Mutex::new(None),
        background: true,
    })));
    state.register_logs_job(&state.pages.logs.logs_state.job.clone().unwrap());
    state.poll_logs_tasks();
    assert_eq!(
        state
            .pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .iter()
            .map(|e| e.message.as_str())
            .collect::<Vec<_>>(),
        ["alpha", "Beta", "Zulu"]
    );
    assert_eq!(
        state.pages.logs.logs_state.snapshot.result.events[state.pages.logs.logs_state.selected]
            .event_id,
        selected_id
    );
    state.logs_follow_control();
    assert!(
        !state
            .pages
            .common
            .table_sorts
            .contains_key(&state.logs_sort_key())
    );
}

#[test]
fn expert_actions_remain_visible_after_filtering_and_changing_selection() {
    let mut state = state(UserRole::Admin);
    state.open_logs();
    state.pages.logs.logs_state.job = None;
    state.pages.logs.logs_state.snapshot.result.events = ["alpha", "beta"]
        .map(|module| {
            let mut event = runtime_log::RuntimeLogEvent::new(
                runtime_log::LogContext::default(),
                LogLevel::Info,
                runtime_log::LogPhase::Observed,
                "example",
            );
            event.context.module = module.into();
            event
        })
        .into();
    state.update_log_records(0);
    key(&mut state, "F3");
    assert!(state.pages.logs.logs_state.expert_open);
    assert!(!state.logs_has_active_overlay());
    key(&mut state, "m");
    assert_eq!(
        state.logs_document_source().query.module.as_deref(),
        Some("alpha")
    );
    key(&mut state, "Down");
    assert!(state.pages.logs.logs_state.expert_open);
    assert!(state.pages.logs.logs_state.more_selected.is_none());
    key(&mut state, "Tab");
    assert_eq!(state.pages.logs.logs_state.expert_focus, Some(0));
    key(&mut state, "Esc");
    assert!(state.pages.logs.logs_state.expert_focus.is_none());
    assert!(state.pages.logs.logs_state.expert_open);
    assert_eq!(state.active_screen(), ShellScreen::Logs);
    key(&mut state, "f");
    key(&mut state, "Esc");
    assert!(state.pages.logs.logs_state.expert_open);
    key(&mut state, "F3");
    assert!(!state.pages.logs.logs_state.expert_open);
}
