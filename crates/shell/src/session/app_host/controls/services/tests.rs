use super::*;
use platform::{
    management::{ManagementCommand, ManagementKind},
    task_history::TaskStatus,
};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use ui::{InputEvent, Key, RenderContext};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};
use workspace_protocol::{ServiceDomain, ServiceError, ServiceVersion};

#[path = "../../../../../tests/unit/session/package_template.rs"]
mod package_template;

fn fixture(config: ServiceDomain, check: impl FnOnce(&mut Services)) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let paths = platform::build_binary_dir_app_paths(&root).unwrap();
    let storage = StorageManager::from_layout(storage::StorageLayout::from_app_paths(&paths));
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "sdk-operation-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("sdk-operation-test"),
            "SDK services test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let auth = AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: "sdk-operation-test".into(),
        user_id: "fixture".into(),
        username: "fixture".into(),
        role: UserRole::User,
        started_at_epoch_ms: 0,
    };
    let session = SessionServicesClient::for_test(ServiceSessionSnapshot {
        authorization: Ok(ServiceVersion {
            revision: 7,
            value: serde_json::to_value(&auth).unwrap(),
        }),
        config,
        profile: Err(ServiceError::Forbidden),
        home: Err(workspace_protocol::ServiceError::Forbidden),
        clock_profile: Err(ServiceError::Forbidden),
        clock_time: Err(ServiceError::Forbidden),
        files: Err(ServiceError::Forbidden),
        system: Err(ServiceError::Forbidden),
        system_requests: Err(ServiceError::Forbidden),
    });
    let language = Arc::new(i18n::LanguageSnapshot::embedded(0));
    let mut services = Services::new(
        &watchdog,
        session,
        Some(auth),
        &storage,
        language,
        crate::process_host::registry::Entry::Packages.registered(),
    );
    check(&mut services);
    drop(services);
    drop(process);
    runtime.shutdown().unwrap();
}

fn config(policy: AutoAdminPolicy) -> ServiceDomain {
    Ok(ServiceVersion {
        revision: 7,
        value: serde_json::to_value(StorageConfig {
            auto_admin: policy,
            ..Default::default()
        })
        .unwrap(),
    })
}

fn prepared() -> packages::Prepared {
    packages::Prepared {
        command: ManagementCommand {
            kind: ManagementKind::Packages,
            action: "remove".into(),
            target: Some("formula:tundra-test-no-real-target".into()),
            values: BTreeMap::new(),
            identity: BTreeMap::new(),
        },
        label: "Fixture operation".into(),
        targets: vec!["fixture-one".into(), "fixture-two".into()],
        dangerous: true,
        privileged: false,
        launch_targets: Vec::new(),
    }
}

fn finish(services: &mut Services) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while services.running() {
        events.extend(services.poll(Instant::now()));
        assert!(Instant::now() < deadline, "package task stayed active");
        std::thread::sleep(Duration::from_millis(5));
    }
    events.extend(services.poll(Instant::now()));
    events
}

#[test]
fn service_timeout_keeps_aa_open_but_does_not_allow_new_work_or_ignore_revocation() {
    fixture(config(AutoAdminPolicy::Manual), |services| {
        let session = services.authority.session.clone();
        let mut snapshot = (*session.snapshot().unwrap().2).clone();
        services.start_operation(1, 7, AutoAdminPolicy::Manual, prepared());
        session.refresh_for_test(None);
        assert!(services.poll(Instant::now()).is_empty());
        assert!(services.awaiting_approval());
        assert!(services.visible());
        services.submit(
            2,
            SystemRequest::List {
                scope: PackageScope::Installed,
                filter: String::new(),
            },
        );
        assert_eq!(
            services.poll(Instant::now()),
            [Event::Result(
                2,
                ServiceResult::Denied(i18n::msg!("workspace-services-unavailable").into())
            )]
        );

        snapshot.authorization.as_mut().unwrap().revision += 1;
        session.refresh_for_test(Some(snapshot));
        assert_eq!(
            finish(services),
            [Event::Result(
                1,
                ServiceResult::Denied(i18n::msg!("sdk-operation-session-denied").into())
            )]
        );
    });
}

#[test]
fn approval_during_an_outage_cannot_run_or_replay_an_operation() {
    fixture(config(AutoAdminPolicy::Deny), |services| {
        let session = services.authority.session.clone();
        let snapshot = session.snapshot().unwrap().2;
        services.start_operation(1, 7, AutoAdminPolicy::Manual, prepared());
        session.refresh_for_test(None);
        let job = services.operation.as_ref().unwrap().job.clone();
        job.decide(true);
        let deadline = Instant::now() + Duration::from_secs(5);
        while job.running() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(services.poll(Instant::now()).is_empty());
        assert!(services.visible());
        session.refresh_for_test(Some((*snapshot).clone()));
        assert_eq!(
            finish(services),
            [Event::Result(
                1,
                ServiceResult::Denied(i18n::msg!("workspace-services-unavailable").into())
            )]
        );
        assert!(services.poll(Instant::now()).is_empty());
    });
}

#[test]
fn cancelled_or_stale_read_cannot_replace_a_trusted_snapshot() {
    fixture(config(AutoAdminPolicy::Manual), |services| {
        let (send, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        services.reads.insert(
            1,
            Read {
                kind: ReadKind::List,
                authorization: 7,
                cancelled: cancelled.clone(),
                result,
            },
        );
        send.send(ReadReply::List(
            TrustedList {
                id: 1,
                authorization: 7,
                scope: PackageScope::Installed,
                unfiltered: true,
                installed: Vec::new(),
                snapshot: ManagementSnapshot::default(),
            },
            PackageList::default(),
        ))
        .ok()
        .unwrap();
        services.cancel(1);
        assert!(cancelled.load(Ordering::Acquire));
        assert_eq!(
            services.poll(Instant::now()),
            [Event::Result(1, ServiceResult::Cancelled)]
        );
        assert!(services.list.is_none());

        services.submit(
            2,
            SystemRequest::Execute {
                list: 1,
                operation: PackageOperation::Remove,
                targets: vec!["fixture".into()],
            },
        );
        assert!(matches!(
            &services.poll(Instant::now())[..],
            [Event::Result(2, ServiceResult::Failed(_))]
        ));
        services.submit(
            2,
            SystemRequest::Execute {
                list: 1,
                operation: PackageOperation::Remove,
                targets: vec!["fixture".into()],
            },
        );
        assert!(services.poll(Instant::now()).is_empty());
        assert!(services.task_ids().is_empty());
    });
}

#[test]
fn manual_and_automatic_present_one_confirmation_with_a_safe_default() {
    for (policy, default_button) in [
        (AutoAdminPolicy::Manual, "aa.deny"),
        (AutoAdminPolicy::Automatic, "confirmation.cancel"),
    ] {
        fixture(config(policy), |services| {
            services.start_operation(1, 7, policy, prepared());
            assert!(services.awaiting_approval());
            let area = Rect::new(0, 0, 106, 16);
            let capture = ui::automation::FrameCapture::begin(area, "packages");
            let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
            terminal
                .draw(|frame| services.render(frame, area, &RenderContext::default()))
                .unwrap();
            assert!(
                capture
                    .finish_controls()
                    .nodes
                    .iter()
                    .any(|node| node.id.ends_with(default_button) && node.focused)
            );
            let InputEvent::Key(key) = InputEvent::key(Key::Enter) else {
                unreachable!()
            };
            let now = Instant::now();
            services.guard_opening_key(&key, now);
            assert!(services.handle_event(&InputEvent::Key(key.clone()), area, now));
            assert!(services.awaiting_approval());
            assert!(services.handle_event(&InputEvent::Key(key), area, now + ACTION_KEY_WAIT));
            let events = finish(services);
            if policy == AutoAdminPolicy::Manual {
                assert!(matches!(
                    &events[..],
                    [Event::Result(1, ServiceResult::Denied(_))]
                ));
            } else {
                assert_eq!(events, [Event::Result(1, ServiceResult::Cancelled)]);
            }
            let history = services.history.read(&services.task_ids()[0]).unwrap();
            assert_eq!(history.status, TaskStatus::Cancelled);
            assert_eq!(history.origin, "packages");
        });
    }
}

const ACTION_KEY_WAIT: Duration = Duration::from_secs(1);

#[test]
fn an_empty_operation_channel_waits_for_a_reply_or_disconnect_after_worker_exit() {
    for deliver in [true, false] {
        fixture(config(AutoAdminPolicy::Manual), |services| {
            services.start_operation(1, 7, AutoAdminPolicy::Manual, prepared());
            let operation = services.operation.as_mut().unwrap();
            // Hold the real denial between an empty poll and the next delivery.
            let (sender, receiver) = mpsc::channel();
            let original = operation.result.replace(receiver).unwrap();
            operation.job.decide(false);
            let timeout = Duration::from_secs(5);
            let denial = original.recv_timeout(timeout).unwrap();
            assert!(matches!(denial, ServiceResult::Denied(_)));
            assert_eq!(services.group.clone().shutdown(timeout).still_running, 0);
            assert_eq!(services.poll(Instant::now()), []);
            let expected = if deliver {
                sender.send(denial.clone()).unwrap();
                denial
            } else {
                ServiceResult::Unknown(i18n::msg!("sdk-operation-unknown").into())
            };
            drop(sender);
            assert_eq!(services.poll(Instant::now()), [Event::Result(1, expected)]);
            assert!(!services.running());
            assert!(services.poll(Instant::now()).is_empty());
        });
    }
}

#[test]
fn operation_checks_policy_after_the_confirmation() {
    fixture(config(AutoAdminPolicy::Deny), |services| {
        services.start_operation(1, 7, AutoAdminPolicy::Manual, prepared());
        let area = Rect::new(0, 0, 106, 16);
        let now = Instant::now();
        services.handle_event(&InputEvent::key(Key::Tab), area, now);
        services.handle_event(&InputEvent::key(Key::Enter), area, now);
        assert_eq!(
            finish(services),
            [Event::Result(
                1,
                ServiceResult::Denied(i18n::msg!("aa-blocked").into())
            )]
        );
    });
}

#[test]
fn unreadable_policy_is_denial() {
    fixture(Err(ServiceError::Unavailable), |services| {
        let (revision, snapshot) = services.authority.snapshot().unwrap();
        services.start_operation(1, revision, Authority::policy(&snapshot), prepared());
        assert!(!services.visible());
        assert!(!services.running());
        assert!(matches!(
            &services.poll(Instant::now())[..],
            [Event::Result(1, ServiceResult::Denied(_))]
        ));
    });
}

#[test]
fn configuration_handoff_requires_a_live_list_and_never_writes_directly() {
    use platform::management::{ManagementAction, ManagementRow};
    fixture(config(AutoAdminPolicy::Manual), |services| {
        let row = ManagementRow {
            id: "source".into(),
            identity: BTreeMap::from([("source_digest".into(), "trusted identity".into())]),
            actions: vec![ManagementAction {
                id: "source_disable".into(),
                values: BTreeMap::from([("path".into(), "/etc/trusted.list".into())]),
                ..Default::default()
            }],
            ..Default::default()
        };
        services.list = Some(TrustedList {
            id: 1,
            authorization: 7,
            scope: PackageScope::Sources,
            unfiltered: true,
            installed: Vec::new(),
            snapshot: ManagementSnapshot {
                rows: vec![row.clone()],
                ..Default::default()
            },
        });
        let execute = |list| SystemRequest::Execute {
            list,
            operation: PackageOperation::DisableSource,
            targets: vec!["source".into()],
        };
        services.submit(2, execute(0));
        assert!(services.configuration.is_none());
        assert!(matches!(
            services.poll(Instant::now()).as_slice(),
            [Event::Result(2, ServiceResult::Failed(_))]
        ));
        services.submit(3, execute(1));
        let request = services.configuration.take().unwrap();
        assert_eq!(request.target, Some(row.id));
        assert_eq!(request.identity, row.identity);
        assert_eq!(request.values, row.actions[0].values);
        assert_eq!(
            services.poll(Instant::now()),
            [Event::Result(3, ServiceResult::ConfigurationOpened)]
        );
        assert!(!services.running());
        assert!(services.task_ids().is_empty());
    });
}

#[cfg(target_os = "macos")]
#[path = "package_launcher.rs"]
mod package_launcher;

#[test]
fn local_list_cannot_borrow_package_or_launcher_services() {
    fixture(config(AutoAdminPolicy::Manual), |services| {
        services.services = &[];
        services.submit(
            1,
            SystemRequest::List {
                scope: PackageScope::Installed,
                filter: String::new(),
            },
        );
        services.services = &[HostService::Packages];
        services.submit(
            2,
            SystemRequest::LauncherCommands {
                target: "demo".into(),
            },
        );
        assert!(services.reads.is_empty());
        assert!(matches!(
            services.poll(Instant::now()).as_slice(),
            [
                Event::Result(1, ServiceResult::Denied(_)),
                Event::Result(2, ServiceResult::Denied(_))
            ]
        ));
    });
}
