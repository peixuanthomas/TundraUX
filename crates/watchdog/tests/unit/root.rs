use super::*;
use serde_json::json;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, TryLockError};
use std::thread;
use std::time::Duration;

static NEXT_TEST_DIRECTORY: AtomicU64 = AtomicU64::new(1);

fn test_runtime(label: &str) -> (WatchdogRuntime, ProcessWatchdog, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "watchdog-test-{label}-{}-{}",
        std::process::id(),
        NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    let mut config = WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("data"),
        "watchdog-test",
        env!("CARGO_PKG_VERSION"),
    );
    config.heartbeat_flush_interval = Duration::ZERO;
    let (runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    (runtime, process, root)
}

fn test_app(process: &ProcessWatchdog) -> AppWatchdog {
    process
        .register_app(AppDescriptor::new(
            AppId::new("test.app").unwrap(),
            "Test App",
            "1.0.0",
            AppCriticality::Optional,
        ))
        .unwrap()
}

fn receive_incident(runtime: &WatchdogRuntime) -> IncidentReceipt {
    for _ in 0..200 {
        if let Some(receipt) = runtime.try_recv_incident() {
            return receipt;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("watchdog did not emit an incident in time")
}

fn cleanup(runtime: WatchdogRuntime, root: &std::path::Path) {
    runtime.shutdown().unwrap();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn reaping_views_preserves_live_workers_open_handles_and_other_components() {
    let (runtime, process, root) = test_runtime("view-groups");
    let app = test_app(&process);
    let views = app.child_component(ComponentId::from_static("views"));
    let window = views.child_component(ComponentId::from_static("settings-1"));
    let open = window.task_group("open");
    drop(app.task_group("other"));
    let (stop, wait) = std::sync::mpsc::channel();
    let worker = window
        .task_group("render")
        .spawn_thread(TaskSpec::one_shot(TaskId::from_static("loop")), move || {
            wait.recv().unwrap();
        })
        .unwrap();
    drop(window.task_group("finished"));
    let count = || process.shared.groups.lock().unwrap().len();
    assert_eq!(count(), 4);
    views.reap_finished_groups();
    assert_eq!(count(), 3);
    drop(open);
    stop.send(()).unwrap();
    worker.join().unwrap();
    views.reap_finished_groups();
    assert_eq!(count(), 1);
    cleanup(runtime, &root);
}

#[test]
fn resources_stop_before_waiting_for_workers_and_reject_late_registration() {
    let (runtime, process, root) = test_runtime("resource-shutdown");
    let app = test_app(&process);
    let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stopped.clone();
    let resource = process
        .manage_resource("child", move || {
            flag.store(true, Ordering::Release);
            Ok(())
        })
        .unwrap();
    let observed = stopped.clone();
    let (entered, ready) = std::sync::mpsc::channel();
    let worker = app
        .task_group("resource-waiter")
        .spawn_thread(TaskSpec::one_shot(TaskId::from_static("wait")), move || {
            entered.send(()).unwrap();
            while !observed.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(1));
            }
        })
        .unwrap();
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    runtime.shutdown().unwrap();
    assert!(stopped.load(Ordering::Acquire));
    worker.join().unwrap();
    assert!(matches!(
        process.manage_resource("late", || Ok(())),
        Err(WatchdogError::RuntimeStopped)
    ));
    assert!(
        app.task_group("late-group")
            .spawn_thread(TaskSpec::one_shot(TaskId::from_static("late")), || {})
            .is_err()
    );
    drop(resource);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resource_drop_retries_failed_cleanup_and_shutdown_reports_failure() {
    let (runtime, process, root) = test_runtime("resource-failure");
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let resource = process
        .manage_resource("stuck-child", move || {
            counter.fetch_add(1, Ordering::Relaxed);
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "fixture did not stop",
            ))
        })
        .unwrap();
    drop(resource);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(matches!(
        runtime.shutdown(),
        Err(WatchdogError::Shutdown(_))
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert!(process.try_recv_incident().is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancellation_callback_observes_cancellation_before_registration() {
    let (runtime, process, root) = test_runtime("cancel-callback");
    let app = test_app(&process);
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let worker = app
        .task_group("callback")
        .spawn_thread_with_cancellation(
            TaskSpec::one_shot(TaskId::from_static("wait")),
            move |cancel| {
                entered.send(()).unwrap();
                released.recv_timeout(Duration::from_secs(2)).unwrap();
                let counter = counter.clone();
                cancel.on_cancel(move || {
                    counter.fetch_add(1, Ordering::Relaxed);
                });
            },
        )
        .unwrap();
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.cancel();
    release.send(()).unwrap();
    worker.join().unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    cleanup(runtime, &root);
}

#[test]
fn cleanup_panic_does_not_prevent_other_resources_from_stopping() {
    let (runtime, process, root) = test_runtime("cleanup-panic");
    let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stopped.clone();
    let normal = process
        .manage_resource("normal", move || {
            flag.store(true, Ordering::Release);
            Ok(())
        })
        .unwrap();
    let panicking = process
        .manage_resource("panicking", || panic!("cleanup fixture"))
        .unwrap();
    assert!(matches!(
        runtime.shutdown(),
        Err(WatchdogError::Shutdown(_))
    ));
    assert!(stopped.load(Ordering::Acquire));
    drop(panicking);
    drop(normal);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_threads_observe_handle_group_and_process_cancellation() {
    for stop in ["handle", "group", "process"] {
        let (runtime, process, root) = test_runtime(stop);
        let app = test_app(&process);
        let group = app.task_group("cooperative-worker");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (stopped_tx, stopped_rx) = std::sync::mpsc::channel();
        let worker = group
            .spawn_thread_with_cancellation(
                TaskSpec::one_shot(TaskId::new("waiting-worker").unwrap()),
                move |cancellation| {
                    started_tx.send(()).unwrap();
                    let deadline = std::time::Instant::now() + Duration::from_secs(5);
                    while !cancellation.is_cancelled() && std::time::Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(1));
                    }
                    stopped_tx.send(cancellation.is_cancelled()).unwrap();
                },
            )
            .unwrap();
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let mut runtime = Some(runtime);
        match stop {
            "handle" => worker.cancel(),
            "group" => assert_eq!(group.shutdown(Duration::from_secs(2)).still_running, 0),
            "process" => runtime.take().unwrap().shutdown().unwrap(),
            _ => unreachable!(),
        }
        assert!(stopped_rx.recv_timeout(Duration::from_secs(2)).unwrap());
        assert_eq!(worker.join().unwrap(), None);
        if let Some(runtime) = runtime {
            runtime.shutdown().unwrap();
        }
        assert!(process.try_recv_incident().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn stale_run_marker_becomes_an_unclean_exit_incident() {
    let (runtime, process, root) = test_runtime("stale-run");
    let marker_directory = root.join("data").join("watchdog").join("runs");
    fs::create_dir_all(&marker_directory).unwrap();
    let marker = marker_directory.join("previous.active.json");
    fs::write(
        &marker,
        serde_json::to_vec_pretty(&json!({
            "schema_version": 1,
            "run_id": "previous-run",
            "process_name": "watchdog-test",
            "process_version": "1.0.0",
            "process_id": 424242,
            "started_at_utc": "2026-07-12T00:00:00Z",
            "last_heartbeat_utc": "2026-07-12T00:00:05Z",
            "snapshot": {
                "screen": "Explorer",
                "last_command": "Copy",
                "terminal_size": [120, 40],
                "active_operation": "copy-1"
            }
        }))
        .unwrap(),
    )
    .unwrap();

    assert_eq!(process.report_stale_runs(|_| false).unwrap(), 1);
    let receipt = receive_incident(&runtime);
    assert!(receipt.summary.contains("previous run previous-run"));
    let previous = process.take_previous_session_exit().unwrap();
    assert_eq!(previous.run_id, "previous-run");
    assert!(!previous.crashed);
    assert_eq!(previous.report_path, receipt.text_report_path);
    assert!(process.take_previous_session_exit().is_none());
    assert!(matches!(
        receipt.recovery,
        RecoveryOutcome::Unrecoverable(_)
    ));
    assert!(!marker.exists());

    cleanup(runtime, &root);
}

#[test]
fn parent_managed_runtime_does_not_create_or_report_run_markers() {
    let root = std::env::temp_dir().join(format!(
        "watchdog-test-parent-managed-{}-{}",
        std::process::id(),
        NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    let config = WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("data"),
        "parent-managed-test",
        env!("CARGO_PKG_VERSION"),
    )
    .with_unclean_exit_tracking(false);
    let (runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    let marker_directory = root.join("data").join("watchdog").join("runs");

    assert!(
        !marker_directory.exists(),
        "a parent-managed process must not leave an unclean-exit marker"
    );

    fs::create_dir_all(&marker_directory).unwrap();
    let unrelated_marker = marker_directory.join("unrelated.active.json");
    fs::write(&unrelated_marker, b"{}").unwrap();
    assert_eq!(process.report_stale_runs(|_| false).unwrap(), 0);
    assert!(
        unrelated_marker.exists(),
        "parent-managed runtimes must not consume another process's markers"
    );
    assert!(runtime.try_recv_incident().is_none());

    cleanup(runtime, &root);
}

#[test]
fn restart_requires_replay_safe_task() {
    let spec = TaskSpec {
        id: TaskId::from_static("unsafe-restart"),
        kind: TaskKind::LongRunning,
        panic_action: PanicAction::RestartTask,
        replay_safety: ReplaySafety::Never,
        restart_policy: RestartPolicy::limited(1, Duration::from_secs(60), vec![Duration::ZERO]),
    };
    assert!(spec.validate().is_err());
}

#[test]
fn identifiers_reject_paths_and_empty_values() {
    assert!(AppId::new("").is_err());
    assert!(AppId::new("../shell").is_err());
    assert_eq!(AppId::new("shell.weathr").unwrap().as_str(), "shell.weathr");
}

#[test]
#[should_panic(expected = "invalid static watchdog identifier")]
fn static_identifiers_cannot_bypass_validation() {
    let _ = AppId::from_static("../shell");
}

#[test]
fn panic_boundary_persists_a_final_report() {
    let (runtime, process, root) = test_runtime("boundary-report");
    let app = test_app(&process).child_component(ComponentId::new("render").unwrap());
    app.breadcrumb(Breadcrumb::new("input", "safe test breadcrumb"));

    let caught = match app.run_boundary(
        BoundarySpec::new("render.frame", BoundaryKind::UiSession),
        || panic!("render exploded"),
    ) {
        Ok(()) => panic!("panic boundary unexpectedly returned successfully"),
        Err(caught) => caught,
    };
    let receipt = caught
        .finalize(RecoveryOutcome::Recovered("session rebuilt".to_string()))
        .unwrap();
    assert_eq!(receipt.summary, "render exploded");
    assert!(receipt.recovery.is_recovered());
    assert_eq!(receipt.component.as_deref(), Some("test.app/render"));

    let json_path = receipt.json_report_path.as_ref().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&fs::read(json_path).unwrap()).unwrap();
    assert_eq!(report["panic"]["payload"], "render exploded");
    assert_eq!(report["app"]["id"], "test.app");
    assert_eq!(report["component"], "test.app/render");
    assert_eq!(report["breadcrumbs"][0]["message"], "safe test breadcrumb");
    assert!(report["panic"]["backtrace"].as_str().is_some());

    let routed = receive_incident(&runtime);
    assert_eq!(routed.incident_id, receipt.incident_id);
    cleanup(runtime, &root);
}

#[test]
fn dropping_caught_panic_still_emits_a_report() {
    let (runtime, process, root) = test_runtime("dropped-panic");
    let app = test_app(&process);
    let caught = app
        .run_boundary(
            BoundarySpec::new("worker.dropped", BoundaryKind::Worker),
            || panic!("forgotten panic"),
        )
        .expect_err("the boundary should catch the panic");
    drop(caught);

    let receipt = receive_incident(&runtime);
    assert_eq!(receipt.summary, "forgotten panic");
    assert!(matches!(
        receipt.recovery,
        RecoveryOutcome::Unrecoverable(_)
    ));
    cleanup(runtime, &root);
}

#[test]
fn zero_breadcrumb_capacity_drops_breadcrumbs_without_looping() {
    let root = std::env::temp_dir().join(format!(
        "watchdog-test-zero-breadcrumb-{}-{}",
        std::process::id(),
        NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    let mut config = WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("data"),
        "watchdog-test",
        "1",
    );
    config.breadcrumb_capacity = 0;
    let (runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    test_app(&process).breadcrumb(Breadcrumb::new("ignored", "ignored"));
    cleanup(runtime, &root);
}

#[test]
fn idempotent_thread_restarts_within_its_limit() {
    let (runtime, process, root) = test_runtime("thread-restart");
    let app = test_app(&process);
    let attempts = Arc::new(AtomicUsize::new(0));
    let worker_attempts = attempts.clone();
    let spec = TaskSpec::idempotent_service(
        TaskId::new("refresh").unwrap(),
        RestartPolicy::limited(1, Duration::from_secs(60), vec![Duration::ZERO]),
    );
    let handle = app
        .task_group("services")
        .spawn_thread(spec, move || {
            if worker_attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("first attempt failed");
            }
            42_u8
        })
        .unwrap();
    assert_eq!(handle.join().unwrap(), Some(42));
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert!(receive_incident(&runtime).recovery.is_recovered());
    cleanup(runtime, &root);
}

#[test]
fn checkpointed_restart_requires_a_registered_handler() {
    let (runtime, process, root) = test_runtime("checkpoint-policy");
    let app = test_app(&process);
    let spec = TaskSpec {
        id: TaskId::new("filesystem").unwrap(),
        kind: TaskKind::LongRunning,
        panic_action: PanicAction::RestartTask,
        replay_safety: ReplaySafety::Checkpointed(OperationKind::new("filesystem.v1").unwrap()),
        restart_policy: RestartPolicy::limited(1, Duration::from_secs(60), vec![Duration::ZERO]),
    };
    let result = app.task_group("workers").spawn_thread(spec, || ());
    assert!(matches!(result, Err(WatchdogError::InvalidTaskPolicy(_))));
    cleanup(runtime, &root);
}

struct CountingRecovery(Arc<AtomicUsize>);

impl RecoveryHandler for CountingRecovery {
    fn version(&self) -> &str {
        "1"
    }

    fn recover(&self, _record: &OperationRecord) -> RecoveryOutcome {
        self.0.fetch_add(1, Ordering::SeqCst);
        RecoveryOutcome::Recovered("journal reconciled".to_string())
    }
}

#[test]
fn operation_journal_rejects_traversal_and_recovers_pending_work() {
    let (runtime, process, root) = test_runtime("journal");
    let app = test_app(&process);
    let kind = OperationKind::new("filesystem.v1").unwrap();

    let mut invalid = OperationDescriptor::new(kind.clone(), "invalid", json!({}));
    invalid.id = "../escape".to_string();
    assert!(matches!(
        app.begin_operation(invalid),
        Err(WatchdogError::InvalidIdentifier(_))
    ));

    let guard = app
        .begin_operation(OperationDescriptor::new(
            kind.clone(),
            "copy a file",
            json!({ "source": "safe" }),
        ))
        .unwrap();
    let journal_directory = root
        .join("data")
        .join("watchdog")
        .join("operations")
        .join("test.app");
    assert!(
        journal_directory
            .join(format!("{}.json", guard.operation_id()))
            .is_file()
    );
    let recovered = Arc::new(AtomicUsize::new(0));
    app.register_recovery_handler(kind, Arc::new(CountingRecovery(recovered.clone())))
        .unwrap();
    assert_eq!(recovered.load(Ordering::SeqCst), 0);
    drop(guard);
    assert!(
        app.reconcile_checkpointed(&OperationKind::new("filesystem.v1").unwrap())
            .is_recovered()
    );
    assert_eq!(recovered.load(Ordering::SeqCst), 1);
    assert_eq!(
        fs::read_dir(&journal_directory)
            .unwrap()
            .filter_map(Result::ok)
            .count(),
        0
    );
    cleanup(runtime, &root);
}

#[test]
fn explicit_operation_id_never_overwrites_a_pending_journal() {
    let (runtime, process, root) = test_runtime("operation-create-new");
    let app = test_app(&process);
    let kind = OperationKind::new("filesystem.v1").unwrap();
    let mut first = OperationDescriptor::new(kind.clone(), "first", json!({ "source": "a" }));
    first.id = "fixed-operation".to_string();
    let guard = app.begin_operation(first).unwrap();

    let mut duplicate = OperationDescriptor::new(kind, "second", json!({ "source": "b" }));
    duplicate.id = "fixed-operation".to_string();
    assert!(matches!(
        app.begin_operation(duplicate),
        Err(WatchdogError::OperationAlreadyExists(id)) if id == "fixed-operation"
    ));
    drop(guard);
    cleanup(runtime, &root);
}

#[test]
fn recovery_scans_are_serialized_with_live_journal_mutations() {
    fn wait_until(expected: &str, ready: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for {expected}"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    let (runtime, process, root) = test_runtime("journal-recovery-race");
    let app = test_app(&process);
    let kind = OperationKind::new("filesystem.v1").unwrap();
    let mut guard = app
        .begin_operation(OperationDescriptor::new(
            kind.clone(),
            "copy file",
            json!({}),
        ))
        .unwrap();
    guard
        .checkpoint(OperationCheckpoint::new("copying", json!({"bytes": 1})))
        .unwrap();
    let journal = root
        .join("data/watchdog/operations/test.app")
        .join(format!("{}.json", guard.operation_id()));
    let read_record = || {
        fs::read(&journal).map(|bytes| serde_json::from_slice::<OperationRecord>(&bytes).unwrap())
    };
    assert_eq!(read_record().unwrap().checkpoint.phase, "copying");

    // Hold the active entry so commit pauses after persisting its record and before removing it.
    let active_operations = process.shared.active_operations.lock().unwrap();
    let writer = thread::spawn(move || guard.commit("complete"));
    wait_until("the committed journal", || {
        read_record().is_ok_and(|record| record.status == OperationStatus::Committed)
    });
    assert!(matches!(
        process.shared.recovery_gate.try_lock(),
        Err(TryLockError::WouldBlock)
    ));

    let recovered = Arc::new(AtomicUsize::new(0));
    let scanner_app = app.clone();
    let scanner_kind = kind.clone();
    let scanner_recovered = Arc::clone(&recovered);
    let scanner = thread::spawn(move || {
        scanner_app
            .register_recovery_handler(scanner_kind, Arc::new(CountingRecovery(scanner_recovered)))
    });
    let registration = (app.descriptor.id.clone(), kind.clone());
    wait_until("recovery handler registration", || {
        process
            .shared
            .recovery_handlers
            .lock()
            .unwrap()
            .contains_key(&registration)
    });
    assert!(!scanner.is_finished());
    drop(active_operations);

    wait_until("the commit and recovery scan to finish", || {
        writer.is_finished() && scanner.is_finished()
    });
    writer.join().unwrap().unwrap();
    scanner.join().unwrap().unwrap();
    assert_eq!(recovered.load(Ordering::SeqCst), 0);
    assert!(!journal.exists());

    let interrupted = app
        .begin_operation(OperationDescriptor::new(
            kind.clone(),
            "interrupted copy",
            json!({}),
        ))
        .unwrap();
    drop(interrupted);
    assert!(app.reconcile_checkpointed(&kind).is_recovered());
    assert_eq!(recovered.load(Ordering::SeqCst), 1);
    cleanup(runtime, &root);
}

#[test]
fn current_uses_the_explicit_runtime_context_without_a_global_install() {
    let (runtime, process, root) = test_runtime("explicit-current");
    let app = test_app(&process);
    let expected_id = app.descriptor().id.clone();
    let result = app.run_boundary(
        BoundarySpec::new("explicit.current", BoundaryKind::Worker),
        || {
            let current = AppWatchdog::current().expect("explicit managed context");
            assert_eq!(current.descriptor().id, expected_id);
        },
    );
    assert!(result.is_ok());
    cleanup(runtime, &root);
}

#[test]
fn reported_errors_have_a_terminal_recovery_state() {
    let (runtime, process, root) = test_runtime("reported-error-state");
    let app = test_app(&process);
    app.report_error(
        ErrorContext::new("cache.save", IncidentSeverity::Error),
        &std::io::Error::other("cache write failed"),
    );
    let receipt = receive_incident(&runtime);
    assert!(matches!(
        receipt.recovery,
        RecoveryOutcome::Unrecoverable(_)
    ));
    cleanup(runtime, &root);
}

#[cfg(feature = "tokio")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn async_task_restarts_and_keeps_its_context_across_await() {
    let (runtime, process, root) = test_runtime("async-restart");
    let app = test_app(&process).child_component(ComponentId::new("weather").unwrap());
    let attempts = Arc::new(AtomicUsize::new(0));
    let factory_attempts = attempts.clone();
    let spec = TaskSpec::idempotent_service(
        TaskId::new("refresh").unwrap(),
        RestartPolicy::limited(1, Duration::from_secs(60), vec![Duration::ZERO]),
    );
    let handle = app
        .task_group("network")
        .spawn_async(spec, move || {
            let attempt = factory_attempts.fetch_add(1, Ordering::SeqCst);
            async move {
                tokio::task::yield_now().await;
                if attempt == 0 {
                    panic!("weather refresh failed");
                }
                7_u8
            }
        })
        .unwrap();
    assert_eq!(handle.join().await.unwrap(), Some(7));
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    let receipt = receive_incident(&runtime);
    assert_eq!(receipt.component.as_deref(), Some("test.app/weather"));
    assert_eq!(
        receipt.task_id.as_ref().map(TaskId::as_str),
        Some("refresh")
    );
    assert!(receipt.recovery.is_recovered());
    cleanup(runtime, &root);
}

#[cfg(feature = "tokio")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_async_task_is_not_reported_as_a_panic() {
    let (runtime, process, root) = test_runtime("async-cancel");
    let app = test_app(&process);
    let handle = app
        .task_group("cancel")
        .spawn_async(
            TaskSpec::one_shot(TaskId::new("pending").unwrap()),
            || async { std::future::pending::<u8>().await },
        )
        .unwrap();
    handle.cancel();
    assert_eq!(handle.join().await.unwrap(), None);
    runtime.shutdown().unwrap();
    assert!(process.try_recv_incident().is_none());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "tokio")]
#[tokio::test(flavor = "current_thread")]
async fn async_group_shutdown_closes_and_reaps_pending_tasks_without_blocking() {
    let (runtime, process, root) = test_runtime("async-group-shutdown");
    let app = test_app(&process);
    let group = app.task_group("session");
    let handle = group
        .spawn_async(
            TaskSpec::one_shot(TaskId::new("pending").unwrap()),
            || async { std::future::pending::<u8>().await },
        )
        .unwrap();
    let closed = group.clone();
    let shutdown = group.shutdown_async(Duration::from_secs(1)).await;
    assert_eq!(shutdown.still_running, 0);
    assert_eq!(handle.join().await.unwrap(), None);
    assert!(
        closed
            .spawn_async(
                TaskSpec::one_shot(TaskId::new("after-close").unwrap()),
                || async { 1_u8 },
            )
            .is_err()
    );
    cleanup(runtime, &root);
}

#[test]
fn global_hook_is_installed_once_in_an_isolated_process() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::global_install_child", "--nocapture"])
        .env("TUNDRA_WATCHDOG_GLOBAL_CHILD", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn global_install_child() {
    if std::env::var_os("TUNDRA_WATCHDOG_GLOBAL_CHILD").is_none() {
        return;
    }
    let (runtime, process, root) = test_runtime("global-child-primary");
    let installed = process.install_global().unwrap();
    let (second_runtime, second_process, second_root) = test_runtime("global-child-secondary");
    assert!(matches!(
        second_process.install_global(),
        Err(WatchdogError::AlreadyInstalled)
    ));

    let cleanup_calls = Arc::new(AtomicUsize::new(0));
    let cleanup_counter = cleanup_calls.clone();
    installed
        .register_emergency_cleanup(Arc::new(move || {
            cleanup_counter.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    let app = test_app(&installed);
    let caught = app
        .run_boundary(
            BoundarySpec::new("global.caught", BoundaryKind::Worker).terminal_owner(),
            || panic!("hook-captured panic"),
        )
        .expect_err("the panic should be caught");
    let receipt = caught
        .finalize(RecoveryOutcome::Recovered("continued".to_string()))
        .unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(receipt.json_report_path.as_ref().unwrap()).unwrap())
            .unwrap();
    assert!(report["panic"]["source_file"].as_str().is_some());
    assert_eq!(
        receipt.source_location.as_deref(),
        Some(
            format!(
                "{}:{}:{}",
                report["panic"]["source_file"].as_str().unwrap(),
                report["panic"]["source_line"],
                report["panic"]["source_column"],
            )
            .as_str()
        ),
    );
    assert_eq!(cleanup_calls.load(Ordering::SeqCst), 1);

    let fail_once = Arc::new(AtomicBool::new(true));
    let resource = installed
        .manage_resource("cleanup-panic", move || {
            assert!(!fail_once.swap(false, Ordering::SeqCst), "cleanup fixture");
            Ok(())
        })
        .unwrap();
    assert!(resource.stop().is_err());
    assert_eq!(
        cleanup_calls.load(Ordering::SeqCst),
        1,
        "a caught resource cleanup panic must leave the UX terminal intact"
    );
    resource.stop().unwrap();
    drop(resource);

    second_runtime.shutdown().unwrap();
    runtime.shutdown().unwrap();
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(second_root);
}

#[test]
fn runtime_log_shares_owner_run_task_operation_and_incident_ids() {
    use runtime_log::{LogLevel, LogPhase, LogQuery, RuntimeLogEvent};
    let (runtime, process, root) = test_runtime("runtime-log-linkage");
    let app = test_app(&process)
        .with_log_owner(Some("alice".into()))
        .with_log_task_id(TaskId::from_static("copy-17"));
    let result = app.run_boundary(BoundarySpec::new("copy", BoundaryKind::Worker), || {
        let operation = app
            .begin_operation(OperationDescriptor::new(
                OperationKind::from_static("test.copy"),
                "copy file",
                json!({}),
            ))
            .unwrap();
        let context = app.log_context("copy");
        assert_eq!(
            context.operation_id.as_deref(),
            Some(operation.operation_id())
        );
        let mut event =
            RuntimeLogEvent::new(context, LogLevel::Error, LogPhase::Failed, "copy failed");
        capture_error(&mut event, &std::io::Error::from_raw_os_error(13));
        app.record_log(event);
        let ticket = app.report_error(
            ErrorContext::new("copy", IncidentSeverity::Error),
            &std::io::Error::from_raw_os_error(13),
        );
        operation.commit("test completed").unwrap();
        ticket
    });
    let ticket = result.ok().unwrap();
    let receipt = receive_incident(&runtime);
    assert_eq!(ticket.incident_id, receipt.incident_id);
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(receipt.json_report_path.unwrap()).unwrap()).unwrap();
    assert_eq!(report["owner_id"], "alice");
    assert_eq!(report["task_id"], "copy-17");
    assert!(report["log_event_id"].is_string());
    runtime.shutdown().unwrap();
    let logs = runtime_log::query_logs(
        &root.join("runtime"),
        &LogQuery {
            owner_id: Some("alice".into()),
            ..LogQuery::default()
        },
    );
    assert_eq!(logs.events.len(), 2);
    assert!(
        logs.events.iter().all(
            |event| event.context.run_id.as_deref() == Some(process.run_id())
                && event.context.task_id.as_deref() == Some("copy-17")
                && event.os_error_code == Some(13)
        )
    );
    assert_eq!(
        logs.events[0].context.operation_id,
        logs.events[1].context.operation_id
    );
    let linked = logs
        .events
        .iter()
        .find(|event| event.incident_id.as_deref() == Some(ticket.incident_id.as_str()))
        .unwrap();
    assert_eq!(report["log_event_id"], linked.event_id);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn runtime_log_failure_does_not_prevent_watchdog_start() {
    let root = std::env::temp_dir().join(format!(
        "watchdog-log-failure-{}-{}",
        std::process::id(),
        NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("runtime"), "occupied").unwrap();
    let config = WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("data"),
        "test",
        "1",
    );
    let (runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    // The asynchronous writer may discover an unavailable directory after start.
    test_app(&process).record_log(runtime_log::RuntimeLogEvent::new(
        process.log_context("ux.test", "test"),
        runtime_log::LogLevel::Info,
        runtime_log::LogPhase::Observed,
        "test",
    ));
    runtime.shutdown().unwrap();
    assert!(process.runtime_log_health().write_failures > 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn submitted_task_owner_and_operation_are_preserved_in_panic_report() {
    let (runtime, process, root) = test_runtime("submitted-context");
    let group = test_app(&process).task_group("io");
    let context = group.new_log_context("ux.editor", "load", Some("alice".into()));
    let operation = context.operation_id.clone().unwrap();
    assert!(operation.starts_with(process.run_id()));
    let submitted = group.with_log_context(context.owner_id.clone(), context.operation_id.clone());
    let task = submitted
        .spawn_thread(TaskSpec::one_shot(TaskId::from_static("load")), move || {
            let current = AppWatchdog::current().unwrap().log_context("load");
            assert_eq!(current.owner_id.as_deref(), Some("alice"));
            assert_eq!(current.operation_id, context.operation_id);
            panic!("reader failed");
        })
        .unwrap();
    let _ = task.join();
    let receipt = receive_incident(&runtime);
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(receipt.json_report_path.unwrap()).unwrap()).unwrap();
    assert_eq!(report["owner_id"], "alice");
    assert_eq!(report["operation_id"], operation);
    assert_eq!(report["task_id"], "load");
    cleanup(runtime, &root);
}

#[test]
fn previous_session_crash_is_consumed_by_the_next_desktop_and_opens_its_own_report() {
    let (runtime, process, root) = test_runtime("previous-crash");
    let config = process.shared.config.clone();
    let run = process.run_id().to_owned();
    let app = test_app(&process);
    let caught = app
        .run_boundary(
            BoundarySpec::new("desktop", BoundaryKind::UiSession),
            || panic!("desktop test crash"),
        )
        .unwrap_err();
    let saved = caught
        .finalize_session_crash(RecoveryOutcome::Unrecoverable("exited".into()))
        .unwrap();
    runtime.shutdown().unwrap();

    let mut cli_config = config.clone();
    cli_config.process_name = "cli-test".into();
    let (cli, cli_process) = WatchdogRuntime::start_isolated(cli_config).unwrap();
    assert_eq!(cli_process.report_own_stale_runs(|_| false).unwrap(), 0);
    cli.shutdown().unwrap();

    let (second, next) = WatchdogRuntime::start_isolated(config.clone()).unwrap();
    assert_eq!(next.report_stale_runs(|_| false).unwrap(), 1);
    let previous = next.take_previous_session_exit().unwrap();
    assert!(previous.crashed);
    assert_eq!(previous.run_id, run);
    assert_eq!(previous.report_path, saved.text_report_path);
    assert!(
        fs::read_to_string(previous.report_path.unwrap())
            .unwrap()
            .contains("desktop test crash")
    );
    assert_eq!(next.report_stale_runs(|_| false).unwrap(), 0);
    assert!(next.take_previous_session_exit().is_none());
    second.shutdown().unwrap();

    let (third, clean) = WatchdogRuntime::start_isolated(config).unwrap();
    assert_eq!(clean.report_stale_runs(|_| false).unwrap(), 0);
    assert!(clean.take_previous_session_exit().is_none());
    cleanup(third, &root);
}

#[test]
#[cfg_attr(not(feature = "native-tests"), ignore = "requires process termination")]
fn previous_session_after_forced_process_exit_contains_that_runs_heartbeat() {
    let (runtime, process, root) = test_runtime("force-exit");
    let config = process.shared.config.clone();
    runtime.shutdown().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::notification_marker_child", "--nocapture"])
        .env("TUNDRA_WATCHDOG_MARKER_TEST", &root)
        .spawn()
        .unwrap();
    let ready = root.join("ready");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !ready.exists()
        && std::time::Instant::now() < deadline
        && child.try_wait().unwrap().is_none()
    {
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let run = fs::read_to_string(ready).unwrap();
    let (runtime, next) = WatchdogRuntime::start_isolated(config).unwrap();
    assert_eq!(next.report_stale_runs(|_| false).unwrap(), 1);
    let previous = next.take_previous_session_exit().unwrap();
    assert!(!previous.crashed);
    assert_eq!(previous.run_id, run);
    assert!(
        fs::read_to_string(previous.report_path.unwrap())
            .unwrap()
            .contains(&run)
    );
    cleanup(runtime, &root);
}

#[test]
fn notification_marker_child() {
    let Some(root) = std::env::var_os("TUNDRA_WATCHDOG_MARKER_TEST") else {
        return;
    };
    let root = std::path::Path::new(&root);
    let config = WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("data"),
        "watchdog-test",
        "test",
    );
    let (_runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    fs::write(root.join("run-id"), process.run_id()).unwrap();
    fs::rename(root.join("run-id"), root.join("ready")).unwrap();
    thread::sleep(Duration::from_secs(20));
}
