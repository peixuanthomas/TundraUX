use super::*;

fn shared_picker_fixture(
    save: bool,
) -> (
    ShellSession,
    platform::mock::MockPlatform,
    SystemStatusTempGuard,
    PathBuf,
) {
    let (mut state, platform, guard) = explorer_terminal_test_fixture();
    state.storage_manager = Some(
        StorageManager::open(platform.app_paths().unwrap())
            .unwrap()
            .manager,
    );
    let root = state.app.explorer_state().unwrap().current_path.clone();
    std::fs::create_dir(root.join("00-folder")).unwrap();
    for name in ["first", "second"] {
        std::fs::rename(
            root.join(format!("{name}.txt")),
            root.join(format!("{name}.mp3")),
        )
        .unwrap();
    }
    state.pages.explorer.explorer_purpose = if save {
        let mut input = ui::components::TextInput::new("explorer.save.name");
        input.set_value("draft.mp3");
        ExplorerPurpose::EditorSaveAs {
            snapshot: None,
            input,
        }
    } else {
        state.update_explorer_state(|s| {
            s.picker_filter = Some(file_service::PickerFilter::files(".mp3"))
        });
        ExplorerPurpose::Pick(tundra_sdk::files::PickMode::Files {
            multiple: true,
            accept: ".mp3".into(),
        })
    };
    state.apply_explorer_command(ExplorerCommand::Refresh, &platform);
    state.set_explorer_focus(ui::ExplorerFocus::Files);
    assert!(state.select_explorer_path(&root.join("first.mp3")));
    state.refresh_hit_map();
    (state, platform, guard, root)
}

#[test]
fn opening_selected_tracks_requests_one_terminal_with_paths_in_display_order() {
    use crate::session::window_launch::{WindowApplication, WindowOwner};
    use tundra_sdk::associations::FileHandler;
    let (mut state, platform, _guard) = explorer_terminal_test_fixture();
    state.window_owner = WindowOwner::View(WindowApplication::Explorer);
    state.storage_manager = Some(
        StorageManager::open(platform.app_paths().unwrap())
            .unwrap()
            .manager,
    );
    let root = state.app.explorer_state().unwrap().current_path.clone();
    let second = root.join("track2 你好.mp3");
    let tenth = root.join("track10.FLAC");
    std::fs::rename(root.join("first.txt"), &tenth).unwrap();
    std::fs::rename(root.join("second.txt"), &second).unwrap();
    let mut config = state.app.storage_config().clone();
    for suffix in ["mp3", "flac"] {
        config.file_associations.insert(
            suffix.into(),
            FileHandler::Command("mpv --no-video {file} --quiet".into()),
        );
    }
    state.replace_storage_config(config);
    state.apply_explorer_command(ExplorerCommand::Refresh, &platform);
    state.set_explorer_focus(ui::ExplorerFocus::Files);
    assert!(state.select_explorer_path(&second));
    state.open_selected_download(&platform);
    assert!(state.window_launches.is_empty());

    state.apply_explorer_command(ExplorerCommand::SelectAll, &platform);
    assert!(
        state
            .to_explorer_layout_view_model()
            .toolbar
            .buttons
            .iter()
            .any(|button| { button.action == ui::ExplorerToolbarAction::Open && button.enabled })
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    let Some(WindowRequest::Open {
        launch:
            WindowLaunch::CommandLine {
                external: Some(launch),
                launcher_id: None,
                ..
            },
        new_session: true,
    }) = state.window_launches.pop_front()
    else {
        panic!("expected a new terminal window");
    };
    assert_eq!(launch.program, PathBuf::from("mpv"));
    assert_eq!(
        launch.args,
        [
            "--no-video".into(),
            second.into_os_string(),
            tenth.into_os_string(),
            "--quiet".into(),
        ]
    );
    assert!(state.window_launches.is_empty());
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
}

#[test]
fn shared_picker_enter_uses_the_selected_file_after_focus_moves_to_a_folder() {
    for save in [false, true] {
        let (mut state, platform, _guard, root) = shared_picker_fixture(save);
        let mut config = state.app.storage_config().clone();
        config.file_associations.insert(
            "mp3".into(),
            tundra_sdk::associations::FileHandler::Command("player".into()),
        );
        state.replace_storage_config(config);
        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Up, InputModifiers::CTRL),
            &platform,
        );
        let explorer = state.app.explorer_state().unwrap();
        assert_eq!(state.explorer_focused_path(), Some(root.join("00-folder")));
        assert_eq!(explorer.single_selected_entry().unwrap().name, "first.mp3");
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert!(state.window_launches.is_empty());
        if save {
            assert_eq!(
                state
                    .to_explorer_view_model()
                    .save_picker
                    .unwrap()
                    .input
                    .value(),
                "first.mp3"
            );
            assert!(state.pages.explorer.picked_files.is_empty());
        } else {
            assert_eq!(state.pages.explorer.picked_files, [root.join("first.mp3")]);
        }
    }
}

#[test]
fn shared_picker_enter_rejects_mixed_selection_and_never_plays_a_save_selection() {
    for save in [false, true] {
        let (mut state, platform, _guard, _) = shared_picker_fixture(save);
        state.apply_explorer_command(ExplorerCommand::SelectAll, &platform);
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        assert!(state.pages.explorer.picked_files.is_empty());
        if save {
            state.update_explorer_state(|s| {
                s.update_browser(ExplorerCommand::Select(
                    file_service::FileSelection::Toggle(s.entries[0].path.clone()),
                ))
            });
            assert!(
                !state
                    .to_explorer_layout_view_model()
                    .toolbar
                    .buttons
                    .iter()
                    .any(|button| {
                        button.action == ui::ExplorerToolbarAction::Open && button.enabled
                    })
            );
            state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
            assert_eq!(
                state
                    .to_explorer_view_model()
                    .save_picker
                    .unwrap()
                    .input
                    .value(),
                "draft.mp3"
            );
        }
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert!(state.window_launches.is_empty());
    }
}

#[test]
fn shared_picker_enter_navigates_the_selected_folder_even_when_a_file_has_focus() {
    for save in [false, true] {
        let (mut state, platform, _guard, root) = shared_picker_fixture(save);
        state.apply_explorer_command(
            ExplorerCommand::Select(file_service::FileSelection::Replace(root.join("00-folder"))),
            &platform,
        );
        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Down, InputModifiers::CTRL),
            &platform,
        );
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        assert_eq!(
            state.app.explorer_state().unwrap().current_path,
            root.join("00-folder")
        );
        assert!(state.pages.explorer.picked_files.is_empty());
    }
}

#[test]
fn shared_picker_double_click_or_tap_targets_only_the_pressed_file() {
    for save in [false, true] {
        for hover in [false, true] {
            let (mut state, platform, _guard, root) = shared_picker_fixture(save);
            state.apply_explorer_command(ExplorerCommand::SelectAll, &platform);
            let row = explorer_test_layout(&state).rows[2].area;
            let point = (row.x, row.y);
            if hover {
                state.apply_input_with_platform(InputEvent::mouse_moved(point), &platform);
            }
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
            if save {
                assert!(state.pages.explorer.picked_files.is_empty());
                state.apply_input_with_platform(InputEvent::key(InputKey::F(10)), &platform);
            }
            assert_eq!(state.pages.explorer.picked_files, [root.join("second.mp3")]);
            assert_eq!(state.active_screen(), ShellScreen::Explorer);
        }
    }
}

fn open_explorer_blank_context_for_test(state: &mut ShellSession, platform: &dyn Platform) {
    let layout = explorer_test_layout(state);
    let point = (layout.table_body.x, layout.table_body.bottom() - 1);
    assert_eq!(
        layout.hit_test(point.0, point.1),
        Some(ui::ExplorerHitTarget::EmptyTable)
    );
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, point),
        platform,
    );
}

fn explorer_test_context_menu(state: &ShellSession) -> ui::ExplorerContextMenuViewModel {
    let Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) =
        state.to_explorer_view_model().overlay
    else {
        panic!("expected Explorer context menu");
    };
    menu
}

#[test]
fn explorer_formats_only_rendered_rows_after_scrolling_and_resizing() {
    use ratatui::{Terminal, backend::TestBackend};

    let (mut state, _, _guard) = explorer_terminal_test_fixture();
    state.update_explorer_state(|explorer| {
        let example = explorer.all_entries[0].clone();
        explorer.all_entries = (0..2_000)
            .map(|index| {
                let mut entry = example.clone();
                entry.name = format!("file-{index:04}.txt");
                entry.path.set_file_name(&entry.name);
                entry.attributes.path.clone_from(&entry.path);
                entry
            })
            .collect();
        explorer.apply_projection();
        explorer.select_path(explorer.entries[1_002].path.clone());
        explorer.update_browser(ExplorerCommand::Select(
            file_service::FileSelection::Toggle(explorer.entries[1_005].path.clone()),
        ));
    });
    state.pages.explorer.interaction.scroll_files(1_000);
    state.take_explorer_formatted_row_count();
    state.refresh_hit_map();

    let model = state.to_explorer_layout_view_model();
    assert_eq!(model.entry_count(), 2_000);
    assert_eq!(model.selected_count, 2);
    assert!(model.entries.is_empty());
    assert!(model.entry_presentations.is_empty());
    let main = state.touch_main();
    let layout = ui::explorer_layout(main, &model);
    assert_eq!(layout.visible_start, 1_000);
    let row = layout.rows.first().unwrap();
    assert_eq!(
        state.explorer_index_at((row.area.x, row.area.y)),
        Some(1_000)
    );
    assert_eq!(state.take_explorer_formatted_row_count(), 0);

    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let command_line = CommandLineHost::new(default_editor_watchdog().unwrap());
    let prepared = compositor.prepare(
        &state,
        &command_line,
        Instant::now(),
        Default::default(),
        ui::RenderContext::from_theme(
            &ui::TundraTheme::default_dark(),
            ui::MotionFrame {
                reduced_motion: true,
                ..Default::default()
            },
            Default::default(),
        ),
        None,
    );
    assert_eq!(state.take_explorer_formatted_row_count(), 0);

    terminal.backend_mut().resize(120, 24);
    terminal
        .draw(|frame| {
            compositor.render(frame, &mut state, &prepared, None, None);
        })
        .unwrap();
    let resized = ui::explorer_layout(state.touch_main(), &model);
    assert!(resized.rows.len() < layout.rows.len());
    assert_eq!(
        state.take_explorer_formatted_row_count(),
        resized.rows.len()
    );
    let first = resized.rows[0].area;
    let row_text = (first.x..first.right())
        .map(|x| terminal.backend().buffer()[(x, first.y)].symbol())
        .collect::<String>();
    assert!(row_text.contains("file-1000.txt"));

    let complete = state.to_explorer_view_model();
    assert_eq!(complete.entries.len(), 2_000);
    assert_eq!(complete.entry_presentations.len(), 2_000);
    assert_eq!(complete.entries[1_000].name, "file-1000.txt");
    assert!(complete.entry_presentations[1_002].selected);
    assert!(complete.entry_presentations[1_005].selected);
}

#[test]
fn explorer_context_and_properties_use_the_selection_when_focus_moves() {
    let (mut state, platform, _guard) = explorer_terminal_test_fixture();
    let _language = i18n::enter_snapshot(state.language.clone());
    state.update_explorer_state(|explorer| {
        explorer.entries[0].open_policy = platform::FileOpenPolicy::launcher_required(
            platform::ExecutableKind::Script,
            "Requires launcher",
        );
        explorer.select_path(explorer.entries[0].path.clone());
    });
    state.apply_input_with_platform(
        InputEvent::key_with_modifiers(InputKey::Down, InputModifiers::CTRL),
        &platform,
    );
    assert_eq!(state.to_explorer_view_model().selected_index, Some(1));
    state.open_explorer_popup(ExplorerOverlayMode::ContextMenu { anchor: (1, 1) }, (1, 1));
    assert!(
        explorer_test_context_menu(&state)
            .items
            .iter()
            .any(|item| item.id == "add-to-launcher")
    );

    state.open_explorer_popup(ExplorerOverlayMode::Properties, (1, 1));
    let Some(ui::ExplorerOverlayViewModel::Properties(properties)) =
        state.to_explorer_layout_view_model().overlay
    else {
        panic!("Explorer properties");
    };
    assert_eq!(properties.properties[0].value, "first.txt");

    state.update_explorer_state(|explorer| {
        explorer.update_browser(ExplorerCommand::Select(
            file_service::FileSelection::Toggle(explorer.entries[1].path.clone()),
        ));
    });
    let Some(ui::ExplorerOverlayViewModel::Properties(properties)) =
        state.to_explorer_layout_view_model().overlay
    else {
        panic!("Explorer properties");
    };
    assert_eq!(properties.properties.len(), 1);
    assert_eq!(
        properties.properties[0].value,
        i18n::tr!("permissions-selection", count = 2)
    );

    state.open_explorer_popup(ExplorerOverlayMode::ContextMenu { anchor: (1, 1) }, (1, 1));
    assert!(
        explorer_test_context_menu(&state)
            .items
            .iter()
            .any(|item| item.id == "add-to-launcher")
    );
    state.update_explorer_state(|explorer| {
        explorer.select_path(explorer.entries[1].path.clone());
    });
    state.navigate_explorer_selection(
        KeyInput::with_modifiers(InputKey::Up, InputModifiers::CTRL),
        &platform,
    );
    assert_eq!(state.to_explorer_view_model().selected_index, Some(0));
    assert!(
        !explorer_test_context_menu(&state)
            .items
            .iter()
            .any(|item| item.id == "add-to-launcher")
    );
}

#[test]
fn explorer_shortcut_and_context_menu_resolve_the_same_live_target() {
    let key = KeyInput::from_label("R");
    for trash in [false, true] {
        let (mut state, _, _guard) = explorer_terminal_test_fixture();
        state.update_explorer_state(|explorer| {
            if trash {
                explorer.current_location = file_service::ExplorerLocation::Trash;
            }
            explorer.select_path(explorer.entries[0].path.clone());
        });
        let (id, routed) = if trash {
            ("restore", ShellCommand::ExplorerRestore)
        } else {
            ("rename", ShellCommand::BeginExplorerRename)
        };
        assert_eq!(state.route_key_input(&key).1, routed);
        state.open_explorer_popup(ExplorerOverlayMode::ContextMenu { anchor: (1, 1) }, (1, 1));
        let index = explorer_test_context_menu(&state)
            .items
            .iter()
            .position(|item| item.id == id && item.enabled)
            .unwrap();
        assert_eq!(
            state.route_key_input(&key).1,
            ShellCommand::ExplorerContextItem(index)
        );
        state.update_explorer_state(|explorer| explorer.select_all());
        assert_eq!(
            state.route_key_input(&key).1,
            ShellCommand::CaptureOverlayInput
        );
    }
}

#[test]
fn explorer_trash_properties_show_the_restore_location() {
    let (mut state, _platform, _guard) = explorer_terminal_test_fixture();
    let _language = i18n::enter_snapshot(state.language.clone());
    let original = std::path::PathBuf::from("/original/first.txt");
    for (path, expected) in [
        (Some(original.clone()), original.display().to_string()),
        (None, i18n::tr!("shell-unavailable")),
    ] {
        state.update_explorer_state(|explorer| {
            explorer.current_location = file_service::ExplorerLocation::Trash;
            explorer.select_path(explorer.entries[0].path.clone());
            explorer.entries[0].original_path = path;
        });
        assert!(explorer_test_layout(&state).action_bar.status.is_empty());
        state.open_explorer_popup(ExplorerOverlayMode::Properties, (0, 0));
        let Some(ui::ExplorerOverlayViewModel::Properties(properties)) =
            state.to_explorer_view_model().overlay
        else {
            panic!("Trash properties");
        };
        let location = properties
            .properties
            .iter()
            .find(|property| property.label == i18n::tr!("ui-explorer-original-location"))
            .unwrap();
        assert_eq!(location.value, expected);
        state.close_explorer_popup();
    }
}

#[test]
fn trash_delete_never_empties_other_items_and_empty_confirmation_defaults_to_cancel() {
    let (mut state, platform, _guard) = explorer_terminal_test_fixture();
    state.storage_manager = Some(
        StorageManager::open(platform.app_paths().unwrap())
            .unwrap()
            .manager,
    );
    state.update_explorer_state(|explorer| {
        explorer.current_location = file_service::ExplorerLocation::Trash;
        explorer.select_path(explorer.entries[0].path.clone());
    });
    let before = state.app.explorer_state().unwrap().entries.clone();
    state.apply_input_with_platform(InputEvent::key(InputKey::Delete), &platform);
    assert!(state.to_notification_view_model().is_none());
    assert!(state.app.explorer_state().unwrap().pending_dialog.is_none());
    open_explorer_blank_context_for_test(&mut state, &platform);
    assert!(
        explorer_test_context_menu(&state)
            .items
            .iter()
            .any(|item| item.id == "dump-trash" && item.shortcut.is_none())
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Delete), &platform);
    assert!(state.app.explorer_state().unwrap().pending_dialog.is_none());
    state.close_explorer_popup();
    state.activate_explorer_toolbar(ui::ExplorerToolbarAction::DumpTrash, (0, 0), &platform);
    let modal = state.to_notification_view_model().unwrap();
    assert_eq!(
        modal
            .actions
            .iter()
            .find(|action| action.selected)
            .unwrap()
            .id,
        "cancel"
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    assert!(state.to_notification_view_model().is_none());
    assert!(state.app.explorer_state().unwrap().pending_dialog.is_none());
    assert_eq!(state.app.explorer_state().unwrap().entries, before);
    assert!(
        !platform
            .calls()
            .contains(&platform::mock::MockCall::EmptyTrash)
    );
}

#[test]
fn explorer_never_receives_shell_chrome_pointer_commands_and_clears_drag() {
    let mut state = explorer_routing_test_state();
    state
        .pages
        .explorer
        .interaction
        .begin_drag((0, 0), 0, vec!["source".into()]);
    let top = hit_region_center(&state, ShellComponent::TopBar);

    let routed = state.route_input_at(
        InputEvent::mouse_drag(PointerButton::Left, top),
        Instant::now(),
    );
    assert_eq!(
        routed.target,
        RoutedTarget::Component(ShellComponent::TopBar)
    );
    assert_eq!(routed.command, ShellCommand::CaptureOverlayInput);
    assert!(!state.pages.explorer.interaction.has_pointer_capture());

    let status = hit_region_center(&state, ShellComponent::StatusBar);
    let routed = state.route_input_at(
        InputEvent::mouse_down(PointerButton::Left, status),
        Instant::now(),
    );
    assert_eq!(
        routed.target,
        RoutedTarget::Component(ShellComponent::StatusBar)
    );
    assert_eq!(
        routed.command,
        ShellCommand::Activate {
            target: ShellComponent::StatusBar,
            coordinates: status,
            click: ClickKind::Single,
        }
    );
    for input in [
        InputEvent::mouse_down(PointerButton::Right, status),
        InputEvent::Mouse(ui::MouseEvent {
            position: ui::Point::new(status.0, status.1),
            kind: ui::MouseEventKind::Scroll(ScrollDirection::Down),
            modifiers: InputModifiers::none(),
        }),
    ] {
        let routed = state.route_input_at(input, Instant::now());
        assert_eq!(
            routed.target,
            RoutedTarget::Component(ShellComponent::StatusBar)
        );
        assert_eq!(routed.command, ShellCommand::CaptureOverlayInput);
    }

    state
        .pages
        .explorer
        .interaction
        .begin_drag((0, 0), 0, vec!["source".into()]);
    let (target, command) = state.route_explorer_mouse(
        ui::MouseEvent {
            position: ui::Point::new(top.0, top.1),
            kind: ui::MouseEventKind::Up(PointerButton::Left),
            modifiers: InputModifiers::none(),
        },
        Some(ShellComponent::TopBar),
        Instant::now(),
    );
    assert_eq!(target, RoutedTarget::Component(ShellComponent::TopBar));
    assert_eq!(command, ShellCommand::CaptureOverlayInput);
    assert!(!state.pages.explorer.interaction.has_pointer_capture());
}

#[test]
fn explorer_toolbar_shortcuts_route_without_shifted_symbols() {
    use ui::ExplorerToolbarAction as Action;
    let mut state = explorer_routing_test_state();
    for (action, command) in [
        (Action::Back, ShellCommand::ExplorerOpenBack),
        (Action::Forward, ShellCommand::ExplorerOpenForward),
        (Action::Up, ShellCommand::ExplorerOpenParent),
        (Action::New, ShellCommand::BeginExplorerNewFolder),
        (Action::Cut, ShellCommand::ExplorerCut),
        (Action::Copy, ShellCommand::ExplorerCopy),
        (Action::Paste, ShellCommand::ExplorerPaste),
        (Action::Rename, ShellCommand::BeginExplorerRename),
        (Action::Delete, ShellCommand::ExplorerDelete),
        (
            Action::Refresh,
            ShellCommand::ExplorerToolbarShortcut(Action::Refresh),
        ),
        (
            Action::Sort,
            ShellCommand::ExplorerToolbarShortcut(Action::Sort),
        ),
        (
            Action::Options,
            ShellCommand::ExplorerToolbarShortcut(Action::Options),
        ),
    ] {
        use tundra_sdk::help::Key;
        let key = match action.keys()[0] {
            Key::Primary(character) => KeyInput::with_modifiers(
                InputKey::Char(character),
                if cfg!(target_os = "macos") {
                    InputModifiers {
                        super_key: true,
                        ..InputModifiers::NONE
                    }
                } else {
                    InputModifiers::CTRL
                },
            ),
            Key::Delete => KeyInput::new(InputKey::Delete),
            Key::Left => KeyInput::new(InputKey::Left),
            Key::Right => KeyInput::new(InputKey::Right),
            key => KeyInput::from_label(key.label()),
        };
        assert_eq!(state.route_key_input(&key).1, command, "{action:?}");
        if let InputKey::Char(character) = key.key {
            for (character, modifiers) in [
                (character.to_ascii_lowercase(), InputModifiers::NONE),
                (character, InputModifiers::SHIFT),
            ] {
                assert_eq!(
                    state
                        .route_key_input(&KeyInput::with_modifiers(
                            InputKey::Char(character),
                            modifiers
                        ))
                        .1,
                    command,
                    "{action:?}: {modifiers:?}"
                );
            }
        }
    }
    for (key, command) in [
        (InputKey::Left, ShellCommand::ExplorerOpenBack),
        (InputKey::Right, ShellCommand::ExplorerOpenForward),
    ] {
        assert_eq!(
            state
                .route_key_input(&KeyInput::with_modifiers(key, InputModifiers::ALT))
                .1,
            command
        );
    }

    state.begin_explorer_input(ExplorerInputMode::NewFolder);
    let key = KeyInput::from_label("N");
    assert_eq!(
        state.route_key_input(&key).1,
        ShellCommand::ExplorerEditInput(InputEvent::Key(key.clone()))
    );
    state.apply_input(InputEvent::Key(key));
    assert_eq!(state.pages.explorer.explorer_input, "N");
    for (label, expected, cursor) in [("Left", "N", 0), ("Delete", "", 0)] {
        let key = KeyInput::from_label(label);
        assert_eq!(
            state.route_key_input(&key).1,
            ShellCommand::ExplorerEditInput(InputEvent::Key(key.clone()))
        );
        state.apply_input(InputEvent::Key(key));
        assert_eq!(state.pages.explorer.explorer_input, expected);
        assert_eq!(state.pages.explorer.explorer_address_cursor, cursor);
        assert_eq!(state.pages.explorer.explorer_overlay_selection, 0);
        assert_eq!(
            state.pages.explorer.explorer_input_mode,
            ExplorerInputMode::NewFolder
        );
    }
}

#[test]
fn subfolder_search_at_minimum_size_uses_the_selected_files_real_directory() {
    use ui::{ExplorerFocus, ExplorerToolbarAction};

    for language in ["en-US", "zh-CN"] {
        for input in ["keyboard", "mouse", "touch"] {
            let (mut state, platform, _guard) = explorer_terminal_test_fixture();
            state.storage_manager = Some(
                StorageManager::open(platform.app_paths().unwrap())
                    .unwrap()
                    .manager,
            );
            let assets =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
            state.language = PreparedLanguage::load(&assets, language).snapshot;
            let _language = i18n::enter_snapshot(state.language.clone());
            state.apply_input_with_platform(
                InputEvent::Resize {
                    width: 108,
                    height: 20,
                },
                &platform,
            );
            let root = state.app.explorer_state().unwrap().current_path.clone();
            let nested = root.join("中文/inside");
            for directory in [&nested, &root.join(".hidden")] {
                std::fs::create_dir_all(directory).unwrap();
                std::fs::write(directory.join("first.txt"), "nested").unwrap();
            }
            #[cfg(windows)]
            assert!(
                std::process::Command::new("attrib.exe")
                    .current_dir(&root)
                    .args(["+H", ".hidden"])
                    .status()
                    .unwrap()
                    .success()
            );
            #[cfg(unix)]
            std::os::unix::fs::symlink(&root, nested.join("loop")).unwrap();
            state.apply_explorer_command(ExplorerCommand::Refresh, &platform);
            state.apply_explorer_command(ExplorerCommand::Search("FIRST".into()), &platform);
            let action = ExplorerToolbarAction::Subfolders;
            assert_eq!(state.app.explorer_state().unwrap().entries.len(), 1);
            assert!(!state.app.explorer_state().unwrap().include_subfolders);
            let button = explorer_test_layout(&state)
                .toolbar_buttons
                .into_iter()
                .find(|b| b.action == action)
                .unwrap();
            let point = (button.area.x, button.area.y);
            assert!(button.area.right() <= 108);
            if input == "keyboard" {
                state.set_explorer_focus(ExplorerFocus::Search);
                state.apply_input_with_platform(InputEvent::key(InputKey::Tab), &platform);
                assert_eq!(
                    state.pages.explorer.interaction.focus,
                    ExplorerFocus::Toolbar(action)
                );
                state.apply_input_with_platform(InputEvent::key(InputKey::Space), &platform);
            } else {
                if input == "mouse" {
                    state.apply_input_with_platform(InputEvent::mouse_moved(point), &platform);
                }
                state.apply_input_with_platform(
                    InputEvent::mouse_down(PointerButton::Left, point),
                    &platform,
                );
                assert!(!state.app.explorer_state().unwrap().include_subfolders);
                state.apply_input_with_platform(
                    InputEvent::mouse_up(PointerButton::Left, point),
                    &platform,
                );
            }
            assert!(state.app.explorer_state().unwrap().include_subfolders);
            for query in ["inside", "second", "FIRST"] {
                state.apply_explorer_command(ExplorerCommand::Search(query.into()), &platform);
            }
            let wait_for_search = |state: &mut ShellSession| {
                let deadline = Instant::now() + Duration::from_secs(4);
                while !(crate::session::runtime::session_has_background_work(state)
                    && state.poll_explorer_background_tasks(&platform))
                {
                    assert!(Instant::now() < deadline, "missing recursive result");
                    std::thread::yield_now();
                }
            };
            wait_for_search(&mut state);
            if input == "keyboard" {
                state.apply_explorer_command(ExplorerCommand::ToggleHidden, &platform);
                wait_for_search(&mut state);
                assert_eq!(state.to_explorer_view_model().entries.len(), 3);
                state.apply_explorer_command(ExplorerCommand::ToggleHidden, &platform);
                wait_for_search(&mut state);
            }
            let model = state.to_explorer_view_model();
            assert_eq!(model.entries.len(), 2);
            let path = nested.join("first.txt");
            let index = state
                .app
                .explorer_state()
                .unwrap()
                .entries
                .iter()
                .position(|entry| entry.path == path)
                .unwrap();
            assert!(model.entries[index].name.contains("inside"));
            state.apply_explorer_command(
                ExplorerCommand::Select(file_service::FileSelection::Replace(path.clone())),
                &platform,
            );
            state.apply_explorer_command(ExplorerCommand::Copy, &platform);
            assert_eq!(
                state
                    .app
                    .explorer_state()
                    .unwrap()
                    .clipboard
                    .as_ref()
                    .unwrap()
                    .paths,
                vec![path.clone()]
            );
            if input == "keyboard" {
                state.apply_explorer_command(
                    ExplorerCommand::Rename("renamed.txt".into()),
                    &platform,
                );
                assert!(nested.join("renamed.txt").exists());
                assert!(root.join("first.txt").exists());
            } else {
                state.pages.explorer.explorer_purpose = ExplorerPurpose::EditorSaveAs {
                    snapshot: None,
                    input: ui::components::TextInput::new("explorer.save.name"),
                };
                state.apply_explorer_command(ExplorerCommand::OpenSelected, &platform);
                let picker = state.to_explorer_view_model();
                assert_eq!(std::path::Path::new(&picker.current_path), nested);
                assert_eq!(picker.save_picker.unwrap().input.value(), "first.txt");
                state.submit_editor_save_as_from_explorer(&platform);
                assert_eq!(state.pages.explorer.picked_files, vec![path]);
            }
            state.apply_explorer_command(ExplorerCommand::Search(String::new()), &platform);
            assert!(state.pages.explorer.search_request.is_none());
        }
    }
}

#[test]
fn delayed_explorer_rename_and_undo_keep_new_search_sort_and_selection() {
    use file_service::{ExplorerSortDirection, ExplorerSortField};

    for (undo, query) in [(false, "second"), (true, "txt")] {
        let (mut state, platform, _guard) = explorer_terminal_test_fixture();
        let storage = StorageManager::open(platform.app_paths().unwrap())
            .unwrap()
            .manager;
        let controller = state.app.explorer_controller();
        let auth = state.app.auth_session().cloned();
        let mut submitted = state.app.explorer_state().unwrap().clone();
        submitted.select_path(submitted.entries[0].path.clone());
        let directory = submitted.current_path.clone();
        if undo {
            controller.apply(
                &mut submitted,
                ExplorerCommand::Rename("renamed.txt".into()),
                auth.as_ref(),
                &platform,
                &storage,
            );
            assert!(submitted.error.is_none());
        }
        state.replace_explorer_state(Some(submitted.clone()));

        // The worker retains the submission snapshot while the page accepts new input.
        for command in [
            ExplorerCommand::Search(query.into()),
            ExplorerCommand::SetSort(ExplorerSortField::Name),
            ExplorerCommand::Select(file_service::FileSelection::Replace(
                directory.join("second.txt"),
            )),
        ] {
            state
                .app
                .dispatch_explorer_at(command, &platform, &storage, Instant::now());
        }
        assert_eq!(
            state.app.explorer_state().unwrap().selected_path(),
            Some(directory.join("second.txt"))
        );

        controller.apply(
            &mut submitted,
            if undo {
                ExplorerCommand::Undo
            } else {
                ExplorerCommand::Rename("renamed.txt".into())
            },
            auth.as_ref(),
            &platform,
            &storage,
        );
        assert!(submitted.error.is_none());
        state.complete_explorer_workspace_command(submitted);

        let live = state.app.explorer_state().unwrap();
        assert_eq!(live.query, query);
        assert_eq!(live.sort_field, ExplorerSortField::Name);
        assert_eq!(live.sort_direction, ExplorerSortDirection::Descending);
        assert_eq!(live.selected_path(), Some(directory.join("second.txt")));
        assert_eq!(
            live.effective_selected_paths(),
            [directory.join("second.txt")]
        );
        assert_eq!(live.entries[0].name, "second.txt");
        assert_eq!(live.entries.len(), if undo { 2 } else { 1 });
        assert_eq!(directory.join("first.txt").exists(), undo);
        assert_eq!(directory.join("renamed.txt").exists(), !undo);
        assert!(
            live.all_entries
                .iter()
                .any(|entry| { entry.name == if undo { "first.txt" } else { "renamed.txt" } })
        );
    }
}

#[test]
fn explorer_selection_taps_wait_for_release_and_cancel_when_a_form_opens() {
    for hover in [false, true] {
        let (mut state, platform, _guard) = explorer_terminal_test_fixture();
        state.storage_manager = Some(
            StorageManager::open(platform.app_paths().unwrap())
                .unwrap()
                .manager,
        );
        while state.notification_dismiss_active_modal_without_response() {}
        state
            .update_explorer_state(|explorer| explorer.clear_selection())
            .unwrap();
        state.activate_explorer_toolbar(
            ui::ExplorerToolbarAction::SelectionMode,
            (0, 0),
            &platform,
        );
        assert!(
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
                .is_empty()
        );
        let row = explorer_test_layout(&state).rows[0].area;
        let point = (row.x, row.y);
        assert!(state.explorer_selection_button_at(point).is_some());
        if hover {
            state.apply_input_with_platform(InputEvent::mouse_moved(point), &platform);
        }
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        assert!(state.interaction.button_capture.is_some());
        assert!(
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
                .is_empty()
        );
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        assert_eq!(
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
                .len(),
            1
        );
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        state.begin_explorer_input(ExplorerInputMode::NewFolder);
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        assert_eq!(
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
                .len(),
            1
        );
        state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
        state.activate_explorer_toolbar(
            ui::ExplorerToolbarAction::SelectionMode,
            (0, 0),
            &platform,
        );
        let explorer = state.app.explorer_state().unwrap();
        assert!(!explorer.selection_mode);
        assert!(explorer.selected_paths.is_empty());
        assert_eq!(explorer.effective_selected_paths().len(), 1);
    }
}

#[test]
fn explorer_blank_context_opens_terminal_at_directory_and_returns_without_reusing_it() {
    for (use_mouse, locale, label) in [
        (true, "en-US", "Open Terminal Here"),
        (false, "zh-CN", "在此处打开终端"),
    ] {
        let (mut state, platform, guard) = explorer_terminal_test_fixture();
        state.language = PreparedLanguage::load(&guard.0, locale).snapshot;
        let _language = i18n::enter_snapshot(state.language.clone());
        state.refresh_hit_map();
        let selected = state
            .app
            .explorer_state()
            .unwrap()
            .effective_selected_paths();
        assert_eq!(selected.len(), 2);

        let row = explorer_test_layout(&state).rows[0].area;
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Right, (row.x, row.y)),
            &platform,
        );
        assert!(
            explorer_test_context_menu(&state)
                .items
                .iter()
                .all(|item| item.id != "open-terminal"),
            "a file selection has no directory terminal action"
        );
        state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
        open_explorer_blank_context_for_test(&mut state, &platform);
        let explorer = state.app.explorer_state().unwrap().clone();
        assert!(explorer.effective_selected_paths().is_empty());
        let directory = explorer.current_path.clone();
        let menu = explorer_test_context_menu(&state);
        let index = menu
            .items
            .iter()
            .position(|item| item.id == "open-terminal")
            .unwrap();
        assert!(menu.items[index].enabled);
        assert_eq!(menu.items[index].label, label);

        if use_mouse {
            let control = explorer_test_layout(&state)
                .overlay
                .unwrap()
                .controls
                .into_iter()
                .find(|control| control.control == ui::ExplorerOverlayControl::ContextItem(index))
                .unwrap();
            let point = (control.area.x, control.area.y);
            state.apply_input_with_platform(
                InputEvent::mouse_down(PointerButton::Left, point),
                &platform,
            );
            state.apply_input_with_platform(
                InputEvent::mouse_up(PointerButton::Left, point),
                &platform,
            );
        } else {
            let steps = menu.items[..index]
                .iter()
                .filter(|item| item.enabled)
                .count();
            for _ in 0..steps {
                state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
            }
            assert_eq!(
                explorer_test_context_menu(&state).selected_index,
                Some(index)
            );
            state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        }

        assert_eq!(state.active_screen(), ShellScreen::CommandLine);
        assert_eq!(state.focused_component(), ShellComponent::CommandLine);
        assert_eq!(
            state
                .pages
                .command_line
                .command_line_start_directory
                .as_ref(),
            Some(&directory)
        );
        assert!(state.pages.common.active_popup.is_none());
        assert!(state.pages.explorer.explorer_overlay_mode.is_none());
        assert_eq!(state.app.explorer_state(), Some(&explorer));
        state.close_command_line();
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert_eq!(state.focused_component(), ShellComponent::Explorer);
        assert!(
            state
                .pages
                .command_line
                .command_line_start_directory
                .is_none()
        );
        assert_eq!(state.app.explorer_state(), Some(&explorer));

        state.enter_screen(ShellScreen::Launcher);
        state.pages.common.focused_component = ShellComponent::Launcher;
        state.select_launcher_index(
            state
                .available_built_in_applications()
                .iter()
                .position(|application| application.id == launch_service::COMMAND_LINE_ID)
                .unwrap(),
        );
        state.refresh_hit_map();
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        assert_eq!(state.active_screen(), ShellScreen::CommandLine);
        assert!(
            state
                .pages
                .command_line
                .command_line_start_directory
                .is_none()
        );
        state.close_command_line();
        assert_eq!(state.active_screen(), ShellScreen::Launcher);
    }
}

#[test]
fn explorer_terminal_action_cannot_bypass_permissions_size_or_trash_location() {
    let (mut state, platform, _guard) = explorer_terminal_test_fixture();
    set_test_auth_role(&mut state, UserRole::Guest);
    assert!(!state.can_execute_command_line());
    open_explorer_blank_context_for_test(&mut state, &platform);
    let menu = explorer_test_context_menu(&state);
    let index = menu
        .items
        .iter()
        .position(|item| item.id == "open-terminal")
        .unwrap();
    assert!(!menu.items[index].enabled);
    let control = explorer_test_layout(&state)
        .overlay
        .unwrap()
        .controls
        .into_iter()
        .find(|control| control.control == ui::ExplorerOverlayControl::ContextItem(index))
        .unwrap();
    assert!(!control.enabled);
    let point = (control.area.x, control.area.y);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, point),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    for _ in 0..menu.items.len() {
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
        assert_ne!(
            explorer_test_context_menu(&state).selected_index,
            Some(index)
        );
    }
    state.activate_explorer_overlay_control(
        ui::ExplorerOverlayControl::ContextItem(index),
        &platform,
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        state
            .pages
            .command_line
            .command_line_start_directory
            .is_none()
    );
    assert!(state.pages.common.active_popup.is_some());
    let directory = state.app.explorer_state().unwrap().current_path.clone();
    state.open_command_line_at(Some(directory.clone()));
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        state
            .pages
            .command_line
            .command_line_start_directory
            .is_none()
    );
    while state.notification_dismiss_active_modal_without_response() {}
    state.close_explorer_popup();

    set_test_auth_role(&mut state, UserRole::Admin);
    state.terminal_size = (107, 22);
    state.refresh_hit_map();
    open_explorer_blank_context_for_test(&mut state, &platform);
    let menu = explorer_test_context_menu(&state);
    let index = menu
        .items
        .iter()
        .position(|item| item.id == "open-terminal")
        .unwrap();
    let steps = menu.items[..index]
        .iter()
        .filter(|item| item.enabled)
        .count();
    for _ in 0..steps {
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        state
            .pages
            .command_line
            .command_line_start_directory
            .is_none()
    );
    assert!(state.pages.common.active_popup.is_none());
    while state.notification_dismiss_active_modal_without_response() {}
    state.terminal_size = (120, 40);
    state.update_explorer_state(|explorer| {
        explorer.current_location = file_service::ExplorerLocation::Trash;
        explorer.entries.clear();
        explorer.all_entries.clear();
        explorer.clear_selection();
    });
    state.refresh_hit_map();
    open_explorer_blank_context_for_test(&mut state, &platform);
    assert!(
        explorer_test_context_menu(&state)
            .items
            .iter()
            .all(|item| item.id != "open-terminal")
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        state
            .pages
            .command_line
            .command_line_start_directory
            .is_none()
    );
}

#[test]
fn rename_shortcuts_stay_disabled_with_zero_or_multiple_files() {
    let (multiple, _, _fixture) = explorer_terminal_test_fixture();
    for mut state in [explorer_routing_test_state(), multiple] {
        for key in ["F2", "r"] {
            state.apply_input(InputEvent::from_key_label(key));
            assert_eq!(
                state.pages.explorer.explorer_input_mode,
                ExplorerInputMode::Browse
            );
            assert!(state.to_explorer_view_model().overlay.is_none());
        }
    }
}

#[test]
fn explorer_search_shortcut_preserves_text_input_and_sort() {
    let state = explorer_routing_test_state();
    for (character, modifiers) in [
        ('d', InputModifiers::ALT),
        ('d', InputModifiers::CTRL),
        ('s', InputModifiers::ALT),
        ('n', InputModifiers::ALT),
        ('r', InputModifiers::ALT),
        ('c', InputModifiers::ALT),
        ('x', InputModifiers::ALT),
        ('v', InputModifiers::ALT),
    ] {
        assert_eq!(
            state
                .route_key_input(&KeyInput::with_modifiers(
                    InputKey::Char(character),
                    modifiers
                ))
                .1,
            ShellCommand::RecordInput,
            "{character}: {modifiers:?}"
        );
    }
    for label in ["s", "S", "/"] {
        assert_eq!(
            state.route_key_input(&KeyInput::from_label(label)).1,
            ShellCommand::BeginExplorerSearch
        );
    }
    assert_eq!(
        state
            .route_key_input(&KeyInput::with_modifiers(
                InputKey::Char('f'),
                InputModifiers::CTRL
            ))
            .1,
        ShellCommand::BeginExplorerSearch
    );
    assert_eq!(
        state.route_key_input(&KeyInput::from_label("F6")).1,
        ShellCommand::ExplorerToolbarShortcut(ui::ExplorerToolbarAction::Sort)
    );
    for mode in [
        ExplorerInputMode::Address,
        ExplorerInputMode::Search,
        ExplorerInputMode::NewFolder,
        ExplorerInputMode::Rename,
    ] {
        let (mut state, platform, _fixture) = explorer_terminal_test_fixture();
        state.storage_manager = Some(
            StorageManager::open(platform.app_paths().unwrap())
                .unwrap()
                .manager,
        );
        if mode == ExplorerInputMode::Rename {
            state.update_explorer_state(|explorer| {
                explorer.select_path(explorer.entries[0].path.clone());
            });
        }
        state.begin_explorer_input(mode);
        assert_eq!(state.pages.explorer.explorer_input_mode, mode);
        state.pages.explorer.explorer_input.clear();
        state.pages.explorer.explorer_address_cursor = 0;
        state.pages.explorer.explorer_address_selection_anchor = None;
        let mut expected = String::new();
        for character in ['s', 'S', 'r', 'c', 'x', 'v', 'd'] {
            let key = KeyInput::new(InputKey::Char(character));
            assert_eq!(
                state.route_key_input(&key).1,
                ShellCommand::ExplorerEditInput(InputEvent::Key(key.clone())),
                "{mode:?}: {character}"
            );
            state.apply_input_with_platform(InputEvent::Key(key), &platform);
            expected.push(character);
            assert_eq!(
                state.pages.explorer.explorer_input, expected,
                "{mode:?}: {character}"
            );
            assert_eq!(state.pages.explorer.explorer_input_mode, mode);
            if mode == ExplorerInputMode::Search {
                assert_eq!(state.app.explorer_state().unwrap().query, expected);
            }
        }
        state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    }
}

#[test]
fn holding_explorer_search_key_does_not_type_into_the_new_search() {
    let mut state = explorer_routing_test_state();
    state.apply_input(InputEvent::from_key_label("s"));
    assert_eq!(
        state.pages.explorer.explorer_input_mode,
        ExplorerInputMode::Search
    );
    let repeated = KeyInput::with_phase(
        InputKey::Char('s'),
        InputModifiers::NONE,
        InputPhase::Repeat,
    );
    for _ in 0..3 {
        assert!(
            state
                .prepare_button_input(InputEvent::Key(repeated.clone()), Instant::now())
                .is_none()
        );
    }
    let press = InputEvent::from_key_label("s");
    assert!(state.prepare_button_input(press, Instant::now()).is_some());
    assert!(
        state
            .prepare_button_input(InputEvent::Key(repeated), Instant::now())
            .is_some()
    );
    state.pages.explorer.explorer_input_mode = ExplorerInputMode::Browse;
    assert_ne!(
        state
            .route_key_input(&KeyInput::with_phase(
                InputKey::F(6),
                InputModifiers::NONE,
                InputPhase::Repeat
            ))
            .1,
        ShellCommand::ExplorerToolbarShortcut(ui::ExplorerToolbarAction::Sort)
    );
}

fn click_archive_control(state: &mut ShellSession, platform: &dyn Platform, area: Rect) {
    let point = (area.x + area.width / 2, area.y);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, point), platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), platform);
}

fn click_archive_menu_item(state: &mut ShellSession, platform: &dyn Platform, id: &str) {
    let index = explorer_test_context_menu(state)
        .items
        .iter()
        .position(|item| item.id == id && item.enabled)
        .unwrap_or_else(|| panic!("missing enabled Explorer menu item {id}"));
    let area = explorer_test_layout(state)
        .overlay
        .unwrap()
        .controls
        .into_iter()
        .find(|control| control.control == ui::ExplorerOverlayControl::ContextItem(index))
        .unwrap()
        .area;
    click_archive_control(state, platform, area);
}

#[test]
fn archive_dialog_creates_from_selection_retries_password_and_never_opens_the_os() {
    use platform::mock::MockCall;
    let (mut state, platform, _guard) = explorer_terminal_test_fixture();
    let storage = StorageManager::open(platform.app_paths().unwrap())
        .unwrap()
        .manager;
    state.explorer_task_runtime = Some(ShellExplorerTaskRuntime::new(storage.clone()));
    state.storage_manager = Some(storage);
    let _language = i18n::enter_snapshot(state.language.clone());
    let directory = state.app.explorer_state().unwrap().current_path.clone();
    let output = directory.join("资料.zip");
    let unpacked = directory.join("资料");
    let key = |state: &mut ShellSession, key: &str| {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    };
    let paste = |state: &mut ShellSession, text: &str| {
        state.apply_input_with_platform(InputEvent::Paste(text.into()), &platform);
    };
    let wait = |state: &mut ShellSession| {
        assert!(
            state.app.explorer_state().unwrap().operation.is_some(),
            "expected running job"
        );
        let until = Instant::now() + Duration::from_secs(15);
        while state.app.explorer_state().unwrap().operation.is_some() {
            assert!(Instant::now() < until, "archive operation timed out");
            state.poll_explorer_background_tasks(&platform);
            std::thread::sleep(Duration::from_millis(3));
        }
    };
    let choose = |state: &mut ShellSession, path: &std::path::Path| {
        state.apply_explorer_command(ExplorerCommand::Refresh, &platform);
        assert!(state.select_explorer_path(path));
        state.set_explorer_focus(ui::ExplorerFocus::Files);
    };

    let more = explorer_test_layout(&state)
        .page_actions
        .into_iter()
        .find(|button| button.action == ui::ExplorerToolbarAction::Menu)
        .unwrap();
    click_archive_control(&mut state, &platform, more.area);
    click_archive_menu_item(&mut state, &platform, "compress");
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Char('a'),
            InputModifiers::CTRL,
        )),
        &platform,
    );
    paste(&mut state, "资料");
    key(&mut state, "Tab");
    key(&mut state, "Tab");
    state.apply_input_with_platform(InputEvent::key(InputKey::Char('密')), &platform);
    assert!(state.last_key_event().is_none());
    paste(&mut state, "码🔒");
    assert!(state.last_key_event().is_none());
    let form = &state.pages.explorer.archive_dialog.as_ref().unwrap().form;
    assert_eq!(form.fields[0].value, "资料");
    assert!(form.fields[2].secret);
    assert_eq!(form.fields[2].value, "密码🔒");
    let submit = form.layout(state.touch_main()).submit;
    click_archive_control(&mut state, &platform, submit);
    wait(&mut state);
    assert!(output.is_file());
    choose(&mut state, &output);
    key(&mut state, "Enter");
    assert_eq!(
        state
            .pages
            .explorer
            .archive_dialog
            .as_ref()
            .unwrap()
            .form
            .fields[0]
            .value,
        unpacked.to_string_lossy()
    );
    for password in [None, Some("incorrect"), Some("密码🔒")] {
        if let Some(password) = password {
            paste(&mut state, password);
        }
        key(&mut state, "F10");
        wait(&mut state);
        if password != Some("密码🔒") {
            let form = &state.pages.explorer.archive_dialog.as_ref().unwrap().form;
            assert_eq!(form.selected, 1);
            assert!(form.fields[1].secret && form.fields[1].value.is_empty());
            assert!(!unpacked.exists());
        }
    }
    for name in ["first.txt", "second.txt"] {
        assert_eq!(std::fs::read(unpacked.join(name)).unwrap(), b"fixture");
    }

    choose(&mut state, &output);
    let row = explorer_test_layout(&state)
        .rows
        .into_iter()
        .find(|row| Some(row.index) == state.to_explorer_layout_view_model().selected_index)
        .unwrap()
        .area;
    let point = (row.x + 1, row.y);
    for _ in 0..2 {
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    }
    assert!(state.pages.explorer.archive_dialog.is_some());
    key(&mut state, "F10");
    assert!(matches!(
        state.to_explorer_view_model().overlay,
        Some(ui::ExplorerOverlayViewModel::Conflict(_))
    ));
    key(&mut state, "Esc");
    assert!(state.pages.explorer.archive_dialog.is_none());

    let damaged = directory.join("damaged.zip");
    let mut config = state.app.storage_config().clone();
    config.file_associations.insert(
        "zip".into(),
        tundra_sdk::associations::FileHandler::SystemDefault,
    );
    state.replace_storage_config(config);
    std::fs::write(&damaged, b"invalid ZIP file").unwrap();
    choose(&mut state, &damaged);
    let row = explorer_test_layout(&state)
        .rows
        .into_iter()
        .find(|row| Some(row.index) == state.to_explorer_layout_view_model().selected_index)
        .unwrap()
        .area;
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, (row.x, row.y)),
        &platform,
    );
    click_archive_menu_item(&mut state, &platform, "extract");
    assert!(state.pages.explorer.archive_dialog.is_some());
    key(&mut state, "F10");
    wait(&mut state);
    let error = state.app.explorer_state().unwrap().error.as_ref().unwrap();
    assert!(
        error
            .render_current()
            .contains(&i18n::tr!("explorer-archive-invalid"))
    );
    assert!(!directory.join("damaged").exists());

    let unsupported = directory.join("other.xz");
    std::fs::write(&unsupported, b"archive").unwrap();
    choose(&mut state, &unsupported);
    key(&mut state, "Enter");
    assert!(state.pages.explorer.archive_dialog.is_none());
    let error = state.app.explorer_state().unwrap().error.as_ref().unwrap();
    assert_eq!(
        error.render_current(),
        i18n::tr!(
            "app-explorer-archive-unsupported",
            path = unsupported.display().to_string()
        )
    );
    assert_eq!(
        platform
            .calls()
            .iter()
            .filter(|call| matches!(
                call,
                MockCall::OpenPath(_) | MockCall::OpenWith { .. } | MockCall::OpenUri(_)
            ))
            .count(),
        0
    );
}

#[test]
fn archive_dialog_discards_password_when_switching_to_tar_gz() {
    let (mut state, platform, guard) = explorer_terminal_test_fixture();
    state.language = PreparedLanguage::load(&guard.0, "zh-CN").snapshot;
    let _language = i18n::enter_snapshot(state.language.clone());
    state.terminal_size = (108, 20);
    state.refresh_hit_map();
    let row = explorer_test_layout(&state).rows[0].area;
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, (row.x, row.y)),
        &platform,
    );
    click_archive_menu_item(&mut state, &platform, "compress");
    let key = |state: &mut ShellSession, key: &str| {
        state.apply_input_with_platform(InputEvent::from_key_label(key), &platform);
    };
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Char('a'),
            InputModifiers::CTRL,
        )),
        &platform,
    );
    state.apply_input_with_platform(InputEvent::Paste("临时归档.zip".into()), &platform);
    key(&mut state, "Tab");
    key(&mut state, "Tab");
    state.apply_input_with_platform(InputEvent::Paste("temporary password".into()), &platform);
    let form = &state.pages.explorer.archive_dialog.as_ref().unwrap().form;
    assert_eq!(form.fields[2].value, "temporary password");

    key(&mut state, "Shift+Tab");
    key(&mut state, "Left");
    let form = &state.pages.explorer.archive_dialog.as_ref().unwrap().form;
    assert_eq!(form.fields[0].value, "临时归档.tar.gz");
    assert_eq!(form.fields[1].value, "TAR.GZ");
    assert_eq!(form.fields.len(), 2);

    key(&mut state, "Right");
    let form = &state.pages.explorer.archive_dialog.as_ref().unwrap().form;
    assert_eq!(form.fields[0].value, "临时归档.zip");
    assert_eq!(form.fields[1].value, "ZIP");
    assert!(form.fields[2].secret && form.fields[2].value.is_empty());
}

#[test]
fn file_rows_share_keyboard_range_and_touch_selection_between_browse_and_picker() {
    for browse in [true, false] {
        let (mut state, platform, _guard, root) = shared_picker_fixture(false);
        if browse {
            state.pages.explorer.explorer_purpose = ExplorerPurpose::Browse;
        }
        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Down, InputModifiers::SHIFT),
            &platform,
        );
        let paths = |state: &ShellSession| {
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
        };
        assert_eq!(
            paths(&state),
            [root.join("first.mp3"), root.join("second.mp3")]
        );
        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Up, InputModifiers::CTRL),
            &platform,
        );
        assert_eq!(state.explorer_focused_path(), Some(root.join("first.mp3")));
        assert_eq!(
            paths(&state),
            [root.join("first.mp3"), root.join("second.mp3")]
        );
        state.apply_explorer_command(
            ExplorerCommand::ToggleSelectionMode { current: None },
            &platform,
        );
        let row = explorer_test_layout(&state).rows[1].area;
        let point = (row.x, row.y);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        assert_eq!(paths(&state), [root.join("second.mp3")]);
    }
}

#[test]
fn explorer_select_button_returns_to_the_current_file_and_restarts_the_range() {
    use ui::{ExplorerFocus, ExplorerToolbarAction};

    for browse in [true, false] {
        let (mut state, platform, _guard, root) = shared_picker_fixture(false);
        if browse {
            state.pages.explorer.explorer_purpose = ExplorerPurpose::Browse;
        }
        state.apply_explorer_command(ExplorerCommand::ClearSelection, &platform);
        let first = root.join("first.mp3");
        let second = root.join("second.mp3");
        let click_select = |state: &mut ShellSession| {
            let layout = explorer_test_layout(state);
            let button = layout
                .toolbar_buttons
                .iter()
                .chain(&layout.page_actions)
                .find(|button| button.action == ExplorerToolbarAction::SelectionMode)
                .unwrap();
            let point = (button.area.x + button.area.width / 2, button.area.y);
            state.apply_input_with_platform(
                InputEvent::mouse_down(PointerButton::Left, point),
                &platform,
            );
            state.apply_input_with_platform(
                InputEvent::mouse_up(PointerButton::Left, point),
                &platform,
            );
        };
        let paths = |state: &ShellSession| {
            state
                .app
                .explorer_state()
                .unwrap()
                .effective_selected_paths()
        };

        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Down, InputModifiers::CTRL),
            &platform,
        );
        assert_eq!(state.explorer_focused_path(), Some(first.clone()));
        click_select(&mut state);
        assert!(state.app.explorer_state().unwrap().selection_mode);
        assert_eq!(
            state.to_explorer_layout_view_model().focus,
            ExplorerFocus::Files
        );
        assert!(paths(&state).is_empty());

        state.apply_input_with_platform(InputEvent::key(InputKey::Down), &platform);
        assert_eq!(state.explorer_focused_path(), Some(second.clone()));
        assert!(paths(&state).is_empty());
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        assert!(state.app.explorer_state().unwrap().selection_mode);
        assert_eq!(paths(&state), [second.clone()]);
        state.apply_input_with_platform(InputEvent::key(InputKey::Up), &platform);
        assert_eq!(state.explorer_focused_path(), Some(first.clone()));
        assert_eq!(paths(&state), [second.clone()]);

        click_select(&mut state);
        assert!(!state.app.explorer_state().unwrap().selection_mode);
        assert_eq!(
            state.to_explorer_layout_view_model().focus,
            ExplorerFocus::Files
        );
        assert_eq!(paths(&state), [first.clone()]);
        state.apply_input_with_platform(
            InputEvent::key_with_modifiers(InputKey::Down, InputModifiers::SHIFT),
            &platform,
        );
        assert_eq!(paths(&state), [first, second]);

        state.apply_explorer_command(ExplorerCommand::Search("no-such-file".into()), &platform);
        assert!(state.app.explorer_state().unwrap().entries.is_empty());
        click_select(&mut state);
        assert!(state.app.explorer_state().unwrap().selection_mode);
        assert_eq!(
            state.to_explorer_layout_view_model().focus,
            ExplorerFocus::Toolbar(ExplorerToolbarAction::SelectionMode)
        );
        state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
        assert!(!state.app.explorer_state().unwrap().selection_mode);
        assert!(paths(&state).is_empty());
    }
}

#[test]
fn file_drag_submits_once_and_discards_old_coordinates_after_interruptions() {
    for interruption in [
        None,
        Some("resize"),
        Some("focus"),
        Some("sort"),
        Some("popup"),
    ] {
        let (mut state, platform, _guard, root) = shared_picker_fixture(false);
        state.pages.explorer.explorer_purpose = ExplorerPurpose::Browse;
        let layout = explorer_test_layout(&state);
        let source = layout.rows[1].area;
        let target = layout.rows[0].area;
        let start = (source.x, source.y);
        let end = (target.x, target.y);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, start),
            &platform,
        );
        state
            .apply_input_with_platform(InputEvent::mouse_drag(PointerButton::Left, end), &platform);
        assert!(state.to_explorer_view_model().entry_presentations[0].drop_target);
        match interruption {
            Some("resize") => {
                state.apply_input_with_platform(
                    InputEvent::Resize {
                        width: 108,
                        height: 20,
                    },
                    &platform,
                );
            }
            Some("focus") => {
                state.apply_input_with_platform(InputEvent::FocusLost, &platform);
            }
            Some("sort") => {
                state.apply_explorer_command(
                    ExplorerCommand::SetSort(file_service::ExplorerSortField::Name),
                    &platform,
                );
            }
            Some("popup") => state.open_explorer_popup(ExplorerOverlayMode::MoreActions, start),
            _ => {}
        }
        let destination = root.join("00-folder").join("first.mp3");
        state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, end), &platform);
        if interruption.is_none() {
            assert!(destination.is_file());
            assert!(!root.join("first.mp3").exists());
            std::fs::write(&destination, "after the first transfer").unwrap();
            state.apply_input_with_platform(
                InputEvent::mouse_up(PointerButton::Left, end),
                &platform,
            );
            assert_eq!(
                std::fs::read_to_string(destination).unwrap(),
                "after the first transfer"
            );
            assert!(
                state
                    .app
                    .explorer_state()
                    .unwrap()
                    .pending_conflict
                    .is_none()
            );
        } else {
            assert!(
                !destination.exists(),
                "unexpected transfer after {interruption:?}"
            );
            assert!(root.join("first.mp3").is_file());
        }
    }
}
