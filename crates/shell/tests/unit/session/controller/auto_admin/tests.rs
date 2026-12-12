use super::*;

#[path = "stop_tests.rs"]
mod stop_tests;

fn job(policy: storage::AutoAdminPolicy) -> (AutoAdminJob, mpsc::Receiver<OperationInput>) {
    let (tx, rx) = mpsc::channel();
    (
        AutoAdminJob::new("Remove demo package".into(), policy, tx),
        rx,
    )
}

#[test]
fn a_new_confirmation_defaults_to_denial_without_running_the_operation() {
    for deny_key in [InputKey::Enter, InputKey::Space, InputKey::Escape] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (tx, rx) = mpsc::channel();
        let job = state
            .begin_auto_admin("Enable demo".into(), true, tx)
            .unwrap();
        assert!(!state.auto_admin_view().unwrap().approve_selected);
        state.apply_input(InputEvent::key(deny_key.clone()));
        assert_eq!(job.phase(), DENIED);
        assert!(job.wait_for_approval().is_err());
        assert!(
            rx.try_iter()
                .all(|input| matches!(input, OperationInput::Resize { .. }))
        );
        assert!(state.auto_admin_view().is_none());
    }
}

#[test]
fn shared_back_cancels_aa_confirmation_on_release_without_leaving_page() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.enter_screen(ShellScreen::Launcher);
    state.enter_screen(ShellScreen::Management);
    let (tx, rx) = mpsc::channel();
    let job = state
        .begin_auto_admin("Enable demo".into(), true, tx)
        .unwrap();
    state.refresh_hit_map();
    let area = state.frame_layout.unwrap().back_button.unwrap();
    let point = (area.x, area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.auto_admin_visible());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, (0, 10)));
    assert!(state.auto_admin_visible());
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert_eq!(job.phase(), WAITING);
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(!state.auto_admin_visible());
    assert_eq!(job.phase(), DENIED);
    assert!(job.wait_for_approval().is_err());
    assert!(
        rx.try_iter()
            .all(|input| matches!(input, OperationInput::Resize { .. }))
    );
    assert_eq!(
        state.screen_stack(),
        &[
            ShellScreen::Home,
            ShellScreen::Launcher,
            ShellScreen::Management
        ]
    );
}

#[test]
fn deny_click_closes_confirmation_without_running_the_operation() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Manual);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    let area = ui::auto_admin_layout(Rect::new(0, 0, 120, 40), &state.auto_admin_view().unwrap())
        .buttons[1];
    let point = (area.x, area.y);
    state.handle_auto_admin_input(&InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.auto_admin_visible());
    assert_eq!(job.phase(), WAITING);
    state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, point));
    assert!(state.auto_admin_view().is_none());
    assert_eq!(job.phase(), DENIED);
    assert!(job.wait_for_approval().is_err());
    assert!(
        rx.try_iter()
            .all(|input| matches!(input, OperationInput::Resize { .. }))
    );
}

#[test]
fn choice_click_must_release_on_the_same_button_and_question() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (108, 20),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    let question = OperationEvent::Question {
        id: "permissions-apply".into(),
        prompt: "Review".into(),
        choices: vec![
            i18n::tr!("permissions-cancel"),
            i18n::tr!("permissions-confirm"),
        ],
        secret: false,
    };
    job.emit(&question);
    let buttons = ui::auto_admin_layout_in(
        state.auto_admin_available_area(),
        &state.auto_admin_view().unwrap(),
    )
    .buttons;
    let cancel = (buttons[2].x, buttons[2].y);
    let apply = (buttons[3].x, buttons[3].y);
    let down = InputEvent::mouse_down(PointerButton::Left, apply);
    let up = InputEvent::mouse_up(PointerButton::Left, apply);
    state.handle_auto_admin_input(&down);
    state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, cancel));
    state.handle_auto_admin_input(&down);
    job.emit(&question);
    state.handle_auto_admin_input(&up);
    state.handle_auto_admin_input(&down);
    assert!(rx.try_recv().is_err());
    state.handle_auto_admin_input(&up);
    assert!(matches!(
        rx.try_recv().unwrap(),
        OperationInput::Answer { id, value } if id == "permissions-apply" && value == i18n::tr!("permissions-confirm")
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn cancelling_the_linux_password_returns_to_the_page_after_the_worker_stops() {
    for cancel in [InputKey::Escape, InputKey::Enter] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (128, 42),
            ShellHomeMode::User,
        );
        let (tx, rx) = mpsc::channel();
        let job = state
            .begin_auto_admin("Change time zone".into(), false, tx)
            .unwrap();
        job.emit(&OperationEvent::Question {
            id: "sudo-password".into(),
            prompt: String::new(),
            choices: vec![],
            secret: true,
        });
        if cancel == InputKey::Enter {
            state.handle_auto_admin_input(&InputEvent::key(InputKey::BackTab));
        }
        state.handle_auto_admin_input(&InputEvent::key(cancel));
        assert!(
            rx.try_iter()
                .any(|message| matches!(message, OperationInput::Cancel))
        );
        assert!(!job.accepts_input());
        job.finish(Err(i18n::tr!("platform-management-cancelled")));
        state.poll_auto_admin();
        assert!(state.auto_admin_view().is_none());
        assert_eq!(
            job.view_model(false, None, 0).status,
            i18n::tr!("platform-management-cancelled")
        );
    }
}

#[test]
fn password_buttons_submit_or_cancel_without_shrinking_the_backing_terminal() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (128, 42),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    for index in [2, 3] {
        job.emit(&OperationEvent::Question {
            id: "sudo-password".into(),
            prompt: String::new(),
            choices: vec![],
            secret: true,
        });
        state.resize_auto_admin();
        let model = state.auto_admin_view().unwrap();
        assert!(model.terminal.rows > 1);
        assert!(state.auto_admin_can_go_back());
        let layout = ui::auto_admin_layout_in(state.auto_admin_available_area(), &model);
        assert!(layout.terminal.is_empty());
        assert!(layout.buttons[1].is_empty());
        let area = layout.buttons[index];
        assert!(!area.is_empty());
        let point = (area.x, area.y);
        state.handle_auto_admin_input(&InputEvent::Paste("private".into()));
        state.handle_auto_admin_input(&InputEvent::mouse_down(PointerButton::Left, point));
        assert!(
            rx.try_iter()
                .all(|event| matches!(event, OperationInput::Resize { .. }))
        );
        state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, point));
        let answer = rx.try_recv().unwrap();
        if index == 2 {
            assert!(
                matches!(answer, OperationInput::Answer { id, value } if id == "sudo-password" && value == "private")
            );
        } else {
            assert!(matches!(answer, OperationInput::Cancel));
        }
    }
}

#[test]
fn held_approval_enter_does_not_answer_the_childs_next_question() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Manual);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        approve_selected: true,
        ..Default::default()
    };
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::Enter)));
    assert_eq!(job.phase(), RUNNING);
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::Enter).repeated()));
    assert!(rx.try_recv().is_err());
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::Char('n'))));
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::Enter)));
    assert_eq!(rx.try_iter().count(), 2);
}

#[test]
fn legacy_terminal_enter_burst_after_approval_does_not_reach_the_child() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Manual);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        approve_selected: true,
        ..Default::default()
    };
    let start = Instant::now();
    // Ordinary VT terminals report every CR/LF, including repeats, as Press.
    for millis in [0, 1, 50, 500, 550, 1000] {
        let input = crossterm_event_to_input(crossterm::event::Event::Key(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Enter,
                crossterm::event::KeyModifiers::NONE,
            ),
        ));
        state.apply_input_at(input, start + Duration::from_millis(millis));
    }
    assert_eq!(job.phase(), RUNNING);
    assert!(
        rx.try_recv().is_err(),
        "approval Enter must not become terminal input"
    );
    state.apply_input_at(
        InputEvent::key(InputKey::Char('y')),
        start + Duration::from_millis(1001),
    );
    state.apply_input_at(
        InputEvent::key(InputKey::Enter),
        start + Duration::from_millis(1002),
    );
    let bytes = rx
        .try_iter()
        .flat_map(|input| match input {
            OperationInput::Terminal { bytes } => bytes,
            _ => panic!("unexpected input"),
        })
        .collect::<Vec<_>>();
    assert_eq!(bytes, b"y\r");
}

#[test]
fn deliberate_enter_after_release_or_a_quiet_interval_reaches_the_terminal() {
    for with_release in [false, true] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (job, rx) = job(storage::AutoAdminPolicy::Manual);
        state.auto_admin = AutoAdminState {
            job: Some(job),
            visible: true,
            approve_selected: true,
            ..Default::default()
        };
        let at = Instant::now();
        state.apply_input_at(InputEvent::key(InputKey::Enter), at);
        let next = if with_release {
            state.apply_input_at(
                InputEvent::Key(KeyInput::with_phase(
                    InputKey::Enter,
                    InputModifiers::NONE,
                    InputPhase::Release,
                )),
                at + Duration::from_millis(1),
            );
            at + Duration::from_millis(2)
        } else {
            at + Duration::from_secs(1)
        };
        state.apply_input_at(InputEvent::key(InputKey::Enter), next);
        assert!(
            matches!(rx.try_recv().unwrap(), OperationInput::Terminal { bytes } if bytes == b"\r")
        );
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn question_submission_enter_cannot_answer_the_next_question_or_enter_the_terminal() {
    for next_question in [false, true] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
        state.auto_admin = AutoAdminState {
            job: Some(job.clone()),
            visible: true,
            ..Default::default()
        };
        let question = OperationEvent::Question {
            id: "password".into(),
            prompt: "Password:".into(),
            choices: vec![],
            secret: true,
        };
        job.emit(&question);
        state.apply_input(InputEvent::Paste("test-secret".into()));
        let at = Instant::now();
        state.apply_input_at(InputEvent::key(InputKey::Enter), at);
        assert!(
            matches!(rx.try_recv().unwrap(), OperationInput::Answer { value, .. } if value == "test-secret")
        );
        if next_question {
            job.emit(&question);
        }
        state.apply_input_at(
            InputEvent::key(InputKey::Enter),
            at + Duration::from_millis(20),
        );
        state.apply_input_at(
            InputEvent::Key(KeyInput::new(InputKey::Enter).repeated()),
            at + Duration::from_millis(50),
        );
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn confirmation_navigation_and_space_activation_stay_out_of_terminal() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Manual);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    for (key, selected) in [
        (InputKey::Tab, true),
        (InputKey::BackTab, false),
        (InputKey::Right, true),
    ] {
        state.apply_input(InputEvent::key(key));
        assert_eq!(state.auto_admin.approve_selected, selected);
    }
    let at = Instant::now();
    state.apply_input_at(InputEvent::key(InputKey::Space), at);
    state.apply_input_at(
        InputEvent::key(InputKey::Space),
        at + Duration::from_millis(20),
    );
    assert_eq!(job.phase(), RUNNING);
    assert!(rx.try_recv().is_err());
    assert_eq!(state.auto_admin.button_focus, None);
}

#[test]
fn running_buttons_are_keyboard_accessible_without_stealing_terminal_tab() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    state.apply_input(InputEvent::key(InputKey::Tab));
    assert!(matches!(rx.try_recv().unwrap(), OperationInput::Terminal { bytes } if bytes == b"\t"));
    state.apply_input(InputEvent::key(InputKey::F(6)));
    assert_eq!(state.auto_admin_view().unwrap().button_focus, Some(0));
    state.apply_input(InputEvent::key(InputKey::Enter));
    assert!(state.input_keyboard_open());
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    assert_eq!(state.auto_admin.button_focus, None);
    for action in [
        ui::ScreenKeyboardAction::Letter('y'),
        ui::ScreenKeyboardAction::Letter('n'),
        ui::ScreenKeyboardAction::Enter,
    ] {
        let layout = state.input_keyboard_layout();
        let area = layout
            .buttons
            .iter()
            .find(|b| b.action == action)
            .unwrap()
            .area;
        state.apply_input(InputEvent::mouse_down(
            PointerButton::Left,
            (area.x, area.y),
        ));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, (area.x, area.y)));
    }
    let bytes = rx
        .try_iter()
        .flat_map(|input| match input {
            OperationInput::Terminal { bytes } => bytes,
            OperationInput::Resize { .. } => vec![],
            other => panic!("unexpected input: {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(bytes, b"yn\r");
    state.apply_input(InputEvent::key(InputKey::F(6)));
    state.apply_input(InputEvent::key(InputKey::BackTab));
    let last = if cfg!(target_os = "linux") { 1 } else { 0 };
    assert_eq!(state.auto_admin.button_focus, Some(last));
    state.apply_input(InputEvent::key(InputKey::Right));
    assert_eq!(state.auto_admin.button_focus, Some(0));
    state.apply_input(InputEvent::key(InputKey::Enter));
    assert!(!state.input_keyboard_open());
    assert!(state.auto_admin_visible());
    assert_eq!(job.phase(), RUNNING);
    job.finish(Ok("Done".into()));
    state.apply_input(InputEvent::key(InputKey::Space));
    assert!(!state.auto_admin_visible());
}

#[test]
fn closing_auto_admin_consumes_the_action_key_before_it_can_reach_the_page() {
    for key in [
        InputKey::Enter,
        InputKey::Space,
        InputKey::Escape,
        InputKey::F(12),
    ] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
        job.finish(Ok("Done".into()));
        state.auto_admin = AutoAdminState {
            job: Some(job),
            visible: true,
            ..Default::default()
        };
        let at = Instant::now();
        assert!(state.handle_auto_admin_input_at(&InputEvent::key(key.clone()), at));
        assert!(!state.auto_admin_visible());
        for millis in [1, 50, 500, 600] {
            assert!(state.handle_auto_admin_input_at(
                &InputEvent::key(key.clone()),
                at + Duration::from_millis(millis)
            ));
        }
        assert!(rx.try_recv().is_err());
        assert!(state.handle_auto_admin_input_at(
            &InputEvent::Key(KeyInput::with_phase(
                key.clone(),
                InputModifiers::NONE,
                InputPhase::Release,
            )),
            at + Duration::from_millis(601)
        ));
        // F12 intentionally opens a finished result again after the key is released.
        if key != InputKey::F(12) {
            assert!(!state.handle_auto_admin_input_at(
                &InputEvent::key(key),
                at + Duration::from_millis(602)
            ));
        }
    }
}

#[test]
fn running_task_cannot_be_closed_or_hidden_before_it_finishes() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    let old_screen = state.active_screen();

    state.close_auto_admin();
    assert!(state.auto_admin_visible());
    // An unknown button action cannot send an active task to the background.
    state.activate_auto_admin_button(&job, 4);
    assert!(state.auto_admin_visible());
    state.apply_input(InputEvent::key(InputKey::F(12)));
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::F(12)).repeated()));
    state.apply_input(InputEvent::Key(KeyInput::with_phase(
        InputKey::F(12),
        InputModifiers::NONE,
        InputPhase::Release,
    )));
    state.apply_input(InputEvent::key(InputKey::F(12)));
    assert!(state.auto_admin_visible());
    assert!(rx.try_recv().is_err(), "F12 must not reach the child");

    for input in [
        InputEvent::mouse_down(PointerButton::Left, (0, 1)),
        InputEvent::mouse_up(PointerButton::Left, (0, 1)),
        InputEvent::FocusLost,
        InputEvent::FocusGained,
        InputEvent::key(InputKey::Escape),
    ] {
        assert_eq!(state.apply_input(input), ShellAction::Redraw);
        assert!(state.auto_admin_visible());
        assert_eq!(job.phase(), RUNNING);
        assert_eq!(state.active_screen(), old_screen);
    }
    let model = state.auto_admin_view().unwrap();
    let terminal = ui::auto_admin_layout_in(state.auto_admin_available_area(), &model).terminal;
    let terminal_inputs = rx
        .try_iter()
        .filter_map(|input| match input {
            OperationInput::Resize { columns, rows } => {
                assert_eq!(
                    (columns, rows),
                    (terminal.width.max(1), terminal.height.max(1))
                );
                None
            }
            OperationInput::Terminal { bytes } => Some(bytes),
            other => panic!("running task received an unexpected operation: {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(terminal_inputs, vec![b"\x1b".to_vec()]);

    job.finish(Ok("Done".into()));
    state.close_auto_admin();
    assert!(!state.auto_admin_visible());
}

#[test]
fn completed_failed_and_disconnected_tasks_can_be_closed() {
    for event in [
        OperationEvent::Completed {
            message: "Done".into(),
        },
        OperationEvent::Failed {
            message: "Fixture failed".into(),
        },
        OperationEvent::Disconnected {
            message: "Fixture disconnected".into(),
        },
    ] {
        for key in [
            InputKey::Enter,
            InputKey::Space,
            InputKey::Escape,
            InputKey::F(12),
        ] {
            let mut state = ShellSession::new_for_home_mode(
                ShellLaunchConfig::default(),
                (120, 40),
                ShellHomeMode::User,
            );
            let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
            state.auto_admin = AutoAdminState {
                job: Some(job.clone()),
                visible: true,
                ..Default::default()
            };
            job.emit(&event);
            assert!(state.auto_admin_visible());
            assert_eq!(job.phase(), FINISHED);
            assert!(state.auto_admin_view().unwrap().finished);
            state.apply_input(InputEvent::key(key));
            assert!(!state.auto_admin_visible());
            assert!(rx.try_recv().is_err());
        }

        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
        state.auto_admin = AutoAdminState {
            job: Some(job.clone()),
            visible: true,
            ..Default::default()
        };
        job.emit(&event);
        let button =
            ui::auto_admin_layout(Rect::new(0, 0, 120, 40), &state.auto_admin_view().unwrap())
                .buttons[0];
        let point = (button.x, button.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert!(state.auto_admin_visible());
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(!state.auto_admin_visible());
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn approval_click_requires_its_own_matching_release_and_resize_cancels_it() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, _rx) = job(storage::AutoAdminPolicy::Manual);
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    let area = ui::auto_admin_layout(Rect::new(0, 0, 120, 40), &state.auto_admin_view().unwrap())
        .buttons[0];
    let point = (area.x, area.y);
    state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(job.phase(), WAITING);
    state.handle_auto_admin_input(&InputEvent::mouse_down(PointerButton::Left, point));
    state.handle_auto_admin_input(&InputEvent::Resize {
        width: 120,
        height: 40,
    });
    state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(job.phase(), WAITING);
    state.handle_auto_admin_input(&InputEvent::mouse_down(PointerButton::Left, point));
    state.handle_auto_admin_input(&InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(job.phase(), RUNNING);
}

#[test]
fn modal_captures_ctrl_c_escape_and_page_shortcuts_and_stays_visible_with_f12() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    state.auto_admin = AutoAdminState {
        job: Some(job),
        visible: true,
        ..Default::default()
    };
    let old_screen = state.active_screen();
    for input in [
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Char('c'),
            InputModifiers::new(true, false, false),
        )),
        InputEvent::Key(KeyInput::new(InputKey::Escape)),
        InputEvent::Key(KeyInput::new(InputKey::Char('r'))),
    ] {
        assert_eq!(state.apply_input(input), ShellAction::Redraw);
    }
    assert_eq!(state.active_screen(), old_screen);
    assert!(state.last_key_event.is_none());
    assert_eq!(rx.try_iter().count(), 3);
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::F(12))));
    assert!(state.auto_admin_visible());
    assert!(state.auto_admin_running());
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::F(12))));
    assert!(
        state.auto_admin_visible(),
        "holding F12 must keep the active task in the foreground"
    );
    state.apply_input(InputEvent::Key(KeyInput::with_phase(
        InputKey::F(12),
        InputModifiers::NONE,
        InputPhase::Release,
    )));
    state.apply_input(InputEvent::Key(KeyInput::new(InputKey::F(12))));
    assert!(state.auto_admin_visible());
    assert!(rx.try_recv().is_err(), "F12 must not reach the child");
}

#[test]
fn finished_terminal_keeps_keyboard_scrollback_available() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (80, 24),
        ShellHomeMode::User,
    );
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    for index in 0..60 {
        job.emit(&OperationEvent::Output {
            text: format!("Output line {index}"),
        });
    }
    job.finish(Ok("Done".into()));
    state.auto_admin = AutoAdminState {
        job: Some(job.clone()),
        visible: true,
        ..Default::default()
    };
    state.apply_input(InputEvent::Key(KeyInput::with_modifiers(
        InputKey::PageUp,
        InputModifiers::SHIFT,
    )));
    assert!(job.view_model(false, None, 0).terminal.scrollback_offset > 0);
    state.apply_input(InputEvent::Key(KeyInput::with_modifiers(
        InputKey::PageDown,
        InputModifiers::SHIFT,
    )));
    assert_eq!(job.view_model(false, None, 0).terminal.scrollback_offset, 0);
    assert!(rx.try_recv().is_err());
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert!(!state.auto_admin_visible());
}

#[test]
fn output_history_can_be_dragged_without_hover_while_running_or_finished() {
    for finished in [false, true] {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
        state.show_auto_admin_job(job.clone());
        for index in 0..80 {
            job.emit(&OperationEvent::Output {
                text: format!("Output line {index}"),
            });
        }
        if finished {
            job.finish(Ok("Done".into()));
        }
        let view = state.auto_admin_view().unwrap();
        let layout = ui::auto_admin_layout_in(state.auto_admin_available_area(), &view);
        let bar = layout.terminal_scrollbar.unwrap();
        state.apply_input(InputEvent::mouse_down(
            PointerButton::Left,
            (bar.thumb.x, bar.thumb.y),
        ));
        state.apply_input(InputEvent::mouse_drag(
            PointerButton::Left,
            (bar.track.x, bar.track.y),
        ));
        let oldest = state.auto_admin_view().unwrap();
        assert_eq!(
            oldest.terminal.scrollback_offset,
            oldest.terminal.scrollback_rows
        );
        assert!(oldest.terminal.cells.iter().any(|cell| cell.symbol == "0"));
        state.apply_input(InputEvent::mouse_drag(
            PointerButton::Left,
            (bar.track.x, bar.track.bottom()),
        ));
        state.apply_input(InputEvent::mouse_up(
            PointerButton::Left,
            (bar.track.x, bar.track.bottom()),
        ));
        assert_eq!(
            state.auto_admin_view().unwrap().terminal.scrollback_offset,
            0
        );
        for cancel in [
            InputEvent::FocusLost,
            InputEvent::Resize {
                width: 120,
                height: 40,
            },
        ] {
            state.apply_input(InputEvent::mouse_down(
                PointerButton::Left,
                (bar.thumb.x, bar.thumb.y),
            ));
            state.apply_input(cancel);
            state.apply_input(InputEvent::mouse_drag(
                PointerButton::Left,
                (bar.track.x, bar.track.y),
            ));
            assert_eq!(
                state.auto_admin_view().unwrap().terminal.scrollback_offset,
                0
            );
        }
        assert!(state.auto_admin_visible());
        assert!(
            rx.try_iter()
                .all(|input| matches!(input, OperationInput::Resize { .. }))
        );
    }
}

#[test]
fn closing_pending_approval_denies_it_and_reopening_cannot_approve_it() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (80, 24),
        ShellHomeMode::User,
    );
    let (tx, _rx) = mpsc::channel();
    let job = state
        .begin_auto_admin("Remove demo".into(), true, tx)
        .unwrap();
    assert_eq!(job.phase(), WAITING);
    assert!(!state.auto_admin.approve_selected);
    let (tx, _rx) = mpsc::channel();
    assert!(
        state
            .begin_auto_admin("Remove other".into(), true, tx)
            .is_none()
    );
    assert_eq!(state.auto_admin.job.as_ref().unwrap(), &job);
    state.apply_input(InputEvent::from_key_label("F12"));
    assert!(job.wait_for_approval().is_err());
    state.apply_input(InputEvent::Key(KeyInput::with_phase(
        InputKey::F(12),
        InputModifiers::NONE,
        InputPhase::Release,
    )));
    state.apply_input(InputEvent::from_key_label("F12"));
    state.apply_input(InputEvent::from_key_label("Right"));
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(job.phase(), DENIED);
}

#[test]
fn requests_read_the_saved_policy_and_fail_closed_when_config_cannot_be_read() {
    let root = std::env::temp_dir().join(format!(
        "tundra-auto-admin-policy-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = platform::build_windows_app_paths(
        root.join("roaming"),
        root.join("local"),
        root.join("temp"),
    )
    .unwrap();
    let storage = StorageManager::open(paths).unwrap().manager;
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (80, 24));
    state.storage_manager = Some(storage.clone());
    for (policy, expected) in [
        (storage::AutoAdminPolicy::Manual, WAITING),
        (storage::AutoAdminPolicy::Automatic, RUNNING),
        (storage::AutoAdminPolicy::Deny, DENIED),
    ] {
        let mut config = storage.load_config().unwrap();
        config.auto_admin = policy;
        storage.save_config(&config).unwrap();
        let (tx, _rx) = mpsc::channel();
        let job = state
            .begin_auto_admin("System operation".into(), true, tx)
            .unwrap();
        assert_eq!(job.phase(), expected);
        state.stop_auto_admin();
        // This policy-only fixture has no worker to report its stopped result.
        job.finish(Err("stopped".into()));
        state.poll_auto_admin();
    }
    std::fs::remove_file(&storage.layout().config_path).unwrap();
    let (tx, _rx) = mpsc::channel();
    let job = state
        .begin_auto_admin("System operation".into(), true, tx)
        .unwrap();
    assert_eq!(job.phase(), DENIED);
    assert!(job.wait_for_approval().is_err());
    platform::cleanup_temp_path(&root).unwrap();
}

#[test]
fn confirmation_scroll_stops_at_the_last_description_line() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    let (tx, _rx) = mpsc::channel();
    state
        .begin_auto_admin(
            (0..30)
                .map(|i| format!("Affected item {i}"))
                .collect::<Vec<_>>()
                .join("\n"),
            true,
            tx,
        )
        .unwrap();
    for _ in 0..30 {
        state.apply_input(InputEvent::key(InputKey::Down));
    }
    let view = state.auto_admin_view().unwrap();
    let layout = ui::auto_admin_layout(Rect::new(0, 0, 120, 40), &view);
    assert_eq!(usize::from(view.scroll + layout.description.height), 30);
    assert!(view.confirming);
}

#[test]
fn background_question_reopens_auto_admin_and_captures_input() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (100, 30),
        ShellHomeMode::User,
    );
    state.enter_new_page(ShellScreen::Management);
    let owner = state.active_page_id();
    let (tx, _rx) = mpsc::channel();
    let job = state
        .begin_auto_admin("Background operation".into(), false, tx)
        .unwrap();
    state.continue_page_tasks_in_background(owner);
    assert!(!state.auto_admin_visible());
    job.emit(&OperationEvent::Question {
        id: "password".into(),
        prompt: "Password".into(),
        choices: vec![],
        secret: true,
    });
    assert!(state.poll_auto_admin());
    assert!(state.auto_admin_visible());
    assert!(state.handle_auto_admin_input(&InputEvent::from_key_label("a")));
    assert_eq!(state.page_screen(owner), None);
    job.finish(Err("fixture complete".into()));
    state.poll_auto_admin();
}

#[test]
fn running_auto_admin_f12_reaches_page_close_choices_and_stay_restores_its_input() {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (100, 30),
        ShellHomeMode::User,
    );
    state.enter_new_page(ShellScreen::Management);
    let owner = state.active_page_id();
    let (tx, rx) = mpsc::channel();
    let job = state
        .begin_auto_admin("Managed operation".into(), false, tx)
        .unwrap();
    state.apply_input(InputEvent::key(InputKey::F(12)));
    assert!(!state.auto_admin_visible());
    assert_eq!(
        state.app.notification_center().active_modal_action_count(),
        3
    );
    job.emit(&OperationEvent::Question {
        id: "choice".into(),
        prompt: "Continue?".into(),
        choices: vec![],
        secret: false,
    });
    state.poll_auto_admin();
    assert!(
        !state.auto_admin_visible(),
        "close choice retains input while pending"
    );
    state.apply_input(InputEvent::key(InputKey::Escape));
    assert!(state.auto_admin_visible());
    assert_eq!(state.active_page_id(), owner);
    assert!(!state.notification_has_active_modal());
    assert!(
        rx.try_iter()
            .all(|input| matches!(input, OperationInput::Resize { .. })),
        "close-choice keys must not reach the operation"
    );
    state.refresh_hit_map();
    assert!(state.frame_layout.unwrap().back_action.is_none());
    state.apply_input(InputEvent::key(InputKey::F(12)));
    assert!(!state.auto_admin_visible());
    assert_eq!(
        state.app.notification_center().active_modal_action_count(),
        3
    );
    state.apply_input(InputEvent::key(InputKey::Enter));
    assert_eq!(state.page_screen(owner), None);
    state.poll_auto_admin();
    assert!(
        state.auto_admin_visible(),
        "background question still needs an answer"
    );
    job.finish(Ok("Done".into()));
    state.poll_auto_admin();
}
