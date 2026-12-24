#[path = "support/home.rs"]
mod home;
use home::open_home_entry;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use platform::mock::{MockCall, MockPlatform};
use platform::{
    Platform, PlatformCapabilities, PlatformKind, UserDirs, build_windows_app_paths,
    cleanup_temp_path,
};
use ratatui::layout::Rect;
use shell::{
    HomeModeOverride, InputEvent, InputKey, InputModifiers, InputPhase, KeyInput, PointerButton,
    ShellCommand, ShellComponent, ShellLaunchConfig, ShellScreen, ShellSession,
    prepare_shell_startup,
};
use storage::StorageManager;
use ui::NotificationTone;

fn default_config() -> ShellLaunchConfig {
    ShellLaunchConfig {
        home_mode_override: HomeModeOverride::BuildDefault,
    }
}

#[test]
fn explorer_undo_is_visible_and_buttons_menu_and_shortcuts_restore_the_same_file() {
    let fixture = FixtureRoot::new("visible-undo");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let original = fixture.path().join("Documents/original.txt");
    fs::write(&original, "keep contents").unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let enabled = |state: &ShellSession| {
        state
            .to_explorer_view_model()
            .toolbar
            .buttons
            .into_iter()
            .find(|button| button.action == ui::ExplorerToolbarAction::Undo)
            .unwrap()
            .enabled
    };
    assert!(!enabled(&state));
    for (index, trigger) in ["button", "control", "command", "menu"]
        .into_iter()
        .enumerate()
    {
        state.apply_input_with_platform(
            InputEvent::Resize {
                width: 160,
                height: 45,
            },
            &platform,
        );
        state.apply_input_with_platform(InputEvent::key(InputKey::F(2)), &platform);
        type_text(&mut state, &platform, &format!("renamed-{index}"));
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        let renamed = fixture
            .path()
            .join(format!("Documents/renamed-{index}.txt"));
        assert!(renamed.exists());
        assert!(enabled(&state));
        if trigger == "control" || trigger == "command" {
            state.apply_input_with_platform(
                InputEvent::Key(KeyInput::with_modifiers(
                    InputKey::Char('z'),
                    if trigger == "control" {
                        InputModifiers::CTRL
                    } else {
                        InputModifiers {
                            super_key: true,
                            ..InputModifiers::none()
                        }
                    },
                )),
                &platform,
            );
        } else {
            if trigger == "menu" {
                state.apply_input_with_platform(
                    InputEvent::Key(KeyInput::with_modifiers(
                        InputKey::F(10),
                        InputModifiers::SHIFT,
                    )),
                    &platform,
                );
            }
            let model = state.to_explorer_view_model();
            let ui::ShellLayout::Full { main, .. } =
                ui::compute_shell_layout(Rect::new(0, 0, 160, 45))
            else {
                panic!("full layout")
            };
            let layout = ui::explorer_layout(main, &model);
            let area = if trigger == "button" {
                layout
                    .page_actions
                    .iter()
                    .find(|button| button.action == ui::ExplorerToolbarAction::Undo)
                    .unwrap()
                    .area
            } else {
                let Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) = &model.overlay else {
                    panic!("context menu")
                };
                let index = menu
                    .items
                    .iter()
                    .position(|item| item.id == "undo")
                    .unwrap();
                assert!(menu.items[index].enabled);
                assert!(menu.items[index].shortcut.is_none());
                layout
                    .overlay
                    .as_ref()
                    .unwrap()
                    .controls
                    .iter()
                    .find(|control| {
                        control.control == ui::ExplorerOverlayControl::ContextItem(index)
                    })
                    .unwrap()
                    .area
            };
            let point = (area.x, area.y);
            state.apply_input_with_platform(
                InputEvent::mouse_down(PointerButton::Left, point),
                &platform,
            );
            assert!(renamed.exists(), "mouse down must not undo");
            state.apply_input_with_platform(
                InputEvent::mouse_up(PointerButton::Left, point),
                &platform,
            );
        }
        assert_eq!(fs::read_to_string(&original).unwrap(), "keep contents");
        assert!(!renamed.exists());
        assert!(!enabled(&state));
    }
}

#[test]
fn rename_uses_shared_selection_clipboard_and_cursor_editing() {
    let fixture = FixtureRoot::new("rename-selection");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let original = documents.join("notes (2).txt");
    fs::write(&original, "keep").unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::from_key_label("F2"), &platform);
    let dialog = match state.to_explorer_view_model().overlay.unwrap() {
        ui::ExplorerOverlayViewModel::Name(dialog) => dialog,
        other => panic!("expected rename input, got {other:?}"),
    };
    assert_eq!(dialog.cursor, "notes (2)".chars().count());
    assert_eq!(dialog.selection_anchor, Some(0));
    type_text(&mut state, &platform, "renamed");
    let name = |state: &ShellSession| match state.to_explorer_view_model().overlay.unwrap() {
        ui::ExplorerOverlayViewModel::Name(dialog) => dialog.value,
        other => panic!("expected name input, got {other:?}"),
    };
    assert_eq!(name(&state), "renamed.txt");
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    type_text(&mut state, &platform, "full.txt");
    assert_eq!(name(&state), "full.txt");
    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::End,
            InputModifiers::SHIFT,
        )),
        &platform,
    );
    state.apply_input_with_platform(ctrl_key('c'), &platform);
    assert_eq!(name(&state), "full.txt");
    state.apply_input_with_platform(ctrl_key('x'), &platform);
    assert_eq!(name(&state), "");
    state.apply_input_with_platform(ctrl_key('v'), &platform);
    assert_eq!(name(&state), "full.txt");
    for key in ["Home", "Delete", "End", "Backspace"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    }
    assert_eq!(name(&state), "ull.tx");
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    state.apply_input_with_platform(InputEvent::Paste("中文.txt\n".into()), &platform);
    assert_eq!(name(&state), "中文.txt");
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(!original.exists());
    assert_eq!(
        fs::read_to_string(documents.join("中文.txt")).unwrap(),
        "keep"
    );
}

#[test]
fn context_menu_shortcuts_work_without_repeating_the_labels() {
    let fixture = FixtureRoot::new("context-shortcut-labels");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    for (key, id) in [
        ("N", "new-folder"),
        ("T", "new-text"),
        ("F5", "refresh"),
        ("F6", "sort"),
        ("O", "options"),
    ] {
        state.apply_input_with_platform(
            InputEvent::Key(KeyInput::with_modifiers(
                InputKey::F(10),
                InputModifiers::SHIFT,
            )),
            &platform,
        );
        let Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) =
            state.to_explorer_view_model().overlay
        else {
            panic!(
                "context menu missing before {key}: screen={:?}, overlay={:?}, notification={:?}",
                state.active_screen(),
                state.to_explorer_view_model().overlay,
                state.to_notification_view_model()
            );
        };
        assert!(
            menu.items
                .iter()
                .any(|item| item.id == id && item.shortcut.is_none())
        );
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
        let overlay = state.to_explorer_view_model().overlay;
        match key {
            "N" | "T" => assert!(matches!(
                overlay,
                Some(ui::ExplorerOverlayViewModel::Name(_))
            )),
            "F5" => assert!(overlay.is_none()),
            "F6" => assert!(matches!(
                overlay,
                Some(ui::ExplorerOverlayViewModel::ContextMenu(_))
            )),
            "O" => assert!(matches!(
                overlay,
                Some(ui::ExplorerOverlayViewModel::Options(_))
            )),
            _ => unreachable!(),
        }
        if overlay.is_some() {
            state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
        }
    }
}

#[test]
fn explorer_options_mark_non_defaults_and_restore_them_without_losing_focus() {
    let fixture = FixtureRoot::new("option-default-markers");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    for key in ["o"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    }
    let options = |state: &ShellSession| match state.to_explorer_view_model().overlay {
        Some(ui::ExplorerOverlayViewModel::Options(options)) => options.options,
        other => panic!("expected options, got {other:?}"),
    };
    assert!(options(&state).iter().all(|option| !option.modified));
    for index in 0..options(&state).len() {
        assert!(options(&state)[index].focused);
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        for (position, option) in options(&state).iter().enumerate() {
            assert_eq!(option.modified, position == index, "{}", option.id);
            assert_eq!(option.focused, position == index, "{}", option.id);
        }
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        assert!(options(&state).iter().all(|option| !option.modified));
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    }
    assert!(options(&state).iter().all(|option| !option.focused));
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(state.to_explorer_view_model().overlay.is_none());
}

#[test]
fn explorer_uses_current_system_account_directories() {
    let fixture = FixtureRoot::new("account-directories");
    let personal = fixture.path().join("personal");
    let second = fixture.path().join("second");
    fs::create_dir_all(second.join("Documents")).unwrap();
    fs::create_dir_all(personal.join("Documents")).unwrap();
    fs::create_dir_all(personal.join("Desktop")).unwrap();
    fs::write(personal.join("Documents/own-file.txt"), "personal").unwrap();
    let platform = mock_platform(fixture.path())
        .with_user_dirs_for_user("AdminUser", Ok(user_dirs(&personal)))
        .with_user_dirs_for_user("SecondUser", Ok(user_dirs(&second)));
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let explorer = state.to_explorer_view_model();
    assert_eq!(
        explorer.current_path,
        personal.join("Documents").to_string_lossy()
    );
    assert!(
        explorer
            .entries
            .iter()
            .any(|entry| entry.name == "own-file.txt")
    );
    for folder in [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Videos",
        "Music",
    ] {
        assert!(
            explorer
                .quick_locations
                .iter()
                .any(|location| location.path == personal.join(folder).to_string_lossy()),
            "{folder}"
        );
    }
    let second_platform = platform.with_current_username("SecondUser");
    initialize_system_profile(&second_platform);
    let mut state = system_home(&second_platform);
    open_home_entry(&mut state, &second_platform, "explorer");
    let explorer = state.to_explorer_view_model();
    assert_eq!(
        explorer.current_path,
        second.join("Documents").to_string_lossy()
    );
    assert!(
        !explorer
            .quick_locations
            .iter()
            .any(|location| Path::new(&location.path).starts_with(&personal))
    );
}

#[test]
fn explorer_remembers_the_closed_folder_and_only_reopens_it_when_enabled() {
    let fixture = FixtureRoot::new("reopen-folder");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let storage = StorageManager::open_from_platform(&platform)
        .unwrap()
        .manager;
    let documents = fixture.path().join("Documents");
    let folder = documents.join("上次打开的文件夹");
    fs::create_dir(&folder).unwrap();

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    assert_eq!(
        state.app_state().explorer_state().unwrap().current_path,
        folder
    );
    state.close_page_instance(state.active_page_id());
    assert_eq!(
        storage.load_explorer_directory("AdminUser").as_ref(),
        Some(&folder)
    );
    assert_eq!(storage.load_explorer_directory("SecondUser"), None);

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(
        state.app_state().explorer_state().unwrap().current_path,
        documents
    );

    let mut config = storage.load_config().unwrap();
    assert!(!config.explorer.reopen_last_directory);
    config.explorer.reopen_last_directory = true;
    storage.save_config(&config).unwrap();

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(
        state.app_state().explorer_state().unwrap().current_path,
        folder
    );
    state.close_page_instance(state.active_page_id());
    fs::remove_dir(&folder).unwrap();

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(
        state.app_state().explorer_state().unwrap().current_path,
        documents
    );
}

#[test]
fn explorer_reports_account_resolution_failure_without_opening_process_directories() {
    let fixture = FixtureRoot::new("missing-account-directories");
    let platform = mock_platform(fixture.path()).with_user_dirs_for_user(
        "AdminUser",
        Err(platform::PlatformError::Native {
            operation: "resolve Linux user home",
            message: "Account removed".into(),
        }),
    );
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert!(state.app_state().explorer_state().is_none());
    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .error
            .unwrap()
            .contains("Account removed")
    );
}

#[test]
fn explorer_prefers_an_existing_personal_directory_when_documents_is_not_a_directory() {
    let fixture = FixtureRoot::new("default-personal-directory");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    fs::remove_dir(fixture.path().join("Documents")).unwrap();
    fs::write(fixture.path().join("Documents"), "not a directory").unwrap();
    fs::create_dir(fixture.path().join("Downloads")).unwrap();
    fs::write(fixture.path().join("Downloads/visible.txt"), "visible").unwrap();
    open_home_entry(&mut state, &platform, "explorer");
    let model = state.to_explorer_view_model();
    assert_eq!(
        model.current_path,
        fixture.path().join("Downloads").to_string_lossy()
    );
    assert!(
        model
            .entries
            .iter()
            .any(|entry| entry.name == "visible.txt")
    );
    assert!(
        model
            .quick_locations
            .iter()
            .any(|location| location.id == "downloads" && location.current)
    );
    assert!(!model.is_trash);
}

#[test]
fn explorer_without_standard_personal_directories_opens_working_directory() {
    let fixture = FixtureRoot::new("default-working-directory");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    fs::remove_dir(fixture.path().join("Documents")).unwrap();
    let working_directory = std::env::current_dir().unwrap();
    open_home_entry(&mut state, &platform, "explorer");
    let model = state.to_explorer_view_model();
    assert_eq!(model.current_path, working_directory.to_string_lossy());
    assert_eq!(
        state.to_shell_chrome_view_model().status.status,
        i18n::tr!(
            "shell-explorer-default-directory-fallback",
            path = working_directory.display().to_string()
        )
    );
    assert!(!model.is_trash);
    assert!(
        model
            .quick_locations
            .iter()
            .all(|location| !location.current)
    );
    assert!(state.app_state().explorer_state().unwrap().error.is_none());
    assert_ne!(
        state.app_state().explorer_state().unwrap().current_path,
        platform.app_paths().unwrap().data_path()
    );
}

#[test]
fn explorer_arrow_history_and_toolbar_keys_perform_actions() {
    let fixture = FixtureRoot::new("toolbar-keys");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let folder = documents.join("folder");
    fs::create_dir(&folder).unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    for key in ["Enter"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    }
    assert_eq!(
        state.to_explorer_view_model().current_path,
        folder.to_string_lossy()
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Left"), &platform);
    assert_eq!(
        state.to_explorer_view_model().current_path,
        documents.to_string_lossy()
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Right"), &platform);
    assert_eq!(
        state.to_explorer_view_model().current_path,
        folder.to_string_lossy()
    );

    fs::write(folder.join("selected.txt"), "text").unwrap();
    state.apply_input_with_platform(InputEvent::from_key_label("F5"), &platform);
    assert_eq!(
        state.to_explorer_view_model().entries[0].name,
        "selected.txt"
    );
    for key in ["F2", "N"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
        assert!(matches!(
            state.to_explorer_view_model().overlay,
            Some(ui::ExplorerOverlayViewModel::Name(_))
        ));
        state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("F6"), &platform);
    assert!(matches!(
        state.to_explorer_view_model().overlay,
        Some(ui::ExplorerOverlayViewModel::ContextMenu(_))
    ));
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("o"), &platform);
    assert!(matches!(
        state.to_explorer_view_model().overlay,
        Some(ui::ExplorerOverlayViewModel::Options(_))
    ));
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    assert!(state.to_notification_view_model().is_some());
    assert!(
        folder.join("selected.txt").exists(),
        "delete still requires confirmation"
    );
}

#[test]
fn login_can_open_explorer_and_search_current_directory() {
    let fixture = FixtureRoot::new("open-search");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents").join("alpha.txt"), "alpha").expect("alpha");
    fs::write(fixture.path().join("Documents").join("beta.txt"), "beta").expect("beta");
    let mut state = system_home(&platform);

    open_home_entry(&mut state, &platform, "explorer");

    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.focused_component(), ShellComponent::Explorer);
    assert_eq!(state.to_explorer_view_model().entries.len(), 2);

    state.apply_input_with_platform(InputEvent::from_key_label("/"), &platform);
    type_text(&mut state, &platform, "alp");
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);

    let explorer = state.to_explorer_view_model();
    assert_eq!(explorer.entries.len(), 1);
    assert_eq!(explorer.entries[0].name, "alpha.txt");
    assert_eq!(
        explorer.search.as_ref().map(|search| search.query.as_str()),
        Some("alp")
    );
}

#[test]
fn escape_clears_explorer_transient_actions_before_location_history() {
    use ui::ExplorerToolbarAction as Action;

    let fixture = FixtureRoot::new("explorer-escape-priority");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let nested = documents.join("nested");
    fs::create_dir(&nested).unwrap();
    for file in ["alpha.txt", "beta.txt", "office.txt"] {
        fs::write(nested.join(file), "file").unwrap();
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    let first = first_entry_coordinates(&state);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, first),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
    assert_eq!(
        Path::new(&state.to_explorer_view_model().current_path),
        nested
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, first), &platform);
    for key in ["/", "a", "Enter"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    }
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    for action in [
        Action::New,
        Action::Copy,
        Action::Cut,
        Action::SelectionMode,
        Action::Delete,
        Action::Menu,
    ] {
        state.apply_input_with_platform(InputEvent::key(InputKey::Tab), &platform);
        assert_eq!(
            state.to_explorer_view_model().focus,
            ui::ExplorerFocus::Toolbar(action)
        );
    }
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    let Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) =
        state.to_explorer_view_model().overlay
    else {
        panic!("More menu");
    };
    assert!(menu.centered);
    assert_eq!(
        menu.items[..3]
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["sort", "properties", "options"]
    );
    for (selected, searched, files) in [(2, true, 2), (0, true, 2), (0, false, 3)] {
        state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
        let model = state.to_explorer_view_model();
        assert_eq!(Path::new(&model.current_path), nested);
        assert!(model.overlay.is_none());
        assert_eq!(model.selected_count, selected);
        assert_eq!(model.search.is_some(), searched);
        assert_eq!(model.entries.len(), files);
    }
    for _ in 0..2 {
        state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert_eq!(
            Path::new(&state.to_explorer_view_model().current_path),
            documents
        );
    }
}

#[test]
fn tab_visits_each_visible_control_without_changing_directory_or_selection() {
    let fixture = FixtureRoot::new("explorer-tab-order");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(
        fixture.path().join("Documents/selected.txt"),
        "keep selection",
    )
    .unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let model = state.to_explorer_view_model();
    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Explorer layout");
    };
    let targets = ui::explorer_layout(main, &model).focus_targets(&model);
    let files = targets
        .iter()
        .position(|(focus, _)| *focus == ui::ExplorerFocus::Files)
        .unwrap();
    assert_eq!(targets[files - 1].0, ui::ExplorerFocus::Sidebar);
    assert_eq!(model.focus, ui::ExplorerFocus::Files);
    for (label, reverse) in [("Tab", false), ("Shift+Tab", true)] {
        for step in 1..=targets.len() {
            state.apply_input_with_platform(InputEvent::from_key_label(label), &platform);
            let next = if reverse {
                files + targets.len() - step
            } else {
                files + step
            };
            let current = state.to_explorer_view_model();
            assert_eq!(current.focus, targets[next % targets.len()].0);
            assert_eq!(current.current_path, model.current_path);
            assert_eq!(current.entries, model.entries);
        }
    }
}

#[test]
fn sidebar_arrows_leave_the_directory_open_until_enter() {
    let fixture = FixtureRoot::new("quick-location-keyboard");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let initial = state.to_explorer_view_model().current_path;
    state.apply_input_with_platform(InputEvent::from_key_label("Shift+Tab"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    let explorer = state.to_explorer_view_model();
    assert_eq!(explorer.focus, ui::ExplorerFocus::Sidebar);
    let location = &explorer.quick_locations[explorer.quick_location_focus.unwrap()];
    assert_eq!(
        location.kind,
        file_service::ExplorerQuickLocationKind::Trash
    );
    assert_eq!(explorer.current_path, initial);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(state.to_explorer_view_model().is_trash);
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.to_explorer_view_model().current_path, initial);
}

#[test]
fn tab_does_not_navigate_when_explorer_sidebar_is_not_rendered() {
    let fixture = FixtureRoot::new("quick-location-tab-hidden");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let initial = state.to_explorer_view_model().current_path;

    state.apply_input_with_platform(
        InputEvent::Resize {
            width: 95,
            height: 40,
        },
        &platform,
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Tab"), &platform);

    assert_ne!(
        state.to_explorer_view_model().focus,
        ui::ExplorerFocus::Sidebar
    );
    assert_eq!(state.to_explorer_view_model().current_path, initial);
}

#[test]
fn narrowing_explorer_restores_file_focus_when_the_sidebar_disappears() {
    let fixture = FixtureRoot::new("explorer-resize-sidebar-focus");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    for name in ["first.txt", "second.txt"] {
        fs::write(fixture.path().join("Documents").join(name), name).unwrap();
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let (width, height) = state.terminal_size();
    state.apply_input_with_platform(InputEvent::key(InputKey::Home), &platform);
    let initial = state.to_explorer_view_model();
    assert_eq!(initial.selected_entry().unwrap().name, "first.txt");

    state.apply_input_with_platform(InputEvent::from_key_label("Shift+Tab"), &platform);
    assert_eq!(
        state.to_explorer_view_model().focus,
        ui::ExplorerFocus::Sidebar
    );
    state.apply_input_with_platform(InputEvent::Resize { width: 95, height }, &platform);
    let narrowed = state.to_explorer_view_model();
    assert_eq!(narrowed.focus, ui::ExplorerFocus::Files);
    assert_eq!(narrowed.current_path, initial.current_path);
    assert_eq!(narrowed.entries, initial.entries);

    state.apply_input_with_platform(InputEvent::key(InputKey::Down), &platform);
    assert_eq!(
        state
            .to_explorer_view_model()
            .selected_entry()
            .unwrap()
            .name,
        "second.txt"
    );
    state.apply_input_with_platform(InputEvent::Resize { width, height }, &platform);
    assert_eq!(
        state.to_explorer_view_model().focus,
        ui::ExplorerFocus::Files
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Shift+Tab"), &platform);
    let widened = state.to_explorer_view_model();
    assert_eq!(widened.focus, ui::ExplorerFocus::Sidebar);
    assert_eq!(widened.selected_entry().unwrap().name, "second.txt");
    assert_eq!(widened.current_path, initial.current_path);
}

#[test]
fn resized_explorer_waits_for_release_before_opening_a_quick_location() {
    let fixture = FixtureRoot::new("explorer-resize-sidebar-tap");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let pictures = fixture.path().join("Pictures");
    fs::create_dir(&pictures).unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let bounds = Rect::new(0, 0, 128, 36);
    state.apply_input_with_platform(
        InputEvent::Resize {
            width: bounds.width,
            height: bounds.height,
        },
        &platform,
    );

    let initial = state.to_explorer_view_model();
    let index = initial
        .quick_locations
        .iter()
        .position(|location| location.path == pictures.to_string_lossy() && location.enabled)
        .unwrap();
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(bounds) else {
        panic!("Explorer layout");
    };
    let layout = ui::explorer_layout(main, &initial);
    let location = layout
        .quick_locations
        .iter()
        .find(|location| location.index == index)
        .unwrap();
    let point = (location.area.x + 1, location.area.y);
    let outside = (layout.table_body.x, layout.table_body.y);

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, point),
        &platform,
    );
    assert_eq!(
        state.to_explorer_view_model().current_path,
        initial.current_path
    );
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, outside),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    assert_eq!(
        state.to_explorer_view_model().current_path,
        initial.current_path
    );

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, point),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    assert_eq!(
        Path::new(&state.to_explorer_view_model().current_path),
        pictures
    );
}

#[test]
fn disabled_quick_location_is_skipped_and_mouse_activation_is_ignored() {
    let fixture = FixtureRoot::new("quick-location-disabled");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let downloads = fixture.path().join("Downloads");
    fs::create_dir(fixture.path().join("Pictures")).expect("Pictures quick location");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");

    let model = state.to_explorer_view_model();
    let disabled_index = model
        .quick_locations
        .iter()
        .position(|location| location.path == downloads.to_string_lossy())
        .expect("Downloads quick location");
    assert!(!model.quick_locations[disabled_index].enabled);
    let pictures = fixture
        .path()
        .join("Pictures")
        .to_string_lossy()
        .into_owned();

    state.apply_input_with_platform(InputEvent::from_key_label("Shift+Tab"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    let model = state.to_explorer_view_model();
    assert_eq!(
        model.quick_locations[model.quick_location_focus.unwrap()].path,
        pictures
    );
    assert_ne!(model.current_path, pictures);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert_eq!(state.to_explorer_view_model().current_path, pictures);

    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("disabled quick location test requires a full layout");
    };
    let layout = ui::explorer_layout(main, &state.to_explorer_view_model());
    let disabled = layout
        .quick_locations
        .iter()
        .find(|location| location.index == disabled_index)
        .expect("visible disabled quick location");
    let coordinates = (disabled.area.x.saturating_add(1), disabled.area.y);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, coordinates),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, coordinates),
        &platform,
    );
    assert_eq!(state.to_explorer_view_model().current_path, pictures);
}

#[test]
fn mouse_single_click_selects_and_double_click_opens_file() {
    let fixture = FixtureRoot::new("mouse-open");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let target = fixture.path().join("Documents").join("alpha.txt");
    fs::write(&target, "alpha").expect("alpha");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let first_entry = first_entry_coordinates(&state);

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, first_entry),
        &platform,
    );
    assert_eq!(
        state
            .to_explorer_view_model()
            .selected_entry()
            .map(|entry| entry.name.as_str()),
        Some("alpha.txt")
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, first_entry),
        &platform,
    );
    let nearby = (first_entry.0 + 1, first_entry.1);
    state.apply_input_with_platform(InputEvent::mouse_moved(nearby), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, nearby),
        &platform,
    );
    drive_editor_tasks_until_idle(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    let editor = state.to_editor_view_model();
    assert_eq!(editor.file_name, "alpha.txt");
    assert_eq!(
        editor.path_hint.as_deref(),
        Some(target.to_string_lossy().as_ref())
    );
    assert_eq!(editor.source_lines.join("\n"), "alpha");
}

#[test]
fn default_rust_suffix_opens_in_editor_from_explorer() {
    let fixture = FixtureRoot::new("default-editor-rust-suffix");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let target = fixture.path().join("Documents").join("main.rs");
    fs::write(&target, "fn main() {}\n").unwrap();

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    for key in ["Enter"] {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    }
    drive_editor_tasks_until_idle(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(state.to_editor_view_model().file_name, "main.rs");
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(path) if path == &target))
    );
}

#[test]
fn configured_suffix_opens_in_editor_from_explorer() {
    let fixture = FixtureRoot::new("configured-editor-suffix");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let storage = StorageManager::open(platform.app_paths().expect("app paths"))
        .expect("storage")
        .manager;
    let mut config = storage.load_config().expect("config");
    config.editor.explorer_open_extensions = vec!["rs".to_string()];
    storage.save_config(&config).expect("save config");
    let target = fixture.path().join("Documents").join("main.RS");
    fs::write(&target, "fn main() {}\n").expect("rust source");

    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    drive_editor_tasks_until_idle(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(state.to_editor_view_model().file_name, "main.RS");
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(path) if path == &target))
    );
}

#[test]
fn explorer_opens_document_and_image_previews_with_pre_office_defaults() {
    for (name, bytes, valid) in [
        (
            "报告.DoCx",
            include_bytes!("fixtures/editor/preview.docx").as_slice(),
            true,
        ),
        (
            "库存.XLSX",
            include_bytes!("fixtures/editor/preview.xlsx").as_slice(),
            true,
        ),
        ("损坏.docx", b"invalid document".as_slice(), false),
        ("损坏.xlsx", b"invalid workbook".as_slice(), false),
        (
            "旧版.DoC",
            include_bytes!("../../document-engine/tests/fixtures/office_preview/inspection.doc")
                .as_slice(),
            true,
        ),
        (
            "色块.PnG",
            include_bytes!("fixtures/editor/red-blue.png").as_slice(),
            true,
        ),
        (
            "色块.HEIC",
            include_bytes!("fixtures/editor/red-blue.heic").as_slice(),
            true,
        ),
        ("损坏.png", b"invalid image".as_slice(), false),
        ("损坏.heic", b"\0\0\0\x18ftypheic".as_slice(), false),
    ] {
        for double_click in [true, false] {
            let fixture = FixtureRoot::new("pre-office-explorer");
            let platform = mock_platform(fixture.path()).with_kind(PlatformKind::Macos);
            initialize_system_profile(&platform);
            let layout = storage::StorageLayout::from_app_paths(&platform.app_paths().unwrap());
            fs::write(
                layout.config_path,
                include_str!("../../storage/tests/fixtures/pre-office-editor.toml"),
            )
            .unwrap();
            fs::write(fixture.path().join("Documents").join(name), bytes).unwrap();
            let mut state = system_home(&platform);
            open_home_entry(&mut state, &platform, "explorer");

            if double_click {
                let point = first_entry_coordinates(&state);
                for _ in 0..2 {
                    state.apply_input_with_platform(
                        InputEvent::mouse_down(PointerButton::Left, point),
                        &platform,
                    );
                    state.apply_input_with_platform(
                        InputEvent::mouse_up(PointerButton::Left, point),
                        &platform,
                    );
                }
            } else {
                state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
            }
            drive_editor_tasks_until_idle(&mut state, &platform);

            assert!(
                !platform.calls().iter().any(|call| matches!(
                    call,
                    MockCall::OpenPath(_) | MockCall::OpenWith { .. } | MockCall::OpenUri(_)
                )),
                "system opened {name}, double_click={double_click}"
            );
            if valid {
                assert_eq!(state.active_screen(), ShellScreen::Editor);
                let editor = state.to_editor_view_model();
                assert_eq!(editor.file_name, name);
                assert_eq!(editor.mode, ui::EditorMode::Rich);
                assert!(editor.read_only);
            } else {
                let error = state.to_shell_chrome_view_model().status.error.unwrap();
                assert!(
                    error.contains(if name.ends_with(".png") || name.ends_with(".heic") {
                        "Could not preview this image"
                    } else {
                        "Office conversion failed"
                    }),
                    "{name}: {error}"
                );
            }
        }
    }
}

#[test]
fn mouse_double_click_on_first_rendered_row_does_not_open_second_entry() {
    let fixture = FixtureRoot::new("mouse-row-offset");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let alpha = fixture.path().join("Documents").join("alpha.txt");
    let beta = fixture.path().join("Documents").join("beta.txt");
    fs::write(&alpha, "alpha").expect("alpha");
    fs::write(&beta, "beta").expect("beta");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let first_entry = first_entry_coordinates(&state);

    let adjacent = (first_entry.0, first_entry.1 + 1);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, adjacent),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, adjacent),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, first_entry),
        &platform,
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, first_entry),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, first_entry),
        &platform,
    );
    drive_editor_tasks_until_idle(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    let editor = state.to_editor_view_model();
    assert_eq!(editor.file_name, "alpha.txt");
    assert_eq!(
        editor.path_hint.as_deref(),
        Some(alpha.to_string_lossy().as_ref())
    );
    assert_eq!(editor.source_lines.join("\n"), "alpha");
}

#[test]
fn mouse_modifiers_select_ranges_and_toggle_files_without_opening_them() {
    let fixture = FixtureRoot::new("mouse-multiselect");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    for index in 0..6 {
        fs::write(
            fixture
                .path()
                .join("Documents")
                .join(format!("file-{index}.txt")),
            "test",
        )
        .unwrap();
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(Rect::new(0, 0, 120, 40))
    else {
        panic!("full layout");
    };
    let layout = ui::explorer_layout(main, &state.to_explorer_view_model());
    let click = |state: &mut ShellSession, index: usize, modifiers| {
        let row = layout
            .rows
            .iter()
            .find(|row| row.index == index)
            .unwrap()
            .area;
        for kind in [
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
        ] {
            let input = shell::crossterm_event_to_input(crossterm::event::Event::Mouse(
                crossterm::event::MouseEvent {
                    kind,
                    column: row.x + 2,
                    row: row.y,
                    modifiers,
                },
            ));
            state.apply_input_with_platform(input, &platform);
        }
    };
    let selected = |state: &ShellSession| {
        state
            .to_explorer_view_model()
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.selected.then_some(i))
            .collect::<Vec<_>>()
    };
    use crossterm::event::KeyModifiers as Mods;
    click(&mut state, 1, Mods::NONE);
    click(&mut state, 4, Mods::SHIFT);
    assert_eq!(selected(&state), vec![1, 2, 3, 4]);
    click(&mut state, 0, Mods::SHIFT);
    assert_eq!(selected(&state), vec![0, 1]);
    click(&mut state, 4, Mods::CONTROL);
    assert_eq!(selected(&state), vec![0, 1, 4]);
    click(&mut state, 1, Mods::CONTROL);
    assert_eq!(selected(&state), vec![0, 4]);
    click(&mut state, 3, Mods::CONTROL | Mods::SHIFT);
    assert_eq!(selected(&state), vec![0, 1, 2, 3, 4]);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(_)))
    );
}

#[test]
fn context_menu_can_be_dismissed_without_changing_selection_or_operated_by_keyboard() {
    let fixture = FixtureRoot::new("context-menu-interaction");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents/alpha.txt"), "test").unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let entry = first_entry_coordinates(&state);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, entry),
        &platform,
    );
    assert_eq!(
        state.active_popup().map(|popup| popup.owner),
        Some(Some(ShellComponent::Explorer))
    );
    let model = state.to_explorer_view_model();
    assert_eq!(
        model.selected_entry().map(|entry| entry.name.as_str()),
        Some("alpha.txt")
    );
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(Rect::new(0, 0, 120, 40))
    else {
        panic!("full layout");
    };
    let layout = ui::explorer_layout(main, &model);
    let overlay = layout.overlay.unwrap().area;
    let blank = main
        .positions()
        .find(|p| !overlay.contains(*p) && p.y > entry.1 + 1)
        .unwrap();
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, (blank.x, blank.y)),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, (blank.x, blank.y)),
        &platform,
    );
    assert!(state.active_popup().is_none());
    assert!(state.to_explorer_view_model().overlay.is_none());
    assert_eq!(state.focused_component(), ShellComponent::Explorer);
    assert_eq!(
        state.to_explorer_view_model().selected_count,
        model.selected_count
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, entry),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(state.active_popup().is_none());
    assert!(state.to_explorer_view_model().entry_presentations[0].cut);
}

#[test]
fn normal_directory_click_release_does_not_start_a_drag_move() {
    let fixture = FixtureRoot::new("click-release");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let folder = fixture.path().join("Documents").join("folder");
    fs::create_dir(&folder).expect("folder");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    let first_entry = first_entry_coordinates(&state);

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, first_entry),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, first_entry),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, first_entry),
        &platform,
    );

    let explorer = state.to_explorer_view_model();
    assert!(folder.is_dir());
    assert!(explorer.operation.is_none());
    assert!(state.to_shell_chrome_view_model().status.error.is_none());
}

#[test]
fn explorer_scrollbar_thumb_drags_to_the_end_without_starting_a_file_drag() {
    let fixture = FixtureRoot::new("scrollbar-drag");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    for index in 0..80 {
        fs::write(
            documents.join(format!("file-{index:03}.txt")),
            index.to_string(),
        )
        .expect("overflowing Explorer fixture");
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");

    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Explorer scrollbar test requires a full layout");
    };
    let layout = ui::explorer_layout(main, &state.to_explorer_view_model());
    let scrollbar = layout.scrollbar.expect("overflowing Explorer scrollbar");
    let grab = (
        scrollbar.thumb.x,
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let bottom = (
        scrollbar.track.x,
        scrollbar.track.bottom().saturating_sub(1),
    );

    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, bottom),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, bottom), &platform);

    let model = state.to_explorer_view_model();
    let final_layout = ui::explorer_layout(main, &model);
    assert!(!model.viewport_follows_focus);
    assert_eq!(
        final_layout.visible_start,
        model
            .entries
            .len()
            .saturating_sub(final_layout.visible_capacity)
    );

    fs::rename(
        documents.join("file-079.txt"),
        documents.join("updated.txt"),
    )
    .unwrap();
    state.apply_input_with_platform(InputEvent::key(InputKey::F(5)), &platform);
    let refreshed = state.to_explorer_view_model();
    assert!(
        refreshed
            .entries
            .iter()
            .any(|row| row.name == "updated.txt")
    );
    assert!(!refreshed.viewport_follows_focus);
    let refreshed_layout = ui::explorer_layout(main, &refreshed);
    assert_eq!(refreshed_layout.visible_start, final_layout.visible_start);

    let scrollbar = refreshed_layout
        .scrollbar
        .expect("Explorer scrollbar after dragging down");
    let grab = (
        scrollbar.thumb.x,
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let top = (scrollbar.track.x, scrollbar.track.y);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(InputEvent::mouse_drag(PointerButton::Left, top), &platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, top), &platform);

    let model = state.to_explorer_view_model();
    assert_eq!(ui::explorer_layout(main, &model).visible_start, 0);
    assert!(model.operation.is_none());
    assert!(state.to_shell_chrome_view_model().status.error.is_none());
}

#[test]
fn admin_batch_adds_launcher_targets_and_high_risk_launch_requires_confirmation() {
    let fixture = FixtureRoot::new("launcher-context");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let executable = fixture.path().join("Documents").join("program.exe");
    let script = fixture.path().join("Documents").join("script.cmd");
    fs::write(&executable, "program").expect("executable");
    fs::write(&script, "echo launcher").expect("script");
    let mut state = system_home(&platform);

    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    let first_entry = first_entry_coordinates(&state);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, first_entry),
        &platform,
    );

    let explorer = state.to_explorer_view_model();
    let menu = match explorer.overlay.as_ref() {
        Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) => menu,
        other => panic!("expected Explorer context menu, got {other:?}"),
    };
    assert!(menu.items.iter().any(|item| {
        item.id == "add-to-launcher"
            && item.label == "Add to Launcher"
            && item.shortcut.is_none()
            && item.enabled
    }));

    state.apply_input_with_platform(InputEvent::from_key_label("a"), &platform);
    assert!(state.active_popup().is_none());
    assert_eq!(
        state.last_command(),
        Some(&ShellCommand::ExplorerAddToLauncher)
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);

    state.apply_input_with_platform(InputEvent::from_key_label("a"), &platform);
    assert_eq!(
        state.last_command(),
        Some(&ShellCommand::ExplorerAddToLauncher)
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);

    state.close_page_instance(state.active_page_id());
    open_home_entry(&mut state, &platform, "launcher");
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert_eq!(state.focused_component(), ShellComponent::Launcher);
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);

    let launcher = state.to_launcher_view_model();
    let built_in_count = launcher
        .items
        .iter()
        .filter(|item| item.is_builtin())
        .count();
    assert_eq!(launcher.items.len(), built_in_count + 2);
    let executable_id = launcher
        .items
        .iter()
        .find(|item| item.name == "program.exe")
        .unwrap()
        .id
        .clone();
    let script_id = launcher
        .items
        .iter()
        .find(|item| item.name == "script.cmd")
        .unwrap()
        .id
        .clone();
    assert_eq!(launcher.items[0].id, launch_service::COMMAND_LINE_ID);
    assert!(launcher.items[0].is_builtin());
    assert_eq!(launcher.items[1].id, launch_service::EDITOR_ID);
    assert!(launcher.items[1].is_builtin());
    assert!(
        launcher
            .items
            .iter()
            .all(|item| { item.status == ui::LauncherItemStatus::Ready })
    );
    assert_eq!(
        launcher
            .toolbar
            .iter()
            .map(|button| button.action)
            .collect::<Vec<_>>(),
        vec![
            ui::LauncherToolbarAction::Open,
            ui::LauncherToolbarAction::Refresh,
            ui::LauncherToolbarAction::ToggleView,
            ui::LauncherToolbarAction::RunSettings,
            ui::LauncherToolbarAction::Organize,
        ]
    );

    state.apply_input_with_platform(InputEvent::from_key_label("F2"), &platform);
    let launcher = state.to_launcher_view_model();
    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Launcher drag test requires the full shell layout");
    };
    let area_for_id = |layout: &ui::LauncherLayout, model: &ui::LauncherViewModel, id: &str| {
        let index = model
            .items
            .iter()
            .position(|item| item.id == id)
            .expect("application ID");
        layout
            .items
            .iter()
            .find(|item| item.index == index)
            .expect("selected applications stay visible")
            .area
    };
    let layout = ui::launcher_layout(main, &launcher);
    let source = area_for_id(&layout, &launcher, &executable_id);
    let destination = area_for_id(&layout, &launcher, &script_id);
    let source_point = (
        source.x.saturating_add(source.width / 2),
        source.y.saturating_add(1),
    );
    let after_destination = (
        destination.right().saturating_sub(1),
        destination.y.saturating_add(1),
    );
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, source_point),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, after_destination),
        &platform,
    );
    let dragging = state.to_launcher_view_model();
    assert_eq!(
        dragging
            .drop_target
            .map(ui::LauncherDropTarget::insertion_index),
        Some(built_in_count + 2)
    );
    assert!(
        ui::launcher_layout(main, &dragging)
            .drop_indicator
            .is_some()
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, after_destination),
        &platform,
    );
    assert_eq!(
        state
            .to_launcher_view_model()
            .items
            .iter()
            .filter(|item| !item.is_builtin())
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["script.cmd", "program.exe"]
    );

    let launcher = state.to_launcher_view_model();
    let layout = ui::launcher_layout(main, &launcher);
    let source = area_for_id(&layout, &launcher, &executable_id);
    let destination = area_for_id(&layout, &launcher, &script_id);
    let source_point = (
        source.x.saturating_add(source.width / 2),
        source.y.saturating_add(1),
    );
    let before_destination = (destination.x, destination.y.saturating_add(1));
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, source_point),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, before_destination),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, before_destination),
        &platform,
    );
    let launcher = state.to_launcher_view_model();
    assert_eq!(
        launcher
            .items
            .iter()
            .filter(|item| !item.is_builtin())
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["program.exe", "script.cmd"]
    );
    assert!(
        !platform.calls().iter().any(|call| {
            matches!(call, MockCall::OpenPath(path) if path == &executable || path == &script)
        }),
        "dragging must not launch either application"
    );

    let layout = ui::launcher_layout(main, &launcher);
    state.apply_input_with_platform(InputEvent::from_key_label("F2"), &platform);
    let executable_area = area_for_id(&layout, &launcher, &executable_id);
    let executable_point = (executable_area.x + 1, executable_area.y + 1);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, executable_point),
        &platform,
    );
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| { matches!(call, MockCall::OpenPath(path) if path == &executable) })
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, executable_point),
        &platform,
    );
    assert_eq!(
        platform
            .calls()
            .iter()
            .filter(|call| { matches!(call, MockCall::OpenPath(path) if path == &executable) })
            .count(),
        1
    );
    let storage = StorageManager::open(platform.app_paths().expect("app paths"))
        .expect("storage")
        .manager;
    assert_eq!(
        storage
            .load_config()
            .expect("Launcher order")
            .launcher
            .entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        launcher
            .items
            .iter()
            .filter(|item| !item.is_builtin())
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>()
    );

    state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
    assert_eq!(
        state.to_launcher_view_model().view_mode,
        ui::LauncherViewMode::Details
    );
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    assert_eq!(
        state
            .to_launcher_view_model()
            .selected_item()
            .map(|item| item.name.as_str()),
        Some("script.cmd")
    );
    let model = state.to_launcher_view_model();
    let layout = ui::launcher_layout(main, &model);
    let script_area = layout.items.last().unwrap().area;
    let script_point = (script_area.x + 1, script_area.y);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, script_point),
        &platform,
    );
    assert!(state.to_launcher_view_model().confirmation.is_none());
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, script_point),
        &platform,
    );
    assert!(state.to_launcher_view_model().confirmation.is_some());
    assert!(!platform.calls().iter().any(|call| {
        matches!(call, MockCall::OpenPath(path) if path.file_name().is_some_and(|name| name == "script.cmd"))
    }));

    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(state.to_launcher_view_model().confirmation.is_none());
    assert!(platform.calls().iter().any(|call| {
        matches!(call, MockCall::OpenPath(path) if path.file_name().is_some_and(|name| name == "script.cmd"))
    }));

    let storage = StorageManager::open(platform.app_paths().expect("app paths"))
        .expect("storage")
        .manager;
    let persisted = storage.load_state().expect("Launcher view state");
    assert!(
        persisted
            .values
            .iter()
            .any(|(key, value)| { key.starts_with("launcher.view.") && value == "details" })
    );
}

#[test]
fn delete_key_moves_selection_to_system_trash() {
    let fixture = FixtureRoot::new("delete-trash");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let target = fixture.path().join("Documents").join("alpha.txt");
    fs::write(&target, "alpha").expect("alpha");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");

    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    let confirmation = state
        .to_notification_view_model()
        .expect("delete confirmation");
    assert!(confirmation.title.contains("Delete"));
    let (width, height) = state.terminal_size();
    let ui::ShellLayout::Full { main, .. } =
        ui::compute_shell_layout(Rect::new(0, 0, width, height))
    else {
        panic!("Explorer uses the full shell layout");
    };
    assert!(
        ui::explorer_layout(main, &state.to_explorer_view_model())
            .overlay
            .is_none(),
        "the global delete confirmation must not also render a legacy Explorer dialog"
    );
    state.apply_input_with_platform(InputEvent::from_key_label("y"), &platform);

    let deleted = platform
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            MockCall::MoveToTrash(paths) => Some(paths),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(deleted, vec![vec![target.clone()]]);
    let explorer = state.to_explorer_view_model();
    assert!(state.to_notification_view_model().is_none());
    assert!(explorer.operation.is_none());
    assert!(
        target.exists(),
        "the mock platform must not mutate the filesystem"
    );
    let storage = prepare_shell_startup(&platform)
        .expect("startup")
        .storage_manager
        .expect("storage");
    assert!(storage.load_trash().expect("trash").records.is_empty());
}

#[test]
fn failed_system_trash_delete_reports_a_stable_operation_error() {
    let fixture = FixtureRoot::new("delete-confirm-failure");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let target = fixture.path().join("Documents").join("alpha.txt");
    fs::write(&target, "alpha").expect("alpha");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    platform.set_move_to_trash_result(Err(platform::PlatformError::Native {
        operation: "move to system Trash",
        message: "injected system Trash failure".to_string(),
    }));

    state.apply_input_with_platform(InputEvent::from_key_label("y"), &platform);
    drive_explorer_tasks_until(&mut state, &platform, |state| {
        let explorer = state.to_explorer_view_model();
        state.to_notification_view_model().is_none()
            && explorer.operation.is_none()
            && state
                .to_shell_chrome_view_model()
                .status
                .error
                .as_deref()
                .is_some_and(|error| {
                    error.contains("failed") || error.contains("error") || error.contains("missing")
                })
    });
    let reported_error = state
        .to_shell_chrome_view_model()
        .status
        .error
        .expect("failed background delete should report an Explorer error");
    assert!(reported_error.contains("injected system Trash failure"));
    assert!(target.exists(), "a failed delete must preserve the source");
    assert!(state.to_notification_view_model().is_none());
    while state.take_notification_response().is_some() {}

    for input in [
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Char('y'),
            InputModifiers {
                control: true,
                ..InputModifiers::none()
            },
            InputPhase::Press,
        )),
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Enter,
            InputModifiers::none(),
            InputPhase::Repeat,
        )),
    ] {
        state.apply_input_with_platform(input, &platform);
        assert_eq!(
            state.to_shell_chrome_view_model().status.error.as_deref(),
            Some(reported_error.as_str())
        );
        assert_eq!(state.take_notification_response(), None);
    }
}

#[test]
fn explorer_alert_survives_selection_and_resolves_on_success_or_close() {
    let fixture = FixtureRoot::new("alert-lifecycle");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    state.notify_alert_with_key(
        "test.unrelated",
        "Unrelated warning",
        NotificationTone::Warning,
    );

    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(
        state.to_shell_chrome_view_model().status.error.as_deref(),
        Some("Unrelated warning")
    );

    state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
    let failed = state.to_shell_chrome_view_model();
    assert!(
        failed
            .status
            .error
            .as_deref()
            .is_some_and(|message| message.contains("clipboard is empty"))
    );
    assert_eq!(failed.status.alert_tone, NotificationTone::Error);
    let error = state.language_snapshot().render_text(
        state
            .app_state()
            .explorer_state()
            .unwrap()
            .error
            .as_ref()
            .unwrap(),
    );
    assert!(error.contains("clipboard is empty"));
    assert!(failed.status.full_message().contains(&error));
    for input in [
        InputEvent::Tick,
        InputEvent::from_key_label("Down"),
        InputEvent::Tick,
    ] {
        state.apply_input_with_platform(input, &platform);
        let status = state.to_shell_chrome_view_model().status.full_message();
        assert!(status.contains(&error), "error was replaced by {status:?}");
    }

    state.apply_input_with_platform(InputEvent::from_key_label("h"), &platform);
    let recovered = state.to_shell_chrome_view_model();
    assert_eq!(recovered.status.error.as_deref(), Some("Unrelated warning"));
    assert_eq!(recovered.status.alert_tone, NotificationTone::Warning);
    assert!(!recovered.status.full_message().contains(&error));

    state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .error
            .as_deref()
            .is_some_and(|message| message.contains("clipboard is empty"))
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    state.close_page_instance(state.active_page_id());
    let closed = state.to_shell_chrome_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert_eq!(closed.status.error.as_deref(), Some("Unrelated warning"));
    assert_eq!(closed.status.alert_tone, NotificationTone::Warning);
}

fn initialize_system_profile(platform: &MockPlatform) {
    let username = platform.current_username().expect("fixture username");
    StorageManager::open_from_platform(platform)
        .expect("fixture storage")
        .manager
        .update_profile(&username, |profile| {
            profile.appearance.icon_display_mode = storage::IconDisplayMode::Ascii;
        })
        .expect("fixture profile");
}

fn system_home(platform: &MockPlatform) -> ShellSession {
    let startup = prepare_shell_startup(platform).expect("startup");
    let state = ShellSession::new_with_startup(default_config(), (120, 40), startup);
    assert_eq!(state.active_screen(), ShellScreen::Home);
    state
}

fn type_text(state: &mut ShellSession, platform: &MockPlatform, text: &str) {
    for character in text.chars() {
        state
            .apply_input_with_platform(InputEvent::from_key_label(character.to_string()), platform);
    }
}

fn ctrl_key(character: char) -> InputEvent {
    InputEvent::Key(KeyInput::with_phase(
        InputKey::Char(character),
        InputModifiers {
            control: true,
            ..InputModifiers::none()
        },
        InputPhase::Press,
    ))
}

fn modified_key(key: InputKey, control: bool, shift: bool) -> InputEvent {
    InputEvent::Key(KeyInput::with_phase(
        key,
        InputModifiers {
            control,
            shift,
            ..InputModifiers::none()
        },
        InputPhase::Press,
    ))
}

#[test]
fn keyboard_selection_supports_pages_focus_invert_and_clear() {
    let fixture = FixtureRoot::new("keyboard-selection");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    for index in 0..80 {
        fs::write(
            fixture
                .path()
                .join(format!("Documents/file-{index:03}.txt")),
            "data",
        )
        .unwrap();
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(modified_key(InputKey::Down, true, false), &platform);
    let model = state.to_explorer_view_model();
    assert_eq!(model.selected_index, Some(1));
    assert!(model.entries[0].selected);
    assert!(!model.entries[1].selected);
    state.apply_input_with_platform(InputEvent::from_key_label("F2"), &platform);
    assert!(matches!(state.to_explorer_view_model().overlay,
        Some(ui::ExplorerOverlayViewModel::Name(dialog)) if dialog.value == "file-000.txt"));
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(modified_key(InputKey::Char(' '), true, false), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 2);
    state.apply_input_with_platform(modified_key(InputKey::End, false, true), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 79);
    state.apply_input_with_platform(ctrl_key('i'), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 1);
    assert!(state.to_explorer_view_model().entries[0].selected);
    state.apply_input_with_platform(modified_key(InputKey::Char('a'), true, true), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 0);
    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    state.apply_input_with_platform(modified_key(InputKey::PageDown, false, true), &platform);
    let model = state.to_explorer_view_model();
    assert!(model.selected_count > 2 && model.selected_count < 80);
    assert_eq!(model.selected_count, model.selected_index.unwrap() + 1);
    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("Explorer layout");
    };
    let expected = model
        .selected_count
        .saturating_sub(ui::explorer_layout(main, &model).visible_capacity)
        .max(1);
    state.apply_input_with_platform(modified_key(InputKey::PageUp, false, true), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, expected);
    state.apply_input_with_platform(modified_key(InputKey::F(10), false, true), &platform);
    assert!(state.to_explorer_view_model().overlay.is_some());
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 80);
    assert!(state.to_explorer_view_model().overlay.is_none());
}

#[test]
fn batch_copy_cut_paste_and_delete_use_the_selected_files() {
    let fixture = FixtureRoot::new("batch-file-actions");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let destination = documents.join("destination");
    fs::create_dir(&destination).unwrap();
    for name in ["alpha.txt", "beta.txt", "untouched.txt"] {
        fs::write(documents.join(name), name).unwrap();
    }
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    state.apply_input_with_platform(modified_key(InputKey::Down, false, true), &platform);
    assert_eq!(state.to_explorer_view_model().selected_count, 2);
    state.apply_input_with_platform(modified_key(InputKey::F(10), false, true), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("c"), &platform);
    assert!(state.to_explorer_view_model().overlay.is_none());
    state.apply_input_with_platform(ctrl_key('c'), &platform);
    assert_eq!(state.last_command(), Some(&ShellCommand::ExplorerCopy));
    assert!(!state.shutdown_requested());
    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
    drive_explorer_tasks_until(&mut state, &platform, |state| {
        state.to_explorer_view_model().operation.is_none()
    });
    for name in ["alpha.txt", "beta.txt"] {
        assert_eq!(fs::read_to_string(destination.join(name)).unwrap(), name);
        assert!(documents.join(name).exists());
    }
    assert!(!destination.join("untouched.txt").exists());

    // Move both copies into a second empty directory using the same clipboard flow.
    let moved = documents.join("moved");
    fs::create_dir(&moved).unwrap();
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("x"), &platform);
    state.apply_input_with_platform(ctrl_key('l'), &platform);
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    type_text(&mut state, &platform, &moved.to_string_lossy());
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
    drive_explorer_tasks_until(&mut state, &platform, |state| {
        state.to_explorer_view_model().operation.is_none()
    });
    for name in ["alpha.txt", "beta.txt"] {
        assert_eq!(fs::read_to_string(moved.join(name)).unwrap(), name);
        assert!(!destination.join(name).exists());
    }
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    assert!(state.to_notification_view_model().is_some());
    state.apply_input_with_platform(InputEvent::from_key_label("n"), &platform);
    assert!(state.to_notification_view_model().is_none());
    assert!(state.to_explorer_view_model().overlay.is_none());
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::MoveToTrash(_)))
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("y"), &platform);
    drive_explorer_tasks_until(&mut state, &platform, |state| {
        state.to_explorer_view_model().operation.is_none()
    });
    let deleted: Vec<_> = platform
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            MockCall::MoveToTrash(paths) => Some(paths),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(
        deleted,
        vec![moved.join("alpha.txt"), moved.join("beta.txt")]
    );
    assert!(documents.join("untouched.txt").exists());
}

#[test]
fn explorer_address_edit_accepts_mixed_separators_and_replacement_paths() {
    let fixture = FixtureRoot::new("address-navigation");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let target = documents.join("子目录/child");
    let replacement = documents.join("目标目录");
    fs::create_dir_all(&target).unwrap();
    fs::create_dir_all(&replacement).unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");

    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("address edit test requires a full layout");
    };
    let button = ui::explorer_layout(main, &state.to_explorer_view_model()).address_button;
    let point = (button.x + 1, button.y);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, point),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    let model = state.to_explorer_view_model();
    assert!(model.address_editing);
    assert_eq!(model.address_value, documents.to_string_lossy());
    assert_eq!(
        model.address_cursor,
        Some(model.address_value.chars().count())
    );
    assert_eq!(model.address_selection_anchor, Some(0));

    state.apply_input_with_platform(InputEvent::key(InputKey::End), &platform);
    type_text(&mut state, &platform, "/子目录\\child");
    assert_eq!(
        state.to_explorer_view_model().address_value,
        target.to_string_lossy()
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    let model = state.to_explorer_view_model();
    assert!(!model.address_editing);
    assert!(state.to_shell_chrome_view_model().status.error.is_none());
    assert_eq!(PathBuf::from(model.current_path), target);

    state.apply_input_with_platform(ctrl_key('l'), &platform);
    state.apply_input_with_platform(InputEvent::key(InputKey::End), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Backspace"), &platform);
    assert_eq!(
        state.to_explorer_view_model().address_value,
        format!("{}", target.display()).trim_end_matches('d')
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(
        PathBuf::from(state.to_explorer_view_model().current_path),
        target
    );

    state.apply_input_with_platform(ctrl_key('l'), &platform);
    assert_eq!(
        state.to_explorer_view_model().address_selection_anchor,
        Some(0)
    );
    state.apply_input_with_platform(
        InputEvent::Paste(replacement.to_string_lossy().into_owned()),
        &platform,
    );
    assert_eq!(
        state.to_explorer_view_model().address_value,
        replacement.to_string_lossy()
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    assert_eq!(
        PathBuf::from(state.to_explorer_view_model().current_path),
        replacement
    );
}

#[test]
fn explorer_address_selection_edits_unicode_and_pasted_paths() {
    let fixture = FixtureRoot::new("address-selection");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(ctrl_key('l'), &platform);
    let original = state.to_explorer_view_model().address_value;
    let prefix = format!("{original}{}", std::path::MAIN_SEPARATOR);
    state.apply_input_with_platform(InputEvent::key(InputKey::End), &platform);
    type_text(&mut state, &platform, "/中文ab");
    let end = state.to_explorer_view_model().address_value.chars().count();

    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Left,
            InputModifiers {
                shift: true,
                ..InputModifiers::none()
            },
            InputPhase::Release,
        )),
        &platform,
    );
    assert_eq!(state.to_explorer_view_model().address_cursor, Some(end));
    for phase in [InputPhase::Press, InputPhase::Repeat, InputPhase::Repeat] {
        state.apply_input_with_platform(
            InputEvent::Key(KeyInput::with_phase(
                InputKey::Left,
                InputModifiers {
                    shift: true,
                    ..InputModifiers::none()
                },
                phase,
            )),
            &platform,
        );
    }
    state.apply_input_with_platform(modified_key(InputKey::Right, false, true), &platform);
    let model = state.to_explorer_view_model();
    assert_eq!(model.address_cursor, Some(end - 2));
    assert_eq!(model.address_selection_anchor, Some(end));
    state.apply_input_with_platform(InputEvent::from_key_label("Left"), &platform);
    let model = state.to_explorer_view_model();
    assert_eq!(model.address_cursor, Some(end - 2));
    assert_eq!(model.address_selection_anchor, None);
    for _ in 0..2 {
        state.apply_input_with_platform(modified_key(InputKey::Right, false, true), &platform);
    }
    type_text(&mut state, &platform, "界");
    assert_eq!(
        state.to_explorer_view_model().address_value,
        format!("{prefix}中文界")
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Left"), &platform);
    type_text(&mut state, &platform, "x");
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Backspace"), &platform);
    assert_eq!(
        state.to_explorer_view_model().address_value,
        format!("{prefix}中文")
    );

    // Both deletion keys remove a selected range, including a multibyte character.
    for delete in [InputKey::Backspace, InputKey::Delete] {
        type_text(&mut state, &platform, "界ab");
        for _ in 0..3 {
            state.apply_input_with_platform(modified_key(InputKey::Left, false, true), &platform);
        }
        state.apply_input_with_platform(InputEvent::key(delete), &platform);
        assert_eq!(
            state.to_explorer_view_model().address_value,
            format!("{prefix}中文")
        );
    }

    state.apply_input_with_platform(modified_key(InputKey::Home, false, true), &platform);
    state.apply_input_with_platform(
        InputEvent::Paste(format!("{original}/子目录\\child")),
        &platform,
    );
    let expected = fixture.path().join("Documents/子目录/child");
    assert_eq!(
        state.to_explorer_view_model().address_value,
        expected.to_string_lossy()
    );
    state.apply_input_with_platform(ctrl_key('a'), &platform);
    state.apply_input_with_platform(InputEvent::Paste(original.clone()), &platform);
    assert_eq!(state.to_explorer_view_model().address_value, original);
    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Backspace"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    assert_eq!(state.to_explorer_view_model().address_value, original);

    // Escape cancels edits; reopening selects the current directory for replacement.
    state.apply_input_with_platform(modified_key(InputKey::Home, false, true), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(ctrl_key('l'), &platform);
    let model = state.to_explorer_view_model();
    assert_eq!(model.address_cursor, Some(original.chars().count()));
    assert_eq!(model.address_selection_anchor, Some(0));
}

#[test]
fn file_action_letters_are_text_in_name_search_and_address_inputs() {
    let fixture = FixtureRoot::new("action-letters-as-text");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    fs::write(documents.join("cxvd.txt"), "keep").unwrap();
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    // Keep a real clipboard available so an accidental V action would have an effect.
    state.apply_input_with_platform(InputEvent::from_key_label("c"), &platform);
    for opener in ["n", "t", "F2"] {
        state.apply_input_with_platform(InputEvent::from_key_label(opener), &platform);
        let initial = match state.to_explorer_view_model().overlay {
            Some(ui::ExplorerOverlayViewModel::Name(dialog)) => dialog.value,
            other => panic!("expected name input, got {other:?}"),
        };
        state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
        type_text(&mut state, &platform, "cCxXvVdDntro");
        let model = state.to_explorer_view_model();
        assert!(
            matches!(model.overlay, Some(ui::ExplorerOverlayViewModel::Name(dialog))
            if dialog.value == format!("{initial}cCxXvVdDntro"))
        );
        assert!(state.to_notification_view_model().is_none());
        assert!(model.operation.is_none());
        state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("/"), &platform);
    type_text(&mut state, &platform, "cxvd");
    let model = state.to_explorer_view_model();
    assert_eq!(model.search.unwrap().query, "cxvd");
    assert_eq!(model.entries.len(), 1);
    assert!(state.to_notification_view_model().is_none());
    assert!(model.operation.is_none());
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(ctrl_key('l'), &platform);
    type_text(&mut state, &platform, "cCxXvVdDntro");
    let model = state.to_explorer_view_model();
    assert!(model.address_editing);
    assert_eq!(model.address_value, "cCxXvVdDntro");
    assert!(state.to_notification_view_model().is_none());
    assert!(model.operation.is_none());
    assert!(!model.entry_presentations.iter().any(|entry| entry.cut));
    assert!(!state.shutdown_requested());
    assert_eq!(fs::read_dir(&documents).unwrap().count(), 1);
    assert!(
        !platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::MoveToTrash(_)))
    );
}

fn first_entry_coordinates(state: &ShellSession) -> (u16, u16) {
    let area = Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1);
    let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(area) else {
        panic!("phase6 tests use a full shell layout");
    };
    let model = state.to_explorer_view_model();
    let row = ui::explorer_layout(main, &model)
        .rows
        .into_iter()
        .next()
        .expect("Explorer should render its first entry row");
    (row.area.x.saturating_add(2), row.area.y)
}

fn drive_explorer_tasks_until(
    state: &mut ShellSession,
    platform: &MockPlatform,
    done: impl Fn(&ShellSession) -> bool,
) {
    for _ in 0..200 {
        state.apply_input_with_platform(InputEvent::Tick, platform);
        if done(state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let explorer = state.to_explorer_view_model();
    panic!(
        "Explorer background task did not finish in time: operation={:?}, dialog={:?}, error={:?}, message={:?}",
        explorer.operation,
        state.to_notification_view_model(),
        state.to_shell_chrome_view_model().status.error,
        state.status()
    );
}

fn drive_editor_tasks_until_idle(state: &mut ShellSession, platform: &MockPlatform) {
    for _ in 0..400 {
        state.apply_input_with_platform(InputEvent::Tick, platform);
        let status = state.to_editor_view_model().status_message;
        let busy = status.as_deref().is_some_and(|message| {
            ["Loading", "Reloading", "Saving"]
                .iter()
                .any(|prefix| message.starts_with(prefix))
        });
        if !busy {
            return;
        }
        std::thread::yield_now();
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "Editor background task did not finish in time: screen={:?}, status={:?}",
        state.active_screen(),
        state.to_editor_view_model().status_message
    );
}

fn mock_platform(base: &Path) -> MockPlatform {
    let documents = base.join("Documents");
    fs::create_dir_all(&documents).expect("documents");
    let app_paths =
        build_windows_app_paths(base.join("Roaming"), base.join("Local"), base.join("Temp"))
            .expect("fixture app paths should resolve");
    MockPlatform::new(user_dirs(base), app_paths)
        .with_kind(PlatformKind::Windows)
        .with_current_username("AdminUser")
        .with_capabilities(PlatformCapabilities::native_supported())
}

fn user_dirs(base: &Path) -> UserDirs {
    UserDirs::new(
        base.join("Desktop"),
        base.join("Documents"),
        base.join("Downloads"),
        base.join("Pictures"),
        base.join("Videos"),
        base.join("Music"),
        base.join("Roaming"),
    )
    .expect("fixture user directories should resolve")
}

struct FixtureRoot {
    path: PathBuf,
}

impl FixtureRoot {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "tundra-shell-phase6-{name}-{}-{}",
            unix_millis(),
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("fixture root");
        let path = fs::canonicalize(&path).expect("canonicalize fixture root");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = cleanup_temp_path(&self.path);
    }
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[test]
fn conflict_buttons_execute_the_same_choice_with_keyboard_and_mouse() {
    use ui::{
        ExplorerConflictChoice as Choice, ExplorerOverlayControl as Control,
        ExplorerOverlayViewModel,
    };
    for choice in [
        Choice::KeepBoth,
        Choice::Replace,
        Choice::Skip,
        Choice::Cancel,
    ] {
        for mouse in [false, true] {
            let fixture = FixtureRoot::new(&format!("conflict-{choice:?}-{mouse}"));
            let platform = mock_platform(fixture.path());
            initialize_system_profile(&platform);
            let target = fixture.path().join("Documents/alpha.txt");
            fs::write(&target, "alpha").unwrap();
            let mut state = system_home(&platform);
            open_home_entry(&mut state, &platform, "explorer");
            for key in ["c", "v"] {
                state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
            }
            let model = state.to_explorer_view_model();
            let Some(ExplorerOverlayViewModel::Conflict(conflict)) = &model.overlay else {
                panic!("paste must show conflict");
            };
            let index = conflict
                .choices
                .iter()
                .position(|item| *item == choice)
                .unwrap();
            if mouse {
                let ui::ShellLayout::Full { main, .. } = ui::compute_shell_layout(Rect::new(
                    0,
                    0,
                    state.terminal_size().0,
                    state.terminal_size().1,
                )) else {
                    panic!("full layout");
                };
                let area = ui::explorer_layout(main, &model)
                    .overlay
                    .unwrap()
                    .controls
                    .into_iter()
                    .find(|control| control.control == Control::ConflictChoice(choice))
                    .unwrap()
                    .area;
                state.apply_input_with_platform(
                    InputEvent::mouse_down(PointerButton::Left, (area.x, area.y)),
                    &platform,
                );
            } else {
                for _ in 0..index {
                    state.apply_input_with_platform(InputEvent::from_key_label("Right"), &platform);
                }
                let Some(ExplorerOverlayViewModel::Conflict(selected)) =
                    state.to_explorer_view_model().overlay
                else {
                    panic!("conflict");
                };
                assert_eq!(selected.selected_choice, choice);
                state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
            }
            assert!(
                state
                    .app_state()
                    .explorer_state()
                    .unwrap()
                    .pending_conflict
                    .is_none(),
                "{choice:?}, mouse={mouse}"
            );
            match choice {
                Choice::KeepBoth => assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 2),
                Choice::Replace => assert!(platform.calls().iter().any(|call| matches!(call, MockCall::MoveToTrash(paths) if paths == &vec![target.clone()]))),
                Choice::Skip | Choice::Cancel => {
                    assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
                    assert_eq!(fs::read_to_string(&target).unwrap(), "alpha");
                }
            }
            // Every new conflict starts on Keep both, even after a destructive choice.
            state.apply_input_with_platform(InputEvent::from_key_label("v"), &platform);
            let Some(ExplorerOverlayViewModel::Conflict(next)) =
                state.to_explorer_view_model().overlay
            else {
                panic!("next conflict");
            };
            assert_eq!(next.selected_choice, Choice::KeepBoth);
        }
    }
}
