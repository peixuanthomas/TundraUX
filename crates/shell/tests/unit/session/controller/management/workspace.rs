use super::*;

#[test]
fn management_actions_require_aa_approval_without_system_privileges() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (runtime, process) =
        watchdog::WatchdogRuntime::start_isolated(watchdog::WatchdogConfig::new(
            root.join("reports"),
            root.join("fallback"),
            root.join("state"),
            "management-approval-test",
            "test",
        ))
        .unwrap();
    let watchdog = process.register_app(shell_watchdog_descriptor()).unwrap();
    for kind in [
        ManagementKind::Services,
        ManagementKind::Processes,
        ManagementKind::ScheduledTasks,
    ] {
        let mut session = selection::list_state(kind);
        let _language = i18n::enter_snapshot(session.language.clone());
        session.settings_task_runtime = ShellSettingsTaskRuntime::new_managed(watchdog.clone());
        session.select_management_row(2, true);
        let ids = session
            .pages
            .management
            .management_state
            .snapshot
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let (mut action, row) = session
            .all_management_actions()
            .into_iter()
            .find(|(action, _)| platform::management::selection::supports(kind, &action.id))
            .unwrap();
        action.requires_approval = true;
        action.privileged = false;
        session.perform_management_action(action, row);
        let job = session
            .pages
            .management
            .management_state
            .auto_admin_job
            .clone()
            .unwrap();
        assert_eq!(job.phase(), ::auto_admin::JobPhase::Waiting);
        let description = job.view_model(true, None, 0).description;
        assert!(description.contains(&ids[1]), "{kind:?}: {description}");
        assert!(description.contains(&ids[2]));
        assert!(!description.contains(&ids[0]));
        job.decide(false);
    }
    runtime.shutdown().unwrap();
}

#[test]
fn management_search_edits_at_the_cursor_and_replaces_selection() {
    for kind in [ManagementKind::Services, ManagementKind::Processes] {
        for modifier in [
            ui::KeyModifiers::CTRL,
            ui::KeyModifiers {
                super_key: true,
                ..Default::default()
            },
        ] {
            let mut session = selection::list_state(kind);
            session.handle_management_key(&KeyInput::new(InputKey::Char('/')));
            session.handle_management_paste("abcd中文");
            session.handle_management_key(&KeyInput::new(InputKey::Left));
            session.handle_management_key(&KeyInput::new(InputKey::Left));
            session.handle_management_paste("X");
            assert_eq!(
                session.pages.management.management_state.filter_input,
                "abcdX中文"
            );
            session.handle_management_key(&KeyInput::new(InputKey::Home));
            session.handle_management_key(&KeyInput::new(InputKey::Delete));
            session.handle_management_key(&KeyInput::new(InputKey::End));
            session.handle_management_key(&KeyInput::new(InputKey::Backspace));
            assert_eq!(
                session.pages.management.management_state.filter_input,
                "bcdX中"
            );
            session.handle_management_key(&KeyInput::with_modifiers(InputKey::Char('a'), modifier));
            session.handle_management_key(&KeyInput::new(InputKey::Char('z')));
            assert_eq!(session.pages.management.management_state.filter_input, "z");
            assert!(session.pages.management.management_state.filtering);
        }
    }
}

#[test]
fn management_search_pointer_places_the_cursor_after_wide_text() {
    let mut session = selection::list_state(ManagementKind::Services);
    session.handle_management_key(&KeyInput::new(InputKey::Char('/')));
    session.handle_management_paste("a中bc");
    let layout = ui::management_layout(
        session.management_main(),
        &session.to_management_view_model(),
    );
    session.handle_management_pointer(MouseInput::new(
        layout.filter_input.x + 3,
        layout.filter_input.y,
        ui::MouseEventKind::Down(PointerButton::Left),
    ));
    session.handle_management_paste("X");
    assert_eq!(
        session.pages.management.management_state.filter_input,
        "a中Xbc"
    );
}

#[test]
fn management_list_ignores_the_empty_space_below_its_records() {
    let mut session = selection::list_state(ManagementKind::Services);
    let layout = ui::management_layout(
        session.management_main(),
        &session.to_management_view_model(),
    );
    let point = (layout.list_rows.x, layout.list_rows.y + 3);
    assert!(layout.list_rows.contains(point.into()));
    assert_eq!(layout.row_at(point), None);
    session.handle_management_pointer(MouseInput::new(
        point.0,
        point.1,
        ui::MouseEventKind::Down(PointerButton::Left),
    ));
    assert_eq!(session.pages.management.management_state.selected, 1);
}

#[test]
fn physical_space_activates_focused_management_buttons() {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    for (kind, action) in [
        (ManagementKind::Services, "start"),
        (ManagementKind::Processes, "term"),
    ] {
        let mut session = shortcut_action_state(kind, action);
        while session.notification_dismiss_active_modal_without_response() {}
        session.focus_management_workspace(ui::components::WorkspaceFocus::Actions);
        let selected = session.pages.management.management_state.selected_action;
        let expected = session.management_actions()[selected].0.id.clone();
        session.apply_input(crossterm_event_to_input(Event::Key(KeyEvent::new(
            KeyCode::Char(' '),
            KeyModifiers::NONE,
        ))));
        assert!(
            matches!(&session.pages.management.management_state.form.as_ref().unwrap().purpose, FormPurpose::Action(action, _) if action.id == expected)
        );
    }
}

#[test]
fn management_numbers_only_activate_visible_workspace_actions() {
    let mut session = shortcut_action_state(ManagementKind::Services, "start");
    session.pages.management.management_state.snapshot.rows[0]
        .actions
        .push(ManagementAction {
            id: "configure_fixture".into(),
            label: "Configure".into(),
            confirm: true,
            ..Default::default()
        });
    let actions = session.management_actions();
    let hidden = actions
        .iter()
        .position(|(action, _)| action.id == "configure_fixture")
        .unwrap();
    assert!(hidden < 10);
    let key = KeyInput::new(InputKey::Char(
        char::from_digit(((hidden + 1) % 10) as u32, 10).unwrap(),
    ));
    session.handle_management_key(&key);
    assert!(session.pages.management.management_state.form.is_none());
    assert!(
        session
            .pages
            .management
            .management_state
            .operation_job
            .is_none()
    );
    session.handle_management_key(&KeyInput::new(InputKey::F(3)));
    session.handle_management_key(&key);
    assert!(
        matches!(&session.pages.management.management_state.form.as_ref().unwrap().purpose, FormPurpose::Action(action, _) if action.id == "configure_fixture")
    );
}

#[test]
fn management_pointer_and_enter_keep_focus_in_the_activated_region() {
    use ui::components::WorkspaceFocus;
    let mut session = shortcut_action_state(ManagementKind::Services, "start");
    session.settings_task_runtime = ShellSettingsTaskRuntime::unavailable();
    session.pages.management.management_state.snapshot.rows[0]
        .actions
        .push(ManagementAction {
            id: "configure_fixture".into(),
            label: "Configure".into(),
            confirm: true,
            ..Default::default()
        });
    let actions = session.management_actions();
    let expert = actions
        .iter()
        .position(|(action, _)| action.id == "expert_mode")
        .unwrap();
    let layout = ui::management_layout(
        session.management_main(),
        &session.to_management_view_model(),
    );
    click_management_point(
        &mut session,
        (layout.actions[expert].x, layout.actions[expert].y),
    );
    assert_eq!(
        session.pages.management.management_state.workspace_focus,
        WorkspaceFocus::Advanced
    );
    assert_eq!(
        session.pages.management.management_state.selected_action,
        expert
    );
    session.handle_management_key(&KeyInput::new(InputKey::Down));
    assert_eq!(
        session.pages.management.management_state.workspace_focus,
        WorkspaceFocus::Advanced
    );
    assert_ne!(
        session.pages.management.management_state.selected_action,
        expert
    );
    session.focus_management_workspace(WorkspaceFocus::List);
    session.handle_management_key(&KeyInput::new(InputKey::Enter));
    assert_eq!(
        session.pages.management.management_state.workspace_focus,
        WorkspaceFocus::Actions
    );
    session.handle_management_key(&KeyInput::new(InputKey::Down));
    assert_eq!(
        session.pages.management.management_state.workspace_focus,
        WorkspaceFocus::Actions
    );
    assert_eq!(session.pages.management.management_state.selected, 0);
}

#[test]
fn expanded_details_restore_the_control_that_opened_them() {
    use ui::components::WorkspaceFocus;
    let mut session = shortcut_action_state(ManagementKind::Services, "start");
    session
        .pages
        .management
        .management_state
        .snapshot
        .details_complete = true;
    for origin in [WorkspaceFocus::List, WorkspaceFocus::Actions] {
        session.focus_management_workspace(origin);
        session.handle_management_key(&KeyInput::new(InputKey::F(4)));
        assert_eq!(
            session.pages.management.management_state.workspace_focus,
            WorkspaceFocus::Details
        );
        session.handle_management_key(&KeyInput::new(InputKey::Escape));
        let state = &session.pages.management.management_state;
        assert_eq!(state.workspace_focus, origin);
        assert_eq!(state.actions_focused, origin == WorkspaceFocus::Actions);
        assert_eq!(state.snapshot.rows[state.selected].id, "mock-selected-item");
    }
}

#[test]
fn expanded_details_page_by_the_actual_visible_height() {
    let mut session = shortcut_action_state(ManagementKind::Services, "start");
    let state = &mut session.pages.management.management_state;
    state.snapshot.details_complete = true;
    state.snapshot.details = (0..150)
        .map(|i| (format!("Row {i}"), "value".into()))
        .collect();
    state.publish_records();
    session.handle_management_key(&KeyInput::new(InputKey::F(4)));
    for size in [(108, 20), (120, 36), (180, 50)] {
        session.apply_input(InputEvent::Resize {
            width: size.0,
            height: size.1,
        });
        let layout = ui::management_layout(
            session.management_main(),
            &session.to_management_view_model(),
        );
        let page = layout.details_text.height;
        assert!(page > 0);
        session.handle_management_key(&KeyInput::new(InputKey::PageDown));
        assert_eq!(
            session.pages.management.management_state.details_scroll,
            page
        );
        session.handle_management_key(&KeyInput::with_modifiers(
            InputKey::PageUp,
            ui::KeyModifiers::ALT,
        ));
        assert_eq!(session.pages.management.management_state.details_scroll, 0);
    }
}
