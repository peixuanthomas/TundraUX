use super::*;
use ui::KeyModifiers as InputModifiers;
fn job(policy: storage::AutoAdminPolicy) -> (AutoAdminJob, mpsc::Receiver<OperationInput>) {
    let (tx, rx) = mpsc::channel();
    (
        AutoAdminJob::new("Remove demo package".into(), policy, tx),
        rx,
    )
}

#[test]
fn short_questions_default_to_cancel_and_accept_arrows_or_numbers() {
    let (job, responses) = job(storage::AutoAdminPolicy::Automatic);
    let cancel = i18n::tr!("permissions-cancel");
    let apply = i18n::tr!("permissions-confirm");
    let question = OperationEvent::Question {
        id: "permissions-apply".into(),
        prompt: "Review".into(),
        choices: vec![cancel.clone(), apply.clone()],
        secret: false,
    };
    for (key, focus, expected) in [
        (None, Some(2), &cancel),
        (Some(InputKey::Right), Some(3), &apply),
        (Some(InputKey::Char('2')), None, &apply),
    ] {
        job.emit(&question);
        if let Some(key) = key {
            job.key(&KeyInput::new(key));
        }
        let model = job.view_model(false, None, 0);
        assert_eq!(model.button_focus, focus);
        assert!(model.choices.is_some());
        assert!(job.key(&KeyInput::new(InputKey::Enter)));
        assert!(matches!(
            responses.try_recv().unwrap(),
            OperationInput::Answer { id, value } if id == "permissions-apply" && &value == expected
        ));
    }
}

#[test]
fn network_questions_send_the_original_safe_reply_in_both_languages() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let (job, responses) = job(storage::AutoAdminPolicy::Automatic);
    for language in ["en-US", "zh-CN"] {
        let snapshot = i18n::LanguageSnapshot::load(&root, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(Arc::new(snapshot));
        for (id, action, safe) in [
            ("network-confirm-120", "Keep", "Restore"),
            ("network-preview", "Apply", "Cancel"),
            ("forget-saved-wifi", "Forget", "Cancel"),
        ] {
            job.emit(&OperationEvent::Question {
                id: id.into(),
                prompt: "Review".into(),
                choices: vec![action.into(), safe.into()],
                secret: false,
            });
            let model = job.view_model(false, None, 0);
            assert_eq!(model.button_focus, Some(3));
            if language == "zh-CN" {
                assert_ne!(model.choices.unwrap().labels[1], safe);
            }
            job.key(&KeyInput::new(InputKey::Enter));
            assert!(matches!(
                responses.try_recv().unwrap(),
                OperationInput::Answer { value, .. } if value == safe
            ));
        }
    }
}

#[test]
fn long_secret_and_multi_choice_questions_keep_numbered_input() {
    let (job, responses) = job(storage::AutoAdminPolicy::Automatic);
    for (secret, choices) in [
        (false, vec!["First".into(), "长".repeat(13)]),
        (false, vec!["First".into(), "Two\nlines".into()]),
        (false, vec!["First".into(), "Second".into(), "Third".into()]),
        (true, vec!["First".into(), "Second".into()]),
    ] {
        job.emit(&OperationEvent::Question {
            id: "choice".into(),
            prompt: "Choose".into(),
            choices,
            secret,
        });
        assert!(job.view_model(false, None, 0).choices.is_none());
        job.key(&KeyInput::new(InputKey::Right));
        job.key(&KeyInput::new(InputKey::Enter));
        assert!(responses.try_recv().is_err());
        job.paste("1");
        job.key(&KeyInput::new(InputKey::Enter));
        assert!(matches!(
            responses.try_recv().unwrap(),
            OperationInput::Answer { value, .. } if value == "First"
        ));
    }
}

#[test]
fn structured_questions_edit_at_the_cursor_and_keep_passwords_masked() {
    for secret in [false, true] {
        let (job, responses) = job(storage::AutoAdminPolicy::Automatic);
        job.emit(&OperationEvent::Question {
            id: "answer".into(),
            prompt: "Input".into(),
            choices: vec![],
            secret,
        });
        job.paste("甲乙");
        job.key(&KeyInput::new(InputKey::Left));
        job.paste("文");
        let model = job.view_model(false, None, 0);
        assert_eq!(
            model.input.as_deref(),
            Some(if secret { "> •••" } else { "> 甲文乙" })
        );
        assert_eq!(
            model
                .input_editing
                .input("answer", if secret { "•••" } else { "甲文乙" })
                .cursor(),
            2
        );
        job.key(&KeyInput::new(InputKey::Enter));
        assert!(
            matches!(responses.recv_timeout(Duration::from_secs(1)).unwrap(),
            OperationInput::Answer { value, .. } if value == "甲文乙")
        );
    }
}

#[test]
fn history_keeps_output_and_result_without_secret_input_or_snapshot_contents() {
    use platform::task_history::{HistoryStore, TaskRecorder, TaskStatus, TaskSummary};
    let temp = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join("TundraUX");
    let root = platform::create_temp_dir(&temp, "aa-history-test").unwrap();
    let store = HistoryStore::new(&root);
    let recorder = TaskRecorder::new(
        store.clone(),
        TaskSummary::new("task".into(), "auto-admin".into(), "services".into()),
    )
    .unwrap();
    let id = recorder.id().to_owned();
    let (job, _) = job(storage::AutoAdminPolicy::Automatic);
    job.record_history(recorder, "services".into());
    job.emit(&OperationEvent::Question {
        id: "sudo-password".into(),
        prompt: "Secret prompt".into(),
        choices: vec![],
        secret: true,
    });
    job.paste("private-password");
    assert!(!format!("{:?}", job.view_model(false, None, 0)).contains("private-password"));
    job.key(&KeyInput::new(InputKey::Enter));
    job.emit(&OperationEvent::Snapshot {
        snapshot: platform::management::ManagementSnapshot {
            notices: vec!["protected configuration contents".into()],
            ..Default::default()
        },
    });
    job.emit(&OperationEvent::Output {
        text: "safe output".into(),
    });
    job.finish(Ok("done".into()));
    let (bytes, _) = store.output(&id, 0, 4096).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("safe output"));
    assert_eq!(text.matches("done").count(), 1);
    assert!(!text.contains("private-password"));
    assert!(!text.contains("protected configuration"));
    assert!(!text.contains("Secret prompt"));
    assert_eq!(store.read(&id).unwrap().status, TaskStatus::Succeeded);
    drop(job);
    platform::cleanup_temp_path(&root).unwrap();
}

#[test]
fn approval_is_required_before_worker_runs_and_denial_never_runs_it() {
    let (manual, _) = job(storage::AutoAdminPolicy::Manual);
    assert_eq!(manual.phase(), WAITING);
    manual.key(&KeyInput::new(InputKey::Char('y')));
    assert_eq!(manual.phase(), WAITING);
    manual.decide(false);
    assert!(manual.wait_for_approval().is_err());
    manual.decide(true);
    assert!(manual.wait_for_approval().is_err());
    let (automatic, _) = job(storage::AutoAdminPolicy::Automatic);
    assert!(automatic.wait_for_approval().is_ok());
    let (denied, _) = job(storage::AutoAdminPolicy::Deny);
    assert!(denied.wait_for_approval().is_err());
}

#[test]
fn worker_waits_for_explicit_approval_and_runs_once() {
    let (job, _inputs) = job(storage::AutoAdminPolicy::Manual);
    let worker_job = job.clone();
    let (done, result) = mpsc::channel();
    let fixture = crate::tasks::tests::TaskFixture::new();
    let worker = spawn_task(
        &fixture.group,
        TaskId::from_static("approval"),
        Arc::new(i18n::LanguageSnapshot::embedded(0)),
        Some(&job),
        move || {
            let result = worker_job.run_approved(std::convert::identity, || {
                done.send("executed").unwrap();
                Ok(())
            });
            worker_job.finish_result(&result, |()| "Done".into());
        },
    )
    .unwrap();
    assert!(result.recv_timeout(Duration::from_millis(30)).is_err());
    job.decide(true);
    assert_eq!(
        result.recv_timeout(Duration::from_secs(2)).unwrap(),
        "executed"
    );
    job.decide(true);
    worker.join().unwrap();
    assert!(result.try_recv().is_err());
    assert_eq!(job.phase(), FINISHED);
    assert_eq!(job.0.display.lock().unwrap().status, "Done");
}

#[test]
fn terminal_accepts_yes_no_navigation_paste_and_enter_without_answer_translation() {
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    for key in [
        InputKey::Char('y'),
        InputKey::Enter,
        InputKey::Up,
        InputKey::Escape,
    ] {
        job.key(&KeyInput::new(key));
    }
    job.paste("中文");
    let bytes = rx
        .try_iter()
        .flat_map(|input| match input {
            OperationInput::Terminal { bytes } => bytes,
            _ => panic!("unexpected input"),
        })
        .collect::<Vec<_>>();
    assert_eq!(bytes, b"y\r\x1b[A\x1b\xe4\xb8\xad\xe6\x96\x87");
    job.key(&KeyInput::with_phase(
        InputKey::Char('n'),
        InputModifiers::NONE,
        InputPhase::Release,
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn password_retry_clears_input_and_ignores_stale_clicks_and_typing_during_verification() {
    let (job, responses) = job(storage::AutoAdminPolicy::Automatic);
    let question = OperationEvent::Question {
        id: "sudo-password".into(),
        prompt: "System authorization required".into(),
        choices: vec![],
        secret: true,
    };
    job.emit(&question);
    let first = job.view_model(false, None, 0);
    assert_eq!(first.body, AutoAdminBody::Password);
    assert!(first.input_sensitive);
    let revision = first.choices.unwrap().revision;
    job.answer_choice(revision, 0);
    assert!(responses.try_recv().is_err());
    job.paste("wrong password");
    job.answer_choice(revision, 0);
    assert!(matches!(
        responses.try_recv().unwrap(),
        OperationInput::Answer { id, value } if id == "sudo-password" && value == "wrong password"
    ));
    assert_eq!(
        job.view_model(false, None, 0).body,
        AutoAdminBody::Verifying
    );
    job.key(&KeyInput::new(InputKey::Char('x')));
    job.paste("ignored");
    job.emit(&question);
    let retry = job.view_model(false, None, 0);
    assert_eq!(retry.body, AutoAdminBody::PasswordRetry);
    assert_eq!(retry.status, i18n::tr!("aa-password-retry"));
    assert_eq!(retry.input.as_deref(), Some("> "));
    assert!(!job.password_cancelled());
    job.answer_choice(revision, 1);
    assert!(responses.try_recv().is_err());
    assert!(job.key(&KeyInput::new(InputKey::Escape)));
    assert!(job.password_cancelled());
    assert!(matches!(
        responses.try_recv().unwrap(),
        OperationInput::Cancel
    ));
    assert!(
        job.0
            .display
            .lock()
            .unwrap()
            .parser
            .screen()
            .contents()
            .is_empty()
    );
}

#[test]
fn policy_change_accepts_enter_and_keeps_the_result_compact() {
    let (tx, responses) = mpsc::channel();
    let job = AutoAdminJob::new(
        i18n::tr!(
            "aa-policy-change",
            policy = i18n::tr!("aa-policy-system-manual")
        ),
        storage::AutoAdminPolicy::Manual,
        tx,
    );
    job.decide(true);
    job.emit(&OperationEvent::Question {
        id: "sudo-password".into(),
        prompt: String::new(),
        choices: vec![],
        secret: true,
    });
    job.paste("private");
    job.key(&KeyInput::new(InputKey::Tab));
    assert_eq!(job.view_model(false, None, 0).button_focus, Some(2));
    assert!(job.key(&KeyInput::new(InputKey::Enter)));
    assert!(
        matches!(responses.try_recv().unwrap(), OperationInput::Answer { value, .. } if value == "private")
    );
    job.finish(Ok(i18n::tr!("aa-completed")));
    let result = job.view_model(false, None, 0);
    assert_eq!(result.body, AutoAdminBody::Status);
    assert_eq!(result.status, i18n::tr!("aa-completed"));
    assert!(result.input.is_none() && result.choices.is_none());
}

#[test]
fn settings_and_progress_do_not_fill_terminal_or_duplicate_the_result() {
    let render = |model: &ui::AutoAdminViewModel| {
        let bounds = Rect::new(0, 0, 128, 42);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(128, 42)).unwrap();
        terminal
            .draw(|frame| {
                ui::render_auto_admin(frame, bounds, model, &ui::RenderContext::default())
            })
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
    };
    for action in ["set_system_timezone", "update_tundraux"] {
        let (job, _) = job(storage::AutoAdminPolicy::Automatic);
        job.emit(&OperationEvent::Started {
            kind: ManagementKind::SystemSettings,
            action: action.into(),
            target: Some("internal".into()),
        });
        if action == "update_tundraux" {
            for percent in 1..=100 {
                job.emit(&OperationEvent::Progress {
                    message: "Downloading".into(),
                    percent: Some(percent),
                });
            }
            let current = job.view_model(false, None, 0);
            assert_eq!(current.body, AutoAdminBody::Status);
            assert_eq!(current.status, "100% Downloading");
            let screen = render(&current);
            assert!(screen.contains("100% Downloading"));
            assert_eq!(screen.matches("Downloading").count(), 1);
        }
        job.finish(Ok("Updated".into()));
        let result = job.view_model(false, None, 0);
        assert_eq!(result.status, "Updated");
        assert_eq!(render(&result).matches("Updated").count(), 1);
        assert!(
            result
                .terminal
                .cells
                .iter()
                .all(|cell| cell.symbol.trim().is_empty())
        );
    }
}

#[test]
fn ordinary_terminal_output_and_result_remain_visible_once() {
    let (job, _) = job(storage::AutoAdminPolicy::Automatic);
    job.emit(&OperationEvent::TerminalOutput {
        bytes: b"child output\r\n".to_vec(),
    });
    job.finish(Ok("Done".into()));
    let model = job.view_model(false, None, 0);
    assert_eq!(model.body, AutoAdminBody::Terminal);
    assert!(model.status.is_empty());
    let text = job.0.display.lock().unwrap().parser.screen().contents();
    assert_eq!(text, "child output\nDone");
}

#[test]
fn password_is_never_added_to_terminal_output_or_debug_text() {
    let (job, rx) = job(storage::AutoAdminPolicy::Automatic);
    job.emit(&OperationEvent::Question {
        id: "sudo-password".into(),
        prompt: "Password:".into(),
        choices: vec![],
        secret: true,
    });
    job.paste("test-secret");
    assert!(job.view_model(false, None, 0).input_sensitive);
    assert!(
        !job.0
            .display
            .lock()
            .unwrap()
            .parser
            .screen()
            .contents()
            .contains("test-secret")
    );
    assert!(!format!("{job:?}").contains("test-secret"));
    job.key(&KeyInput::new(InputKey::Enter));
    assert!(
        matches!(rx.try_recv().unwrap(), OperationInput::Answer { id, value } if id == "sudo-password" && value == "test-secret")
    );
    assert!(job.0.display.lock().unwrap().question.is_none());
    assert!(!job.view_model(false, None, 0).input_sensitive);
}
