use std::path::PathBuf;

use file_service::{
    ExplorerClipboard, ExplorerClipboardMode, ExplorerSharedRequest, ExplorerSharedSnapshot,
};
use identity::{AuthSession, IdentitySource, UserRole};
use platform::AppPaths;
use platform::mock::UnsupportedPlatform;
use serde::de::DeserializeOwned;
use serde_json::json;
use storage::{StorageConfig, StorageManager};
use workspace_protocol::{ProcessGeneration, RunId, SessionId};

use super::*;

fn snapshot_request() -> ServiceOperation {
    ServiceOperation::ReadSessionSnapshot {
        released_components: Vec::new(),
    }
}

fn component(id: u64, revision: u64, operation: ServiceOperation) -> ServiceOperation {
    ServiceOperation::Authorized {
        authorization_revision: revision,
        component: Some(SessionId(id)),
        operation: Box::new(operation),
    }
}

#[test]
fn editing_the_selected_config_publishes_one_revision_and_rejects_stale_or_invalid_writes() {
    let fixture = Fixture::new();
    let path = &fixture.storage.layout().config_path;
    let original = platform::read_document_bytes(path).unwrap();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    state.register(shell);
    let request = |revision, text: &str| ServiceOperation::WriteConfigDocument {
        revision,
        text: text.into(),
        expected: json!(original.fingerprint),
    };
    let text = format!(
        "# keep this comment\nschema_version = {}\n[file_associations]\nmp3 = {{ command = 'player' }}\n",
        storage::SCHEMA_VERSION
    );
    assert_eq!(
        state.execute(shell, request(0, &text), &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    login(&mut state, shell, 0, "writer");
    let reader = worker(WorkerRole::App(SessionId(2)), 2);
    state.register(reader);
    for invalid in [
        "schema_version = ",
        "schema_version = 3\n[file_associations]\nmp3 = 'html'",
    ] {
        assert!(matches!(
            state.execute(
                shell,
                component(1, 1, request(0, invalid)),
                &UnsupportedPlatform
            ),
            Err(ServiceError::OperationFailed { .. })
        ));
        assert_eq!(state.config.0, 0);
        assert_eq!(platform::read_document_bytes(path).unwrap(), original);
    }
    let (revision, fingerprint): (_, platform::DocumentFingerprint) =
        read(&mut state, shell, component(1, 1, request(0, &text)));
    assert_eq!(revision, 1);
    assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    assert_eq!(platform::document_fingerprint(path).unwrap(), fingerprint);
    let (published, config): (_, StorageConfig) =
        read(&mut state, reader, ServiceOperation::ReadConfig);
    assert_eq!(published, revision);
    assert_eq!(
        config.file_associations["mp3"],
        tundra_sdk::associations::FileHandler::Command("player".into())
    );
    for revision in [0, 1] {
        assert_eq!(
            state.execute(
                shell,
                component(1, 1, request(revision, &text)),
                &UnsupportedPlatform
            ),
            Err(ServiceError::Conflict)
        );
    }
    assert_eq!(state.config.0, 1);
    assert_eq!(std::fs::read_to_string(path).unwrap(), text);
}

#[test]
fn component_requests_keep_window_permissions_and_the_original_login() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let app = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    assert_eq!(
        state.execute(
            shell,
            component(
                1,
                0,
                ServiceOperation::WriteConfig {
                    revision: 0,
                    config: json!(StorageConfig::default()),
                }
            ),
            &UnsupportedPlatform
        ),
        Err(ServiceError::Forbidden)
    );
    login(&mut state, shell, 0, "first");
    state.register(app);
    for operation in [
        ServiceOperation::WriteAuthorization {
            revision: 1,
            policy: Value::Null,
        },
        ServiceOperation::WriteClockTime {
            anchor: Value::Null,
        },
        ServiceOperation::WriteSystemSnapshot {
            snapshot: Value::Null,
        },
        ServiceOperation::ReadSystemStatusRequests,
        snapshot_request(),
        component(2, 1, ServiceOperation::ReadConfig),
    ] {
        assert_eq!(
            state.execute(shell, component(1, 1, operation), &UnsupportedPlatform),
            Err(ServiceError::Forbidden)
        );
    }
    let write = component(
        1,
        1,
        ServiceOperation::WriteTextClipboard {
            text: "first".into(),
        },
    );
    assert_eq!(
        state.execute(app, write.clone(), &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    state
        .execute(shell, write.clone(), &UnsupportedPlatform)
        .unwrap();
    assert_eq!(
        read::<String>(&mut state, app, ServiceOperation::ReadTextClipboard).1,
        "first"
    );
    login(&mut state, shell, 1, "second");
    assert_eq!(
        state.execute(shell, write, &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    assert!(
        read::<String>(&mut state, shell, ServiceOperation::ReadTextClipboard)
            .1
            .is_empty()
    );
}

#[test]
fn closing_a_component_releases_only_its_file_and_status_activity() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let app = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(app);
    for id in [1, 2] {
        for operation in [
            ServiceOperation::UpdateFileOperations {
                operation: json!(ExplorerSharedRequest::SetBusy(true)),
            },
            ServiceOperation::RequestSystemStatus {
                active: Some(true),
                refresh: false,
            },
        ] {
            state
                .execute(shell, component(id, 1, operation), &UnsupportedPlatform)
                .unwrap();
        }
    }
    let release = |id| ServiceOperation::ReadSessionSnapshot {
        released_components: vec![SessionId(id)],
    };
    assert_eq!(
        state.execute(app, release(2), &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    for (id, active) in [(1, true), (1, true), (2, false)] {
        let (_, snapshot): (_, ServiceSessionSnapshot) = read(&mut state, shell, release(id));
        assert_eq!(snapshot.files.unwrap().value["busy"], active);
        assert_eq!(snapshot.system_requests.unwrap().value["active"], active);
    }
    state
        .execute(
            shell,
            component(
                3,
                1,
                ServiceOperation::RequestSystemStatus {
                    active: Some(true),
                    refresh: false,
                },
            ),
            &UnsupportedPlatform,
        )
        .unwrap();
    state.unregister(shell);
    assert!(state.system_active.is_empty());
}

#[test]
fn first_profile_is_published_once_and_never_overwrites_an_existing_user() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let setup = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    login(&mut state, shell, 0, "initial");
    state.register(setup);
    let (revision, profile) =
        read::<SessionProfile>(&mut state, setup, ServiceOperation::ReadProfile);
    assert_eq!(profile, SessionProfile::default());
    let mut appearance = storage::AppearanceConfig::default();
    appearance.border_shape = storage::BorderShape::Square;
    let save = |revision| ServiceOperation::WriteProfile {
        revision,
        profile: json!(SessionProfile {
            appearance: Some(appearance.clone()),
            dashboard: None
        }),
    };
    let (next, saved) = read::<SessionProfile>(&mut state, setup, save(revision));
    assert_eq!(next, revision + 1);
    assert_eq!(saved.appearance, Some(appearance.clone()));
    assert_eq!(
        saved.dashboard,
        Some(storage::SystemStatusDashboardConfig::for_role("admin"))
    );
    assert_eq!(
        read::<SessionProfile>(&mut state, shell, ServiceOperation::ReadProfile),
        (next, saved)
    );
    assert_eq!(
        state.execute(setup, save(revision), &UnsupportedPlatform),
        Err(ServiceError::Conflict)
    );
    let file = &fixture.storage.layout().profiles_path;
    let before = std::fs::read(file).unwrap();
    login(&mut state, shell, 1, "another-session");
    let other = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(other);
    let (revision, _) = read::<SessionProfile>(&mut state, other, ServiceOperation::ReadProfile);
    assert_eq!(
        state.execute(other, save(revision), &UnsupportedPlatform),
        Err(ServiceError::Conflict)
    );
    assert_eq!(std::fs::read(file).unwrap(), before);
    assert_eq!(
        state.execute(setup, save(revision), &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
}

#[test]
fn home_preferences_reject_concurrent_edits_and_expired_windows() {
    use workspace_protocol::{HomePreferences, HomeUpdate};
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(1)), 2);
    let second = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(first);
    state.register(second);
    let (revision, before) = read::<HomePreferences>(&mut state, first, ServiceOperation::ReadHome);
    assert_eq!(before, HomePreferences::default());
    let shortcuts = vec!["music".to_owned(), "local.中文".to_owned()];
    let (next, saved) = read::<HomePreferences>(
        &mut state,
        second,
        ServiceOperation::WriteHome {
            revision,
            update: HomeUpdate::Shortcuts(shortcuts.clone()),
        },
    );
    assert_eq!(saved.shortcuts, Some(shortcuts));
    assert_eq!(next, revision + 1);
    let stale = ServiceOperation::WriteHome {
        revision,
        update: HomeUpdate::Shortcuts(Vec::new()),
    };
    assert_eq!(
        state.execute(first, stale, &UnsupportedPlatform),
        Err(ServiceError::Conflict)
    );
    assert_eq!(
        read::<HomePreferences>(&mut state, first, ServiceOperation::ReadHome),
        (next, saved.clone())
    );
    login(&mut state, shell, 1, "next");
    assert_eq!(
        state.execute(first, ServiceOperation::ReadHome, &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    assert_eq!(
        read::<HomePreferences>(&mut state, shell, ServiceOperation::ReadHome).1,
        saved
    );
}

#[test]
fn text_clipboard_is_shared_by_current_windows_and_clears_with_authorization() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(1)), 2);
    let second = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(first);
    state.register(second);
    let text = "clipboard-fixture e\u{301} 中文🙂\n\t\0";
    assert_eq!(
        state.execute(
            first,
            ServiceOperation::WriteTextClipboard { text: text.into() },
            &UnsupportedPlatform
        ),
        Ok(ServiceValue::Empty)
    );
    assert_eq!(
        read::<String>(&mut state, second, ServiceOperation::ReadTextClipboard).1,
        text
    );
    assert!(
        read::<ExplorerSharedSnapshot>(&mut state, second, ServiceOperation::ReadFileOperations)
            .1
            .clipboard
            .is_none()
    );
    let (_, snapshot): (_, Value) = read(&mut state, second, snapshot_request());
    assert!(!snapshot.to_string().contains("clipboard-fixture"));

    login(&mut state, shell, 1, "next");
    assert_eq!(
        state.execute(
            second,
            ServiceOperation::ReadTextClipboard,
            &UnsupportedPlatform
        ),
        Err(ServiceError::Forbidden)
    );
    assert_eq!(
        read::<String>(&mut state, shell, ServiceOperation::ReadTextClipboard).1,
        ""
    );
}

#[test]
fn session_snapshot_keeps_domain_permissions_and_stale_window_identity() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let guest = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    state.register(guest);
    let (_, snapshot): (_, workspace_protocol::ServiceSessionSnapshot) =
        read(&mut state, guest, snapshot_request());
    assert!(snapshot.config.is_ok());
    assert!(snapshot.authorization.is_ok());
    assert!(snapshot.clock_time.is_ok());
    assert_eq!(snapshot.profile, Err(ServiceError::Forbidden));
    assert_eq!(snapshot.files, Err(ServiceError::Forbidden));
    assert_eq!(snapshot.system_requests, Err(ServiceError::Forbidden));

    login(&mut state, shell, 0, "next");
    let (_, stale): (_, workspace_protocol::ServiceSessionSnapshot) =
        read(&mut state, guest, snapshot_request());
    assert_eq!(stale.authorization.unwrap().value, Value::Null);
    assert_eq!(stale.config, Err(ServiceError::Forbidden));
    assert_eq!(stale.profile, Err(ServiceError::Forbidden));
    assert_eq!(stale.clock_time, Err(ServiceError::Forbidden));
}

#[test]
fn queued_shell_write_cannot_cross_an_authorization_revision() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    state.register(shell);
    let (revision, config): (_, StorageConfig) =
        read(&mut state, shell, ServiceOperation::ReadConfig);
    login(&mut state, shell, 0, "next");
    assert_eq!(
        state.execute(
            shell,
            ServiceOperation::Authorized {
                authorization_revision: 0,
                component: None,
                operation: Box::new(ServiceOperation::WriteConfig {
                    revision,
                    config: json!(config)
                }),
            },
            &UnsupportedPlatform
        ),
        Err(ServiceError::Forbidden)
    );
    assert_eq!(
        read::<StorageConfig>(&mut state, shell, ServiceOperation::ReadConfig),
        (revision, config)
    );
}

#[test]
fn only_current_authorized_configuration_revision_can_be_saved() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let guest = worker(WorkerRole::App(SessionId(7)), 2);
    let app = worker(WorkerRole::App(SessionId(8)), 3);
    state.register(shell);
    let (revision, current): (u64, StorageConfig) =
        read(&mut state, shell, ServiceOperation::ReadConfig);
    assert_eq!(revision, 0);

    assert_eq!(
        state.execute(guest, ServiceOperation::ReadConfig, &UnsupportedPlatform),
        Err(ServiceError::Forbidden)
    );
    state.register(guest);
    let (_, guest_config): (u64, StorageConfig) =
        read(&mut state, guest, ServiceOperation::ReadConfig);
    assert_eq!(guest_config, current);
    assert_eq!(
        state.execute(
            guest,
            ServiceOperation::WriteConfig {
                revision,
                config: json!(current),
            },
            &UnsupportedPlatform,
        ),
        Err(ServiceError::Forbidden)
    );
    assert_eq!(
        state.execute(
            guest,
            ServiceOperation::ReadFileOperations,
            &UnsupportedPlatform
        ),
        Err(ServiceError::Forbidden)
    );
    login(&mut state, shell, 0, "first");
    state.register(app);

    let (revision, mut older): (u64, StorageConfig) =
        read(&mut state, app, ServiceOperation::ReadConfig);
    let (same_revision, mut newer): (u64, StorageConfig) =
        read(&mut state, app, ServiceOperation::ReadConfig);
    assert_eq!(revision, same_revision);
    older.language = "en-US".into();
    newer.language = "zh-CN".into();
    let (next_revision, saved): (u64, StorageConfig) = read(
        &mut state,
        app,
        ServiceOperation::WriteConfig {
            revision: same_revision,
            config: json!(newer),
        },
    );
    assert_eq!(next_revision, revision + 1);
    assert_eq!(saved.language, "zh-CN");
    assert_eq!(
        state.execute(
            app,
            ServiceOperation::WriteConfig {
                revision,
                config: json!(older),
            },
            &UnsupportedPlatform,
        ),
        Err(ServiceError::Conflict)
    );
    let (visible_revision, visible): (u64, StorageConfig) =
        read(&mut state, shell, ServiceOperation::ReadConfig);
    assert_eq!(visible_revision, next_revision);
    assert_eq!(visible, saved);
    assert_eq!(fixture.storage.load_config().unwrap(), saved);
}

#[test]
fn profile_edits_reject_an_old_draft_before_touching_the_profile_file() {
    let fixture = Fixture::new();
    let auth = test_session("profile-user");
    let account = fixture
        .storage
        .update_profile(&auth.username, |_| {})
        .unwrap();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let settings = worker(WorkerRole::App(SessionId(1)), 2);
    let status = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(shell);
    let _ = read::<Option<AuthSession>>(
        &mut state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision: 0,
            policy: json!(auth),
        },
    );
    let initial = SessionProfile {
        appearance: Some(account.appearance.clone()),
        dashboard: Some(account.system_status_dashboard.clone()),
    };
    let (revision, _): (u64, SessionProfile) =
        read(&mut state, shell, ServiceOperation::ReadProfile);
    let (seeded, profile): (u64, SessionProfile) = read(
        &mut state,
        shell,
        ServiceOperation::WriteProfile {
            revision,
            profile: json!(initial),
        },
    );
    assert_eq!(profile, initial);
    state.register(settings);
    state.register(status);
    let (settings_revision, _): (u64, SessionProfile) =
        read(&mut state, settings, ServiceOperation::ReadProfile);
    let (dashboard_revision, _): (u64, SessionProfile) =
        read(&mut state, status, ServiceOperation::ReadProfile);
    assert_eq!((settings_revision, dashboard_revision), (seeded, seeded));

    let mut appearance = account.appearance;
    appearance.border_shape = match appearance.border_shape {
        storage::BorderShape::Rounded => storage::BorderShape::Square,
        storage::BorderShape::Square => storage::BorderShape::Rounded,
    };
    let (updated, saved): (u64, SessionProfile) = read(
        &mut state,
        settings,
        ServiceOperation::WriteProfile {
            revision: settings_revision,
            profile: json!(SessionProfile {
                appearance: Some(appearance.clone()),
                dashboard: None
            }),
        },
    );
    assert_eq!(updated, seeded + 1);
    assert_eq!(saved.appearance, Some(appearance.clone()));
    assert_eq!(saved.dashboard, initial.dashboard);
    let disk = std::fs::read(&fixture.storage.layout().profiles_path).unwrap();

    let mut dashboard = account.system_status_dashboard;
    assert!(dashboard.remove_widget(storage::SystemStatusWidgetKind::Network));
    let patch = json!(SessionProfile {
        appearance: None,
        dashboard: Some(dashboard.clone())
    });
    assert_eq!(
        state.execute(
            status,
            ServiceOperation::WriteProfile {
                revision: dashboard_revision,
                profile: patch.clone()
            },
            &UnsupportedPlatform
        ),
        Err(ServiceError::Conflict)
    );
    assert_eq!(
        std::fs::read(&fixture.storage.layout().profiles_path).unwrap(),
        disk
    );
    let (current, profile): (u64, SessionProfile) =
        read(&mut state, status, ServiceOperation::ReadProfile);
    assert_eq!((current, profile), (updated, saved));

    let (latest, saved): (u64, SessionProfile) = read(
        &mut state,
        status,
        ServiceOperation::WriteProfile {
            revision: current,
            profile: patch,
        },
    );
    assert_eq!(latest, current + 1);
    assert_eq!(saved.appearance, Some(appearance.clone()));
    assert_eq!(saved.dashboard, Some(dashboard.clone()));
    let disk = fixture
        .storage
        .load_profile(&auth.username)
        .unwrap()
        .unwrap();
    assert_eq!(disk.appearance, appearance);
    assert_eq!(disk.system_status_dashboard, dashboard);
}

#[test]
fn large_file_clipboards_stay_out_of_routine_snapshots() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(7)), 2);
    let second = worker(WorkerRole::App(SessionId(8)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(first);
    state.register(second);
    let clipboard = ExplorerClipboard {
        paths: (0..4096)
            .map(|index| PathBuf::from(format!("bulk-clipboard-{index}-测试.txt")))
            .collect(),
        mode: ExplorerClipboardMode::Cut,
    };
    update_files(
        &mut state,
        first,
        ExplorerSharedRequest::SetClipboard(Some(clipboard.clone())),
    );
    let (revision, shared): (_, ExplorerSharedSnapshot) =
        read(&mut state, second, ServiceOperation::ReadFileOperations);
    assert_eq!(shared.clipboard, Some(clipboard));
    for client in [shell, first, second] {
        let (_, snapshot): (_, ServiceSessionSnapshot) =
            read(&mut state, client, snapshot_request());
        let files = snapshot.files.unwrap();
        assert_eq!(files.revision, revision);
        assert_eq!(
            files.value,
            json!({"has_clipboard": true, "can_undo": false, "busy": false})
        );
    }
    update_files(&mut state, first, ExplorerSharedRequest::SetClipboard(None));
    let (_, snapshot): (_, ServiceSessionSnapshot) = read(&mut state, second, snapshot_request());
    let files = snapshot.files.unwrap();
    assert!(files.revision > revision);
    assert_eq!(files.value["has_clipboard"], false);
}

#[test]
fn windows_share_explorer_state_and_unregister_releases_activity() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(7)), 2);
    let second = worker(WorkerRole::App(SessionId(8)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(first);
    state.register(second);
    let clipboard = ExplorerClipboard {
        paths: vec![fixture.root.join("测试文件")],
        mode: ExplorerClipboardMode::Cut,
    };
    update_files(
        &mut state,
        first,
        ExplorerSharedRequest::SetClipboard(Some(clipboard.clone())),
    );
    let (_, shared): (u64, ExplorerSharedSnapshot) =
        read(&mut state, second, ServiceOperation::ReadFileOperations);
    assert_eq!(shared.clipboard, Some(clipboard));
    assert!(update_files(&mut state, first, ExplorerSharedRequest::SetBusy(true)).busy);
    assert!(update_files(&mut state, second, ExplorerSharedRequest::SetBusy(true)).busy);

    assert_eq!(
        state.execute(
            first,
            ServiceOperation::RequestSystemStatus {
                active: Some(true),
                refresh: true,
            },
            &UnsupportedPlatform,
        ),
        Ok(ServiceValue::Empty)
    );
    let (_, requests): (u64, SystemStatusRequests) = read(
        &mut state,
        shell,
        ServiceOperation::ReadSystemStatusRequests,
    );
    assert!(requests.active && requests.refresh);
    state.unregister(first);
    let (_, requests): (u64, SystemStatusRequests) = read(
        &mut state,
        shell,
        ServiceOperation::ReadSystemStatusRequests,
    );
    assert!(!requests.active && !requests.refresh);
    let (_, shared): (u64, ExplorerSharedSnapshot) =
        read(&mut state, second, ServiceOperation::ReadFileOperations);
    assert!(shared.busy);
    state.unregister(second);
    let (_, shared): (u64, ExplorerSharedSnapshot) =
        read(&mut state, shell, ServiceOperation::ReadFileOperations);
    assert!(!shared.busy);
}

#[test]
fn relogin_does_not_reauthorize_a_previous_window() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let stale = worker(WorkerRole::App(SessionId(7)), 2);
    let next = worker(WorkerRole::App(SessionId(8)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(stale);
    update_files(
        &mut state,
        stale,
        ExplorerSharedRequest::SetClipboard(Some(ExplorerClipboard {
            paths: vec![fixture.root.join("saved")],
            mode: ExplorerClipboardMode::Copy,
        })),
    );
    let (_, logout): (u64, Option<AuthSession>) = read(
        &mut state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision: 1,
            policy: Value::Null,
        },
    );
    assert!(logout.is_none());
    login(&mut state, shell, 2, "second");
    state.register(stale);
    state.register(next);

    let (_, old_policy): (u64, Option<AuthSession>) =
        read(&mut state, stale, ServiceOperation::ReadAuthorization);
    assert!(old_policy.is_none());
    assert_eq!(
        state.execute(
            stale,
            ServiceOperation::ReadFileOperations,
            &UnsupportedPlatform
        ),
        Err(ServiceError::Forbidden)
    );
    let (_, shared): (u64, ExplorerSharedSnapshot) =
        read(&mut state, next, ServiceOperation::ReadFileOperations);
    assert!(shared.clipboard.is_none());
}

#[test]
fn clock_profile_rejects_stale_revisions_and_saves_by_username() {
    use crate::session_services::clock::SharedClockProfile;
    let fixture = Fixture::new();
    let auth = test_session("clock-admin");
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(1)), 2);
    let second = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(shell);
    let _ = read::<Option<AuthSession>>(
        &mut state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision: 0,
            policy: json!(auth),
        },
    );
    state.register(first);
    state.register(second);
    let (revision, mut profile) =
        read::<storage::ClockProfile>(&mut state, first, ServiceOperation::ReadClockProfile);
    let (other_revision, _) =
        read::<storage::ClockProfile>(&mut state, second, ServiceOperation::ReadClockProfile);
    assert_eq!(revision, other_revision);
    profile.next_id = 2;
    profile.entries.push(storage::ClockEntryRecord::Countdown {
        id: 1,
        deadline_epoch_ms: 100_000,
        strong: false,
    });
    let (updated, ()) = read(
        &mut state,
        first,
        ServiceOperation::WriteClockProfile {
            revision,
            profile: json!(profile),
        },
    );
    assert_eq!(
        state.execute(
            second,
            ServiceOperation::WriteClockProfile {
                revision,
                profile: json!(profile)
            },
            &UnsupportedPlatform,
        ),
        Err(ServiceError::Conflict),
    );
    assert_eq!(
        read::<storage::ClockProfile>(&mut state, shell, ServiceOperation::ReadClockProfile),
        (updated, profile.clone()),
    );
    let stored = fixture.storage.load_clock().unwrap();
    assert_eq!(stored.profiles.get(&auth.username), Some(&profile));
    assert!(!stored.profiles.contains_key(&auth.user_id));
    let live = read::<SharedClockProfile>(&mut state, shell, ServiceOperation::ReadClockProfile).1;
    assert!(!live.restore_after_sync);
    let mut next = auth;
    next.session_id.push_str("-next");
    let _ = read::<Option<AuthSession>>(
        &mut state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision: 1,
            policy: json!(next),
        },
    );
    let restored =
        read::<SharedClockProfile>(&mut state, shell, ServiceOperation::ReadClockProfile).1;
    assert!(restored.restore_after_sync);
    assert_eq!(live.profile, restored.profile);
}

#[test]
fn only_shell_can_publish_the_shared_clock_time() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let guest = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    state.register(guest);
    let now = chrono::Utc::now();
    let anchor = crate::session_services::clock::ClockAnchor {
        utc: Some(now + chrono::TimeDelta::hours(1)),
        observed_at: now,
    };
    let update = ServiceOperation::WriteClockTime {
        anchor: json!(anchor),
    };
    assert_eq!(
        state.execute(guest, update.clone(), &UnsupportedPlatform),
        Err(ServiceError::Forbidden),
    );
    let (revision, _) =
        read::<crate::session_services::clock::ClockAnchor>(&mut state, shell, update);
    let (received, observed) = read::<crate::session_services::clock::ClockAnchor>(
        &mut state,
        guest,
        ServiceOperation::ReadClockTime,
    );
    assert_eq!(received, revision);
    assert_eq!(observed, anchor);
}

#[test]
fn shared_clock_keeps_new_alarm_dates_until_shell_advances_them() {
    use crate::session_services::clock::SharedClockProfile;
    let fixture = Fixture::new();
    let auth = test_session("alarm-admin");
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let clock = worker(WorkerRole::App(SessionId(1)), 2);
    state.register(shell);
    let _ = read::<Option<AuthSession>>(
        &mut state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision: 0,
            policy: json!(auth),
        },
    );
    state.register(clock);
    let (revision, mut shared): (_, SharedClockProfile) =
        read(&mut state, clock, ServiceOperation::ReadClockProfile);
    let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 14).unwrap();
    let tomorrow = today.succ_opt().unwrap();
    shared.profile.next_id = 2;
    shared
        .profile
        .entries
        .push(storage::ClockEntryRecord::DailyAlarm {
            id: 1,
            hour: 10,
            minute: 0,
            second: 0,
            strong: false,
            snooze_deadline_epoch_ms: None,
        });
    shared.alarm_dates.insert(1, today);
    let (revision, ()) = read(
        &mut state,
        clock,
        ServiceOperation::WriteClockProfile {
            revision,
            profile: json!(shared),
        },
    );
    assert_eq!(
        read::<SharedClockProfile>(&mut state, shell, ServiceOperation::ReadClockProfile).1,
        shared
    );

    shared.alarm_dates.insert(1, tomorrow);
    let (unchanged, ()) = read(
        &mut state,
        clock,
        ServiceOperation::WriteClockProfile {
            revision,
            profile: json!(shared),
        },
    );
    assert_eq!(unchanged, revision);
    let (advanced, ()) = read(
        &mut state,
        shell,
        ServiceOperation::WriteClockProfile {
            revision,
            profile: json!(shared),
        },
    );
    assert_eq!(advanced, revision + 1);
    assert_eq!(
        read::<SharedClockProfile>(&mut state, shell, ServiceOperation::ReadClockProfile).1,
        shared
    );
    assert_eq!(
        fixture.storage.load_clock().unwrap().profiles[&auth.username],
        shared.profile
    );
}

fn worker(role: WorkerRole, generation: u64) -> WorkerId {
    WorkerId {
        run: RunId(1),
        role,
        generation: ProcessGeneration(generation),
    }
}

fn test_session(username: &str) -> AuthSession {
    AuthSession {
        source: IdentitySource::SystemCurrentProcess,
        session_id: format!("{username}-session"),
        user_id: format!("process-{username}"),
        username: username.to_owned(),
        role: UserRole::User,
        started_at_epoch_ms: 1,
    }
}

fn login(state: &mut ServiceState, shell: WorkerId, revision: u64, session_id: &str) {
    let auth = AuthSession {
        source: IdentitySource::SystemCurrentProcess,
        session_id: session_id.into(),
        user_id: "test-user".into(),
        username: "test-user".into(),
        role: UserRole::Admin,
        started_at_epoch_ms: 1,
    };
    let (next, assigned): (u64, Option<AuthSession>) = read(
        state,
        shell,
        ServiceOperation::WriteAuthorization {
            revision,
            policy: json!(auth),
        },
    );
    assert_eq!(next, revision + 1);
    assert_eq!(assigned, Some(auth));
}

fn read<T: DeserializeOwned>(
    state: &mut ServiceState,
    worker: WorkerId,
    operation: ServiceOperation,
) -> (u64, T) {
    let ServiceValue::Versioned { revision, value } = state
        .execute(worker, operation, &UnsupportedPlatform)
        .unwrap()
    else {
        panic!("expected a versioned state")
    };
    (revision, serde_json::from_value(value).unwrap())
}

fn update_files(
    state: &mut ServiceState,
    worker: WorkerId,
    operation: ExplorerSharedRequest,
) -> ExplorerSharedSnapshot {
    read(
        state,
        worker,
        ServiceOperation::UpdateFileOperations {
            operation: json!(operation),
        },
    )
    .1
}

struct Fixture {
    root: PathBuf,
    storage: StorageManager,
}

impl Fixture {
    fn new() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "tundra-services-{}-{}",
            std::process::id(),
            now.as_nanos()
        ));
        let paths = AppPaths::from_parts(
            root.join("config.toml"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("tmp"),
        )
        .unwrap();
        let storage = StorageManager::open(paths).unwrap().manager;
        Self { root, storage }
    }

    fn state(&self) -> ServiceState {
        ServiceState::new(self.storage.clone()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_reserved_file_undo_leaves_session_services_available_and_checks_the_login_before_rename() {
    use workspace_protocol::NativePath;
    for expired in [false, true] {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        let shell = worker(WorkerRole::Shell, 1);
        let explorer = worker(WorkerRole::App(SessionId(1)), 2);
        state.register(shell);
        login(&mut state, shell, 0, "reader");
        state.register(explorer);
        let source = fixture.root.join("before");
        let target = fixture.root.join("after");
        std::fs::write(&target, "contents").unwrap();
        let parent = platform::file_identity(&fixture.root).unwrap();
        let movement = serde_json::from_value(json!({
            "source": NativePath(source.clone()),
            "target": NativePath(target.clone()),
            "source_parent": parent,
            "target_parent": parent,
            "identity": platform::file_identity(&target).unwrap(),
        }))
        .unwrap();
        update_files(
            &mut state,
            explorer,
            ExplorerSharedRequest::RecordMoves(Some(vec![movement])),
        );
        let before = state.files_revision;
        let undo = ServiceOperation::UpdateFileOperations {
            operation: json!(ExplorerSharedRequest::Undo),
        };
        let Prepared::Undo(task) = state
            .prepare(explorer, undo.clone(), &UnsupportedPlatform)
            .unwrap()
        else {
            panic!("expected deferred undo")
        };
        assert!(state.prepare(explorer, undo, &UnsupportedPlatform).is_err());
        let (_, snapshot) = read::<ServiceSessionSnapshot>(&mut state, shell, snapshot_request());
        let files = snapshot.files.unwrap();
        assert!(files.revision > before);
        assert_eq!(files.value["busy"], true);
        assert!(snapshot.clock_time.is_ok() && snapshot.config.is_ok());
        if expired {
            login(&mut state, shell, 1, "new-user");
        }
        let state = std::sync::Mutex::new(state);
        let result = task.run(&state, platform::native_platform().as_ref());
        let state = state.into_inner().unwrap();
        assert!(state.files_revision > files.revision);
        assert!(!state.files.shared_status().busy);
        if expired {
            assert_eq!(result, Err(ServiceError::Forbidden));
            assert!(target.exists() && !source.exists());
        } else {
            let ServiceValue::Versioned { value, .. } = result.unwrap() else {
                panic!()
            };
            assert_eq!(value["undone"], 1);
            assert!(source.exists() && !target.exists());
        }
    }
}

#[test]
fn file_completion_batch_releases_only_its_workers_busy_reservation() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let shell = worker(WorkerRole::Shell, 1);
    let first = worker(WorkerRole::App(SessionId(1)), 2);
    let second = worker(WorkerRole::App(SessionId(2)), 3);
    state.register(shell);
    login(&mut state, shell, 0, "first");
    state.register(first);
    state.register(second);
    update_files(&mut state, first, ExplorerSharedRequest::SetBusy(true));
    update_files(&mut state, second, ExplorerSharedRequest::SetBusy(true));
    let (before, _): (_, ExplorerSharedSnapshot) =
        read(&mut state, shell, ServiceOperation::ReadFileOperations);
    let shared = update_files(
        &mut state,
        first,
        ExplorerSharedRequest::Batch(vec![
            ExplorerSharedRequest::RecordMoves(None),
            ExplorerSharedRequest::ConsumeCutPaths(Vec::new()),
            ExplorerSharedRequest::SetBusy(false),
        ]),
    );
    assert!(shared.busy);
    let (completed, _): (_, ExplorerSharedSnapshot) =
        read(&mut state, shell, ServiceOperation::ReadFileOperations);
    assert_eq!(completed, before + 1);
    state.unregister(second);
    let (released, shared): (_, ExplorerSharedSnapshot) =
        read(&mut state, shell, ServiceOperation::ReadFileOperations);
    assert!(released > completed);
    assert!(!shared.busy);
}
