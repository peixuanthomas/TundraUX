use super::*;
use platform::{PlatformKind, mock::MockPlatform};
use ratatui::{Terminal, backend::TestBackend};

struct Fixture {
    _language: i18n::SnapshotGuard,
    state: ShellSession,
    platform: MockPlatform,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "tundra-run-settings-{}-{}",
            std::process::id(),
            PageInstanceId::new().get()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let platform = MockPlatform::new(
            platform::UserDirs::new(
                root.join("Desktop"),
                root.join("Documents"),
                root.join("Downloads"),
                root.join("Pictures"),
                root.join("Videos"),
                root.join("Music"),
                root.join("Roaming"),
            )
            .unwrap(),
            platform::build_windows_app_paths(
                root.join("Roaming"),
                root.join("Local"),
                root.join("Temp"),
            )
            .unwrap(),
        )
        .with_kind(PlatformKind::Windows);
        let storage = StorageManager::open(platform.app_paths().unwrap())
            .unwrap()
            .manager;
        let mut config = storage.load_config().unwrap();
        config.launcher.entries.push(storage::LauncherEntryRecord {
            id: "tui".into(),
            path: root.join("program.exe").to_string_lossy().into_owned(),
            executable_kind: Some(LauncherExecutableKind::NativeBinary),
            ..Default::default()
        });
        storage.save_config(&config).unwrap();
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (120, 40),
            ShellHomeMode::User,
        );
        state.storage_manager = Some(storage);
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
                source: identity::IdentitySource::SystemCurrentProcess,
                session_id: "run-settings".into(),
                user_id: "admin".into(),
                username: "admin".into(),
                role: UserRole::Admin,
                started_at_epoch_ms: 1,
            })),
            Instant::now(),
        );
        while state.notification_dismiss_active_modal_without_response() {}
        state.set_navigation_path(vec![ShellScreen::Home, ShellScreen::Launcher]);
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetLauncherState(Some(LauncherState::from_config(
                &config.launcher,
            ))),
            Instant::now(),
        );
        state.select_launcher_index(state.built_in_launcher_count());
        state.pages.common.focused_component = ShellComponent::Launcher;
        state.refresh_hit_map();
        Self {
            _language: i18n::enter_snapshot(state.language.clone()),
            state,
            platform,
            root,
        }
    }

    fn make_custom(&mut self) {
        let storage = self.state.storage_manager.clone().unwrap();
        let mut config = storage.load_config().unwrap();
        config.launcher.entries[0].custom = Some(storage::LauncherCustomCommand {
            name: "custom tool".into(),
            command: "printf done".into(),
            ..Default::default()
        });
        storage.save_config(&config).unwrap();
        self.state.replace_storage_config(config.clone());
        self.state.app.dispatch_at(
            crate::host_state::SessionCommand::SetLauncherState(Some(LauncherState::from_config(
                &config.launcher,
            ))),
            Instant::now(),
        );
    }

    fn start_shell_launcher(&mut self) {
        self.state.window_owner = crate::session::window_launch::WindowOwner::Shell;
        self.state.reset_navigation(ShellScreen::Home);
        self.state.launcher_task_runtime = Some(ShellLauncherTaskRuntime::new_managed(
            Arc::from(platform::native_platform()),
            default_editor_watchdog().unwrap(),
        ));
    }

    fn input(&mut self, input: InputEvent) {
        self.state.apply_input_with_platform(input, &self.platform);
    }

    fn draw(&mut self) -> ui::LauncherLayout {
        let mut terminal = Terminal::new(TestBackend::new(
            self.state.terminal_size.0,
            self.state.terminal_size.1,
        ))
        .unwrap();
        let theme = ui::TundraTheme::default_dark();
        let buttons = ui::components::ButtonFrame::new(None, None, &theme);
        let mut context =
            ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
        context.buttons = Some(buttons.clone());
        let model = self.state.to_launcher_view_model();
        let ui::ShellLayout::Full { main, .. } = self.state.shell_layout_for(Rect::new(
            0,
            0,
            self.state.terminal_size.0,
            self.state.terminal_size.1,
        )) else {
            panic!("full layout");
        };
        terminal
            .draw(|frame| {
                ui::render_launcher_content(frame, main, &model, &context, None);
                ui::render_launcher_overlay(frame, main, &model, &context);
            })
            .unwrap();
        self.state.button_regions = buttons.regions();
        ui::launcher_layout(main, &model)
    }

    fn click(&mut self, area: Rect, hover: bool) {
        let point = (area.x, area.y);
        if hover {
            self.input(InputEvent::mouse_moved(point));
        }
        self.input(InputEvent::mouse_down(PointerButton::Left, point));
        self.input(InputEvent::mouse_up(PointerButton::Left, point));
    }

    fn main_area(&self) -> Rect {
        let ui::ShellLayout::Full { main, .. } = self.state.shell_layout_for(Rect::new(
            0,
            0,
            self.state.terminal_size.0,
            self.state.terminal_size.1,
        )) else {
            panic!("full layout");
        };
        main
    }

    fn open_context_menu(&mut self) -> ui::LauncherContextMenu {
        let layout = self.draw();
        let selected = self.state.to_launcher_view_model().selected_index.unwrap();
        let area = layout
            .items
            .iter()
            .find(|item| item.index == selected)
            .unwrap()
            .area;
        self.input(InputEvent::mouse_down(
            PointerButton::Right,
            (area.x + 1, area.y),
        ));
        self.input(InputEvent::mouse_up(
            PointerButton::Right,
            (area.x + 1, area.y),
        ));
        self.state
            .pages
            .launcher
            .context_menu
            .as_ref()
            .unwrap()
            .menu
            .clone()
    }

    fn choose_context_action(&mut self, action: ui::LauncherEntryAction, hover: bool) {
        let menu = self.open_context_menu();
        let index = menu.actions().position(|item| item == action).unwrap();
        let (_, rows) = ui::launcher_context_menu_layout(self.main_area(), &menu);
        self.draw();
        self.click(rows[index], hover);
    }
}

#[test]
fn home_and_launcher_hosts_send_requests_without_entering_target_pages() {
    use crate::session::window_launch::{WindowApplication, WindowOwner};
    let mut fixture = Fixture::new();
    let state = &mut fixture.state;
    state.window_owner = WindowOwner::View(WindowApplication::Home);
    state.reset_navigation(ShellScreen::Home);
    let index = state
        .user_home_entries()
        .iter()
        .position(|item| item.icon_identity() == "launcher")
        .unwrap();
    state.activate_home_entry(index, &fixture.platform);
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert!(matches!(
        state.window_launches.pop_front(),
        Some(WindowRequest::ShowLauncher { select: None })
    ));
    state.apply_input(InputEvent::from_key_label("Esc"));
    assert!(matches!(
        state.window_launches.pop_front(),
        Some(WindowRequest::ShowPowerMenu)
    ));

    state.window_owner = WindowOwner::View(WindowApplication::Launcher);
    let path = fixture.root.join("program.exe");
    WindowLaunch::Launcher {
        select: Some(path.into_os_string()),
        command: None,
    }
    .activate(state, &fixture.platform);
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert_eq!(state.selected_launcher_id().as_deref(), Some("tui"));
    assert!(state.window_launches.is_empty());
    let index = state
        .to_launcher_view_model()
        .items
        .iter()
        .position(|item| item.id == "builtin.explorer")
        .unwrap();
    state.select_launcher_index(index);
    state.request_launcher_launch(&fixture.platform);
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert!(matches!(
        state.window_launches.pop_front(),
        Some(WindowRequest::Open {
            new_session: false,
            ..
        })
    ));

    WindowLaunch::Launcher {
        select: None,
        command: Some(("Example".into(), "printf done".into())),
    }
    .activate(state, &fixture.platform);
    let form = state.pages.launcher.launcher_run_settings.as_ref().unwrap();
    assert_eq!(form.name.value(), "Example");
    assert_eq!(form.arguments.value(), "printf done");
    assert!(state.window_launches.is_empty());
}

#[test]
fn home_first_frame_after_focus_shows_the_shortcut_added_by_a_separate_launcher() {
    use crate::session::window_launch::{WindowApplication, WindowOwner};
    let mut launcher = Fixture::new();
    launcher.state.window_owner = WindowOwner::View(WindowApplication::Launcher);
    launcher.state.pages.home.app = None;
    let mut home = Fixture::new();
    home.state.storage_manager = launcher.state.storage_manager.clone();
    home.state.window_owner = WindowOwner::View(WindowApplication::Home);
    home.state.reset_navigation(ShellScreen::Home);
    home.state.reload_home_on_focus();
    let contains_editor = |state: &ShellSession| {
        state
            .user_home_entries()
            .iter()
            .any(|entry| entry.icon_identity() == "editor")
    };
    assert!(!contains_editor(&home.state));
    let index = launcher
        .state
        .to_launcher_view_model()
        .items
        .iter()
        .position(|item| item.id == launch_service::EDITOR_ID)
        .unwrap();
    launcher.state.select_launcher_index(index);
    launcher.choose_context_action(ui::LauncherEntryAction::AddToHome, false);
    assert!(launcher.state.pages.home.app.is_none());
    assert!(!contains_editor(&home.state));
    home.state.reload_home_on_focus();
    assert!(contains_editor(&home.state));
    assert_eq!(home.state.active_screen(), ShellScreen::Home);
    assert_eq!(launcher.state.active_screen(), ShellScreen::Launcher);
}

#[test]
fn disabling_example_hides_its_home_shortcut_without_forgetting_it() {
    let mut fixture = Fixture::new();
    let state = &mut fixture.state;
    state.close_launcher();
    let mut config = state.app.storage_config().clone();
    config.launcher.show_example = true;
    state.replace_storage_config(config.clone());
    state.set_home_shortcut("example".into(), true);
    for enabled in [true, false, true] {
        config.launcher.show_example = enabled;
        state.replace_storage_config(config.clone());
        assert_eq!(
            state
                .user_home_entries()
                .iter()
                .any(|entry| entry.icon_identity() == "example"),
            enabled
        );
    }
}

#[test]
fn custom_icon_open_reuses_its_entry_and_new_session_launches_independently() {
    use crate::session::window_launch::WindowOwner;
    let mut fixture = Fixture::new();
    fixture.make_custom();
    fixture.state.window_owner = WindowOwner::Shell;
    fixture.input(InputEvent::key(InputKey::Enter));
    assert!(matches!(
        fixture.state.window_launches.pop_front(),
        Some(WindowRequest::LauncherEntry { id }) if id == "tui"
    ));
    fixture.choose_context_action(ui::LauncherEntryAction::NewSession, false);
    assert!(matches!(
        fixture.state.window_launches.pop_front(),
        Some(WindowRequest::Open {
            launch: WindowLaunch::CommandLine { launcher_id: Some(id), .. },
            new_session: true,
        }) if id == "tui"
    ));
}

#[test]
fn custom_launcher_entry_can_be_added_to_home_without_changing_its_definition() {
    let mut fixture = Fixture::new();
    fixture.make_custom();
    let config = fixture
        .state
        .storage_manager
        .as_ref()
        .unwrap()
        .load_config()
        .unwrap();
    fixture.choose_context_action(ui::LauncherEntryAction::AddToHome, false);
    assert!(
        fixture.state.user_home_entries().iter().any(|entry| {
            entry.icon_identity() == "launcher.tui" && entry.label == "custom tool"
        })
    );
    assert_eq!(
        fixture
            .state
            .storage_manager
            .as_ref()
            .unwrap()
            .load_config()
            .unwrap()
            .launcher,
        config.launcher
    );
}

fn receive_launch(state: &mut ShellSession) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.poll_launcher_background_tasks() {
        assert!(Instant::now() < deadline, "Launcher check did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn shell_resolves_the_saved_command_from_the_reply_even_if_its_snapshot_is_stale() {
    let mut fixture = Fixture::new();
    fixture.make_custom();
    fixture.start_shell_launcher();
    let storage = fixture.state.storage_manager.clone().unwrap();
    let mut latest = storage.load_config().unwrap();
    latest.session_revision = Some(10);
    latest.launcher.entries[0].custom.as_mut().unwrap().command = "printf just-saved".into();
    fixture.state.resolve_saved_launch(
        "tui".into(),
        false,
        false,
        latest.clone(),
        &fixture.platform,
    );
    assert!(fixture.state.window_launches.is_empty());
    receive_launch(&mut fixture.state);
    assert!(matches!(
        fixture.state.window_launches.pop_front(),
        Some(WindowRequest::Open {
            launch: WindowLaunch::CommandLine { external: Some(launch), .. },
            new_session: false,
        }) if launch.args.last().is_some_and(|arg| arg == "printf just-saved")
    ));
    latest.launcher.entries.clear();
    fixture
        .state
        .resolve_saved_launch("tui".into(), false, false, latest, &fixture.platform);
    receive_launch(&mut fixture.state);
    assert!(fixture.state.window_launches.is_empty());
}

#[test]
fn saved_file_launch_waits_for_the_worker_and_rejects_removed_targets_and_old_logins() {
    let mut fixture = Fixture::new();
    fixture.start_shell_launcher();
    let state = &mut fixture.state;
    let mut config = state
        .storage_manager
        .as_ref()
        .unwrap()
        .load_config()
        .unwrap();
    config.session_revision = Some(10);
    let entry = &mut config.launcher.entries[0];
    std::fs::write(&entry.path, b"test program").unwrap();
    entry.terminal = Some(storage::LauncherTerminalSettings {
        working_directory: Some(fixture.root.to_string_lossy().into_owned()),
        ..Default::default()
    });
    let check = |state: &mut ShellSession| {
        state.resolve_saved_launch("tui".into(), false, true, config.clone(), &fixture.platform);
        assert!(state.window_launches.is_empty());
    };
    check(state);
    receive_launch(state);
    assert!(matches!(
        state.window_launches.pop_front(),
        Some(WindowRequest::Open {
            launch: WindowLaunch::CommandLine { launcher_id: Some(id), .. },
            new_session: true,
        }) if id == "tui"
    ));

    check(state);
    let mut removed = config.clone();
    removed.session_revision = Some(11);
    removed.launcher.entries.clear();
    state.replace_storage_config(removed);
    receive_launch(state);
    assert!(state.window_launches.is_empty());

    state.replace_storage_config(config.clone());
    check(state);
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(None),
        Instant::now(),
    );
    receive_launch(state);
    assert!(state.window_launches.is_empty());
}

#[test]
fn new_terminal_session_reads_the_current_launcher_command() {
    let mut fixture = Fixture::new();
    fixture.make_custom();
    fixture.state.window_owner = crate::session::window_launch::WindowOwner::Shell;
    fixture.state.reset_navigation(ShellScreen::Home);
    assert!(fixture.state.app.launcher_state().is_none());
    let storage = fixture.state.storage_manager.clone().unwrap();
    let mut config = storage.load_config().unwrap();
    config.launcher.entries[0].custom.as_mut().unwrap().command = "printf updated".into();
    storage.save_config(&config).unwrap();
    fixture.state.open_taskbar_launcher_session(
        LauncherCommand::RequestLaunch("tui".into()),
        &fixture.platform,
    );
    assert!(fixture.state.app.launcher_state().is_none());
    assert!(fixture.state.pages.launcher.app.is_none());
    assert!(matches!(
        fixture.state.window_launches.pop_front(),
        Some(WindowRequest::Open {
            launch: WindowLaunch::CommandLine { external: Some(launch), .. },
            new_session: true,
        }) if launch.args.last().is_some_and(|arg| arg == "printf updated")
    ));
}

#[test]
fn context_exit_switch_persists_for_custom_and_embedded_programs_and_is_hidden_for_system_launch() {
    for custom in [false, true] {
        for hover in [false, true] {
            let mut fixture = Fixture::new();
            let menu = fixture.open_context_menu();
            assert_eq!(menu.wait_for_enter, None);
            assert!(
                !menu
                    .actions()
                    .any(|action| action == ui::LauncherEntryAction::NewSession)
            );
            fixture.input(InputEvent::from_key_label("Esc"));
            let storage = fixture.state.storage_manager.clone().unwrap();
            let mut config = storage.load_config().unwrap();
            let record = &mut config.launcher.entries[0];
            if custom {
                record.custom = Some(storage::LauncherCustomCommand {
                    name: "custom tool".into(),
                    command: "printf done".into(),
                    ..Default::default()
                });
            } else {
                record.terminal = Some(storage::LauncherTerminalSettings::default());
            }
            storage.save_config(&config).unwrap();
            fixture.state.app.dispatch_at(
                crate::host_state::SessionCommand::SetLauncherState(Some(
                    LauncherState::from_config(&config.launcher),
                )),
                Instant::now(),
            );
            fixture.choose_context_action(ui::LauncherEntryAction::WaitForEnter, hover);
            let menu = &fixture
                .state
                .pages
                .launcher
                .context_menu
                .as_ref()
                .unwrap()
                .menu;
            assert_eq!(menu.wait_for_enter, Some(true));
            assert!(
                menu.actions()
                    .any(|action| action == ui::LauncherEntryAction::NewSession)
            );
            fixture.input(InputEvent::from_key_label("Esc"));
            assert_eq!(fixture.open_context_menu().wait_for_enter, Some(true));
            fixture.input(InputEvent::from_key_label("Up"));
            fixture.input(InputEvent::from_key_label("Up"));
            let menu = &fixture
                .state
                .pages
                .launcher
                .context_menu
                .as_ref()
                .unwrap()
                .menu;
            assert_eq!(
                menu.actions().nth(menu.selected),
                Some(ui::LauncherEntryAction::WaitForEnter)
            );
            fixture.input(InputEvent::key(InputKey::Space));
            assert_eq!(
                fixture
                    .state
                    .pages
                    .launcher
                    .context_menu
                    .as_ref()
                    .unwrap()
                    .menu
                    .wait_for_enter,
                Some(false)
            );
            fixture.input(InputEvent::from_key_label("Enter"));
            fixture.input(InputEvent::from_key_label("Esc"));
            if !custom {
                fixture.input(InputEvent::from_key_label("F4"));
                fixture.input(InputEvent::from_key_label("F10"));
            }
            let record = storage.load_config().unwrap().launcher.entries.remove(0);
            let wait = record
                .custom
                .as_ref()
                .map(|custom| custom.wait_for_enter)
                .or_else(|| {
                    record
                        .terminal
                        .as_ref()
                        .map(|settings| settings.wait_for_enter)
                });
            assert_eq!(wait, Some(true));
            if !custom {
                fixture.input(InputEvent::from_key_label("F4"));
                fixture.input(InputEvent::key(InputKey::Space));
                fixture.input(InputEvent::from_key_label("F10"));
                assert_eq!(fixture.open_context_menu().wait_for_enter, None);
            }
        }
    }
}

#[test]
fn launcher_ico_is_optional_in_image_mode_and_keeps_the_text_icon() {
    let mut fixture = Fixture::new();
    fixture.make_custom();
    let path = fixture.root.join("图标 one.ico");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([90, 180, 240, 255]))
        .save(&path)
        .unwrap();
    let action = ui::LauncherEntryAction::IcoPath;
    fixture.state.set_terminal_image_support(false);
    assert!(!fixture.open_context_menu().actions().any(|a| a == action));
    fixture.input(InputEvent::key(InputKey::Escape));
    fixture.choose_context_action(ui::LauncherEntryAction::Icon, true);
    fixture.input(InputEvent::Paste("中文x\n12345".into()));
    fixture.input(InputEvent::from_key_label("F10"));
    fixture.choose_context_action(ui::LauncherEntryAction::AddToHome, false);
    fixture.state.set_terminal_image_support(true);
    fixture.state.default_icon_display_mode = storage::IconDisplayMode::Image;
    assert!(fixture.state.graphical_icons_enabled());
    fixture.choose_context_action(action, false);
    fixture.input(InputEvent::Paste("missing.ico".into()));
    fixture.input(InputEvent::from_key_label("F10"));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .entry_editor
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    let select_all = InputEvent::key_with_modifiers(InputKey::Char('a'), InputModifiers::CTRL);
    fixture.input(select_all.clone());
    fixture.input(InputEvent::Paste(format!("\"{}\"", path.display())));
    fixture.input(InputEvent::from_key_label("Enter"));
    assert!(fixture.state.pages.launcher.entry_editor.is_none());
    let model = fixture.state.to_launcher_view_model();
    let tool = model.items.last().unwrap();
    assert_eq!(tool.ico_path.as_ref(), Some(&path));
    assert_eq!(tool.custom_icon.as_deref(), Some("中文x\n12345"));
    let home = fixture.state.user_home_entries();
    let shortcut = home
        .iter()
        .find(|item| item.icon_identity() == "launcher.tui")
        .unwrap();
    assert_eq!(shortcut.ico_path, tool.ico_path);
    assert_eq!(shortcut.custom_icon, tool.custom_icon);
    fixture.choose_context_action(action, true);
    fixture.input(select_all);
    fixture.input(InputEvent::from_key_label("Backspace"));
    fixture.input(InputEvent::from_key_label("F10"));
    let saved = fixture
        .state
        .storage_manager
        .as_ref()
        .unwrap()
        .load_config()
        .unwrap();
    let record = &saved.launcher.entries[0];
    assert!(record.ico_path.is_none());
    assert_eq!(
        launch_service::launcher_text_icon(record),
        Some("中文x\n12345")
    );
}

#[test]
fn context_menu_edits_and_deletes_user_entries_in_both_views() {
    for (mode, hover) in [
        (launch_service::LauncherViewMode::LargeIcons, true),
        (launch_service::LauncherViewMode::Details, false),
    ] {
        let mut fixture = Fixture::new();
        fixture.state.pages.launcher.launcher_view_mode = mode;
        let storage = fixture.state.storage_manager.clone().unwrap();
        let original_id = storage.load_config().unwrap().launcher.entries[0]
            .id
            .clone();
        fixture.choose_context_action(ui::LauncherEntryAction::Name, hover);
        fixture.input(InputEvent::key_with_modifiers(
            InputKey::Char('a'),
            InputModifiers::CTRL,
        ));
        fixture.input(InputEvent::Paste("中文 renamed".into()));
        fixture.input(InputEvent::from_key_label("Enter"));
        assert_eq!(
            storage.load_config().unwrap().launcher.entries[0]
                .name
                .as_deref(),
            Some("中文 renamed")
        );
        assert_eq!(
            fixture
                .state
                .to_launcher_view_model()
                .items
                .last()
                .unwrap()
                .name,
            "中文 renamed"
        );
        fixture.choose_context_action(ui::LauncherEntryAction::Name, hover);
        fixture.input(InputEvent::Paste("discarded".into()));
        fixture.input(InputEvent::from_key_label("Esc"));
        assert_eq!(
            storage.load_config().unwrap().launcher.entries[0]
                .name
                .as_deref(),
            Some("中文 renamed")
        );
        fixture.choose_context_action(ui::LauncherEntryAction::Command, hover);
        fixture.input(InputEvent::key_with_modifiers(
            InputKey::Char('a'),
            InputModifiers::CTRL,
        ));
        fixture.input(InputEvent::from_key_label("Backspace"));
        fixture.input(InputEvent::from_key_label("F10"));
        assert!(
            fixture
                .state
                .pages
                .launcher
                .entry_editor
                .as_ref()
                .unwrap()
                .error
                .is_some()
        );
        fixture.input(InputEvent::Paste("printf 'changed command'".into()));
        fixture.input(InputEvent::from_key_label("F10"));
        assert!(fixture.state.pages.launcher.entry_editor.is_none());
        let record = storage.load_config().unwrap().launcher.entries.remove(0);
        assert_eq!(record.id, original_id);
        assert_eq!(record.custom.unwrap().command, "printf 'changed command'");
        fixture.choose_context_action(ui::LauncherEntryAction::Icon, hover);
        assert!(fixture.state.page_keyboard_identity().is_some());
        fixture.input(InputEvent::Paste("中文x\n★ e\u{301}".into()));
        let draft = fixture.state.pages.launcher.entry_editor.clone().unwrap();
        assert_eq!(draft.inputs[0].value(), "中文x");
        assert_eq!(draft.inputs[1].value(), "★ e\u{301}");
        for input in [
            InputEvent::from_key_label("z"),
            InputEvent::Paste("a\nb\nc".into()),
            InputEvent::Paste("\u{1b}[31m".into()),
        ] {
            fixture.input(input);
            let editor = fixture.state.pages.launcher.entry_editor.as_ref().unwrap();
            assert_eq!(editor.inputs, draft.inputs);
            assert!(editor.error.is_some());
        }
        fixture.input(InputEvent::from_key_label("F10"));
        let record = storage.load_config().unwrap().launcher.entries.remove(0);
        assert_eq!(record.custom.unwrap().icon, "中文x\n★ e\u{301}");
        assert_eq!(
            fixture
                .state
                .to_launcher_view_model()
                .items
                .last()
                .unwrap()
                .custom_icon
                .as_deref(),
            Some("中文x\n★ e\u{301}")
        );
        assert!(!fixture.state.pages.launcher.organizing());
        fixture.choose_context_action(ui::LauncherEntryAction::Remove, hover);
        assert!(
            fixture
                .state
                .pages
                .launcher
                .launcher_pending_confirmation
                .is_some()
        );
        fixture.input(InputEvent::from_key_label("Esc"));
        assert_eq!(storage.load_config().unwrap().launcher.entries.len(), 1);
        fixture.choose_context_action(ui::LauncherEntryAction::Remove, hover);
        fixture.input(InputEvent::from_key_label("Enter"));
        assert!(storage.load_config().unwrap().launcher.entries.is_empty());
        assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
    }
}

#[test]
fn context_menu_outside_clicks_and_canceled_presses_do_not_activate_the_page() {
    for hover in [false, true] {
        let mut fixture = Fixture::new();
        let layout = fixture.draw();
        let area = layout
            .items
            .iter()
            .find(|item| item.index == fixture.state.built_in_launcher_count())
            .unwrap()
            .area;
        let point = (area.x + 1, area.y);
        fixture.input(InputEvent::mouse_down(PointerButton::Right, point));
        let menu = fixture
            .state
            .pages
            .launcher
            .context_menu
            .as_ref()
            .unwrap()
            .menu
            .clone();
        let (menu_area, rows) = ui::launcher_context_menu_layout(fixture.main_area(), &menu);
        let outside = layout
            .toolbar_buttons
            .iter()
            .find(|button| !rect_contains(menu_area, (button.area.x, button.area.y)))
            .unwrap()
            .area;
        // Keep the old page registry to verify immediate modal ownership.
        fixture.click(outside, hover);
        assert!(fixture.state.pages.launcher.context_menu.is_none());
        assert!(!fixture.state.pages.launcher.organizing());
        assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
        fixture.input(InputEvent::mouse_down(PointerButton::Right, point));
        fixture.draw();
        fixture.input(InputEvent::mouse_down(
            PointerButton::Left,
            (rows[0].x, rows[0].y),
        ));
        fixture.input(InputEvent::mouse_moved((outside.x, outside.y)));
        fixture.input(InputEvent::mouse_up(
            PointerButton::Left,
            (outside.x, outside.y),
        ));
        assert!(fixture.state.pages.launcher.context_menu.is_some());
        assert!(fixture.state.pages.launcher.entry_editor.is_none());
        fixture.input(InputEvent::from_key_label("Esc"));
        assert!(fixture.state.pages.launcher.context_menu.is_none());
        assert_eq!(fixture.state.focused_component(), ShellComponent::Launcher);
        fixture.state.select_launcher_index(0);
        let layout = fixture.draw();
        let builtin = layout.items[0].area;
        fixture.input(InputEvent::mouse_down(
            PointerButton::Right,
            (builtin.x, builtin.y),
        ));
        assert!(
            fixture
                .state
                .pages
                .launcher
                .context_menu
                .as_ref()
                .is_some_and(|state| !state.menu.editable)
        );
        assert!(fixture.state.pages.launcher.entry_editor.is_none());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = platform::cleanup_temp_path(&self.root);
    }
}

#[test]
fn enter_advances_launcher_fields_and_submits_the_last_field() {
    for custom in [false, true] {
        let mut fixture = Fixture::new();
        if custom {
            fixture.input(InputEvent::from_key_label("F2"));
            fixture.input(InputEvent::from_key_label("Insert"));
            fixture.input(InputEvent::Paste("Enter workflow".into()));
        } else {
            fixture.input(InputEvent::from_key_label("F4"));
            fixture.input(InputEvent::key(InputKey::Space));
        }
        fixture.input(InputEvent::key(InputKey::Enter));
        assert_eq!(
            fixture.state.launcher_run_settings_form().unwrap().selected,
            1
        );
        fixture.input(InputEvent::key_with_phase(
            InputKey::Enter,
            InputModifiers::NONE,
            InputPhase::Repeat,
        ));
        assert_eq!(
            fixture.state.launcher_run_settings_form().unwrap().selected,
            1
        );
        fixture.input(InputEvent::Paste(
            if custom { "printf done" } else { "--preview" }.into(),
        ));
        fixture.input(InputEvent::key(InputKey::Enter));
        assert_eq!(
            fixture.state.launcher_run_settings_form().unwrap().selected,
            2
        );
        if custom {
            fixture.input(InputEvent::key(InputKey::Space));
        }
        fixture.input(InputEvent::key(InputKey::Enter));
        assert!(fixture.state.launcher_run_settings_form().is_none());
        let record = fixture
            .state
            .storage_manager
            .as_ref()
            .unwrap()
            .load_config()
            .unwrap()
            .launcher
            .entries
            .pop()
            .unwrap();
        if custom {
            assert!(record.custom.unwrap().wait_for_enter);
        } else {
            assert_eq!(record.terminal.unwrap().arguments, ["--preview"]);
        }
    }
}

#[test]
fn custom_launcher_exit_choice_defaults_to_immediate_and_accepts_each_input_method() {
    for (hover, height) in [(true, 40), (false, 24)] {
        let mut fixture = Fixture::new();
        fixture.input(InputEvent::Resize { width: 120, height });
        fixture.input(InputEvent::from_key_label("F2"));
        fixture.input(InputEvent::from_key_label("Insert"));
        let form = fixture.state.launcher_run_settings_form().unwrap();
        assert_eq!(form.fields.len(), 3);
        assert_eq!(form.fields[2].id, "exit");
        assert_eq!(form.fields[2].control, ui::ManagementFormControl::Toggle);
        assert_eq!(form.fields[2].value, "false");
        assert!(form.fields[2].choices.is_empty());
        for _ in 0..2 {
            fixture.input(InputEvent::from_key_label("Tab"));
        }
        assert!(fixture.state.page_keyboard_identity().is_none());
        for key in ["Left", "Right"] {
            fixture.input(InputEvent::from_key_label(key));
            assert_eq!(
                fixture.state.launcher_run_settings_form().unwrap().fields[2].value,
                "false"
            );
        }
        fixture.input(InputEvent::key(InputKey::Char(' ')));
        let form = fixture.state.launcher_run_settings_form().unwrap();
        assert_eq!(form.fields[2].value, "true");
        let layout = fixture.draw();
        let choice = layout
            .run_settings
            .as_ref()
            .unwrap()
            .fields
            .iter()
            .find(|(index, _)| *index == 2)
            .unwrap()
            .1;
        fixture.click(choice, hover);
        let form = fixture.state.launcher_run_settings_form().unwrap();
        assert_eq!(form.fields[2].value, "false");
        assert_eq!(form.selected, 2);
        for _ in 0..2 {
            fixture.input(InputEvent::from_key_label("Shift+Tab"));
        }
        for text in ["exit choice", "printf done"] {
            fixture.input(InputEvent::Paste(text.into()));
            fixture.input(InputEvent::from_key_label("Tab"));
        }
        fixture.input(InputEvent::key(InputKey::Space));
        fixture.input(InputEvent::from_key_label("Enter"));
        assert!(fixture.state.launcher_run_settings_form().is_none());
        let config = fixture
            .state
            .storage_manager
            .as_ref()
            .unwrap()
            .load_config()
            .unwrap();
        assert!(
            config
                .launcher
                .entries
                .last()
                .unwrap()
                .custom
                .as_ref()
                .unwrap()
                .wait_for_enter
        );
    }
}

#[test]
fn keyboard_saves_arguments_as_data_and_keeps_invalid_drafts_open() {
    let mut fixture = Fixture::new();
    fixture.input(InputEvent::from_key_label("F4"));
    fixture.input(InputEvent::key(InputKey::Space));
    fixture.input(InputEvent::from_key_label("Tab"));
    assert!(fixture.state.page_keyboard_identity().is_some());
    fixture.input(InputEvent::Paste("\"unterminated".into()));
    fixture.input(InputEvent::from_key_label("F10"));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_run_settings
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    fixture.input(InputEvent::key_with_modifiers(
        InputKey::Char('a'),
        InputModifiers::CTRL,
    ));
    fixture.input(InputEvent::Paste(
        "--name 'a b' '$HOME' '$(printf nope)'".into(),
    ));
    fixture.input(InputEvent::from_key_label("Tab"));
    let directory = fixture.root.join("中文 working folder");
    std::fs::create_dir(&directory).unwrap();
    fixture.input(InputEvent::Paste(directory.to_string_lossy().into_owned()));
    fixture.input(InputEvent::from_key_label("F10"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
    let config = fixture
        .state
        .storage_manager
        .as_ref()
        .unwrap()
        .load_config()
        .unwrap();
    let settings = config.launcher.entries[0].terminal.as_ref().unwrap();
    assert_eq!(
        settings.arguments,
        ["--name", "a b", "$HOME", "$(printf nope)"]
    );
    assert_eq!(settings.working_directory.as_deref(), directory.to_str());
    assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
}

#[test]
fn mouse_and_touch_can_open_edit_and_cancel_without_background_activation() {
    for hover in [false, true] {
        let mut fixture = Fixture::new();
        let layout = fixture.draw();
        let button = layout
            .toolbar_buttons
            .iter()
            .find(|button| button.action == ui::LauncherToolbarAction::RunSettings)
            .unwrap()
            .area;
        fixture.click(button, hover);
        assert!(fixture.state.pages.launcher.launcher_run_settings.is_some());
        // The form must own clicks even while the registry still describes the old page.
        let layout = fixture.draw();
        fixture.click(layout.run_settings.as_ref().unwrap().fields[0].1, hover);
        let layout = fixture.draw();
        let form = layout.run_settings.unwrap();
        fixture.click(
            form.fields.iter().find(|(index, _)| *index == 1).unwrap().1,
            hover,
        );
        assert!(fixture.state.page_keyboard_identity().is_some());
        fixture.input(InputEvent::Paste("--preview '图片.png'".into()));
        fixture.click(form.cancel, hover);
        assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
        assert!(
            fixture.state.app.launcher_state().unwrap().items[0]
                .record
                .terminal
                .is_none()
        );
        assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
    }
}

#[test]
fn builtins_and_unattached_sessions_cannot_open_run_settings() {
    let mut fixture = Fixture::new();
    fixture.state.select_launcher_index(0);
    fixture.input(InputEvent::from_key_label("F4"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
    let model = fixture.state.to_launcher_view_model();
    assert!(
        !model
            .toolbar
            .iter()
            .find(|button| button.action == ui::LauncherToolbarAction::RunSettings)
            .unwrap()
            .enabled
    );
    fixture
        .state
        .select_launcher_index(fixture.state.built_in_launcher_count());
    fixture.state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(None),
        Instant::now(),
    );
    fixture.input(InputEvent::from_key_label("F4"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
}

#[test]
fn launcher_wheel_pages_to_boundaries_in_both_views() {
    for mode in [
        launch_service::LauncherViewMode::LargeIcons,
        launch_service::LauncherViewMode::Details,
    ] {
        let mut fixture = Fixture::new();
        fixture.state.update_launcher_state(|state| {
            for n in 0..80 {
                state.items.push(launch_service::LauncherItem {
                    record: storage::LauncherEntryRecord {
                        id: format!("extra-{n}"),
                        ..Default::default()
                    },
                    status: LauncherItemStatus::Ready,
                });
            }
        });
        fixture.state.pages.launcher.launcher_view_mode = mode;
        fixture.state.select_launcher_index(0);
        let layout = fixture.draw();
        let point = (layout.content.x + 1, layout.content.y + 1);
        fixture.input(InputEvent::mouse_scroll(ScrollDirection::Up, point));
        assert_eq!(fixture.draw().visible_start, 0);
        fixture.input(InputEvent::mouse_scroll(ScrollDirection::Down, point));
        assert_eq!(fixture.draw().visible_start, layout.visible_capacity);
        for _ in 0..100 {
            fixture.input(InputEvent::mouse_scroll(ScrollDirection::Down, point));
        }
        let tail = fixture.draw();
        assert_eq!(
            tail.visible_start,
            tail.scroll_content_len
                .saturating_sub(tail.visible_capacity)
        );
        fixture.input(InputEvent::mouse_scroll(ScrollDirection::Down, point));
        assert_eq!(fixture.draw().visible_start, tail.visible_start);
        for _ in 0..100 {
            fixture.input(InputEvent::mouse_scroll(ScrollDirection::Up, point));
        }
        assert_eq!(fixture.draw().visible_start, 0);
        assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
    }
}

#[test]
fn organizing_add_cancel_persist_and_delete_only_user_entries() {
    let mut fixture = Fixture::new();
    fixture.input(InputEvent::from_key_label("Insert"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_some());
    fixture.input(InputEvent::key(InputKey::Escape));
    fixture.input(InputEvent::from_key_label("Delete"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_none()
    );
    fixture.input(InputEvent::from_key_label("F2"));
    assert!(fixture.state.pages.launcher.organizing());
    fixture.input(InputEvent::from_key_label("Home"));
    fixture.input(InputEvent::from_key_label("Delete"));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_none()
    );
    fixture.input(InputEvent::from_key_label("Insert"));
    assert!(fixture.state.page_keyboard_identity().is_some());
    fixture.input(InputEvent::Paste("discard".into()));
    fixture.input(InputEvent::from_key_label("Esc"));
    assert_eq!(fixture.state.app.launcher_state().unwrap().items.len(), 1);
    fixture.input(InputEvent::from_key_label("Insert"));
    fixture.input(InputEvent::from_key_label("F10"));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_run_settings
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    for (index, text) in ["中文 tool", "printf 'hello world'"].iter().enumerate() {
        if index > 0 {
            fixture.input(InputEvent::from_key_label("Tab"));
        }
        fixture.input(InputEvent::Paste((*text).into()));
    }
    fixture.input(InputEvent::from_key_label("F10"));
    assert!(fixture.state.pages.launcher.launcher_run_settings.is_none());
    let storage = fixture.state.storage_manager.clone().unwrap();
    let config = storage.load_config().unwrap();
    let custom = config
        .launcher
        .entries
        .last()
        .unwrap()
        .custom
        .as_ref()
        .unwrap();
    assert_eq!(custom.name, "中文 tool");
    assert_eq!(custom.command, "printf 'hello world'");
    assert!(custom.icon.is_empty());
    assert!(!custom.wait_for_enter);
    fixture.input(InputEvent::from_key_label("End"));
    fixture.input(InputEvent::from_key_label("Enter"));
    assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
    fixture.input(InputEvent::from_key_label("Delete"));
    assert!(
        fixture
            .state
            .to_launcher_view_model()
            .confirmation
            .unwrap()
            .message
            .contains("中文 tool")
    );
    fixture.input(InputEvent::from_key_label("Esc"));
    assert_eq!(storage.load_config().unwrap().launcher.entries.len(), 2);
    fixture.input(InputEvent::from_key_label("Delete"));
    fixture.input(InputEvent::from_key_label("Enter"));
    assert_eq!(storage.load_config().unwrap().launcher.entries.len(), 1);
    fixture.input(InputEvent::from_key_label("Esc"));
    assert!(!fixture.state.pages.launcher.organizing());
    assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
}

#[test]
fn organize_pointer_and_keyboard_reorder_builtin_icons_and_reopen() {
    for hover in [false, true] {
        let mut fixture = Fixture::new();
        fixture.state.select_launcher_index(0);
        let layout = fixture.draw();
        let button = layout
            .toolbar_buttons
            .iter()
            .find(|b| b.action == ui::LauncherToolbarAction::Organize)
            .unwrap()
            .area;
        fixture.click(button, hover);
        assert!(fixture.state.pages.launcher.organizing());
        let layout = fixture.draw();
        let before = fixture
            .state
            .to_launcher_view_model()
            .items
            .iter()
            .map(|i| i.id.clone())
            .collect::<Vec<_>>();
        let source = layout.items[0].area;
        let target = layout.items[1].area;
        let start = (source.x + 1, source.y + 1);
        let end = (target.right() - 1, target.y + 1);
        fixture.input(InputEvent::mouse_down(PointerButton::Left, start));
        fixture.input(InputEvent::mouse_drag(PointerButton::Left, end));
        fixture.input(InputEvent::from_key_label("Esc"));
        fixture.input(InputEvent::mouse_up(PointerButton::Left, end));
        assert!(fixture.state.pages.launcher.organizing());
        assert_eq!(
            fixture.state.to_launcher_view_model().items[0].id,
            before[0]
        );
        fixture.input(InputEvent::mouse_down(PointerButton::Left, start));
        fixture.input(InputEvent::mouse_drag(PointerButton::Left, end));
        fixture.input(InputEvent::mouse_up(PointerButton::Left, end));
        let after = fixture
            .state
            .to_launcher_view_model()
            .items
            .iter()
            .map(|i| i.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(after[0], before[1]);
        assert_eq!(after[1], before[0]);
        assert_eq!(fixture.state.active_screen(), ShellScreen::Launcher);
        let storage = fixture.state.storage_manager.clone().unwrap();
        assert_eq!(storage.load_config().unwrap().launcher.order, after);
        fixture.input(InputEvent::key_with_modifiers(
            InputKey::Left,
            InputModifiers::SHIFT,
        ));
        assert_eq!(
            fixture.state.to_launcher_view_model().items[0].id,
            before[0]
        );
        fixture.state.close_launcher();
        fixture.state.open_launcher(&fixture.platform);
        assert!(!fixture.state.pages.launcher.organizing());
        assert_eq!(
            fixture.state.to_launcher_view_model().items[0].id,
            before[0]
        );
    }
}

#[test]
fn confirmation_entry_keeps_covered_search_unfocused_and_cancel_ready() {
    let mut fixture = Fixture::new();
    let covered = fixture.draw().search;
    fixture.state.pages.launcher.launcher_pending_confirmation =
        Some(LauncherPendingConfirmation::Launch {
            id: "tui".into(),
            path: fixture.root.join("program.exe"),
            kind: LauncherExecutableKind::NativeBinary,
            new_session: false,
        });
    fixture
        .state
        .refresh_hit_map_with_motion(ui::MotionTransitions {
            overlay: Some(ui::MotionTransition {
                kind: ui::MotionTransitionKind::Dialog,
                direction: ui::MotionDirection::Entering,
                progress: 0,
                phase_progress: 0,
                active: true,
                next_redraw_in: Duration::from_millis(16),
            }),
            ..Default::default()
        });
    fixture.input(InputEvent::from_key_label("Right"));
    assert!(!fixture.state.pages.launcher.launcher_confirm_selected);
    fixture.input(InputEvent::from_key_label("Left"));
    assert!(fixture.state.pages.launcher.launcher_confirm_selected);
    let before = fixture.state.pages.launcher.clone();
    let calls_before = fixture.platform.calls();
    let confirmation =
        ui::launcher_layout(fixture.main_area(), &fixture.state.to_launcher_view_model())
            .confirmation
            .unwrap();
    assert!(!rect_contains(confirmation.area, (covered.x, covered.y)));
    fixture.click(covered, false);
    fixture.input(InputEvent::Paste("covered input".into()));
    assert_eq!(fixture.state.pages.launcher, before);
    assert_eq!(fixture.platform.calls(), calls_before);

    let cancel = confirmation.cancel;
    for drag_out in [false, true] {
        fixture.input(InputEvent::mouse_down(
            PointerButton::Left,
            (cancel.x, cancel.y),
        ));
        assert!(
            fixture
                .state
                .pages
                .launcher
                .launcher_pending_confirmation
                .is_some()
        );
        if drag_out {
            fixture.input(InputEvent::mouse_drag(
                PointerButton::Left,
                (covered.x, covered.y),
            ));
        }
        fixture.input(InputEvent::mouse_up(
            PointerButton::Left,
            if drag_out {
                (cancel.x, cancel.y)
            } else {
                (covered.x, covered.y)
            },
        ));
        assert_eq!(fixture.state.pages.launcher, before);
        assert_eq!(fixture.platform.calls(), calls_before);
    }
    fixture.input(InputEvent::mouse_down(
        PointerButton::Left,
        (cancel.x, cancel.y),
    ));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_some()
    );
    fixture.input(InputEvent::mouse_up(
        PointerButton::Left,
        (cancel.x, cancel.y),
    ));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_none()
    );
    assert_eq!(
        fixture.state.pages.common.focused_component,
        ShellComponent::Launcher
    );
    assert_eq!(fixture.platform.calls(), calls_before);
    fixture.input(InputEvent::key_with_modifiers(
        InputKey::Char('f'),
        InputModifiers::CTRL,
    ));
    assert!(fixture.state.pages.launcher.search.state.focused);
    fixture.input(InputEvent::Paste("program.exe".into()));
    assert_eq!(fixture.state.pages.launcher.search.value(), "program.exe");
}

#[test]
fn confirmation_entry_does_not_scroll_or_open_covered_launcher_items() {
    let mut fixture = Fixture::new();
    let covered = fixture.draw().items[0].area;
    fixture.state.pages.launcher.launcher_pending_confirmation =
        Some(LauncherPendingConfirmation::Remove {
            ids: vec!["tui".into()],
            label: "program.exe".into(),
        });
    fixture
        .state
        .refresh_hit_map_with_motion(ui::MotionTransitions {
            overlay: Some(ui::MotionTransition {
                kind: ui::MotionTransitionKind::Dialog,
                direction: ui::MotionDirection::Entering,
                progress: 0,
                phase_progress: 0,
                active: true,
                next_redraw_in: Duration::from_millis(16),
            }),
            ..Default::default()
        });
    let before = fixture.state.pages.launcher.clone();
    let data_before = fixture.state.app.launcher_state().cloned();
    let calls_before = fixture.platform.calls();
    let point = (covered.x, covered.y);
    assert!(!rect_contains(
        ui::launcher_layout(fixture.main_area(), &fixture.state.to_launcher_view_model())
            .confirmation
            .unwrap()
            .area,
        point,
    ));
    for input in [
        InputEvent::mouse_scroll(ScrollDirection::Down, point),
        InputEvent::mouse_scroll(ScrollDirection::Up, point),
        InputEvent::mouse_down(PointerButton::Right, point),
        InputEvent::mouse_up(PointerButton::Right, point),
        InputEvent::mouse_down(PointerButton::Left, point),
        InputEvent::mouse_up(PointerButton::Left, point),
    ] {
        fixture.input(input);
        assert_eq!(fixture.state.pages.launcher, before);
        assert_eq!(fixture.state.app.launcher_state(), data_before.as_ref());
        assert_eq!(fixture.platform.calls(), calls_before);
    }
    fixture.input(InputEvent::from_key_label("Esc"));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_none()
    );
    assert_eq!(fixture.state.app.launcher_state(), data_before.as_ref());
    assert_eq!(
        fixture.state.pages.common.focused_component,
        ShellComponent::Launcher
    );
}

#[test]
fn confirmation_press_waits_for_release_and_launches_once() {
    let mut fixture = Fixture::new();
    let path = fixture.root.join("program.exe");
    std::fs::write(&path, "mock launcher target").unwrap();
    fixture.draw();
    fixture.state.pages.launcher.launcher_pending_confirmation =
        Some(LauncherPendingConfirmation::Launch {
            id: "tui".into(),
            path: path.clone(),
            kind: LauncherExecutableKind::NativeBinary,
            new_session: false,
        });
    fixture
        .state
        .refresh_hit_map_with_motion(ui::MotionTransitions {
            overlay: Some(ui::MotionTransition {
                kind: ui::MotionTransitionKind::Dialog,
                direction: ui::MotionDirection::Entering,
                progress: 0,
                phase_progress: 0,
                active: true,
                next_redraw_in: Duration::from_millis(16),
            }),
            ..Default::default()
        });
    let confirm = ui::launcher_layout(fixture.main_area(), &fixture.state.to_launcher_view_model())
        .confirmation
        .unwrap()
        .confirm;
    let point = (confirm.x, confirm.y);
    let data_before = fixture.state.app.launcher_state().cloned();
    let mut expected_calls = fixture.platform.calls();
    fixture.input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_some()
    );
    assert_eq!(fixture.state.app.launcher_state(), data_before.as_ref());
    assert_eq!(fixture.platform.calls(), expected_calls);
    fixture.input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(
        fixture
            .state
            .pages
            .launcher
            .launcher_pending_confirmation
            .is_none()
    );
    expected_calls.push(platform::mock::MockCall::OpenPath(path));
    assert_eq!(fixture.platform.calls(), expected_calls);
    fixture.input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(fixture.platform.calls(), expected_calls);
}

#[path = "search_context.rs"]
mod search_context;
