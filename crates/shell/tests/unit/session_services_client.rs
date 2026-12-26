use super::*;
use identity::{AuthSession, IdentitySource, UserRole};
use serde_json::json;
use storage::SessionConfigStore;
use workspace_protocol::ServiceVersion;

fn snapshot(session: Option<&str>, revision: u64) -> ServiceSessionSnapshot {
    let domain = |value| Ok(ServiceVersion { revision, value });
    let auth = session.map(|session| AuthSession {
        source: IdentitySource::SystemCurrentProcess,
        session_id: session.into(),
        user_id: "user".into(),
        username: "user".into(),
        role: UserRole::User,
        started_at_epoch_ms: 1,
    });
    ServiceSessionSnapshot {
        authorization: domain(json!(auth)),
        config: domain(json!(storage::StorageConfig::default())),
        profile: domain(json!(SessionProfile::default())),
        home: domain(json!(workspace_protocol::HomePreferences::default())),
        clock_profile: domain(json!(
            crate::session_services::clock::SharedClockProfile::default()
        )),
        clock_time: domain(json!(null)),
        files: domain(json!(FileOperationStatus::default())),
        system: domain(json!(null)),
        system_requests: domain(json!({"active": true, "refresh": true})),
    }
}

#[test]
fn component_context_is_thread_local_and_restored_during_unwind() {
    let (shell, _) = SessionServicesClient::test_connection(snapshot(None, 0), WorkerRole::Shell);
    let first = shell.for_component(SessionId(1)).unwrap();
    let second = shell.for_component(SessionId(2)).unwrap();
    let current = || SessionServicesClient::current().unwrap();
    shell.with_current(|| {
        std::thread::scope(|threads| {
            threads.spawn(|| {
                first.with_current(|| {
                    assert!(Arc::ptr_eq(&current(), &first));
                    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        second.with_current(|| {
                            assert!(Arc::ptr_eq(&current(), &second));
                            panic!("component stopped");
                        })
                    }));
                    assert!(panic.is_err());
                    assert!(Arc::ptr_eq(&current(), &first));
                })
            });
            assert!(Arc::ptr_eq(&current(), &shell));
        });
    });
    assert!(SessionServicesClient::current().is_none());
}

#[test]
fn components_observe_every_publication_and_only_their_own_replies() {
    let initial = snapshot(Some("first"), 1);
    let (shell, mut requests) =
        SessionServicesClient::test_connection(initial.clone(), WorkerRole::Shell);
    let first = shell.for_component(SessionId(1)).unwrap();
    let second = shell.for_component(SessionId(2)).unwrap();
    assert!(Arc::ptr_eq(&shell.connection, &first.connection));
    assert!(Arc::ptr_eq(
        &first.snapshot().unwrap().2,
        &second.snapshot().unwrap().2
    ));
    assert!(!first.is_shell() && !second.is_shell());
    assert!(!first.take_system_refresh());
    assert!(shell.take_system_refresh());
    for refresh in [
        None,
        Some(initial.clone()),
        Some(snapshot(Some("first"), 2)),
    ] {
        for client in [&shell, &first, &second] {
            assert!(client.has_updates());
            client.acknowledge_updates();
            assert!(!client.has_updates());
        }
        shell.refresh_for_test(refresh);
    }
    for client in [&shell, &first, &second] {
        assert!(client.has_updates());
        client.acknowledge_updates();
    }
    let operation = SessionServicesClient::authorized(ServiceOperation::ReadTextClipboard, 2);
    let first_reply = first.submit(operation.clone()).unwrap();
    let second_reply = second.submit(operation).unwrap();
    let first_request = requests.try_recv().unwrap();
    let second_request = requests.try_recv().unwrap();
    assert!(matches!(
        first_request.operation,
        ServiceOperation::Authorized {
            component: Some(SessionId(1)),
            authorization_revision: 2,
            ..
        }
    ));
    second_request
        .completion
        .finish(Err(ServiceError::Conflict));
    assert_eq!(
        second_reply.try_recv().unwrap(),
        Err(ServiceError::Conflict)
    );
    assert!(second.has_updates());
    assert!(!first.has_updates() && !shell.has_updates());
    first_request.completion.finish(Ok(ServiceValue::Empty));
    assert_eq!(first_reply.try_recv().unwrap(), Ok(ServiceValue::Empty));
    assert!(first.has_updates());
    first.sync.lock().unwrap().pending_profile = true;
    assert!(!second.sync.lock().unwrap().pending_profile);
    first.request_system_status(Some(true), false).unwrap();
    assert_eq!(first.completions.lock().unwrap().len(), 1);
    assert!(second.completions.lock().unwrap().is_empty());
    assert!(shell.completions.lock().unwrap().is_empty());
    let token = first.submit_input_effect_token();
    second.complete_input_effect_token(second.submit_input_effect_token());
    assert!(!first.input_effect_fence_complete(token));
    assert_eq!(shell.input_effect_fence(), 0);
}

#[test]
fn component_reads_and_queued_work_cannot_cross_logins() {
    let (shell, _) = SessionServicesClient::test_connection(snapshot(None, 0), WorkerRole::Shell);
    let guest = shell.for_component(SessionId(1)).unwrap();
    let (_, _, view) = guest.snapshot().unwrap();
    assert!(view.config.is_ok() && view.clock_time.is_ok());
    assert!(view.profile.is_err() && view.files.is_err() && view.system.is_err());
    assert!(view.system_requests.is_err());
    assert!(guest.for_component(SessionId(2)).is_err());
    assert!(
        SessionServicesClient::for_test(snapshot(None, 0))
            .for_component(SessionId(3))
            .is_err()
    );
    guest.with_current(|| {
        assert!(shell.execute(ExplorerSharedRequest::Snapshot).is_err());
        assert!(shell.load_config().is_ok());
    });
    shell.refresh_for_test(Some(snapshot(Some("first"), 1)));
    assert!(guest.snapshot().is_err());
    let component = shell.for_component(SessionId(2)).unwrap();
    component.with_context(Some(1), || {
        assert!(shell.execute(ExplorerSharedRequest::Snapshot).is_ok());
        shell.refresh_for_test(Some(snapshot(Some("first"), 2)));
        assert!(shell.load_config().is_err());
    });
    assert!(component.snapshot().is_ok());
    shell.refresh_for_test(Some(snapshot(Some("second"), 3)));
    assert!(component.snapshot().is_err());
    let (_, expired) = component.snapshot_for_update().unwrap();
    assert_eq!(
        expired.authorization.as_ref().unwrap().value,
        serde_json::Value::Null
    );
    assert!(expired.config.is_err() && expired.clock_time.is_err());
    assert!(
        component
            .submit(SessionServicesClient::authorized(
                ServiceOperation::ReadTextClipboard,
                3,
            ))
            .is_err()
    );
    assert!(shell.load_config().is_ok());
}

#[test]
fn a_saturated_queue_still_accepts_a_file_completion() {
    let (client, mut requests) = SessionServicesClient::test_connection(
        snapshot(Some("user"), 7),
        WorkerRole::App(SessionId(1)),
    );
    let mut ordinary = 0;
    while client.submit(ServiceOperation::ReadConfig).is_ok() {
        ordinary += 1;
    }
    assert!(ordinary > 0);
    assert!(
        client
            .submit_file_activity(&ExplorerSharedRequest::SetBusy(true), 7)
            .is_err()
    );
    let finished = client
        .submit_file_activity(
            &ExplorerSharedRequest::Batch(vec![ExplorerSharedRequest::SetBusy(false)]),
            7,
        )
        .unwrap();
    for _ in 0..ordinary {
        assert!(matches!(
            requests.try_recv().unwrap().operation,
            ServiceOperation::ReadConfig
        ));
    }
    let request = requests.try_recv().unwrap();
    assert!(matches!(
        request.operation,
        ServiceOperation::Authorized { .. }
    ));
    request.completion.finish(Ok(ServiceValue::Versioned {
        revision: 8,
        value: json!(ExplorerSharedSnapshot::default()),
    }));
    assert!(finished.try_recv().unwrap().is_ok());
}

#[test]
fn slow_file_reservation_waits_for_the_actual_outcome() {
    let (client, mut requests) = SessionServicesClient::test_connection(
        snapshot(Some("user"), 7),
        WorkerRole::App(SessionId(1)),
    );
    std::thread::scope(|scope| {
        let started = scope.spawn(|| client.execute(ExplorerSharedRequest::SetBusy(true)));
        let request = requests.blocking_recv().unwrap();
        std::thread::sleep(REQUEST_TIMEOUT + Duration::from_millis(100));
        request.completion.finish(Ok(ServiceValue::Versioned {
            revision: 8,
            value: json!(ExplorerSharedSnapshot {
                busy: true,
                ..Default::default()
            }),
        }));
        assert!(started.join().unwrap().unwrap().busy);
    });
}

#[test]
fn only_file_views_fetch_paths_once_per_authorized_revision() {
    let mut initial = snapshot(Some("first"), 1);
    initial.files.as_mut().unwrap().value = json!({
        "has_clipboard": true, "can_undo": false, "busy": true,
    });
    let (shell, mut requests) =
        SessionServicesClient::test_connection(initial.clone(), WorkerRole::Shell);
    let explorer = shell.for_component(SessionId(1)).unwrap();
    let clock = shell.for_component(SessionId(2)).unwrap();
    for client in [&shell, &explorer, &clock] {
        let (_, snapshot) = client.snapshot_for_update().unwrap();
        assert!(
            snapshot
                .files
                .as_ref()
                .unwrap()
                .value
                .get("clipboard")
                .is_none()
        );
    }
    let navigation = explorer.execute(ExplorerSharedRequest::Snapshot).unwrap();
    assert!(navigation.busy && navigation.clipboard.is_none());
    assert!(requests.is_empty());
    let read_files = || {
        explorer
            .file_snapshot(&explorer.snapshot().unwrap().2, true)
            .unwrap()
            .0
    };
    let clipboard = ExplorerClipboard {
        mode: file_service::ExplorerClipboardMode::Copy,
        paths: vec!["selected.txt".into()],
    };
    for _ in 0..8 {
        let pending = read_files();
        assert!(pending.busy && pending.clipboard.is_none());
        assert!(explorer.clipboard_available(false));
    }
    let request = requests.try_recv().unwrap();
    assert!(requests.is_empty());
    assert_eq!(
        request.operation,
        ServiceOperation::Authorized {
            authorization_revision: 1,
            component: Some(SessionId(1)),
            operation: Box::new(ServiceOperation::ReadFileOperations),
        }
    );
    let reply = Ok(ServiceValue::Versioned {
        revision: 1,
        value: json!(ExplorerSharedSnapshot {
            clipboard: Some(clipboard.clone()),
            busy: true,
            ..ExplorerSharedSnapshot::default()
        }),
    });
    request.completion.finish(reply.clone());
    assert!(explorer.has_updates());
    assert!(!clock.has_updates() && !shell.has_updates());
    for _ in 0..8 {
        assert_eq!(read_files().clipboard.as_ref(), Some(&clipboard));
    }
    assert!(requests.is_empty());

    initial.authorization.as_mut().unwrap().revision = 2;
    shell.refresh_for_test(Some(initial.clone()));
    assert!(read_files().clipboard.is_none());
    let pending = requests.try_recv().unwrap();
    initial.files.as_mut().unwrap().revision = 2;
    shell.refresh_for_test(Some(initial.clone()));
    pending.completion.finish(reply);
    assert!(!explorer.clipboard_available(false));
    assert!(read_files().clipboard.is_none());
    let pending = requests.try_recv().unwrap();
    pending.completion.finish(Err(ServiceError::Unavailable));
    assert!(
        explorer
            .file_snapshot(&explorer.snapshot().unwrap().2, true)
            .is_err()
    );
    assert!(!explorer.clipboard_available(false));
    initial.files.as_mut().unwrap().revision = 3;
    initial.files.as_mut().unwrap().value = json!(FileOperationStatus::default());
    shell.refresh_for_test(Some(initial));
    let cleared = read_files();
    assert!(!cleared.busy && cleared.clipboard.is_none());
    assert!(!explorer.clipboard_available(true));
    assert!(requests.is_empty());
}

#[test]
fn local_copy_reuses_only_the_current_authorized_reply() {
    let mut initial = snapshot(Some("first"), 1);
    initial.files.as_mut().unwrap().value["has_clipboard"] = json!(true);
    let (client, requests) =
        SessionServicesClient::test_connection(initial, WorkerRole::App(SessionId(1)));
    let reply = |revision, path: &str| ServiceValue::Versioned {
        revision,
        value: json!(ExplorerSharedSnapshot {
            clipboard: Some(ExplorerClipboard {
                mode: file_service::ExplorerClipboardMode::Copy,
                paths: vec![path.into()],
            }),
            ..ExplorerSharedSnapshot::default()
        }),
    };
    client.cache_clipboard_reply(1, reply(1, "new")).unwrap();
    client.cache_clipboard_reply(1, reply(0, "old")).unwrap();
    client
        .cache_clipboard_reply(0, reply(1, "previous-login"))
        .unwrap();
    let copied = client.execute(ExplorerSharedRequest::Snapshot).unwrap();
    assert_eq!(
        copied.clipboard.unwrap().paths,
        [std::path::PathBuf::from("new")]
    );
    assert!(requests.is_empty());
    assert!(client.clipboard_available(true));
    client.refresh_for_test(None);
    assert!(!client.clipboard_available(true));
}

#[test]
fn background_undo_cannot_fall_back_to_the_regular_service_queue() {
    let (client, requests) = SessionServicesClient::test_connection(
        snapshot(Some("first"), 1),
        WorkerRole::App(SessionId(7)),
    );
    // The test worker has no process connection for the dedicated handshake.
    client.with_context(Some(1), || {
        assert!(client.execute(ExplorerSharedRequest::Undo).is_err());
    });
    assert!(requests.is_empty());
}

#[test]
fn component_release_waits_for_its_final_queued_request() {
    let (shell, mut requests) =
        SessionServicesClient::test_connection(snapshot(Some("first"), 1), WorkerRole::Shell);
    let client = shell.for_component(SessionId(42)).unwrap();
    client.request_system_status(Some(true), false).unwrap();
    drop(client);
    let released = &shell.connection.shared.released_components;
    assert!(released.lock().unwrap().is_empty());
    let request = requests.try_recv().unwrap();
    request.completion.finish(Ok(ServiceValue::Empty));
    assert_eq!(*released.lock().unwrap(), [SessionId(42)]);
}
