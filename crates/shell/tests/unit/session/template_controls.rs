use super::*;
#[path = "video.rs"]
mod video;
use crate::process_host::registry::{Entry, add_resources};
use tundra_sdk::{Command, ListDetail, Shortcut};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};
use workspace_protocol::{
    MIN_CONTENT_SIZE, ServiceDomain, ServiceError, ServiceSessionSnapshot, ServiceVersion,
};

#[test]
fn registered_window_requests_round_trip_without_changing_their_owner() {
    for registration in crate::process_host::registry::catalog() {
        let launch = WindowLaunch::for_builtin(registration.descriptor.id);
        if registration.entry.is_layer() {
            assert!(launch.is_none());
            continue;
        }
        let launch = launch.unwrap();
        let payload = serde_json::to_vec(&launch).unwrap();
        let decoded: WindowLaunch = serde_json::from_slice(&payload).unwrap();
        assert_eq!(decoded, launch);
        assert_eq!(decoded.application(), registration.entry);
        assert_eq!(decoded.for_new_session().application(), registration.entry);
    }
}

#[test]
fn package_shortcuts_restore_the_registered_app() {
    let old = WindowLaunch::for_builtin("builtin.packages").unwrap();
    let new = WindowLaunch::for_builtin("builtin.packages-next").unwrap();
    assert_eq!(new, WindowLaunch::for_builtin("packages-next").unwrap());
    assert_eq!(old.id(), "packages");
    assert_eq!(old, new);
    assert!(new.can_reuse(&old));
    assert!(new.can_reuse(&new.for_new_session()));
    for service in [HostService::Packages, HostService::LauncherCommands] {
        assert!(old.application().needs(service) && new.application().needs(service));
        assert!(!Entry::Editor.needs(service));
    }
    let configuration =
        WindowLaunch::PackageConfig(crate::session::window_launch::PackageConfiguration {
            action: "source_add".into(),
            target: None,
            identity: Default::default(),
            values: Default::default(),
        });
    for (code, label, config_title) in [
        ("en-US", "Packages", "Package configuration"),
        ("zh-CN", "软件包", "软件包配置"),
    ] {
        let mut language = i18n::LanguageSnapshotData {
            code: code.into(),
            generation: 1,
            current: Vec::new(),
            english: Vec::new(),
        }
        .restore_validated()
        .unwrap();
        add_resources(&mut language).unwrap();
        i18n::with_snapshot(&Arc::new(language), || {
            assert_eq!(new.title(), label);
            assert_eq!(configuration.title(), config_title);
        });
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Probe {
    seen: u64,
    close: Close,
}

impl App for Probe {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }
    fn update(&mut self, event: Event) -> Vec<Effect> {
        if let Event::Command(id) = event {
            assert_eq!(id, "advance");
            self.seen += 1;
            self.close = Close::Wait;
        }
        Vec::new()
    }
    fn page(&self) -> ListDetail<'_> {
        let mut command = Command::new("advance", "Advance");
        command.shortcut = Some(Shortcut::Function(5));
        let mut blocked = Command::new("disabled", "Unavailable");
        blocked.disabled = Some("disabled".into());
        ListDetail {
            id: "probe",
            revision: self.seen,
            refresh: Some(command),
            actions: vec![blocked],
            ..Default::default()
        }
    }
    fn request_close(&mut self) -> Close {
        self.close
    }
}

fn versioned(value: impl serde::Serialize) -> ServiceDomain {
    Ok(ServiceVersion {
        revision: 1,
        value: serde_json::to_value(value).unwrap(),
    })
}

fn launch_input(entry: Entry, role: UserRole) -> (WindowInit, Arc<SessionServicesClient>) {
    let auth = AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: "sdk-host-test".into(),
        user_id: "fixture".into(),
        username: "fixture".into(),
        role,
        started_at_epoch_ms: 1,
    };
    let session = SessionServicesClient::for_test(ServiceSessionSnapshot {
        authorization: Ok(ServiceVersion {
            revision: 7,
            value: serde_json::to_value(&auth).unwrap(),
        }),
        config: versioned(storage::StorageConfig {
            language: "en-US".into(),
            ..Default::default()
        }),
        profile: versioned(SessionProfile::default()),
        home: Err(workspace_protocol::ServiceError::Forbidden),
        clock_profile: Err(ServiceError::Forbidden),
        clock_time: Err(ServiceError::Forbidden),
        files: Err(ServiceError::Forbidden),
        system: Err(ServiceError::Forbidden),
        system_requests: Err(ServiceError::Forbidden),
    });
    let mut snapshot = i18n::LanguageSnapshot::embedded(1);
    add_resources(&mut snapshot).unwrap();
    let language = serde_json::json!({
        "snapshot": snapshot.export(),
        "catalog": i18n::LanguageCatalog::built_in(),
    });
    let init = WindowInit {
        launch: WindowLaunch::for_builtin(entry.id()).unwrap(),
        profile: Some(serde_json::to_value(auth).unwrap()),
        language: Some(Arc::new(language)),
        size: MIN_CONTENT_SIZE,
        layout: LayoutGeneration(1),
        focused: true,
        image_cell_size: None,
        inline_jpeg: false,
        text_sizing: false,
        ansi_colors: true,
    };
    (init, session)
}

#[test]
fn a_stale_example_launch_is_rejected_after_debug_is_disabled() {
    let (init, services) = launch_input(Entry::Example, UserRole::Admin);
    assert!(matches!(
        HostLaunch::authorize(init, &services),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied
    ));
}

#[test]
fn terminal_start_rechecks_the_same_permission_as_the_launcher() {
    let app = WindowApplication::CommandLine;
    for role in [UserRole::Guest, UserRole::User, UserRole::Admin] {
        let (init, services) = launch_input(app, role);
        let allowed = role != UserRole::Guest;
        assert_eq!(
            HostLaunch::authorize(init, &services).is_ok(),
            allowed,
            "{role}"
        );
    }
    let (stale, _) = launch_input(app, UserRole::Admin);
    let (_, current) = launch_input(app, UserRole::User);
    assert!(HostLaunch::authorize(stale, &current).is_err());
}

#[test]
fn window_launch_passes_checked_revisions_and_keeps_guest_profiles_private() {
    let page = WindowApplication::Settings;
    let (init, session) = launch_input(page, UserRole::User);
    let context = HostLaunch::authorize(init, &session).unwrap();
    let (revision, config) = &context.session.config;
    assert_eq!(*revision, 1);
    assert_eq!(config.session_revision, Some(*revision));
    assert_eq!(config.session_authorization_revision, Some(7));
    assert_eq!(context.session.profile.as_ref().unwrap().0, 1);

    let (init, guest) = launch_input(page, UserRole::Guest);
    assert!(HostLaunch::authorize(init.clone(), &session).is_err());
    let context = HostLaunch::authorize(init, &guest).unwrap();
    assert!(context.session.profile.is_none());

    let list = Entry::Packages;
    let (init, guest) = launch_input(list, UserRole::Guest);
    assert!(HostLaunch::authorize(init, &guest).is_err());
}

fn with_host(registration: &Application, run: impl FnOnce(&mut AppHost<Controls>)) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "sdk-host-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("sdk-host-test"),
            "SDK host test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let (init, session) = launch_input(registration.metadata.entry, UserRole::User);
    let directory = root.canonicalize().unwrap();
    let platform = platform::mock::MockPlatform::new(
        platform::UserDirs::new(
            &directory, &directory, &directory, &directory, &directory, &directory, &directory,
        )
        .unwrap(),
        platform::AppPaths::from_binary_dir(&directory).unwrap(),
    )
    .with_kind(platform::native_platform().kind());
    let context = HostLaunch::authorize_on(init, &session, Arc::new(platform)).unwrap();
    let window = HostWindow::new(session, Instant::now());
    let mut host = AppHost::controls(
        context,
        window,
        registration,
        watchdog,
        &mut Default::default(),
    )
    .unwrap();
    run(&mut host);
    host.shutdown().unwrap();
    drop(host);
    drop(process);
    runtime.shutdown().unwrap();
}

fn key(layout: u64, serial: u64, key: InputKey) -> ShellToApp {
    ShellToApp::Input {
        serial,
        layout: LayoutGeneration(layout),
        event: serde_json::to_value(InputEvent::key(key)).unwrap(),
    }
}

#[test]
fn list_with_its_own_service_runs_without_package_access() {
    use crate::process_host::list::{ListFactory, ListService};
    use tundra_sdk::list;

    #[derive(Clone, PartialEq, Eq)]
    struct Counter(u64);

    impl App<list::Template<u64, u64>> for Counter {
        fn start(&mut self, _: Launch) -> Vec<list::Effect<u64>> {
            vec![
                list::Effect::Request(1, 15),
                list::Effect::Request(2, 40),
                list::Effect::Cancel(2),
            ]
        }
        fn update(&mut self, event: list::Event<u64>) -> Vec<list::Effect<u64>> {
            match event {
                list::Event::Result(1, value) => self.0 += value,
                list::Event::Result(..) => panic!("cancelled or unknown reply"),
                list::Event::Command(id) if id == "advance" => self.0 += 1,
                _ => {}
            }
            vec![]
        }
        fn page(&self) -> ListDetail<'_> {
            let mut refresh = Command::new("advance", "Advance");
            refresh.shortcut = Some(Shortcut::Function(5));
            ListDetail {
                id: "counter",
                revision: self.0,
                refresh: Some(refresh),
                ..Default::default()
            }
        }
        fn request_close(&mut self) -> Close {
            Close::Allow
        }
    }

    #[derive(Default)]
    struct Doubler(Vec<(u64, u64)>);
    impl ListService for Doubler {
        type Request = u64;
        type Reply = u64;
        fn submit(&mut self, id: u64, value: u64) {
            self.0.push((id, value * 2));
            self.0.push((id, value * 2));
        }
        fn poll(&mut self) -> Vec<(u64, u64)> {
            std::mem::take(&mut self.0)
        }
        fn cancel(&mut self, id: u64) {
            // Simulate replies already in flight when cancellation reaches the service.
            assert_eq!(id, 2);
        }
    }

    let mut registration = Entry::Packages.registered().clone();
    registration.metadata.services = &[];
    registration.factory = Factory::List(ListFactory::Bound(|| {
        crate::process_host::list::bind(tundra_sdk::Instance::new(Counter(0)), Doubler::default())
    }));
    with_host(&registration, |host| {
        let now = Instant::now();
        host.poll(now).unwrap();
        assert_eq!(host.frame(now).unwrap().unwrap().page, "counter");
        host.receive(key(1, 1, InputKey::F(5))).unwrap();
        let Content::List(list) = &host.view.content else {
            panic!()
        };
        assert!(list.services.is_none());
        assert!(!list.app.waiting());
        assert_eq!(list.app.page().revision, 31);
    });
}

#[test]
fn service_timeout_keeps_the_window_interactive_until_a_confirmed_logout() {
    let mut registration = Entry::Packages.registered().clone();
    registration.factory = Factory::List(crate::process_host::list::ListFactory::Standard(|| {
        tundra_sdk::Instance::new(Probe {
            seen: 0,
            close: Close::Allow,
        })
    }));
    with_host(&registration, |host| {
        let client = host.window.services.clone();
        let mut snapshot = (*client.snapshot().unwrap().2).clone();
        let now = Instant::now();
        host.poll(now).unwrap();
        host.frame(now).unwrap().unwrap();

        client.refresh_for_test(None);
        host.poll(now).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Idle);
        host.receive(key(1, 1, InputKey::F(5))).unwrap();
        let Content::List(list) = &host.view.content else {
            panic!()
        };
        assert_eq!(list.app.page().revision, 1);
        let frame = host.frame(now).unwrap().unwrap();
        assert_eq!(frame.processed_input_serial, 1);
        assert_eq!(
            frame.status,
            host.view
                .language
                .render(&i18n::msg!("workspace-services-unavailable"))
        );

        client.refresh_for_test(Some(snapshot.clone()));
        host.poll(now).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Idle);
        assert!(host.frame(now).unwrap().unwrap().status.is_empty());

        snapshot.authorization = Ok(ServiceVersion {
            revision: 8,
            value: serde_json::Value::Null,
        });
        client.refresh_for_test(Some(snapshot));
        host.poll(now).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Confirmed);
    });
}

#[test]
fn stale_inputs_hidden_frames_and_close_negotiation_stay_window_local() {
    let mut registration = Entry::Packages.registered().clone();
    registration.factory = Factory::List(crate::process_host::list::ListFactory::Standard(|| {
        tundra_sdk::Instance::new(Probe {
            seen: 0,
            close: Close::Cancel,
        })
    }));
    with_host(&registration, |host| {
        let now = Instant::now();
        host.poll(now).unwrap();
        assert_eq!(host.frame(now).unwrap().unwrap().page, "probe");
        assert!(host.frame(now + Duration::from_secs(1)).unwrap().is_none());
        let Content::List(list) = &mut host.view.content else {
            panic!()
        };
        list.update(
            Event::Command("disabled".into()),
            &mut host.window,
            &mut host.view.notifications,
        )
        .unwrap();
        host.receive(ShellToApp::RequestClose).unwrap();
        assert_eq!(
            host.window.output.pop_back(),
            Some(AppToShell::CloseCancelled)
        );
        let viewport = |generation, visible| ShellToApp::Viewport {
            layout: LayoutGeneration(generation),
            size: Some(Size::new(118, 32)),
            visible,
            focused: visible,
        };
        host.receive(viewport(2, false)).unwrap();
        host.receive(viewport(1, true)).unwrap();
        host.receive(key(2, 1, InputKey::F(5))).unwrap();
        host.receive(ShellToApp::InputFence { serial: 2 }).unwrap();
        host.poll(now).unwrap();
        assert_eq!(host.window.input_fences.confirmed, 2);
        assert!(host.frame(now).unwrap().is_none());
        host.receive(viewport(3, true)).unwrap();
        host.receive(key(2, 3, InputKey::F(5))).unwrap();
        let Content::List(list) = &host.view.content else {
            panic!()
        };
        assert_eq!(list.app.page().revision, 0);
        host.receive(key(3, 4, InputKey::F(5))).unwrap();
        host.receive(key(3, 4, InputKey::F(5))).unwrap();
        let Content::List(list) = &host.view.content else {
            panic!()
        };
        assert_eq!(list.app.page().revision, 1);
        let frame = host.frame(now).unwrap().unwrap();
        assert_eq!(frame.processed_input_serial, 4);
        assert_eq!(frame.size, Size::new(118, 32));
        host.receive(ShellToApp::RequestClose).unwrap();
        assert!(host.frame(now).unwrap().unwrap().modal);
        host.receive(key(3, 5, InputKey::Enter)).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Idle);
        host.receive(ShellToApp::RequestClose).unwrap();
        host.receive(key(3, 6, InputKey::Tab)).unwrap();
        host.receive(key(3, 7, InputKey::Enter)).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Confirmed);
    });
}

#[test]
fn sdk_music_receives_picker_results_and_background_file_opens_in_its_own_host() {
    use tundra_sdk::files::PickMode;
    use workspace_protocol::NativePath;

    with_host(Entry::Music.registered(), |host| {
        let now = Instant::now();
        host.poll(now).unwrap();
        let frame = host.frame(now).unwrap().unwrap();
        assert_eq!(frame.page, "music");
        assert_eq!(frame.status, "Music");
        let enabled = |id: &str| {
            frame
                .controls
                .iter()
                .find(|c| c.id.ends_with(id))
                .unwrap()
                .enabled
        };
        assert!(enabled("music.open"));
        assert!(!enabled("music.toggle"));
        assert!(host.frame(now).unwrap().is_none());

        host.receive(key(1, 1, InputKey::F(1))).unwrap();
        assert!(host.frame(now).unwrap().unwrap().modal);
        host.receive(key(1, 2, InputKey::Escape)).unwrap();
        assert!(!host.frame(now).unwrap().unwrap().modal);
        host.receive(key(1, 3, InputKey::Char('o'))).unwrap();
        assert!(
            !host
                .window
                .output
                .iter()
                .any(|message| matches!(message, AppToShell::OpenApp(_)))
        );
        let picker = &host.view.picker.as_ref().unwrap().page.view.state;
        assert_eq!(
            picker.pages.explorer.explorer_purpose,
            ExplorerPurpose::Pick(PickMode::Files {
                multiple: true,
                accept: ".mp3,.wav,.flac,.ogg,.m4a,.aac".into()
            })
        );
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert_eq!(frame.size, MIN_CONTENT_SIZE);
        assert_eq!(frame.back_action, Some(BackAction::PreviousPage));
        assert!(!frame.controls.iter().any(|c| c.id.ends_with("music.open")));
        host.view
            .picker
            .as_mut()
            .unwrap()
            .page
            .view
            .state
            .notify_page_error("picker error");
        host.poll(Instant::now()).unwrap();
        let picker_report = host
            .frame(Instant::now())
            .unwrap()
            .unwrap()
            .status_report
            .unwrap();
        let viewport = |generation, visible| ShellToApp::Viewport {
            layout: LayoutGeneration(generation),
            size: Some(MIN_CONTENT_SIZE),
            visible,
            focused: visible,
        };
        host.receive(viewport(2, false)).unwrap();
        host.receive(key(2, 4, InputKey::Escape)).unwrap();
        assert!(host.view.picker.is_some());
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("冬日.wav");
        host.receive(ShellToApp::OpenMusic(vec![NativePath(missing.clone())]))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let now = Instant::now();
            host.poll(now).unwrap();
            assert!(host.frame(now).unwrap().is_none());
            if host.view.notifications.active_report_id().is_some() {
                break;
            }
            assert!(now < deadline, "no background audio error report");
            std::thread::sleep(Duration::from_millis(5));
        }
        let Content::Player(player) = &host.view.content else {
            panic!()
        };
        let page = player.app.page();
        assert!(page.player.picker.is_some());
        assert_eq!(page.player.snapshot.queue.as_slice(), &[missing]);
        assert_eq!(
            page.player.snapshot.error,
            Some(audio_runtime::AudioError::ReadFile)
        );
        assert!(
            host.window
                .output
                .contains(&AppToShell::MusicPlayback(None))
        );
        host.receive(viewport(3, true)).unwrap();
        host.receive(ShellToApp::DismissNotificationReports {
            ids: vec![picker_report],
        })
        .unwrap();
        assert!(host.view.notifications.active_report_id().is_some());
        host.receive(key(1, 5, InputKey::Escape)).unwrap();
        assert!(host.view.picker.is_some());
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert_eq!(frame.back_action, Some(BackAction::PreviousPage));
        host.receive(key(3, 6, InputKey::Escape)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while host.view.picker.is_some() {
            let now = Instant::now();
            assert!(now < deadline, "picker still open after Escape");
            host.poll(now).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        host.poll(Instant::now()).unwrap();
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert_eq!(frame.page, "music");
        assert_ne!(frame.status_report.unwrap(), picker_report);
        assert!(
            frame
                .controls
                .iter()
                .any(|c| c.id.ends_with("music.track.0"))
        );
        host.receive(ShellToApp::RequestClose).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Confirmed);
    });
}

#[path = "music.rs"]
mod music;
