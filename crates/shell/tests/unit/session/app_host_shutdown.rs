use std::path::Path;

use super::*;
use watchdog::{WatchdogConfig, WatchdogRuntime};
use workspace_protocol::{ServiceError, ServiceSessionSnapshot};

struct TestDirectory(PathBuf);

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn host(watchdog: AppWatchdog, paths: &platform::AppPaths) -> AppHost<Pages> {
    let now = Instant::now();
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    state.open_editor();
    state.storage_manager = Some(
        storage::StorageManager::open(paths.clone())
            .unwrap()
            .manager,
    );
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
            source: identity::IdentitySource::SystemCurrentProcess,
            session_id: "host-shutdown".into(),
            user_id: "alice".into(),
            username: "alice".into(),
            role: identity::UserRole::User,
            started_at_epoch_ms: 1,
        })),
        now,
    );
    let redraw = RedrawScheduler::new(now, RedrawIdentity::from_session(&state), false);
    let storage = state.storage_manager.clone();
    let last_storage_config_revision = state.app.storage_config_revision();
    let unavailable = Err(ServiceError::Unavailable);
    AppHost {
        view: Pages {
            state,
            platform: Arc::new(platform::mock::UnsupportedPlatform),
            command_lines: Some(CommandLineHosts::new(watchdog.clone())),
            vim: Some(vim_host::EditorVimHost::new(watchdog.clone())),
            browser: Some(Default::default()),
            scripts: Some(script_host::ScriptHosts::new(watchdog.clone())),
            watchdog,
            compositor: ScreenCompositor::default(),
            icons: None,
            theme: ui::TundraTheme::default_dark(),
            theme_reloader: UserThemeReloader::new(storage, now),
            last_background_poll: now,
            last_storage_config_revision,
        },
        window: HostWindow {
            next_service_sync: now,
            ..HostWindow::new(
                SessionServicesClient::for_test(ServiceSessionSnapshot {
                    authorization: unavailable.clone(),
                    config: unavailable.clone(),
                    profile: unavailable.clone(),
                    home: Err(workspace_protocol::ServiceError::Forbidden),
                    clock_profile: unavailable.clone(),
                    clock_time: unavailable.clone(),
                    files: unavailable.clone(),
                    system: unavailable.clone(),
                    system_requests: unavailable,
                }),
                now,
            )
        },
        terminal: Terminal::new(TestBackend::new(120, 40)).unwrap(),
        redraw,
        content_top: 1,
        status_dirty: true,
        size: Size::new(120, 38),
        layout: LayoutGeneration(1),
        focused: true,
        last_status: None,
        frame_sequence: 0,
    }
}

fn with_browser_host(run: impl FnOnce(&mut AppHost<Pages>)) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let paths = platform::build_binary_dir_app_paths(&root).unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "app-host-browser-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host-browser-test"),
            "AppHost browser test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let mut host = host(watchdog, &paths);
    host.view.state.enter_screen(ShellScreen::Browser);
    run(&mut host);
    host.shutdown().unwrap();
    drop(host);
    drop(process);
    runtime.shutdown().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn script_service_follows_the_document_when_editor_switches_workspaces() {
    with_browser_host(|host| {
        host.view.state.window_owner = WindowOwner::View(WindowApplication::Editor);
        host.view.state.enter_screen(ShellScreen::Editor);
        host.view.scripts = None;
        host.window.services.acknowledge_updates();
        host.window.next_service_sync = Instant::now() + Duration::from_secs(60);
        host.poll(Instant::now()).unwrap();
        assert!(host.view.scripts.is_none());

        host.view.state.pages.editor.set_script_workspace(true);
        host.poll(Instant::now()).unwrap();
        assert!(host.view.scripts.is_some());
    });
}

#[test]
fn background_queries_have_a_worker_without_enabling_settings_updates_in_other_windows() {
    use platform::management::ManagementKind;
    with_browser_host(|host| {
        let startup =
            ShellStartupState::clean(host.view.platform.kind(), host.view.platform.capabilities());
        for application in [
            WindowApplication::Explorer,
            WindowApplication::Logs,
            WindowApplication::Editor,
            WindowApplication::Management(ManagementKind::FilePermissions),
            WindowApplication::Management(ManagementKind::Tasks),
            WindowApplication::Settings,
        ] {
            let runtime = AppHost::<Pages>::background_tasks(
                application,
                host.view.watchdog.clone(),
                &startup,
                &host.view.platform,
            );
            assert!(runtime.shared.task_group.is_some(), "{application:?}");
            assert_eq!(
                runtime.shared.platform.is_some(),
                application == WindowApplication::Settings
            );
        }
    });
}

#[cfg(target_os = "linux")]
#[test]
fn opening_permissions_from_explorer_loads_the_file_and_offers_an_authorized_edit() {
    use platform::management::{ManagementKind, ManagementQuery, file_permissions};
    with_browser_host(|host| {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().canonicalize().unwrap();
        let mut query = ManagementQuery::new(ManagementKind::FilePermissions);
        query.options.insert(
            "paths".into(),
            file_permissions::encode_paths(&[path.clone()]),
        );
        host.view.state.platform_kind = PlatformKind::Linux;
        host.view.state.window_owner = WindowOwner::View(WindowApplication::Explorer);
        host.view.state.open_management_query(query);
        let Some(WindowRequest::Open { launch, .. }) = host.view.state.window_launches.pop_front()
        else {
            panic!("file properties must open a management window");
        };
        let application = launch.application();
        assert_eq!(
            application,
            WindowApplication::Management(ManagementKind::FilePermissions)
        );
        let startup =
            ShellStartupState::clean(host.view.platform.kind(), host.view.platform.capabilities());
        host.view.state.window_owner = WindowOwner::View(application);
        host.view.state.settings_task_runtime = AppHost::<Pages>::background_tasks(
            application,
            host.view.watchdog.clone(),
            &startup,
            &host.view.platform,
        );
        launch.activate(&mut host.view.state, host.view.platform.as_ref());
        assert_eq!(host.view.state.active_screen(), ShellScreen::Management);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            host.view.state.poll_management();
            let model = host.view.state.to_management_view_model();
            if !model.rows.is_empty() {
                assert_eq!(model.rows[0][0], format!("{path:?}"));
                break;
            }
            assert!(Instant::now() < deadline, "file permissions did not load");
            std::thread::sleep(HOST_TICK);
        }
        assert!(
            host.view
                .state
                .all_management_actions()
                .iter()
                .any(|(action, _)| { action.id == "change_permissions" && action.privileged })
        );
    });
}

#[test]
fn app_host_draws_grid_images_only_when_supported_and_selected() {
    with_browser_host(|host| {
        host.view.state.window_owner = WindowOwner::View(WindowApplication::Home);
        host.view.state.reset_navigation(ShellScreen::Home);
        host.view.state.ascii_assets = ui::RuntimeAsciiAssets::load_default().unwrap();
        host.view.state.terminal_capabilities.color = ui::ColorCapability::TrueColor;
        host.view.state.set_terminal_image_support(true);
        host.enable_workspace_images(WindowApplication::Home, 8, 16);
        for (mode, supported, expected) in [
            (storage::IconDisplayMode::Image, true, true),
            (storage::IconDisplayMode::Ascii, true, false),
            (storage::IconDisplayMode::Image, false, false),
            (storage::IconDisplayMode::Image, true, true),
        ] {
            host.view.state.set_terminal_image_support(supported);
            let appearance = storage::AppearanceConfig {
                icon_display_mode: mode,
                ..Default::default()
            };
            host.view.state.app.dispatch_at(
                crate::host_state::SessionCommand::SetActiveAppearance(Some(appearance)),
                Instant::now(),
            );
            host.redraw.request_input_redraw();
            let frame = host
                .frame(Instant::now() + Duration::from_secs(1))
                .unwrap()
                .unwrap();
            assert_eq!(!frame.images.is_empty(), expected, "{mode:?} {supported}");
            for image in frame.images {
                assert_eq!(image.cell_size, [8, 16]);
                assert!(!image.rgba.is_empty() && !image.visible.is_empty());
            }
        }
    });
}

#[test]
fn setup_can_veto_window_close_and_then_finish_after_its_save() {
    use tundra_sdk::wizard::{Effect, Environment, Event};
    with_browser_host(|host| {
        host.view.state.window_owner = WindowOwner::View(WindowApplication::Setup);
        host.view.state.reset_navigation(ShellScreen::FirstRunSetup);
        while host
            .view
            .state
            .notification_dismiss_active_modal_without_response()
        {}
        host.view
            .state
            .pages
            .setup
            .update(Event::Load(Environment::default()));
        host.receive(ShellToApp::RequestClose).unwrap();
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Cancelled);

        host.poll_close();
        assert_eq!(
            host.window.output.pop_back(),
            Some(AppToShell::CloseCancelled)
        );
        assert_eq!(host.window.close_status, WindowClose::Idle);
        let save = host
            .view
            .state
            .pages
            .setup
            .update(Event::Invoke("SetupDefaults"));
        let [Effect::Save { request, .. }] = save.as_slice() else {
            panic!("expected setup save");
        };
        host.receive(ShellToApp::RequestClose).unwrap();
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Checking);
        host.view
            .state
            .pages
            .setup
            .update(Event::Saved(*request, Ok(())));
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Confirmed);
    });
}

#[test]
fn close_waits_for_background_dashboard_and_clock_writes_without_starting_other_apps() {
    use tundra_sdk::App;
    use tundra_sdk::clock::{Event, Kind, Mutation};
    use tundra_sdk::dashboard::{Effect as DashboardEffect, Event as DashboardEvent, Metric};
    with_browser_host(|host| {
        host.view.state.reset_navigation(ShellScreen::SystemStatus);
        while host
            .view
            .state
            .notification_dismiss_active_modal_without_response()
        {}
        host.view.state.dashboard_update(DashboardEvent::Edit {
            revision: Some(1),
            dashboard: Default::default(),
        });
        host.view
            .state
            .dashboard_update(DashboardEvent::Exclude(Metric::Cpu));
        let Some(DashboardEffect::Save { request, .. }) =
            host.view.state.dashboard_update(DashboardEvent::Save)
        else {
            panic!("expected dashboard save");
        };
        host.view.state.enter_new_page(ShellScreen::Clock);
        let mut clock = crate::components::clock::create();
        clock.update(Event::Snapshot {
            entries: Vec::new(),
            writable: true,
        });
        clock.update(Event::Submit(Mutation::Create(Kind::Alarm, [0; 3])));
        host.view.state.pages.clock.clock_app = Some(clock);
        host.view.state.enter_new_page(ShellScreen::Logs);
        host.receive(ShellToApp::RequestClose).unwrap();
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Checking);
        host.view
            .state
            .dashboard_update(DashboardEvent::Saved(request, Ok(Some(2))));
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Checking);
        host.view
            .state
            .pages
            .clock
            .clock_app
            .as_mut()
            .unwrap()
            .update(Event::Saved(1, Ok(Some(42))));
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Confirmed);
        assert!(host.view.state.pages.logs.logs_app.get().is_none());
    });
}

#[test]
fn browser_keeps_native_frames_above_the_open_keyboard() {
    with_browser_host(|host| {
        host.view.state.window_owner =
            WindowOwner::View(crate::session::window_launch::WindowApplication::Browser);
        host.view.compositor.capture_workspace_images = true;
        let view = &mut host.view.state.pages.browser.view;
        view.panel_to(ui::browser::Panel::Web, ui::browser::Control::Address);
        view.engine.running = true;
        view.image_support = true;
        view.graphical_icons = true;
        view.page = Arc::new(browser_runtime::Page {
            tab: 1,
            document: 2,
            url: "https://example.org/".into(),
            ..Default::default()
        });
        view.frame = Some(browser_runtime::Frame {
            id: 100,
            tab: 1,
            width: 320,
            height: 180,
            rgba: vec![255; 320 * 180 * 4].into(),
            jpeg: None,
        });
        host.view.state.toggle_input_keyboard();
        host.view
            .state
            .advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
        let keyboard = host.view.state.input_keyboard_layout().keyboard;
        assert!(host.view.state.input_keyboard_open() && !keyboard.is_empty());
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert!(!frame.modal);
        let image = frame
            .images
            .iter()
            .find(|image| image.image_id == 100)
            .unwrap();
        assert!(image.area.y + image.area.height + 1 <= keyboard.y);
    });
}

#[test]
fn cancel_pointer_clears_a_host_hover_without_losing_focus() {
    with_browser_host(|host| {
        host.view.state.pages.browser.view.pressed = Some(ui::browser::Control::Canvas);
        let moved = InputEvent::mouse_moved((2, 3));
        host.view.state.update_button_input_mode(&moved);
        assert_eq!(host.view.state.interaction.hover_position(), Some((2, 3)));
        host.redraw.did_draw(Instant::now());

        host.receive(ShellToApp::CancelPointer {
            layout: host.layout,
        })
        .unwrap();
        assert_eq!(host.view.state.interaction.hover_position(), None);
        assert_eq!(host.view.state.pages.browser.view.pressed, None);
        assert!(matches!(
            host.view.state.pages.browser.commands.pop_front(),
            Some(browser_runtime::Command::CancelPointer)
        ));
        assert!(host.focused && host.redraw.is_due(Instant::now()));
        host.view.state.update_button_input_mode(&moved);
        assert_eq!(host.view.state.interaction.hover_position(), Some((2, 3)));
    });
}

#[test]
fn app_host_forwards_transient_feedback_without_painting_it_in_the_window() {
    with_browser_host(|host| {
        host.view.state.window_owner =
            WindowOwner::View(WindowLaunch::BrowserSettings.application());
        WindowLaunch::BrowserSettings.activate(&mut host.view.state, host.view.platform.as_ref());
        host.view.state.notify_toast("Changed search engine");
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert_eq!(frame.status, "Changed search engine");
        assert!(frame.status_report.is_none());
        let content: String = frame
            .cells
            .iter()
            .map(|cell| cell.symbol.as_str())
            .collect();
        assert!(!content.contains(&frame.status));
    });
}

#[test]
fn settings_shows_browser_errors_but_only_reports_its_own_offline_failures() {
    with_browser_host(|host| {
        host.view.state.window_owner =
            WindowOwner::View(WindowLaunch::BrowserSettings.application());
        WindowLaunch::BrowserSettings.activate(&mut host.view.state, host.view.platform.as_ref());
        for reported in [true, false] {
            let status = BrowserSettings {
                error: Some("Cannot save preferences".into()),
                error_reported: reported,
                ..Default::default()
            };
            host.receive(ShellToApp::BrowserStatus(Some(status.clone())))
                .unwrap();
            assert!(
                host.view
                    .state
                    .to_shell_chrome_view_model()
                    .status
                    .full_message()
                    .contains("Cannot save preferences")
            );
            assert_eq!(
                host.view.state.app.take_notification_reports().len(),
                usize::from(!reported)
            );
        }
    });
}

#[test]
fn browser_restore_toggle_sends_one_action_on_release() {
    with_browser_host(|host| {
        host.view.state.window_owner =
            WindowOwner::View(WindowLaunch::BrowserSettings.application());
        WindowLaunch::BrowserSettings.activate(&mut host.view.state, host.view.platform.as_ref());
        host.frame(Instant::now()).unwrap().unwrap();
        let area = host
            .view
            .state
            .button_regions
            .iter()
            .find(|b| b.id.as_str() == "settings.field.browser(restoretabs)")
            .unwrap()
            .area;
        let point = (area.x, area.y);
        host.view
            .state
            .apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert!(host.view.state.window_launches.is_empty());
        host.view
            .state
            .apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(matches!(
            host.view.state.window_launches.pop_front(),
            Some(WindowRequest::BrowserAction(
                tundra_sdk::web::Request::SetRestoreTabs(true)
            ))
        ));
        assert!(host.view.state.window_launches.is_empty());
    });
}

#[test]
fn browser_settings_launch_selects_the_provider_and_tracks_engine_progress() {
    use tundra_sdk::{settings::BrowserField, web::Request};
    with_browser_host(|host| {
        let _language = i18n::enter_snapshot(host.view.state.language_snapshot());
        host.view.state.window_owner =
            WindowOwner::View(WindowLaunch::BrowserSettings.application());
        WindowLaunch::BrowserSettings.activate(&mut host.view.state, host.view.platform.as_ref());
        let model = host.view.state.to_settings_view_model().unwrap();
        assert_eq!(model.selected_category, ui::SettingsCategory::Applications);
        assert_eq!(model.selected_application, ui::SettingsApplication::Browser);
        assert_eq!(
            model.selected_field,
            ui::SettingsField::Browser(BrowserField::SearchEngine)
        );
        let mut status = BrowserSettings::default();
        status.provider = tundra_sdk::web::Provider::Bing;
        status.engine.installed = Some("1.2.3".into());
        status.engine.running = true;
        status.engine.can_rollback = true;
        host.receive(ShellToApp::BrowserStatus(Some(status.clone())))
            .unwrap();
        let model = host.view.state.to_settings_view_model().unwrap();
        assert_eq!(model.cards[0].items[0].value, "Bing");
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert_eq!(frame.status, i18n::tr!("app-settings-browser-search-help"));
        assert!(frame.status_report.is_none());
        let engine = &model.cards[1];
        assert!(engine.title.contains("1.2.3"));
        assert_eq!(engine.items.len(), 4);
        let mut terminal = Terminal::new(TestBackend::new(106, 16)).unwrap();
        let context =
            ui::RenderContext::from_theme(&host.view.theme, Default::default(), Default::default());
        let capture = ui::automation::FrameCapture::begin(Rect::new(0, 0, 106, 16), "settings");
        terminal
            .draw(|frame| {
                let layout = ui::settings_layout(frame.area(), &model);
                ui::render_settings_content(frame, &layout, &model, &context);
            })
            .unwrap();
        let snapshot = capture.finish(terminal.backend().buffer());
        let text = snapshot.lines.join("\n");
        assert!(!text.contains(&i18n::tr!("app-settings-browser-search-help")));
        for label in [
            "Bing",
            &i18n::tr!("app-settings-browser-restore-tabs"),
            "1.2.3",
            &i18n::tr!("app-settings-browser-check"),
            &i18n::tr!("app-settings-browser-delete-data"),
        ] {
            assert!(text.contains(label), "{text}");
        }
        host.view
            .state
            .apply_input(InputEvent::key(InputKey::Enter));
        let picker = host
            .view
            .state
            .to_settings_view_model()
            .unwrap()
            .picker
            .unwrap();
        assert_eq!(picker.selected_index, 1);
        host.view.state.apply_input(InputEvent::key(InputKey::Up));
        host.view
            .state
            .apply_input(InputEvent::key(InputKey::Enter));
        assert!(matches!(
            host.view.state.window_launches.pop_back(),
            Some(WindowRequest::BrowserAction(Request::SetSearchEngine(
                tundra_sdk::web::Provider::Google
            )))
        ));
        host.view.state.apply_input(InputEvent::key(InputKey::Down));
        host.view
            .state
            .apply_input(InputEvent::key(InputKey::Char(' ')));
        assert!(matches!(
            host.view.state.window_launches.pop_back(),
            Some(WindowRequest::BrowserAction(Request::SetRestoreTabs(true)))
        ));
        status.restore_tabs = true;
        host.receive(ShellToApp::BrowserStatus(Some(status.clone())))
            .unwrap();
        let model = host.view.state.to_settings_view_model().unwrap();
        assert_eq!(
            model.selected_field,
            ui::SettingsField::Browser(BrowserField::RestoreTabs)
        );
        assert_eq!(model.cards[0].items[1].checked, Some(true));
        host.view.state.apply_input(InputEvent::key(InputKey::Down));
        status.engine.busy = true;
        status.engine.progress = Some(Default::default());
        host.receive(ShellToApp::BrowserStatus(Some(status.clone())))
            .unwrap();
        let model = host.view.state.to_settings_view_model().unwrap();
        assert_eq!(model.cards[1].items.len(), 1);
        assert_eq!(
            model.selected_field,
            ui::SettingsField::Browser(BrowserField::CancelJob)
        );
        host.view
            .state
            .apply_input(InputEvent::key(InputKey::Enter));
        assert!(matches!(
            host.view.state.window_launches.pop_back(),
            Some(WindowRequest::BrowserAction(Request::CancelJob))
        ));
    });
}

#[test]
fn browser_close_preserves_all_settings_received_before_the_close_request() {
    use tundra_sdk::web::{Provider, Request};

    with_browser_host(|host| {
        let now = Instant::now();
        host.view.state.window_owner = WindowOwner::View(WindowApplication::Browser);
        host.view.state.reset_navigation(ShellScreen::Browser);
        host.view.theme_reloader = UserThemeReloader::new(None, now);
        host.window.services.acknowledge_updates();
        host.window.next_service_sync = now + Duration::from_secs(60);
        while host
            .view
            .state
            .notification_dismiss_active_modal_without_response()
        {}
        for action in [
            Request::SetRestoreTabs(true),
            Request::SetSearchEngine(Provider::Bing),
        ] {
            host.receive(ShellToApp::BrowserAction(action)).unwrap();
        }
        host.receive(ShellToApp::RequestClose).unwrap();
        while host.window.close_status == WindowClose::Checking {
            assert!(
                now.elapsed() < Duration::from_secs(3),
                "browser did not close"
            );
            host.poll(Instant::now()).unwrap();
            std::thread::sleep(HOST_TICK);
        }
        assert_eq!(host.window.close_status, WindowClose::Confirmed);
        host.view.browser.take().unwrap().stop();
        let storage = host.view.state.storage_manager.as_ref().unwrap();
        let saved = storage.load_browser_data("alice").unwrap();
        assert!(saved.restore_tabs);
        assert_eq!(saved.search_engine, Provider::Bing);
    });
}

#[test]
fn cancelling_browser_close_preserves_the_upload_picker_and_its_selection() {
    use browser_runtime::{Command, Download, DownloadState, Upload};
    use ui::browser::{Control, Panel, Transfer};

    let root = tempfile::tempdir().unwrap();
    let folder = root.path().canonicalize().unwrap();
    let selected = folder.join("upload.txt");
    std::fs::write(&selected, "data").unwrap();
    with_browser_host(|host| {
        let now = Instant::now();
        host.window.services.acknowledge_updates();
        host.window.next_service_sync = now + Duration::from_secs(60);
        host.view.theme_reloader = UserThemeReloader::new(None, now);
        let state = &mut host.view.state;
        state.window_owner = WindowOwner::View(WindowApplication::Browser);
        state.reset_navigation(ShellScreen::Home);
        state.open_browser(None);
        while state.notification_dismiss_active_modal_without_response() {}
        let platform = state.picker_fixture(&folder);
        let view = &mut state.pages.browser.view;
        view.transfers.push(Transfer {
            info: Download {
                id: "active".into(),
                name: "active.bin".into(),
                url: "https://example.org/active".into(),
                received: 1,
                total: Some(1024),
                state: DownloadState::InProgress,
            },
            target: Some(folder.join("active.bin")),
            saved: None,
            speed: 0,
            saving: false,
            failure: None,
        });
        view.upload = Some(Upload {
            id: 42,
            origin: "https://example.org".into(),
            multiple: false,
            accept: ".txt".into(),
        });
        view.panel_to(Panel::Upload, Control::Apply);
        state.handle_browser_input_at(InputEvent::key(InputKey::Enter), now, &platform);
        let picker = state.pages.browser.picker.clone().unwrap();
        assert!(state.select_explorer_path(&selected));

        host.receive(ShellToApp::RequestClose).unwrap();
        host.poll(Instant::now()).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Checking);
        assert!(host.view.state.notification_has_active_modal());
        host.receive(ShellToApp::Input {
            serial: 1,
            layout: host.layout,
            event: serde_json::to_value(InputEvent::key(InputKey::Escape)).unwrap(),
        })
        .unwrap();
        host.poll(Instant::now()).unwrap();
        assert_eq!(host.window.close_status, WindowClose::Idle);
        assert!(host.window.output.contains(&AppToShell::CloseCancelled));
        let state = &mut host.view.state;
        assert_eq!(state.active_page_id(), picker.0);
        assert_eq!(state.pages.browser.picker, Some(picker));
        assert!(state.pages.browser.commands.is_empty());
        state.confirm_picker();
        assert_eq!(state.active_screen(), ShellScreen::Browser);
        assert_eq!(
            state.pages.browser.commands,
            [Command::Upload {
                id: 42,
                paths: vec![selected],
            }]
        );
    });
}

#[test]
fn closing_an_installing_browser_requires_confirmation_but_a_version_check_does_not() {
    with_browser_host(|host| {
        while host
            .view
            .state
            .notification_dismiss_active_modal_without_response()
        {}
        host.view.state.pages.browser.job = Some(tundra_sdk::web::Job::Check);
        assert!(!host.has_running_operations());
        host.view.state.pages.browser.job = Some(tundra_sdk::web::Job::Install);
        host.receive(ShellToApp::BrowserAction(
            tundra_sdk::web::Request::SetRestoreTabs(true),
        ))
        .unwrap();
        host.receive(ShellToApp::RequestClose).unwrap();
        host.check_close();
        assert_eq!(host.view.state.window_close, WindowClose::Checking);
        assert!(host.view.state.notification_has_active_modal());
        host.view
            .state
            .apply_input(InputEvent::key(InputKey::Escape));
        assert_eq!(host.view.state.window_close, WindowClose::Cancelled);
        assert_eq!(
            host.view.state.pages.browser.job,
            Some(tundra_sdk::web::Job::Install)
        );
        assert_eq!(host.view.state.pages.browser.settings_actions.len(), 1);
    });
}

#[test]
fn scrolling_explorer_clears_wide_characters_from_shorter_type_labels() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let paths = platform::AppPaths::from_parts(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
    .unwrap();
    let (_runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "app-host-explorer-scroll-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host-explorer-scroll-test"),
            "AppHost Explorer scroll test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let files = root.join("files");
    std::fs::create_dir_all(files.join("a-folder")).unwrap();
    std::fs::create_dir(files.join("b-folder")).unwrap();
    for name in ["01.xlsx", "02.pdf"] {
        std::fs::write(files.join(name), []).unwrap();
    }
    for index in 0..40 {
        std::fs::write(files.join(format!("tail-{index:02}.txt")), []).unwrap();
    }

    let mut host = host(watchdog, &paths);
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    host.view.state.language = Arc::new(
        i18n::LanguageSnapshot::load(assets, "zh-CN", 1)
            .unwrap()
            .snapshot,
    );
    let _language = i18n::enter_snapshot(host.view.state.language.clone());
    host.view.state.window_owner = WindowOwner::View(window_launch::WindowApplication::Explorer);
    host.view.state.reset_navigation(ShellScreen::Home);
    let storage = host.view.state.storage_manager.clone().unwrap();
    host.view.state.open_explorer_at(
        host.view.platform.as_ref(),
        &storage,
        files,
        ExplorerPurpose::Browse,
    );

    for (offset, expected) in [(3, "PDF 文件"), (2, "XLSX 文件"), (1, "文件夹")] {
        host.view
            .state
            .pages
            .explorer
            .interaction
            .scroll_files(offset);
        host.redraw.request_input_redraw();
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        let bounds = Rect::new(0, 0, host.size.width, host.size.height + 2);
        let ui::ShellLayout::Full { main, .. } = host.view.state.shell_layout_for(bounds) else {
            panic!("expected full shell layout");
        };
        let layout = ui::explorer_layout(main, &host.view.state.to_explorer_view_model());
        let column = layout
            .columns
            .iter()
            .find(|column| column.column == ui::ExplorerSortColumn::Type)
            .unwrap()
            .area;
        let start = usize::from(layout.rows[0].area.y - 1) * usize::from(frame.size.width)
            + usize::from(column.x);
        let label: String = frame.cells[start..start + usize::from(column.width)]
            .iter()
            .filter(|cell| !cell.skip)
            .map(|cell| cell.symbol.as_str())
            .collect();
        assert_eq!(label.split('|').next().unwrap().trim_end(), expected);
    }
}

#[test]
fn app_host_keeps_the_editor_visible_after_an_image_open_fails() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let paths = platform::AppPaths::from_parts(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
    .unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "app-host-editor-load-error-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host-editor-load-error-test"),
            "AppHost editor load error test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let broken = root.join("broken.png");
    let document = root.join("retry.txt");
    std::fs::write(&broken, b"invalid image").unwrap();
    std::fs::write(&document, "a readable document").unwrap();

    let mut host = host(watchdog.clone(), &paths);
    host.view.state.window_owner =
        WindowOwner::View(crate::session::window_launch::WindowApplication::Editor);
    host.view.state.reset_navigation(ShellScreen::Home);
    host.view.state.editor_task_runtime = ShellEditorTaskRuntime::new_managed(watchdog);
    host.view.compositor.capture_enabled = true;
    host.window.services.acknowledge_updates();
    host.view.theme_reloader = UserThemeReloader::new(None, Instant::now());
    host.window.next_service_sync = Instant::now() + Duration::from_secs(60);
    while host
        .view
        .state
        .notification_dismiss_active_modal_without_response()
    {}

    let start_load = |host: &mut AppHost<Pages>, path: &Path| {
        WindowLaunch::EditorPath(path.as_os_str().to_owned())
            .activate(&mut host.view.state, host.view.platform.as_ref());
        assert!(host.view.state.pages.editor.editor_load_state.is_some());
    };
    let wait_for_load = |host: &mut AppHost<Pages>| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while host.view.state.pages.editor.editor_load_state.is_some() {
            host.poll(Instant::now()).unwrap();
            assert!(Instant::now() < deadline, "editor load did not finish");
            std::thread::sleep(HOST_TICK);
        }
    };

    start_load(&mut host, &broken);
    let editor = host.view.state.content_page_id();
    wait_for_load(&mut host);
    assert_eq!(host.view.state.content_screen(), ShellScreen::Editor);
    assert_eq!(host.view.state.content_page_id(), editor);
    assert_eq!(host.view.state.window_close, WindowClose::Idle);
    assert_eq!(host.window.close_status, WindowClose::Idle);
    let reason = host
        .view
        .state
        .to_shell_chrome_view_model()
        .status
        .error
        .unwrap();
    assert!(
        reason.find("Could not preview this image").unwrap() < reason.find("broken.png").unwrap()
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let now = Instant::now();
        host.poll(now).unwrap();
        if let Some(frame) = host.frame(now).unwrap() {
            assert_eq!(
                frame.status_report,
                host.view.state.app.notification_center().active_report_id()
            );
            assert!(frame.status_report.is_some());
            assert!(!frame.status.contains(&reason));
            assert!(!frame.status.starts_with("Loading "));
            break;
        }
        assert!(now < deadline, "AppHost did not emit the error frame");
        std::thread::sleep(HOST_TICK);
    }

    start_load(&mut host, &document);
    wait_for_load(&mut host);
    assert_eq!(
        host.view.state.to_editor_view_model().file_name,
        "retry.txt"
    );
    assert!(
        host.view
            .state
            .to_shell_chrome_view_model()
            .status
            .error
            .is_none()
    );
    start_load(&mut host, &broken);
    wait_for_load(&mut host);
    assert_eq!(host.view.state.content_page_id(), editor);
    assert_eq!(
        host.view.state.to_editor_view_model().file_name,
        "retry.txt"
    );

    host.view.state.reset_navigation(ShellScreen::Home);
    start_load(&mut host, &broken);
    host.receive(ShellToApp::Input {
        serial: 1,
        layout: host.layout,
        event: serde_json::to_value(InputEvent::key(InputKey::Escape)).unwrap(),
    })
    .unwrap();
    host.poll(Instant::now()).unwrap();
    assert_eq!(host.view.state.content_screen(), ShellScreen::Home);
    assert_eq!(host.view.state.window_close, WindowClose::Confirmed);

    host.shutdown().unwrap();
    drop(host);
    drop(process);
    runtime.shutdown().unwrap();
}

#[test]
fn app_host_polls_pdf_on_open_and_resize_and_uses_warm_pages_on_the_first_input_frame() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let paths = platform::AppPaths::from_parts(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
    .unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.join("reports"),
        root.join("fallback"),
        root.join("watchdog"),
        "app-host-pdf-render-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host-pdf-render-test"),
            "AppHost PDF render test",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let path = root.join("sample.PDF");
    std::fs::write(
        &path,
        include_bytes!("../../../../document-engine/tests/fixtures/pdf/preview.pdf"),
    )
    .unwrap();
    let mut host = host(watchdog.clone(), &paths);
    host.view.state.window_owner =
        WindowOwner::View(crate::session::window_launch::WindowApplication::Editor);
    host.view.state.editor_task_runtime = ShellEditorTaskRuntime::new_managed(watchdog);
    host.view.compositor.capture_enabled = true;
    host.view.compositor.capture_workspace_images = true;
    host.window.services.acknowledge_updates();
    host.view.theme_reloader = UserThemeReloader::new(None, Instant::now());
    host.window.next_service_sync = Instant::now() + Duration::from_secs(60);
    while host
        .view
        .state
        .notification_dismiss_active_modal_without_response()
    {}
    WindowLaunch::EditorPath(path.into())
        .activate(&mut host.view.state, host.view.platform.as_ref());
    assert!(host.view.state.pages.editor.editor_load_state.is_some());

    let wait_for_image = |host: &mut AppHost<Pages>, after: u64, input: Option<u64>| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let now = Instant::now();
            host.poll(now).unwrap();
            if let Some(frame) = host.frame(now).unwrap()
                && input.is_none_or(|serial| frame.processed_input_serial >= serial)
            {
                assert!(
                    !frame.modal,
                    "Unexpected test overlay: {:?}",
                    host.view.state.to_notification_view_model()
                );
                if let Some(image) = frame
                    .images
                    .into_iter()
                    .find(|image| image.image_id > after)
                {
                    return image;
                }
                assert!(
                    input.is_none(),
                    "warm PDF page was missing from the first input frame"
                );
            }
            assert!(
                now < deadline,
                "AppHost did not publish the requested PDF page after image {after}"
            );
            std::thread::sleep(HOST_TICK);
        }
    };

    let first = wait_for_image(&mut host, 0, None);
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.view.state.editor_pdf_has_background_work() {
        host.poll(Instant::now()).unwrap();
        assert!(
            Instant::now() < deadline,
            "AppHost did not settle PDF prefetch"
        );
        std::thread::sleep(HOST_TICK);
    }
    let press = |host: &mut AppHost<Pages>, serial, key| {
        host.receive(ShellToApp::Input {
            serial,
            layout: host.layout,
            event: serde_json::to_value(InputEvent::key(key)).unwrap(),
        })
        .unwrap();
    };
    press(&mut host, 1, InputKey::PageDown);
    let scan = wait_for_image(&mut host, first.image_id, Some(1));
    assert!(
        scan.rgba
            .chunks_exact(4)
            .any(|pixel| pixel == [162, 40, 20, 255])
    );
    press(&mut host, 2, InputKey::PageUp);
    let again = wait_for_image(&mut host, 0, Some(2));
    assert_eq!(again.image_id, first.image_id);
    assert!(Arc::ptr_eq(&again.rgba, &first.rgba));
    press(&mut host, 3, InputKey::PageDown);
    host.receive(ShellToApp::Viewport {
        layout: LayoutGeneration(2),
        size: Some(MIN_CONTENT_SIZE),
        visible: true,
        focused: true,
    })
    .unwrap();
    let resized = wait_for_image(&mut host, scan.image_id, None);
    assert!(resized.width < scan.width && resized.height < scan.height);
    assert_eq!(host.view.state.to_editor_view_model().pdf.unwrap().page, 1);

    host.shutdown().unwrap();
    drop(host);
    drop(process);
    runtime.shutdown().unwrap();
}

#[test]
fn an_explicit_debug_request_is_forwarded_before_close_without_panicking_the_host() {
    let directory = TestDirectory(std::env::temp_dir().join(format!(
        "tundra-app-debug-{}-{}",
        std::process::id(),
        PageInstanceId::new().get()
    )));
    std::fs::create_dir_all(&directory.0).unwrap();
    let paths = platform::AppPaths::from_parts(
        directory.0.join("config"),
        directory.0.join("data"),
        directory.0.join("cache"),
        directory.0.join("logs"),
        directory.0.join("temp"),
    )
    .unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        directory.0.join("reports"),
        directory.0.join("fallback"),
        directory.0.join("watchdog"),
        "app-debug-route-test",
        "test",
    ))
    .unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("app-host"),
            "AppHost",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let mut host = host(watchdog, &paths);
    host.command_line_event(CommandLineHostEvent::PanicRequested);
    assert_eq!(host.window.close_status, WindowClose::Idle);
    assert_eq!(host.view.state.window_close, WindowClose::Idle);
    host.receive(ShellToApp::RequestClose).unwrap();
    host.receive(ShellToApp::RequestClose).unwrap();
    assert_eq!(
        host.window.output.pop_front(),
        Some(AppToShell::ShellAction(HostAction::DebugPanicRequested))
    );
    assert_eq!(
        host.window.output.pop_front(),
        Some(AppToShell::CloseDeferred)
    );
    assert!(host.window.output.is_empty());
    host.shutdown().unwrap();
    drop(host);
    drop(process);
    runtime.shutdown().unwrap();
}

#[test]
fn shutdown_preserves_latest_dirty_text_and_confirmed_discard_removes_it() {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    for discard in [false, true] {
        let directory = TestDirectory(temp.join(format!(
            "tundra-app-host-shutdown-{}-{}",
            std::process::id(),
            PageInstanceId::new().get()
        )));
        std::fs::create_dir_all(&directory.0).unwrap();
        let paths = platform::AppPaths::from_parts(
            directory.0.join("config"),
            directory.0.join("data"),
            directory.0.join("cache"),
            directory.0.join("logs"),
            directory.0.join("temp"),
        )
        .unwrap();
        let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
            directory.0.join("reports"),
            directory.0.join("fallback"),
            directory.0.join("watchdog-data"),
            "app-host-shutdown-test",
            env!("CARGO_PKG_VERSION"),
        ))
        .unwrap();
        let watchdog = process
            .register_app(AppDescriptor::new(
                AppId::from_static("app-host-shutdown-test"),
                "AppHost shutdown test",
                env!("CARGO_PKG_VERSION"),
                AppCriticality::Optional,
            ))
            .unwrap();
        let mut host = host(watchdog, &paths);
        host.view.state.apply_editor_command(
            document_engine::EditorCommand::InsertText("earlier draft".into()),
            host.view.platform.as_ref(),
        );
        assert!(
            host.view
                .state
                .persist_all_editor_recovery_now(Instant::now())
        );
        let recovery = host
            .view
            .state
            .pages
            .editor
            .editor_recovery_lease
            .as_ref()
            .unwrap()
            .path()
            .to_owned();
        host.view.state.apply_editor_command(
            document_engine::EditorCommand::InsertText(" plus latest GUI edits".into()),
            host.view.platform.as_ref(),
        );
        if discard {
            let page = host.view.state.active_page_id();
            let revision = host.view.state.app.editor_state().unwrap().revision();
            host.view
                .state
                .approved_editor_closes
                .insert(page, (Some(revision), true));
            host.view.state.window_close = WindowClose::Confirmed;
            host.window.close_status = WindowClose::Confirmed;
        }

        host.shutdown().unwrap();

        if discard {
            assert!(
                !recovery.exists(),
                "Explicit discard must not leave a draft"
            );
        } else {
            let record: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&recovery).unwrap()).unwrap();
            assert_eq!(
                record["payload"]["text"],
                "earlier draft plus latest GUI edits"
            );
            assert!(host.view.state.app.editor_state().unwrap().is_dirty());
        }
        drop(host);
        drop(process);
        runtime.shutdown().unwrap();
        assert_eq!(recovery.exists(), !discard);
    }
}

#[test]
fn a_visible_unfocused_pane_only_accepts_current_wheel_input_and_cancels_armed_controls() {
    with_browser_host(|host| {
        host.view.state.pages.browser.view.pressed = Some(ui::browser::Control::Canvas);
        host.receive(ShellToApp::Viewport {
            layout: LayoutGeneration(2),
            size: Some(host.size),
            visible: true,
            focused: false,
        })
        .unwrap();
        assert!(host.view.state.pages.browser.view.pressed.is_none());
        for layout in [1, 2] {
            host.receive(ShellToApp::Input {
                serial: layout,
                layout: LayoutGeneration(layout),
                event: serde_json::to_value(InputEvent::key(InputKey::F(1))).unwrap(),
            })
            .unwrap();
        }
        assert_eq!(host.window.input_fences.processed, 0);
        assert!(!host.view.state.help_open);

        let view = &mut host.view.state.pages.browser.view;
        view.panel = ui::browser::Panel::Bookmarks;
        Arc::make_mut(&mut view.data).bookmarks = (0..80)
            .map(|index| tundra_sdk::web::Bookmark {
                title: index.to_string(),
                url: format!("https://example.org/{index}"),
            })
            .collect();
        let wheel = |layout, serial| ShellToApp::Input {
            serial,
            layout: LayoutGeneration(layout),
            event: serde_json::to_value(InputEvent::mouse_scroll(ScrollDirection::Down, (24, 10)))
                .unwrap(),
        };
        host.receive(wheel(1, 3)).unwrap();
        assert_eq!(host.view.state.pages.browser.view.offset(), 0);
        host.receive(wheel(2, 4)).unwrap();
        host.receive(wheel(2, 4)).unwrap();
        assert_eq!(host.window.input_fences.processed, 4);
        assert_eq!(host.view.state.pages.browser.view.offset(), 3);
        assert!(!host.focused);

        host.receive(ShellToApp::Viewport {
            layout: LayoutGeneration(3),
            size: Some(host.size),
            visible: false,
            focused: false,
        })
        .unwrap();
        host.receive(wheel(3, 5)).unwrap();
        assert_eq!(host.window.input_fences.processed, 4);
        assert_eq!(host.view.state.pages.browser.view.offset(), 3);
    });
}
