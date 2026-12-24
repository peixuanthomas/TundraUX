#[path = "support/home.rs"]
mod home;
use home::open_home_entry;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use platform::mock::MockPlatform;
use platform::{
    AppPaths, Platform, PlatformCapabilities, PlatformKind, UserDirs, build_windows_app_paths,
    cleanup_temp_path,
};
use ratatui::layout::Rect;
use shell::{
    HomeModeOverride, InputEvent, InputKey, InputModifiers, InputPhase, KeyInput, PointerButton,
    ShellAction, ShellComponent, ShellLaunchConfig, ShellScreen, ShellSession,
    prepare_shell_startup,
};
use ui::{EditorHitTarget, EditorMenu, EditorMode, EditorRenderBlock, ShellLayout};

fn default_config() -> ShellLaunchConfig {
    ShellLaunchConfig {
        home_mode_override: HomeModeOverride::BuildDefault,
    }
}

#[test]
fn vim_toggle_stays_in_the_current_editor_and_waits_for_the_engine() {
    let fixture = FixtureRoot::new("vim-mode");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    assert_eq!(state.to_editor_view_model().vim_mode, None);
    type_text(&mut state, &platform, "hello\nworld");
    state.apply_input_with_platform(InputEvent::key(InputKey::F(8)), &platform);
    assert_eq!(
        state.to_editor_view_model().vim_mode,
        Some(ui::EditorVimMode::Normal)
    );
    type_text(&mut state, &platform, "ggi中0xddp");
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(state.to_notification_view_model().is_none());
    assert_eq!(
        state.to_editor_view_model().vim_mode,
        Some(ui::EditorVimMode::Normal)
    );
    assert_eq!(
        state.to_editor_view_model().source_lines,
        vec!["hello", "world"],
        "the real runtime owns Vim commands; a pending engine must not edit the source"
    );

    let mut reopened = system_home(&platform);
    open_editor_from_home(&mut reopened, &platform);
    assert_eq!(reopened.to_editor_view_model().vim_mode, None);
    assert_eq!(
        state.to_editor_view_model().vim_mode,
        Some(ui::EditorVimMode::Normal)
    );
    let toggle = current_editor_layout(&reopened).vim_toggle;
    assert_eq!(
        current_editor_layout(&reopened).hit_test(toggle.x, toggle.y),
        Some(EditorHitTarget::MenuAction(ui::EditorMenuAction::ToggleVim))
    );
    reopened.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, (toggle.x, toggle.y)),
        &platform,
    );
    reopened.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, (toggle.x, toggle.y)),
        &platform,
    );
    assert_eq!(
        reopened.to_editor_view_model().vim_mode,
        Some(ui::EditorVimMode::Normal)
    );
    reopened.apply_input_with_platform(InputEvent::key(InputKey::F(8)), &platform);
    assert_eq!(reopened.to_editor_view_model().vim_mode, None);
    let stored = storage::StorageManager::open(app_paths(fixture.path()))
        .unwrap()
        .manager
        .load_config()
        .unwrap();
    assert!(!stored.editor.vim_mode_enabled);
    type_text(&mut reopened, &platform, "hjkl");
    assert_eq!(reopened.to_editor_view_model().source_lines, vec!["hjkl"]);
}

#[test]
fn editing_and_saving_plain_text_updates_the_original_explorer_metadata() {
    let fixture = FixtureRoot::new("save-refreshes-explorer");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents/note.txt");
    fs::write(&path, "old").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    let opened = state.to_editor_view_model();
    assert!(!opened.read_only);
    assert!(!opened.reload_available);
    type_text(&mut state, &platform, "saved prefix ");
    let edited = state.to_editor_view_model();
    assert_eq!(edited.source_lines, ["saved prefix old"]);
    assert!(edited.dirty);
    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert!(state.status().starts_with("Saved "), "{}", state.status());
    assert!(!state.to_editor_view_model().dirty);
    state.apply_input_with_platform(ctrl('w'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    let entry = state
        .app_state()
        .explorer_state()
        .unwrap()
        .selected_entry()
        .unwrap();
    let metadata = fs::metadata(&path).unwrap();
    assert_eq!(entry.path, path);
    assert_eq!(entry.size, metadata.len());
    assert_eq!(entry.modified, metadata.modified().ok());
}

#[test]
fn new_documents_keep_their_own_text_undo_and_close_confirmations() {
    let fixture = FixtureRoot::new("multiple-documents");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    let first = state.active_page_id();
    type_text(&mut state, &platform, "first draft");
    state.apply_input_with_platform(ctrl('n'), &platform);
    let second = state.active_page_id();
    assert_ne!(second, first);
    type_text(&mut state, &platform, "second draft");
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Char('w'),
            InputModifiers {
                control: true,
                ..InputModifiers::none()
            },
            InputPhase::Repeat,
        )),
        &platform,
    );
    assert_eq!(state.active_page_id(), second);
    assert!(state.to_notification_view_model().is_none());
    state.apply_input_with_platform(ctrl('w'), &platform);
    assert!(state.to_notification_view_model().is_some());
    state.apply_input_with_platform(InputEvent::from_key_label("Tab"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert_eq!(state.active_page_id(), first);
    assert_eq!(
        state.to_editor_view_model().source_lines,
        vec!["first draft"]
    );
    state.apply_input_with_platform(ctrl('z'), &platform);
    assert_eq!(
        state.to_editor_view_model().source_lines,
        vec!["first draf"]
    );
}

#[test]
fn f10_and_arrow_keys_operate_menus_without_typing_into_the_document() {
    let fixture = FixtureRoot::new("keyboard-menu");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "draft");
    state.apply_input_with_platform(InputEvent::from_key_label("F10"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Right"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    assert_eq!(
        state.to_editor_view_model().open_menu,
        Some(EditorMenu::Edit)
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert_eq!(state.to_editor_view_model().source_lines, vec!["draf"]);
    assert!(state.to_editor_view_model().open_menu.is_none());
}

#[test]
fn search_field_clipboard_and_word_keys_never_edit_the_document() {
    let fixture = FixtureRoot::new("search-field-clipboard");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "original document");
    state.apply_input_with_platform(ctrl('f'), &platform);
    state.apply_input_with_platform(InputEvent::Paste("first second".into()), &platform);
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Backspace,
            InputModifiers::CTRL,
        )),
        &platform,
    );
    assert_eq!(
        state
            .to_editor_view_model()
            .search_bar
            .unwrap()
            .query
            .value(),
        "first "
    );
    state.apply_input_with_platform(ctrl('a'), &platform);
    state.apply_input_with_platform(ctrl('x'), &platform);
    assert_eq!(
        state
            .to_editor_view_model()
            .search_bar
            .unwrap()
            .query
            .value(),
        ""
    );
    state.apply_input_with_platform(ctrl('v'), &platform);
    assert_eq!(
        state
            .to_editor_view_model()
            .search_bar
            .unwrap()
            .query
            .value(),
        "first "
    );
    assert_eq!(
        state.to_editor_view_model().source_lines,
        vec!["original document"]
    );
}

#[test]
fn soft_wrap_keyboard_navigation_resize_and_save_keep_source_unchanged() {
    let fixture = FixtureRoot::new("soft-wrap-navigation");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("notes.txt");
    let source = "中文e\u{301}👩‍💻 abc ".repeat(60);
    fs::write(&path, &source).unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    let toggle = InputEvent::Key(KeyInput::with_phase(
        InputKey::Char('z'),
        InputModifiers {
            alt: true,
            ..InputModifiers::none()
        },
        InputPhase::Press,
    ));
    state.apply_input_with_platform(toggle.clone(), &platform);
    let model = state.to_editor_view_model();
    assert!(model.soft_wrap);
    assert!(!model.dirty);
    let wrapped = model.wrap_layout.unwrap();
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    assert_eq!(
        state.to_editor_view_model().cursor_offset,
        Some(wrapped.row(1).unwrap().range.start)
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Up"), &platform);
    assert_eq!(state.to_editor_view_model().cursor_offset, Some(0));
    state.apply_input_with_platform(
        InputEvent::Resize {
            width: 64,
            height: 22,
        },
        &platform,
    );
    let resized = state.to_editor_view_model();
    assert!(resized.wrap_layout.unwrap().width < wrapped.width);
    assert_eq!(resized.horizontal_scroll, 0);
    state.apply_input_with_platform(toggle, &platform);
    assert!(!state.to_editor_view_model().soft_wrap);
    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn completed_background_wrap_reveals_the_caret_in_a_large_file() {
    let fixture = FixtureRoot::new("large-soft-wrap");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("large.txt");
    fs::write(&path, "a".repeat(100_000)).unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Char('z'),
            InputModifiers {
                alt: true,
                ..InputModifiers::none()
            },
            InputPhase::Press,
        )),
        &platform,
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        state.apply_input_with_platform(InputEvent::Tick, &platform);
        let model = state.to_editor_view_model();
        if let Some(wrapped) = model.wrap_layout {
            let (row, _) = wrapped.position(model.cursor_offset.unwrap());
            let layout = current_editor_layout(&state);
            assert!(
                (layout.visible_start..layout.visible_start + layout.visible_capacity)
                    .contains(&row)
            );
            assert!(!model.dirty);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn json_shortcut_is_reachable_and_undo_restores_compact_source() {
    let fixture = FixtureRoot::new("json-format-shortcut");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("data.json");
    fs::write(&path, "{\"a\":1,\"b\":{\"c\":2}}").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    state.apply_input_with_platform(ctrl_shift('j'), &platform);
    let model = state.to_editor_view_model();
    assert!(model.dirty);
    assert!(model.source_lines.iter().any(|line| line == "  \"a\": 1,"));
    assert!(model.source_lines.iter().any(|line| line == "    \"c\": 2"));
    state.apply_input_with_platform(ctrl('z'), &platform);
    assert!(!state.to_editor_view_model().dirty);
    assert_eq!(
        state.to_editor_view_model().source_lines,
        vec!["{\"a\":1,\"b\":{\"c\":2}}"]
    );
}

#[test]
fn inline_find_replace_cancel_and_atomic_undo_work_from_keyboard() {
    let fixture = FixtureRoot::new("search-keyboard");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents/notes.txt"), "cat cat").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    state.apply_input_with_platform(ctrl('f'), &platform);
    type_text(&mut state, &platform, "cat");
    assert_eq!(&*state.to_editor_view_model().search_matches, &[0..3, 4..7]);
    assert_eq!(state.to_editor_view_model().cursor_offset, Some(3));
    state.apply_input_with_platform(InputEvent::from_key_label("F3"), &platform);
    assert_eq!(state.to_editor_view_model().cursor_offset, Some(7));
    state.apply_input_with_platform(ctrl('r'), &platform);
    type_text(&mut state, &platform, "dog");
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert!(state.to_editor_view_model().search_bar.is_none());
    assert_eq!(state.to_editor_view_model().source_lines, vec!["cat cat"]);
    state.apply_input_with_platform(ctrl('r'), &platform);
    // The selected match seeds the query; the remembered replacement is selected explicitly.
    state.apply_input_with_platform(ctrl('a'), &platform);
    type_text(&mut state, &platform, "dog");
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Enter,
            InputModifiers {
                control: true,
                ..InputModifiers::none()
            },
            InputPhase::Press,
        )),
        &platform,
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while state.to_editor_view_model().source_lines != vec!["dog dog"] && Instant::now() < deadline
    {
        state.apply_input_with_platform(InputEvent::Tick, &platform);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.to_editor_view_model().source_lines, vec!["dog dog"]);
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    state.apply_input_with_platform(ctrl('z'), &platform);
    assert_eq!(state.to_editor_view_model().source_lines, vec!["cat cat"]);
}

#[test]
fn launcher_editor_entry_opens_a_plain_text_document() {
    let fixture = FixtureRoot::new("home-open");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);

    open_editor_from_home(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(state.focused_component(), ShellComponent::Editor);
    assert_eq!(
        state.screen_stack(),
        &[
            ShellScreen::Home,
            ShellScreen::Launcher,
            ShellScreen::Editor
        ]
    );
    let editor = state.to_editor_view_model();
    assert_eq!(editor.file_name, "Untitled.txt");
    assert_eq!(editor.mode, EditorMode::Source);
    assert!(!editor.dirty);
    assert!(editor.blocks.is_empty());
    assert!(current_editor_layout(&state).modes.is_empty());
}

#[test]
fn explorer_opens_c_with_cached_highlights_that_update_after_typing() {
    let fixture = FixtureRoot::new("c-highlights");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents/main.c"), "int x = 42;").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    let model = state.to_editor_view_model();
    assert!(model.line_markers.is_empty());
    assert!(
        model.source.is_none(),
        "the shell still sends only a viewport"
    );
    assert_eq!(
        model.syntax_highlights[0].kind,
        document_engine::syntax::HighlightKind::StorageType
    );
    assert!(std::sync::Arc::ptr_eq(
        &model.syntax_highlights,
        &state.to_editor_view_model().syntax_highlights
    ));
    type_text(&mut state, &platform, "/*");
    let edited = state.to_editor_view_model();
    assert_eq!(
        edited.line_markers[0].change,
        document_engine::line_changes::LineChange::Modified
    );
    assert_eq!(edited.syntax_highlights.len(), 1);
    assert_eq!(
        edited.syntax_highlights[0].kind,
        document_engine::syntax::HighlightKind::Comment
    );
    assert_eq!(
        fs::read_to_string(fixture.path().join("Documents/main.c")).unwrap(),
        "int x = 42;"
    );
}

#[test]
fn editor_accepts_unicode_and_inserts_spaces_to_the_next_tab_stop() {
    let fixture = FixtureRoot::new("unicode-tab");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);

    type_text(&mut state, &platform, "你好🙂");
    state.apply_input_with_platform(InputEvent::from_key_label("Tab"), &platform);
    state.apply_input_with_platform(ctrl_shift('m'), &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(editor.mode, EditorMode::Source);
    assert_eq!(editor.source_lines.join("\n"), "你好🙂  ");
    assert!(editor.dirty);
    assert_eq!(editor.cursor.map(|cursor| cursor.column), Some(8));
}

#[test]
fn source_caret_reveals_a_long_line_and_the_horizontal_scrollbar_moves_the_viewport() {
    let fixture = FixtureRoot::new("source-horizontal-caret");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(
        fixture.path().join("Documents").join("wide.log"),
        "0123456789".repeat(30),
    )
    .expect("seed wide log");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    assert!(state.to_editor_view_model().read_only);

    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    let home = state.to_editor_view_model();
    let home_layout = current_editor_layout(&state);
    assert_eq!(home.horizontal_scroll, 0);
    assert!(home_layout.horizontal_scrollbar.is_some());

    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    let end = state.to_editor_view_model();
    let end_layout = current_editor_layout(&state);
    let cursor = end.cursor.expect("Source caret");
    assert!(end.horizontal_scroll > 0);
    assert!(cursor.column >= end.horizontal_scroll);
    assert!(
        cursor.column
            < end
                .horizontal_scroll
                .saturating_add(usize::from(end_layout.canvas.width))
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    let scrollbar = current_editor_layout(&state)
        .horizontal_scrollbar
        .expect("horizontal scrollbar");
    let track_end = (scrollbar.track.right().saturating_sub(1), scrollbar.track.y);

    // Match Explorer: the track is not itself a draggable grab target.
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, track_end),
        &platform,
    );
    assert_eq!(state.to_editor_view_model().horizontal_scroll, 0);

    let grab = (
        scrollbar.thumb.x.saturating_add(scrollbar.thumb.width / 2),
        scrollbar.thumb.y - 1,
    );
    let captured_track_end = (track_end.0, 0);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, captured_track_end),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, captured_track_end),
        &platform,
    );

    let model = state.to_editor_view_model();
    let layout = current_editor_layout(&state);
    assert_eq!(
        model.horizontal_scroll,
        model
            .horizontal_content_width
            .saturating_sub(usize::from(layout.canvas.width))
    );
}

#[test]
fn source_caret_follows_vertical_navigation_in_editable_and_read_only_files() {
    for name in ["notes.txt", "service.log"] {
        let fixture = FixtureRoot::new("source-vertical-caret");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        // Long lines reserve a horizontal scrollbar, reducing the visible height.
        let source = (0..100)
            .map(|line| format!("line {line:03} {}", "x".repeat(150)))
            .collect::<Vec<_>>()
            .join("\n");
        let path = fixture.path().join("Documents").join(name);
        fs::write(&path, &source).unwrap();
        let mut state = system_home(&platform);
        open_only_document_in_editor(&mut state, &platform);
        assert_eq!(
            state.to_editor_view_model().read_only,
            name.ends_with(".log")
        );
        assert!(current_editor_layout(&state).horizontal_scrollbar.is_some());
        let initial_top = current_editor_layout(&state).visible_start;
        state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
        assert_eq!(current_editor_layout(&state).visible_start, initial_top);

        // Logs start at the bottom with a requested offset clamped by layout.
        // Cross both edges repeatedly, including Shift+Down selection.
        for (key, shift) in [
            (InputKey::Up, false),
            (InputKey::Down, true),
            (InputKey::Up, false),
            (InputKey::Down, false),
        ] {
            for _ in 0..105 {
                state.apply_input_with_platform(
                    InputEvent::Key(KeyInput::with_phase(
                        key.clone(),
                        InputModifiers {
                            shift,
                            ..InputModifiers::none()
                        },
                        InputPhase::Press,
                    )),
                    &platform,
                );
                let model = state.to_editor_view_model();
                let layout = current_editor_layout(&state);
                let cursor = model.cursor.unwrap();
                assert!(
                    (layout.visible_start..layout.visible_start + layout.visible_capacity)
                        .contains(&cursor.line),
                    "{name}: {key:?} left caret {cursor:?} outside visible rows {}..{}",
                    layout.visible_start,
                    layout.visible_start + layout.visible_capacity,
                );
                let window = model.source_window.as_ref().unwrap();
                assert!(
                    window.lines[cursor.line - window.first_line]
                        .text
                        .starts_with(&format!("line {:03}", cursor.line))
                );
                if shift && cursor.line > 0 {
                    let selection = model.selection.unwrap();
                    assert_eq!(selection.anchor.line, 0);
                    assert_eq!(selection.active.line, cursor.line);
                }
            }
            assert_source_caret_rendered(&state);
        }
        // Manual wheel scrolling stays independent until the next caret action.
        let canvas = current_editor_layout(&state).canvas;
        let old_top = current_editor_layout(&state).visible_start;
        state.apply_input_with_platform(
            InputEvent::mouse_scroll(ui::ScrollDirection::Up, (canvas.x, canvas.y)),
            &platform,
        );
        assert_eq!(current_editor_layout(&state).visible_start, old_top - 3);
        assert_eq!(state.to_editor_view_model().cursor.unwrap().line, 99);
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
        assert_eq!(current_editor_layout(&state).visible_start, old_top);
        assert_source_caret_rendered(&state);
        assert!(!state.to_editor_view_model().dirty);
        assert_eq!(fs::read_to_string(path).unwrap(), source);
    }
}

#[test]
fn source_caret_follows_newlines_beyond_the_bottom_edge() {
    let fixture = FixtureRoot::new("source-vertical-edit");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    for line in 1..70 {
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        let model = state.to_editor_view_model();
        let layout = current_editor_layout(&state);
        assert_eq!(model.cursor.unwrap().line, line);
        assert!(line < layout.visible_start + layout.visible_capacity);
    }
    assert!(state.to_editor_view_model().dirty);
}

#[test]
fn unicode_document_can_scroll_horizontally_past_short_lines() {
    let fixture = FixtureRoot::new("unicode-horizontal-scroll");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let short_line = format!("{}好", "a".repeat(106));
    let source = format!("{short_line}\n{}", "x".repeat(300));
    let path = fixture.path().join("Documents/mixed.txt");
    fs::write(&path, &source).unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);

    // Revealing the caret on the long line also clips the shorter Unicode line.
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("End"), &platform);
    let model = state.to_editor_view_model();
    assert!(model.horizontal_scroll > 108);
    assert_eq!(
        model.source_window.as_ref().unwrap().lines[0].text.as_ref(),
        ""
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    let scrollbar = current_editor_layout(&state).horizontal_scrollbar.unwrap();
    let grab = (scrollbar.thumb.x, scrollbar.thumb.bottom());
    let end = (scrollbar.track.right().saturating_sub(1), scrollbar.track.y);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(InputEvent::mouse_drag(PointerButton::Left, end), &platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, end), &platform);
    let model = state.to_editor_view_model();
    assert!(model.horizontal_scroll > 108);
    assert_eq!(
        model.source_window.as_ref().unwrap().lines[0].text.as_ref(),
        ""
    );
    assert_eq!(state.active_screen(), ShellScreen::Editor);

    state.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    let model = state.to_editor_view_model();
    assert_eq!(model.horizontal_scroll, 0);
    assert_eq!(
        model.source_window.as_ref().unwrap().lines[0].text.as_ref(),
        short_line
    );
    assert!(!model.dirty);
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn editor_vertical_scrollbar_thumb_drags_to_both_ends() {
    let fixture = FixtureRoot::new("vertical-scrollbar-drag");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let contents = (0..160)
        .map(|index| format!("line-{index:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(fixture.path().join("Documents").join("long.log"), contents).expect("seed long log");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);

    let scrollbar = current_editor_layout(&state)
        .vertical_scrollbar
        .expect("vertical scrollbar");
    let initial_start = current_editor_layout(&state).visible_start;
    let track_start = (scrollbar.track.x, scrollbar.track.y);

    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, track_start),
        &platform,
    );
    assert_eq!(current_editor_layout(&state).visible_start, initial_start);

    let grab = (
        scrollbar.thumb.x - 1,
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let captured_track_start = (0, track_start.1);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, captured_track_start),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, captured_track_start),
        &platform,
    );
    assert_eq!(current_editor_layout(&state).visible_start, 0);

    let layout = current_editor_layout(&state);
    let scrollbar = layout
        .vertical_scrollbar
        .expect("vertical scrollbar after dragging up");
    let grab = (
        scrollbar.thumb.right(),
        scrollbar.thumb.y.saturating_add(scrollbar.thumb.height / 2),
    );
    let track_end = (
        scrollbar.track.x,
        scrollbar.track.bottom().saturating_sub(1),
    );
    let captured_track_end = (0, track_end.1);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(
        InputEvent::mouse_drag(PointerButton::Left, captured_track_end),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, captured_track_end),
        &platform,
    );
    let layout = current_editor_layout(&state);
    assert_eq!(
        layout.visible_start,
        layout
            .document_line_count
            .saturating_sub(layout.visible_capacity)
    );
}

#[test]
fn plain_text_editor_omits_markdown_controls_and_preserves_markdown_syntax() {
    let fixture = FixtureRoot::new("plain-text-controls");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);

    type_text(&mut state, &platform, "# **text**");
    state.apply_input_with_platform(ctrl('a'), &platform);
    for shortcut in [
        ctrl('b'),
        ctrl('i'),
        ctrl('k'),
        ctrl_shift('m'),
        ctrl_shift('x'),
        InputEvent::from_key_label("Ctrl+Alt+2"),
    ] {
        state.apply_input_with_platform(shortcut, &platform);
    }

    let editor = state.to_editor_view_model();
    assert_eq!(editor.mode, EditorMode::Source);
    assert_eq!(editor.source_lines.join("\n"), "# **text**");
    assert!(editor.render_blocks().is_empty());

    let layout = current_editor_layout(&state);
    assert!(layout.modes.is_empty());
    assert_eq!(
        layout
            .menus
            .iter()
            .map(|item| item.menu)
            .collect::<Vec<_>>(),
        vec![
            EditorMenu::File,
            EditorMenu::Edit,
            EditorMenu::View,
            EditorMenu::Help
        ]
    );
    assert!(
        layout
            .toolbar_items
            .iter()
            .any(|item| item.action == ui::EditorToolbarAction::Save)
    );

    let coordinates = editor_canvas_point(&state);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, coordinates),
        &platform,
    );
    assert_eq!(state.to_editor_view_model().quick_menu, None);
}

#[test]
fn escape_closes_an_open_menu_and_keeps_the_editor_at_its_root() {
    let fixture = FixtureRoot::new("escape-menu");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);

    let file_menu = current_editor_layout(&state)
        .menus
        .into_iter()
        .find(|menu| menu.menu == EditorMenu::File)
        .expect("File menu");
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, (file_menu.area.x, file_menu.area.y)),
        &platform,
    );
    assert_eq!(
        state.to_editor_view_model().open_menu,
        Some(EditorMenu::File)
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(state.to_editor_view_model().open_menu, None);

    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
}
#[test]
fn held_direction_keys_accelerate_non_linearly_with_slower_vertical_shift_selection() {
    let fixture = FixtureRoot::new("cursor-acceleration");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    for character in "01234567890123456789\n".repeat(20).chars() {
        state.apply_input(InputEvent::from_key_label(character.to_string()));
    }
    state.apply_input(ctrl_shift('m'));
    let started_at = Instant::now();
    let shift = InputModifiers {
        shift: true,
        ..InputModifiers::none()
    };

    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(InputKey::Up, shift, InputPhase::Press)),
        started_at,
    );
    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Up,
            shift,
            InputPhase::Repeat,
        )),
        started_at + Duration::from_millis(5_100),
    );
    let vertical = state.to_editor_view_model();
    assert_eq!(vertical.cursor.map(|cursor| cursor.line), Some(16));
    let selection = vertical.selection.expect("accelerated Shift selection");
    assert_eq!(selection.anchor.line, 20);
    assert_eq!(selection.active.line, 16);

    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Up,
            shift,
            InputPhase::Release,
        )),
        started_at + Duration::from_millis(5_200),
    );
    state.apply_input_at(
        InputEvent::from_key_label("Home"),
        started_at + Duration::from_millis(5_300),
    );
    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Press,
        )),
        started_at + Duration::from_secs(6),
    );
    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Repeat,
        )),
        started_at + Duration::from_millis(6_650),
    );
    assert_eq!(
        state
            .to_editor_view_model()
            .cursor
            .map(|cursor| cursor.column),
        Some(2),
        "movement before the activation delay should retain one-cell precision"
    );
    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Repeat,
        )),
        started_at + Duration::from_millis(6_850),
    );
    assert_eq!(
        state
            .to_editor_view_model()
            .cursor
            .map(|cursor| cursor.column),
        Some(4),
        "the quadratic curve should begin after 750 milliseconds"
    );
    state.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Repeat,
        )),
        started_at + Duration::from_millis(8_100),
    );
    assert_eq!(
        state
            .to_editor_view_model()
            .cursor
            .map(|cursor| cursor.column),
        Some(12),
        "horizontal movement should reach its higher eight-cell maximum"
    );
}

#[test]
fn editor_settings_restore_defaults_and_persist_saved_acceleration_values() {
    let fixture = FixtureRoot::new("cursor-acceleration-settings");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let manager = storage::StorageManager::open(app_paths(fixture.path()))
        .expect("open storage")
        .manager;
    let mut config = manager.load_config().expect("load config");
    config.editor.explorer_open_extensions = vec!["rs".to_string()];
    manager.save_config(&config).expect("save custom suffix");
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);

    open_editor_preferences(&mut state, &platform);
    assert_eq!(cursor_form_value(&state, "enabled"), "true");
    assert_eq!(cursor_form_value(&state, "delay"), "750");
    assert_eq!(cursor_form_value(&state, "horizontal"), "8");
    assert_eq!(cursor_form_value(&state, "vertical"), "3");

    click_editor_setting(
        &mut state,
        &platform,
        "management.field.editor.settings.enabled",
    );
    click_editor_setting(
        &mut state,
        &platform,
        "management.field.editor.settings.delay.increase",
    );
    assert_eq!(cursor_form_value(&state, "enabled"), "false");
    assert_eq!(cursor_form_value(&state, "delay"), "1000");
    state.apply_input_with_platform(InputEvent::from_key_label("R"), &platform);
    assert_eq!(cursor_form_value(&state, "enabled"), "true");
    assert_eq!(cursor_form_value(&state, "delay"), "750");

    state.apply_input_with_platform(InputEvent::from_key_label("T"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Tab"), &platform);
    state.apply_input_with_platform(InputEvent::key(InputKey::Char('+')), &platform);
    state.apply_input_with_platform(ctrl('s'), &platform);
    assert!(state.to_editor_view_model().settings.is_none());

    let stored = storage::StorageManager::open(app_paths(fixture.path()))
        .expect("reopen storage")
        .manager
        .load_config()
        .expect("load persisted config")
        .editor;
    assert!(!stored.cursor_acceleration_enabled);
    assert_eq!(stored.cursor_acceleration_delay_ms, 1_000);
    assert_eq!(stored.cursor_acceleration_ramp_ms, 1_250);
    assert!(stored.cursor_vertical_max_step < stored.cursor_horizontal_max_step);
    assert_eq!(stored.explorer_open_extensions, vec!["rs".to_string()]);

    let mut reloaded = system_home(&platform);
    open_editor_from_home(&mut reloaded, &platform);
    open_editor_preferences(&mut reloaded, &platform);
    assert_eq!(cursor_form_value(&reloaded, "enabled"), "false");
    assert_eq!(cursor_form_value(&reloaded, "delay"), "1000");
    click_editor_setting(
        &mut reloaded,
        &platform,
        "management.cancel.editor.settings",
    );

    type_text(&mut reloaded, &platform, "abcdefghijklmnopqrst");
    reloaded.apply_input_with_platform(ctrl_shift('m'), &platform);
    reloaded.apply_input_with_platform(InputEvent::from_key_label("Home"), &platform);
    let started_at = Instant::now();
    reloaded.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Press,
        )),
        started_at,
    );
    reloaded.apply_input_at(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Right,
            InputModifiers::none(),
            InputPhase::Repeat,
        )),
        started_at + Duration::from_secs(6),
    );
    assert_eq!(
        reloaded
            .to_editor_view_model()
            .cursor
            .map(|cursor| cursor.column),
        Some(2),
        "the persisted off switch must keep held movement at one cell per event"
    );
}

#[test]
fn ctrl_c_copies_selection_in_editor_instead_of_shutting_down() {
    let fixture = FixtureRoot::new("copy");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "copy me");
    state.apply_input_with_platform(ctrl('a'), &platform);

    let action = state.apply_input_with_platform(InputEvent::from_key_label("Ctrl+C"), &platform);

    assert_eq!(action, ShellAction::Redraw);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(!state.shutdown_requested());
    assert_eq!(state.status(), "Copied");
    assert!(state.to_editor_view_model().status_message.is_none());
    state.apply_input_with_platform(InputEvent::from_key_label("Delete"), &platform);
    state.apply_input_with_platform(ctrl('v'), &platform);
    assert_eq!(state.to_editor_view_model().source_lines, ["copy me"]);
}

#[test]
fn dirty_editor_close_can_be_cancelled_or_discarded() {
    let fixture = FixtureRoot::new("dirty-close");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "unsaved");

    state.apply_input_with_platform(ctrl('w'), &platform);
    let modal = state
        .to_notification_view_model()
        .expect("dirty-close modal");
    assert_eq!(modal.title, "Unsaved document");
    assert_eq!(
        modal
            .actions
            .iter()
            .map(|action| action.label.as_str())
            .collect::<Vec<_>>(),
        vec!["Save", "Discard", "Cancel"]
    );

    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(state.to_notification_view_model().is_none());
    assert!(state.to_editor_view_model().dirty);

    state.apply_input_with_platform(ctrl('w'), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Tab"), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);

    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert_eq!(
        state.screen_stack(),
        &[ShellScreen::Home, ShellScreen::Launcher]
    );
    assert!(state.to_notification_view_model().is_none());
}

#[test]
fn opening_the_picker_keeps_the_dirty_document_and_cancel_returns_to_it() {
    let fixture = FixtureRoot::new("dirty-open-cancel");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "keep this unsaved text");
    let page = state.active_page_id();
    state.apply_input_with_platform(ctrl('o'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(state.to_notification_view_model().is_none());
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_page_id(), page);
    let editor = state.to_editor_view_model();
    assert_eq!(editor.source_lines.join("\n"), "keep this unsaved text");
    assert!(editor.dirty);
}

#[test]
fn opening_another_file_keeps_the_original_buffer_and_recovery() {
    let fixture = FixtureRoot::new("dirty-open-discard");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let current = documents.join("note.md");
    let replacement = documents.join("other.md");
    fs::write(&current, "original").expect("seed current document");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    fs::write(&replacement, "replacement").expect("seed replacement document");
    type_text(&mut state, &platform, "local ");
    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let paths = app_paths(fixture.path());
    let user_key = state.auth_session().unwrap().user_id.clone();
    let original_recovery =
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(original_recovery.len(), 1);

    state.apply_input_with_platform(ctrl('o'), &platform);

    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(
        fs::read_to_string(&current).expect("current document remains untouched"),
        "original"
    );
    let entries = state.to_explorer_view_model().entries;
    let replacement_index = entries
        .iter()
        .position(|entry| entry.name == "other.md")
        .expect("replacement entry");
    for _ in 0..replacement_index {
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(
        editor.path_hint.as_deref(),
        Some(replacement.to_string_lossy().as_ref())
    );
    assert_eq!(editor.mode, EditorMode::Source);
    assert_eq!(editor.source_lines.join("\n"), "replacement");
    assert!(!editor.dirty);
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap(),
        original_recovery
    );
    type_text(&mut state, &platform, "edited ");
    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let replacement_recovery =
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(replacement_recovery.len(), 2);
    assert!(
        replacement_recovery
            .iter()
            .any(|r| r.0 == original_recovery[0].0)
    );
}

#[test]
fn failed_picker_replacement_keeps_the_original_document_and_recovery() {
    let fixture = FixtureRoot::new("failed-replacement-recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    fs::write(documents.join("original.txt"), "original").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    let original_page = state.active_page_id();
    type_text(&mut state, &platform, "unsaved ");
    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let paths = app_paths(fixture.path());
    let user_key = state.auth_session().unwrap().user_id.clone();
    let before = document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    let file = fs::File::create(documents.join("z-too-large.txt")).unwrap();
    file.set_len(platform::MAX_DOCUMENT_BYTES + 1).unwrap();
    drop(file);
    state.apply_input_with_platform(ctrl('o'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    let picker_page = state.active_page_id();
    let index = state
        .to_explorer_view_model()
        .entries
        .iter()
        .position(|entry| entry.name == "z-too-large.txt")
        .unwrap();
    for _ in 0..index {
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.active_page_id(), picker_page);
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap(),
        before
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_page_id(), original_page);
    assert_eq!(
        state.to_editor_view_model().source_lines.join("\n"),
        "unsaved original"
    );
    assert!(state.to_editor_view_model().dirty);
    assert!(state.to_editor_view_model().status_message.is_none());
    assert!(state.to_editor_view_model().dirty);
    assert!(
        document_engine::recovery::claim_next_editor_recovery(&paths, &user_key)
            .unwrap()
            .is_none()
    );
}

#[test]
fn save_then_open_continues_to_the_picker_after_the_save_succeeds() {
    let fixture = FixtureRoot::new("dirty-open-save");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let current = documents.join("note.md");
    let replacement = documents.join("other.md");
    fs::write(&current, "original").expect("seed current document");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    fs::write(&replacement, "replacement").expect("seed replacement document");
    type_text(&mut state, &platform, "saved ");

    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);
    state.apply_input_with_platform(ctrl('o'), &platform);

    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(
        fs::read_to_string(&current).expect("saved current document"),
        "saved original"
    );
    let entries = state.to_explorer_view_model().entries;
    let replacement_index = entries
        .iter()
        .position(|entry| entry.name == "other.md")
        .expect("replacement entry");
    for _ in 0..replacement_index {
        state.apply_input_with_platform(InputEvent::from_key_label("Down"), &platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(
        editor.path_hint.as_deref(),
        Some(replacement.to_string_lossy().as_ref())
    );
    assert_eq!(editor.mode, EditorMode::Source);
    assert_eq!(editor.source_lines.join("\n"), "replacement");
}

#[test]
fn explorer_opens_markdown_and_ctrl_s_saves_the_edited_document() {
    let fixture = FixtureRoot::new("open-save");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("note.md");
    fs::write(&path, "original").expect("seed markdown");
    let mut state = system_home(&platform);

    open_only_document_in_editor(&mut state, &platform);
    type_text(&mut state, &platform, "edited ");
    assert_eq!(
        state.to_editor_view_model().line_markers[0].change,
        document_engine::line_changes::LineChange::Modified
    );
    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(
        fs::read_to_string(&path).expect("saved markdown"),
        "edited original"
    );
    let editor = state.to_editor_view_model();
    assert_eq!(
        editor.path_hint.as_deref(),
        Some(path.to_string_lossy().as_ref())
    );
    assert!(!editor.dirty);
    assert!(editor.status_message.is_none());
    assert!(state.status().starts_with("Saved "));
    assert!(editor.line_markers.is_empty());
}

#[test]
fn explorer_opens_word_as_rendered_read_only_markdown() {
    let fixture = FixtureRoot::new("word-preview");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let manager = storage::StorageManager::open(app_paths(fixture.path()))
        .unwrap()
        .manager;
    let mut config = manager.load_config().unwrap();
    config.editor.vim_mode_enabled = true;
    manager.save_config(&config).unwrap();
    let path = fixture.path().join("Documents/巡检.DOCX");
    let original = include_bytes!("fixtures/editor/preview.docx");
    fs::write(&path, original).unwrap();
    let mut state = system_home(&platform);

    open_only_document_in_editor(&mut state, &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(editor.file_name, "巡检.DOCX");
    assert_eq!(editor.mode, EditorMode::Rich);
    assert!(editor.read_only);
    assert!(editor.render_blocks().iter().any(|block| matches!(
        block, EditorRenderBlock::Heading { level: 1, spans } if spans[0].text == "巡检报告"
    )));
    assert!(editor.render_blocks().iter().any(|block| matches!(
        block, EditorRenderBlock::RichTable { rows, .. } if rows[0][1].spans[0].text == "通畅"
    )));
    assert!(!editor.toolbar.can_save);
    assert!(current_editor_layout(&state).vim_toggle.is_empty());

    type_text(&mut state, &platform, "ignored");
    for input in [ctrl('s'), ctrl_shift('s'), InputEvent::key(InputKey::F(8))] {
        state.apply_input_with_platform(input, &platform);
    }
    wait_for_editor_background_tasks(&mut state, &platform);

    let preview = state.to_editor_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(preview.render_blocks(), editor.render_blocks());
    assert!(!preview.dirty);
    assert_eq!(preview.vim_mode, None);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn explorer_renders_word_table_cells_with_scientific_notation_in_the_grid() {
    for (name, original) in [
        (
            "记录.doc",
            include_bytes!("../../document-engine/tests/fixtures/office_preview/word-table.doc")
                .as_slice(),
        ),
        (
            "记录.docx",
            include_bytes!(
                "../../document-engine/tests/fixtures/office_preview/word-table-nested.docx"
            )
            .as_slice(),
        ),
    ] {
        let fixture = FixtureRoot::new("word-table-grid");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        let path = fixture.path().join("Documents").join(name);
        fs::write(&path, original).unwrap();
        let mut state = system_home(&platform);
        open_only_document_in_editor(&mut state, &platform);
        let model = state.to_editor_view_model();
        assert!(model.read_only);
        let context = ui::RenderContext::from_theme(
            &ui::TundraTheme::default_dark(),
            Default::default(),
            Default::default(),
        );
        let mut screen =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
        screen
            .draw(|frame| {
                ui::render_editor_contextual(frame, frame.area(), &model, &context);
            })
            .unwrap();
        let buffer = screen.backend().buffer();
        let lines: Vec<_> = (0..36)
            .map(|y| {
                (0..120)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect();
        assert!(
            lines.iter().any(|line| line.contains('┬')),
            "{name}: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("H₂O") && line.matches('│').count() >= 4),
            "{name}: {lines:?}"
        );
        assert!(
            lines.iter().all(|line| !line.contains("| --- |")),
            "{name}: {lines:?}"
        );
        assert_eq!(fs::read(path).unwrap(), original);
    }
}

#[test]
fn editor_open_picker_renders_excel_sheets_and_multiline_cells() {
    let fixture = FixtureRoot::new("excel-preview");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    let path = fixture.path().join("Documents/库存.xlsx");
    let original = include_bytes!("fixtures/editor/preview.xlsx");
    fs::write(&path, original).unwrap();
    open_editor_from_home(&mut state, &platform);
    state.apply_input_with_platform(ctrl('o'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.to_explorer_view_model().entries.len(), 1);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(editor.file_name, "库存.xlsx");
    assert_eq!(editor.mode, EditorMode::Rich);
    assert!(editor.read_only);
    let headings: Vec<_> = editor
        .render_blocks()
        .iter()
        .filter_map(|block| match block {
            EditorRenderBlock::Heading { spans, .. } => Some(spans[0].text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(headings, ["库存", "价格"]);
    let tables: Vec<_> = editor
        .render_blocks()
        .iter()
        .filter_map(|block| match block {
            EditorRenderBlock::RichTable { rows, .. } => Some(rows),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0][0][0].spans[0].text, "螺丝|A");
    assert_eq!(
        tables[0][0][1]
            .spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<String>(),
        format!("第一行\n第二行 <明细> {}End42", "a".repeat(40))
    );
    assert_eq!(tables[1][0][0].spans[0].text, "42.5");
    assert_eq!(fs::read(path).unwrap(), original);

    let context = ui::RenderContext::from_theme(
        &ui::TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                let area = match ui::compute_shell_layout(frame.area()) {
                    ShellLayout::Compact(compact) => compact,
                    ShellLayout::Full { main, .. } => main,
                };
                ui::render_editor_contextual(frame, area, &editor, &context);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert!(
            (0..height).any(|y| {
                let row = (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>();
                row.contains("End42")
            }),
            "long cell text must remain visible at {width}x{height}"
        );
    }
}

#[test]
fn editor_picker_prepares_standalone_and_embedded_pictures_before_scrolling() {
    for (name, bytes, embedded) in [
        (
            "照片.PNG",
            include_bytes!("fixtures/editor/red-blue.png").as_slice(),
            false,
        ),
        (
            "照片.HEIC",
            include_bytes!("fixtures/editor/red-blue.heic").as_slice(),
            false,
        ),
        (
            "插图.docx",
            include_bytes!("fixtures/editor/illustrated.docx").as_slice(),
            true,
        ),
    ] {
        let fixture = FixtureRoot::new("prepared-picture");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        let path = fixture.path().join("Documents").join(name);
        fs::write(&path, bytes).unwrap();
        let mut state = new_user_home_state(&platform);
        open_editor_from_home(&mut state, &platform);
        state.apply_input_with_platform(ctrl('o'), &platform);
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        wait_for_editor_background_tasks(&mut state, &platform);
        let model = state.to_editor_view_model();
        assert!(
            model.read_only && !model.vim_available,
            "{name}: {:?}",
            state.to_shell_chrome_view_model().status.error
        );
        let blocks = model.render_blocks();
        let picture = blocks
            .iter()
            .position(|block| matches!(block, EditorRenderBlock::Picture { .. }))
            .expect("decoded picture at open");
        let EditorRenderBlock::Picture { image, .. } = &blocks[picture] else {
            unreachable!()
        };
        assert_eq!([image.width, image.height], [160, 192]);
        let expected = [[255, 0, 0, 255], [0, 0, 255, 255]];
        let tolerance = if name.ends_with(".HEIC") { 20 } else { 0 };
        for (row, expected) in expected.into_iter().enumerate() {
            let actual = image.sample(0, row as u32, 1, 2);
            assert!(
                actual
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= tolerance),
                "{name}: {actual:?} differs from {expected:?}",
            );
        }
        if embedded {
            let has_text = |blocks: &[EditorRenderBlock], text: &str| {
                blocks.iter().any(|block| matches!(block, EditorRenderBlock::Paragraph(spans) if spans.iter().any(|s| s.text.contains(text))))
            };
            assert!(has_text(&blocks[..picture], "插图之前"));
            assert!(has_text(&blocks[picture + 1..], "插图之后"));
        }
        state.apply_input_with_platform(InputEvent::key(InputKey::Char('a')), &platform);
        state.apply_input_with_platform(ctrl('s'), &platform);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn explorer_scrolls_a_long_png_to_its_last_pixels() {
    let fixture = FixtureRoot::new("long-png-scroll");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents/长图.png");
    let original = include_bytes!("../../document-engine/tests/fixtures/long-bands.png");
    fs::write(&path, original).unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    assert!(state.to_editor_view_model().read_only);
    let context = ui::RenderContext::from_theme(
        &ui::TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
    let mut screen_color = |state: &ShellSession, bottom: bool| {
        let model = state.to_editor_view_model();
        let mut canvas = Rect::default();
        terminal
            .draw(|frame| {
                let area = match ui::compute_shell_layout(frame.area()) {
                    ShellLayout::Compact(compact) => compact,
                    ShellLayout::Full { main, .. } => main,
                };
                canvas = ui::render_editor_contextual(frame, area, &model, &context).canvas;
            })
            .unwrap();
        let y = if bottom {
            canvas.bottom() - 1
        } else {
            canvas.y
        };
        terminal.backend().buffer()[(canvas.x + canvas.width / 2, y)].bg
    };
    let first = current_editor_layout(&state);
    assert_eq!(first.visible_start, 0);
    assert_eq!(
        screen_color(&state, false),
        ratatui::style::Color::Rgb(230, 20, 30)
    );
    let last = first.document_line_count - first.visible_capacity;
    assert!(last > first.visible_capacity * 3);
    state.apply_input_with_platform(InputEvent::key(InputKey::Down), &platform);
    assert_eq!(current_editor_layout(&state).visible_start, 1);
    state.apply_input_with_platform(InputEvent::key(InputKey::PageDown), &platform);
    assert_eq!(
        current_editor_layout(&state).visible_start,
        first.visible_capacity
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::End), &platform);
    assert_eq!(current_editor_layout(&state).visible_start, last);
    assert_eq!(
        screen_color(&state, true),
        ratatui::style::Color::Rgb(40, 70, 220)
    );
    let canvas = (first.canvas.x, first.canvas.y);
    state.apply_input_with_platform(
        InputEvent::mouse_scroll(ui::ScrollDirection::Down, canvas),
        &platform,
    );
    assert_eq!(current_editor_layout(&state).visible_start, last);
    state.apply_input_with_platform(
        InputEvent::mouse_scroll(ui::ScrollDirection::Up, canvas),
        &platform,
    );
    assert_eq!(current_editor_layout(&state).visible_start, last - 3);
    state.apply_input_with_platform(InputEvent::key(InputKey::Home), &platform);
    assert_eq!(current_editor_layout(&state).visible_start, 0);
    let bar = current_editor_layout(&state).vertical_scrollbar.unwrap();
    let grab = (bar.thumb.x, bar.thumb.y);
    let end = (bar.track.x, bar.track.bottom() - 1);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, grab), &platform);
    state.apply_input_with_platform(InputEvent::mouse_drag(PointerButton::Left, end), &platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, end), &platform);
    assert_eq!(current_editor_layout(&state).visible_start, last);

    let zoom_in = current_editor_layout(&state)
        .status_items
        .into_iter()
        .find(|item| item.action == ui::EditorMenuAction::ZoomIn)
        .unwrap()
        .area;
    let point = (zoom_in.x, zoom_in.y);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, point),
        &platform,
    );
    assert!(current_editor_layout(&state).picture_window.is_none());
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
    let center = current_editor_layout(&state).picture_window.unwrap();
    assert!(center.limit[1] > 2);
    assert_eq!(center.offset[1], center.limit[1] / 2);
    state.apply_input_with_platform(InputEvent::key(InputKey::Up), &platform);
    assert_eq!(
        current_editor_layout(&state).visible_start,
        center.offset[1] as usize - 1
    );
    state.apply_input_with_platform(InputEvent::key(InputKey::Char('-')), &platform);
    assert_eq!(current_editor_layout(&state).visible_start, last);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn invalid_office_file_reports_conversion_error_and_keeps_existing_document() {
    let fixture = FixtureRoot::new("invalid-office-preview");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    fs::write(
        fixture.path().join("Documents/corrupt.xlsx"),
        "invalid workbook",
    )
    .unwrap();
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "unsaved draft");

    state.apply_input_with_platform(ctrl('o'), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    let error = state.to_shell_chrome_view_model().status.error.unwrap();
    assert!(error.contains("Office conversion failed"), "{error}");
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);

    let editor = state.to_editor_view_model();
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(editor.source_lines.join("\n"), "unsaved draft");
    assert!(editor.dirty);
}

#[test]
fn save_locks_editor_input_until_the_background_write_finishes() {
    let fixture = FixtureRoot::new("save-locks-input");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("notes.txt");
    fs::write(&path, "original").expect("seed text document");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    type_text(&mut state, &platform, "saved ");

    state.apply_input_with_platform(ctrl('s'), &platform);
    assert!(
        state
            .to_editor_view_model()
            .status_message
            .as_deref()
            .is_some_and(|message| message.starts_with("Saving"))
    );
    type_text(&mut state, &platform, "ignored ");
    wait_for_editor_background_tasks(&mut state, &platform);

    assert_eq!(
        fs::read_to_string(&path).expect("saved text document"),
        "saved original"
    );
    let editor = state.to_editor_view_model();
    assert_eq!(editor.source_lines.join("\n"), "saved original");
    assert!(!editor.dirty);
}

#[test]
fn log_name_variants_open_read_only_at_the_document_bottom() {
    let fixture = FixtureRoot::new("readonly-log-variants");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    let contents = (0..100)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    for file_name in ["service.log", "service.LOG", "service.log.1"] {
        let path = fixture.path().join("Documents").join(file_name);
        fs::write(&path, &contents).expect("seed log");

        open_only_document_in_editor(&mut state, &platform);

        let editor = state.to_editor_view_model();
        assert_eq!(editor.mode, EditorMode::Source);
        assert!(editor.read_only, "{file_name} must be read-only");
        assert!(editor.reload_available, "{file_name} must support reload");
        assert_eq!(editor.cursor.map(|cursor| cursor.line), Some(99));
        assert_eq!(
            editor.source_lines.last().map(String::as_str),
            Some("line 99")
        );
        assert!(editor.source_lines.iter().any(|line| line == "line 90"));
        let layout = current_editor_layout(&state);
        assert_eq!(
            layout.visible_start,
            layout
                .document_line_count
                .saturating_sub(layout.visible_capacity)
        );

        type_text(&mut state, &platform, "x");
        let unchanged = state.to_editor_view_model();
        assert_eq!(
            unchanged.source_lines.last().map(String::as_str),
            Some("line 99")
        );
        assert!(!unchanged.dirty);

        state.apply_input_with_platform(ctrl('w'), &platform);
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        state.close_page_instance(state.active_page_id());
        assert_eq!(state.active_screen(), ShellScreen::Home);
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn log_snapshot_changes_only_after_r_reload() {
    let fixture = FixtureRoot::new("log-reload-snapshot");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("service.log");
    fs::write(&path, "first\nsecond").expect("seed log");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);

    assert_eq!(
        state.to_editor_view_model().source_lines.join("\n"),
        "first\nsecond"
    );
    fs::write(&path, "first\nsecond\nthird").expect("append log snapshot");
    for _ in 0..3 {
        state.apply_input_with_platform(InputEvent::Tick, &platform);
        std::thread::yield_now();
    }
    assert_eq!(
        state.to_editor_view_model().source_lines.join("\n"),
        "first\nsecond",
        "an open log must not follow file changes automatically"
    );

    state.apply_input_with_platform(InputEvent::from_key_label("R"), &platform);
    assert!(
        state
            .to_editor_view_model()
            .status_message
            .as_deref()
            .is_some_and(|message| message.starts_with("Reloading"))
    );
    wait_for_editor_background_tasks(&mut state, &platform);

    let reloaded = state.to_editor_view_model();
    assert!(reloaded.read_only);
    assert!(reloaded.reload_available);
    assert!(reloaded.source_lines.join("\n").ends_with("third"));
    assert_eq!(reloaded.cursor.map(|cursor| cursor.line), Some(2));
}

#[test]
fn nested_file_picker_returns_to_the_original_directory_and_selection() {
    for select_file in [false, true] {
        let fixture = FixtureRoot::new("nested-picker-navigation");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        fs::write(
            fixture.path().join("Documents").join("original.txt"),
            "original contents",
        )
        .expect("seed document");
        let mut state = system_home(&platform);
        open_home_entry(&mut state, &platform, "explorer");
        let original = state.to_explorer_view_model();
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        wait_for_editor_background_tasks(&mut state, &platform);
        assert_eq!(state.active_screen(), ShellScreen::Editor);
        state.apply_input_with_platform(ctrl('o'), &platform);
        assert_eq!(
            state.screen_stack(),
            &[
                ShellScreen::Home,
                ShellScreen::Explorer,
                ShellScreen::Editor,
                ShellScreen::Explorer
            ]
        );
        state.apply_input_with_platform(
            InputEvent::from_key_label(if select_file { "Enter" } else { "Esc" }),
            &platform,
        );
        wait_for_editor_background_tasks(&mut state, &platform);
        assert_eq!(state.active_screen(), ShellScreen::Editor);
        state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
        if select_file {
            state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
        }
        assert_eq!(
            state.screen_stack(),
            &[ShellScreen::Home, ShellScreen::Explorer]
        );
        let restored = state.to_explorer_view_model();
        assert_eq!(restored.current_path, original.current_path);
        assert_eq!(restored.entries, original.entries);
        assert_eq!(restored.selected_index, original.selected_index);
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        wait_for_editor_background_tasks(&mut state, &platform);
        assert_eq!(state.active_screen(), ShellScreen::Editor);
    }
}

#[test]
fn escape_cancels_an_in_flight_large_file_open() {
    let fixture = FixtureRoot::new("cancel-large-open");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(
        fixture.path().join("Documents").join("large.txt"),
        vec![b'x'; 8 * 1024 * 1024],
    )
    .expect("seed large log");
    let mut state = system_home(&platform);
    open_home_entry(&mut state, &platform, "explorer");
    assert_eq!(state.active_screen(), ShellScreen::Explorer);

    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    assert!(
        state
            .to_editor_view_model()
            .status_message
            .as_deref()
            .is_some_and(|message| message.starts_with("Loading"))
    );
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    wait_for_editor_background_tasks(&mut state, &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
}

#[test]
fn editor_rejects_documents_above_the_one_gibibyte_limit_without_allocating_them() {
    let fixture = FixtureRoot::new("open-size-limit");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("oversized.txt");
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&path)
        .expect("create sparse oversized document");
    file.set_len(platform::MAX_DOCUMENT_BYTES + 1)
        .expect("size sparse oversized document");
    let mut state = system_home(&platform);

    open_home_entry(&mut state, &platform, "explorer");
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .error
            .as_deref()
            .is_some_and(|message| {
                message.contains("too large") && message.contains("1073741824")
            })
    );
}

#[test]
fn closing_editor_returns_to_the_original_explorer_for_markdown_and_text_files() {
    for (case, file_name, contents, expected_mode) in [
        (
            "close-to-explorer-markdown",
            "note.md",
            "# Title",
            EditorMode::Source,
        ),
        (
            "close-to-explorer-text",
            "note.txt",
            "plain text",
            EditorMode::Source,
        ),
    ] {
        let fixture = FixtureRoot::new(case);
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        fs::write(fixture.path().join("Documents").join(file_name), contents)
            .expect("seed editor document");
        let mut state = system_home(&platform);

        open_home_entry(&mut state, &platform, "explorer");
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        let explorer_before = state.to_explorer_view_model();
        let entry_names_before = explorer_before
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect::<Vec<_>>();

        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        wait_for_editor_background_tasks(&mut state, &platform);
        assert_eq!(state.active_screen(), ShellScreen::Editor);
        assert_eq!(state.to_editor_view_model().mode, expected_mode);

        state.apply_input_with_platform(ctrl('w'), &platform);

        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert_eq!(state.focused_component(), ShellComponent::Explorer);
        assert_eq!(
            state.screen_stack(),
            &[ShellScreen::Home, ShellScreen::Explorer]
        );
        let explorer_after = state.to_explorer_view_model();
        assert_eq!(explorer_after.current_path, explorer_before.current_path);
        assert_eq!(
            explorer_after.selected_index,
            explorer_before.selected_index
        );
        assert_eq!(
            explorer_after
                .entries
                .iter()
                .map(|entry| entry.name.clone())
                .collect::<Vec<_>>(),
            entry_names_before
        );
    }
}

#[test]
fn save_refuses_to_overwrite_a_file_changed_outside_the_editor() {
    let fixture = FixtureRoot::new("external-change");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("note.md");
    fs::write(&path, "original").expect("seed markdown");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    type_text(&mut state, &platform, "local ");
    fs::write(&path, "external").expect("external update");

    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert_eq!(
        fs::read_to_string(&path).expect("external contents"),
        "external"
    );
    let editor = state.to_editor_view_model();
    assert!(editor.dirty);
    assert!(editor.status_message.is_none());
    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .full_message()
            .contains("changed outside")
    );
}

#[test]
fn save_picker_keeps_filename_visible_while_browsing_and_saves_to_the_chosen_directory() {
    for (width, height, save_as) in [(140, 40, false), (108, 20, true)] {
        let fixture = FixtureRoot::new("save-picker-browse");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        let folder = fixture.path().join("Documents/destination");
        fs::create_dir_all(&folder).unwrap();
        let mut state = system_home(&platform);
        state.apply_input_with_platform(InputEvent::Resize { width, height }, &platform);
        open_editor_from_home(&mut state, &platform);
        type_text(&mut state, &platform, "saved content");
        state.apply_input_with_platform(
            if save_as { ctrl_shift('s') } else { ctrl('s') },
            &platform,
        );
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        assert!(state.to_explorer_view_model().overlay.is_none());
        type_text(&mut state, &platform, "chosen.txt");
        for _ in 0..3 {
            state.apply_input_with_platform(InputEvent::key(InputKey::BackTab), &platform);
        }
        let model = state.to_explorer_view_model();
        assert_eq!(model.focus, ui::ExplorerFocus::Files);
        state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
        let model = state.to_explorer_view_model();
        assert_eq!(Path::new(&model.current_path), folder);
        assert_eq!(
            model.save_picker.as_ref().unwrap().input.value(),
            "chosen.txt"
        );
        let ShellLayout::Full { main, .. } =
            ui::compute_shell_layout(Rect::new(0, 0, width, height))
        else {
            panic!("full layout")
        };
        let layout = ui::explorer_layout(main, &model);
        for area in [layout.save_name, layout.save_button, layout.save_cancel] {
            assert!(!area.is_empty());
            assert!(area.bottom() <= main.bottom());
            assert!(area.right() <= main.right());
        }
        let point = (layout.save_button.x + 1, layout.save_button.y);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        assert!(!folder.join("chosen.txt").exists());
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        wait_for_editor_background_tasks(&mut state, &platform);
        assert_eq!(
            fs::read_to_string(folder.join("chosen.txt")).unwrap(),
            "saved content"
        );
        assert_eq!(state.active_screen(), ShellScreen::Editor);
        assert!(!state.to_editor_view_model().dirty);
    }
}

#[test]
fn save_picker_browse_shift_f10_opens_context_menu_and_f10_saves() {
    let fixture = FixtureRoot::new("save-picker-context-shortcut");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "save only on F10");
    state.apply_input_with_platform(ctrl('s'), &platform);
    type_text(&mut state, &platform, "shortcut.txt");
    state.apply_input_with_platform(InputEvent::key(InputKey::BackTab), &platform);
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::F(10),
            InputModifiers::SHIFT,
        )),
        &platform,
    );
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert!(matches!(
        state.to_explorer_view_model().overlay,
        Some(ui::ExplorerOverlayViewModel::ContextMenu(_))
    ));
    let path = fixture.path().join("Documents/shortcut.txt");
    assert!(!path.exists());
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
    state.apply_input_with_platform(InputEvent::key(InputKey::F(10)), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);
    assert_eq!(fs::read_to_string(path).unwrap(), "save only on F10");
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(!state.to_editor_view_model().dirty);
}

#[test]
fn save_picker_cancel_preserves_the_unsaved_document() {
    let fixture = FixtureRoot::new("save-picker-cancel");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let nested = fixture.path().join("Documents/nested");
    fs::create_dir(&nested).unwrap();
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "keep this draft");
    state.apply_input_with_platform(ctrl('s'), &platform);
    type_text(&mut state, &platform, "cancelled.txt");
    for focus in [ui::ExplorerSaveFocus::Save, ui::ExplorerSaveFocus::Cancel] {
        state.apply_input_with_platform(InputEvent::key(InputKey::Tab), &platform);
        assert_eq!(
            state.to_explorer_view_model().focus,
            ui::ExplorerFocus::SavePicker(focus)
        );
    }
    state.apply_input_with_platform(ctrl('l'), &platform);
    state.apply_input_with_platform(InputEvent::Paste(nested.display().to_string()), &platform);
    state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    assert!(state.to_explorer_view_model().can_go_back);
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(state.to_editor_view_model().dirty);
    assert_eq!(
        state.to_editor_view_model().source_lines,
        ["keep this draft"]
    );
    assert!(!fixture.path().join("Documents/cancelled.txt").exists());
    assert!(!nested.join("cancelled.txt").exists());
}

#[test]
fn save_as_does_not_clobber_an_existing_document() {
    let fixture = FixtureRoot::new("save-as-no-clobber");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let existing = fixture.path().join("Documents").join("taken.md");
    fs::write(&existing, "keep me").expect("seed existing file");
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "new contents");

    state.apply_input_with_platform(ctrl_shift('s'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    type_text(&mut state, &platform, "taken.md");
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert_eq!(
        fs::read_to_string(&existing).expect("existing file"),
        "keep me"
    );
    let editor = state.to_editor_view_model();
    assert!(editor.dirty);
    assert!(editor.status_message.is_none());
    assert!(
        state
            .to_shell_chrome_view_model()
            .status
            .full_message()
            .contains("changed outside")
    );
}

#[test]
fn failed_save_keeps_the_document_dirty() {
    let fixture = FixtureRoot::new("save-failure-dirty");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let documents = fixture.path().join("Documents");
    let path = documents.join("note.md");
    fs::write(&path, "original").expect("seed markdown");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    type_text(&mut state, &platform, "local ");
    fs::remove_file(&path).expect("remove opened document");
    fs::remove_dir(&documents).expect("remove document parent");
    fs::write(&documents, "not a directory").expect("replace parent with a file");

    state.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut state, &platform);

    assert!(!path.exists());
    let editor = state.to_editor_view_model();
    assert!(editor.dirty);
    assert_eq!(
        editor.line_markers[0].change,
        document_engine::line_changes::LineChange::Modified
    );
    assert!(editor.status_message.is_none());
    let message = state.to_shell_chrome_view_model().status.error.unwrap();
    assert!(message.starts_with("Could not save") || message.contains("changed outside"));
    state.clear_notification_alert();
    assert!(
        !state
            .to_shell_chrome_view_model()
            .status
            .full_message()
            .starts_with("Saving ")
    );
}

#[test]
fn recovery_tick_never_writes_or_touches_the_open_markdown_file() {
    let fixture = FixtureRoot::new("recovery-does-not-save");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents").join("note.md");
    let original = b"original markdown\n";
    fs::write(&path, original).expect("seed markdown");
    let before = fs::metadata(&path).expect("metadata before recovery tick");
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    type_text(&mut state, &platform, "unsaved ");

    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));

    assert_eq!(
        fs::read(&path).expect("markdown after recovery tick"),
        original
    );
    let after = fs::metadata(&path).expect("metadata after recovery tick");
    assert_eq!(after.len(), before.len());
    assert_eq!(after.modified().ok(), before.modified().ok());
    assert_eq!(
        fs::read_dir(path.parent().expect("document parent"))
            .expect("document directory")
            .count(),
        1,
        "recovery must not create a Markdown sidecar"
    );
    assert!(state.to_editor_view_model().dirty);
}

#[test]
fn unsaved_document_is_recovered_dirty_after_a_new_login_session() {
    let fixture = FixtureRoot::new("recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "需要恢复的内容");

    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    drop(state);

    let mut restored = system_home(&platform);
    open_editor_from_home(&mut restored, &platform);
    restored.apply_input_with_platform(ctrl_shift('m'), &platform);
    let editor = restored.to_editor_view_model();
    assert_eq!(editor.source_lines.join("\n"), "需要恢复的内容");
    assert!(editor.dirty);
    assert!(editor.status_message.is_none());
    assert!(restored.status().contains("Recovered"));
}

#[test]
fn undo_to_saved_checkpoint_removes_stale_recovery_before_shutdown() {
    for opened_file in [false, true] {
        let fixture = FixtureRoot::new("undo-stale-recovery");
        let platform = mock_platform(fixture.path());
        initialize_system_profile(&platform);
        let path = fixture.path().join("Documents/note.txt");
        if opened_file {
            fs::write(&path, b"saved text").unwrap();
        }
        let mut state = system_home(&platform);
        if opened_file {
            open_only_document_in_editor(&mut state, &platform);
        } else {
            open_editor_from_home(&mut state, &platform);
        }
        let user_key = state.auth_session().unwrap().user_id.clone();
        let paths = app_paths(fixture.path());
        type_text(&mut state, &platform, "X");
        state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
        assert!(
            !document_engine::recovery::read_editor_recoveries(&paths, &user_key)
                .unwrap()
                .is_empty()
        );

        state.apply_input_with_platform(ctrl('z'), &platform);

        assert!(!state.to_editor_view_model().dirty);
        assert_eq!(
            state.to_editor_view_model().source_lines.join("\n"),
            if opened_file { "saved text" } else { "" }
        );
        assert!(
            document_engine::recovery::read_editor_recoveries(&paths, &user_key)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            state.apply_input_with_platform(InputEvent::Shutdown, &platform),
            ShellAction::Exit
        );
        drop(state);

        let mut restored = system_home(&platform);
        open_editor_from_home(&mut restored, &platform);
        assert!(!restored.to_editor_view_model().dirty);
        assert_eq!(restored.to_editor_view_model().source_lines.join("\n"), "");
        if opened_file {
            assert_eq!(fs::read(&path).unwrap(), b"saved text");
        }
    }
}

#[test]
fn clean_editor_navigation_does_not_clear_another_sessions_recovery() {
    let fixture = FixtureRoot::new("clean-keeps-other-recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut clean = system_home(&platform);
    open_editor_from_home(&mut clean, &platform);
    let user_key = clean.auth_session().unwrap().user_id.clone();
    let paths = app_paths(fixture.path());

    let mut dirty = system_home(&platform);
    open_editor_from_home(&mut dirty, &platform);
    type_text(&mut dirty, &platform, "other draft");
    dirty.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let recovery = document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(recovery.len(), 1, "other session persisted its draft");

    clean.apply_input_with_platform(InputEvent::from_key_label("Right"), &platform);
    // Even a dirty-to-clean transition must not clear a draft when this
    // session never wrote recovery of its own.
    type_text(&mut clean, &platform, "X");
    clean.apply_input_with_platform(ctrl('z'), &platform);
    assert!(!clean.to_editor_view_model().dirty);
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap(),
        recovery
    );
}

#[test]
fn saving_and_discarding_recovery_only_clear_the_owning_editor() {
    let fixture = FixtureRoot::new("separate-editor-recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let path = fixture.path().join("Documents/note.txt");
    fs::write(&path, b"saved text").unwrap();
    let mut first = system_home(&platform);
    open_only_document_in_editor(&mut first, &platform);
    let paths = app_paths(fixture.path());
    let user_key = first.auth_session().unwrap().user_id.clone();
    type_text(&mut first, &platform, "first ");
    first.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let first_records =
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(first_records.len(), 1);

    let mut second = system_home(&platform);
    open_editor_from_home(&mut second, &platform);
    assert!(
        !second.to_editor_view_model().dirty,
        "an active session's draft must not be restored into a second editor"
    );
    assert!(
        second
            .to_editor_view_model()
            .source_lines
            .join("\n")
            .is_empty()
    );
    type_text(&mut second, &platform, "second draft");
    second.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let records = document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(records.len(), 2);
    let second_record = records
        .into_iter()
        .find(|(id, _)| id != &first_records[0].0)
        .unwrap();

    first.apply_input_with_platform(ctrl('s'), &platform);
    wait_for_editor_background_tasks(&mut first, &platform);
    assert!(!first.to_editor_view_model().dirty);
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap(),
        vec![second_record]
    );
    assert_eq!(
        second.to_editor_view_model().source_lines.join("\n"),
        "second draft"
    );
    second.apply_input_with_platform(ctrl('w'), &platform);
    second.apply_input_with_platform(InputEvent::from_key_label("d"), &platform);
    assert_eq!(second.active_screen(), ShellScreen::Launcher);
    assert!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn failed_recovery_cleanup_keeps_the_editor_open_until_retry_succeeds() {
    let fixture = FixtureRoot::new("failed-recovery-cleanup");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    let paths = app_paths(fixture.path());
    let user_key = state.auth_session().unwrap().user_id.clone();
    type_text(&mut state, &platform, "keep until cleanup succeeds");
    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let recovery_directory =
        document_engine::recovery::editor_recovery_directory(&paths, &user_key);
    let recovery_path = fs::read_dir(recovery_directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .unwrap();
    let record = fs::read(&recovery_path).unwrap();
    // A directory at the owned JSON path makes file deletion fail on both OSes.
    fs::remove_file(&recovery_path).unwrap();
    fs::create_dir(&recovery_path).unwrap();
    state.apply_input_with_platform(ctrl('w'), &platform);
    state.apply_input_with_platform(InputEvent::from_key_label("d"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert_eq!(
        state.to_editor_view_model().source_lines.join("\n"),
        "keep until cleanup succeeds"
    );
    type_text(&mut state, &platform, " plus new edits");
    fs::remove_dir(&recovery_path).unwrap();
    fs::write(&recovery_path, record).unwrap();
    assert!(
        document_engine::recovery::claim_next_editor_recovery(&paths, &user_key)
            .unwrap()
            .is_none(),
        "failed cleanup must keep the original lease"
    );
    state.apply_input_with_platform(ctrl('w'), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(state.to_notification_view_model().is_some());
    assert_eq!(
        state.to_editor_view_model().source_lines.join("\n"),
        "keep until cleanup succeeds plus new edits"
    );
    state.apply_input_with_platform(InputEvent::from_key_label("d"), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    assert!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn read_only_log_does_not_claim_or_write_editor_recovery() {
    let fixture = FixtureRoot::new("log-preserves-recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents/service.log"), b"log line\n").unwrap();
    let mut state = system_home(&platform);
    let user_key = state.auth_session().unwrap().user_id.clone();
    let paths = app_paths(fixture.path());
    let lease = document_engine::recovery::acquire_editor_recovery(
        &paths,
        &user_key,
        &document_engine::recovery::RecoveryId::default(),
    )
    .unwrap();
    let draft = document_engine::recovery::EditorRecoveryRecordV2::source(
        "an unrelated abandoned draft",
        document_engine::recovery::RecoveryDocumentKind::PlainText,
    );
    document_engine::recovery::write_editor_recovery_v2(&lease, &draft).unwrap();
    drop(lease);
    let before = document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();

    open_only_document_in_editor(&mut state, &platform);
    assert!(state.to_editor_view_model().read_only);
    type_text(&mut state, &platform, "ignored");
    state.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    state.apply_input_with_platform(InputEvent::from_key_label("Esc"), &platform);
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap(),
        before
    );
    assert!(
        document_engine::recovery::claim_next_editor_recovery(&paths, &user_key)
            .unwrap()
            .is_some()
    );
}

#[test]
fn abandoned_recovery_drafts_are_claimed_once_per_new_editor() {
    let fixture = FixtureRoot::new("several-abandoned-recoveries");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let paths = app_paths(fixture.path());
    let mut first = system_home(&platform);
    open_editor_from_home(&mut first, &platform);
    let user_key = first.auth_session().unwrap().user_id.clone();
    type_text(&mut first, &platform, "first abandoned draft");
    first.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let mut second = system_home(&platform);
    open_editor_from_home(&mut second, &platform);
    type_text(&mut second, &platform, "second abandoned draft");
    second.apply_input_at(InputEvent::Tick, Instant::now() + Duration::from_secs(3));
    let records = document_engine::recovery::read_editor_recoveries(&paths, &user_key).unwrap();
    assert_eq!(records.len(), 2);
    let expected_text: Vec<_> = records
        .iter()
        .map(|(_, record)| {
            let document_engine::recovery::VersionedEditorRecovery::V2(record) = record else {
                panic!("expected v2")
            };
            let document_engine::recovery::EditorRecoveryPayload::Source { text, .. } =
                &record.payload
            else {
                panic!("expected source")
            };
            text.clone()
        })
        .collect();
    drop(first);
    drop(second);

    let mut restored_first = system_home(&platform);
    open_editor_from_home(&mut restored_first, &platform);
    assert_eq!(
        restored_first
            .to_editor_view_model()
            .source_lines
            .join("\n"),
        expected_text[0]
    );
    let mut restored_second = system_home(&platform);
    open_editor_from_home(&mut restored_second, &platform);
    assert_eq!(
        restored_second
            .to_editor_view_model()
            .source_lines
            .join("\n"),
        expected_text[1]
    );
    assert!(restored_first.to_editor_view_model().dirty);
    assert!(restored_second.to_editor_view_model().dirty);
    assert!(
        document_engine::recovery::claim_next_editor_recovery(&paths, &user_key)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        document_engine::recovery::read_editor_recoveries(&paths, &user_key)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn shutdown_flushes_recovery_without_waiting_for_the_autosave_tick() {
    let fixture = FixtureRoot::new("shutdown-recovery");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    let mut state = system_home(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "immediate recovery");

    assert_eq!(
        state.apply_input_with_platform(InputEvent::Shutdown, &platform),
        ShellAction::Exit
    );
    drop(state);

    let mut restored = system_home(&platform);
    open_editor_from_home(&mut restored, &platform);
    restored.apply_input_with_platform(ctrl_shift('m'), &platform);
    let editor = restored.to_editor_view_model();
    assert_eq!(editor.source_lines.join("\n"), "immediate recovery");
    assert!(editor.dirty);
}

fn editor_canvas_point(state: &ShellSession) -> (u16, u16) {
    let layout = current_editor_layout(state);
    let coordinates = (
        layout.canvas.x + layout.canvas.width / 2,
        layout.canvas.y + layout.canvas.height.saturating_sub(1),
    );
    assert!(matches!(
        layout.hit_test(coordinates.0, coordinates.1),
        Some(EditorHitTarget::Canvas(_))
    ));
    coordinates
}

fn new_user_home_state(platform: &MockPlatform) -> ShellSession {
    initialize_system_profile(platform);
    system_home(platform)
}

fn current_editor_layout(state: &ShellSession) -> ui::EditorLayout {
    let editor_area = match ui::compute_shell_layout(Rect::new(0, 0, 120, 40)) {
        ShellLayout::Compact(compact) => compact,
        ShellLayout::Full { main, .. } => main,
    };
    ui::editor_layout(editor_area, &state.to_editor_view_model())
}

fn assert_source_caret_rendered(state: &ShellSession) {
    let model = state.to_editor_view_model();
    let layout = current_editor_layout(state);
    let cursor = model.cursor.unwrap();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
    let context = ui::RenderContext::from_theme(
        &ui::TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    terminal
        .set_cursor_position(ratatui::layout::Position::new(119, 39))
        .unwrap();
    terminal
        .draw(|frame| {
            let area = match ui::compute_shell_layout(frame.area()) {
                ShellLayout::Compact(compact) => compact,
                ShellLayout::Full { main, .. } => main,
            };
            ui::render_editor_contextual(frame, area, &model, &context);
        })
        .unwrap();
    let screen_cursor = ratatui::layout::Position::new(
        layout.canvas.x + (cursor.column - layout.horizontal_scroll) as u16,
        layout.canvas.y + (cursor.line - layout.visible_start) as u16,
    );
    assert_eq!(terminal.get_cursor_position().unwrap(), screen_cursor);
    let row = (layout.canvas.x..layout.canvas.x + 8)
        .map(|x| terminal.backend().buffer()[(x, screen_cursor.y)].symbol())
        .collect::<String>();
    assert_eq!(row, format!("line {:03}", cursor.line));
}

fn cursor_form_value(state: &ShellSession, id: &str) -> String {
    state
        .to_editor_view_model()
        .settings
        .expect("settings form")
        .dialog()
        .fields
        .into_iter()
        .find(|field| field.id == id)
        .unwrap()
        .value
}

fn click_editor_setting(state: &mut ShellSession, platform: &MockPlatform, id: &str) {
    let _language = i18n::enter_snapshot(state.language_snapshot());
    let form = state
        .to_editor_view_model()
        .settings
        .expect("settings form")
        .dialog();
    let layout = current_editor_layout(state)
        .settings
        .expect("settings layout");
    let area = form
        .button_regions_in(&layout)
        .into_iter()
        .find(|button| button.id.as_str() == id)
        .unwrap_or_else(|| panic!("missing settings control {id}"))
        .area;
    let point = (area.x + area.width / 2, area.y + area.height / 2);
    state.apply_input_with_platform(InputEvent::mouse_down(PointerButton::Left, point), platform);
    state.apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), platform);
}

fn open_editor_from_home(state: &mut ShellSession, platform: &MockPlatform) {
    open_home_entry(state, platform, "launcher");
    assert_eq!(state.active_screen(), ShellScreen::Launcher);
    state.apply_input_with_platform(InputEvent::from_key_label("Down"), platform);
    let editor_index = state
        .to_launcher_view_model()
        .items
        .iter()
        .position(|item| item.id == launch_service::EDITOR_ID)
        .expect("built-in Editor application");
    state.apply_input_with_platform(InputEvent::from_key_label("Home"), platform);
    for _ in 0..editor_index {
        state.apply_input_with_platform(InputEvent::from_key_label("Right"), platform);
    }
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), platform);
}

fn open_only_document_in_editor(state: &mut ShellSession, platform: &MockPlatform) {
    open_home_entry(state, platform, "explorer");
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.to_explorer_view_model().entries.len(), 1);
    state.apply_input_with_platform(InputEvent::from_key_label("Enter"), platform);
    wait_for_editor_background_tasks(state, platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
}

fn wait_for_editor_background_tasks(state: &mut ShellSession, platform: &MockPlatform) {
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

fn type_text(state: &mut ShellSession, platform: &MockPlatform, text: &str) {
    for character in text.chars() {
        state
            .apply_input_with_platform(InputEvent::from_key_label(character.to_string()), platform);
    }
}

fn ctrl(character: char) -> InputEvent {
    modified_key(character, true, false)
}

fn ctrl_shift(character: char) -> InputEvent {
    modified_key(character, true, true)
}

fn modified_key(character: char, control: bool, shift: bool) -> InputEvent {
    InputEvent::Key(KeyInput::with_phase(
        InputKey::Char(character),
        InputModifiers {
            control,
            shift,
            ..InputModifiers::none()
        },
        InputPhase::Press,
    ))
}

fn mock_platform(base: &Path) -> MockPlatform {
    for directory in [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Videos",
        "Music",
        "Roaming",
        "Local",
        "Temp",
    ] {
        fs::create_dir_all(base.join(directory)).expect("fixture directory");
    }
    MockPlatform::new(user_dirs(base), app_paths(base))
        .with_kind(PlatformKind::Windows)
        .with_current_username("AdminUser")
        .with_capabilities(PlatformCapabilities::native_supported())
}

fn initialize_system_profile(platform: &MockPlatform) {
    let username = platform.current_username().expect("fixture username");
    storage::StorageManager::open_from_platform(platform)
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
    .expect("fixture user directories")
}

fn app_paths(base: &Path) -> AppPaths {
    build_windows_app_paths(base.join("Roaming"), base.join("Local"), base.join("Temp"))
        .expect("fixture app paths")
}

struct FixtureRoot {
    path: PathBuf,
}

impl FixtureRoot {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "tundra-shell-editor-{name}-{}-{}",
            unix_millis(),
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create fixture root");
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

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis()
}

fn open_editor_preferences(state: &mut ShellSession, platform: &MockPlatform) {
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_phase(
            InputKey::Char('f'),
            InputModifiers {
                alt: true,
                ..InputModifiers::none()
            },
            InputPhase::Press,
        )),
        platform,
    );
    let item = current_editor_layout(state)
        .menu_items
        .into_iter()
        .find(|i| i.action == ui::EditorMenuAction::Preferences)
        .unwrap();
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, (item.area.x, item.area.y)),
        platform,
    );
}

#[test]
fn ordinary_editor_context_menu_preserves_selection_and_reuses_clipboard_actions() {
    let fixture = FixtureRoot::new("ordinary-editor-context");
    let platform = mock_platform(fixture.path());
    let mut state = new_user_home_state(&platform);
    open_editor_from_home(&mut state, &platform);
    type_text(&mut state, &platform, "copy this 中文");
    state.apply_input_with_platform(ctrl('a'), &platform);
    let selected = state.to_editor_view_model().selection;
    let anchor = editor_canvas_point(&state);
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Right, anchor),
        &platform,
    );
    let layout = current_editor_layout(&state);
    let outside = (layout.canvas.x, layout.canvas.y);
    assert!(!layout.menu_popup.unwrap().contains(outside.into()));
    state.apply_input_with_platform(
        InputEvent::mouse_down(PointerButton::Left, outside),
        &platform,
    );
    state.apply_input_with_platform(
        InputEvent::mouse_up(PointerButton::Left, outside),
        &platform,
    );
    let dismissed = state.to_editor_view_model();
    assert!(dismissed.open_menu.is_none());
    assert_eq!(dismissed.selection, selected);
    assert_eq!(dismissed.source_lines, ["copy this 中文"]);

    for action in [
        ui::EditorMenuAction::Copy,
        ui::EditorMenuAction::Cut,
        ui::EditorMenuAction::Paste,
    ] {
        let point = editor_canvas_point(&state);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Right, point),
            &platform,
        );
        let model = state.to_editor_view_model();
        assert_eq!(model.open_menu, Some(EditorMenu::Edit));
        assert_eq!(model.context_menu_anchor, Some(point));
        if action == ui::EditorMenuAction::Copy {
            assert_eq!(model.selection, selected);
        }
        let item = current_editor_layout(&state)
            .menu_items
            .into_iter()
            .find(|item| item.action == action)
            .unwrap();
        assert!(item.enabled);
        let point = (item.area.x, item.area.y);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        assert!(state.to_editor_view_model().open_menu.is_none());
        assert_eq!(
            state.to_editor_view_model().source_lines.join("\n"),
            if action == ui::EditorMenuAction::Cut {
                ""
            } else {
                "copy this 中文"
            }
        );
    }
}

#[test]
fn readonly_editor_context_menu_allows_copy_and_keyboard_escape_restores_document() {
    let fixture = FixtureRoot::new("readonly-editor-context");
    let platform = mock_platform(fixture.path());
    initialize_system_profile(&platform);
    fs::write(fixture.path().join("Documents/service.log"), "read only").unwrap();
    let mut state = system_home(&platform);
    open_only_document_in_editor(&mut state, &platform);
    state.apply_input_with_platform(ctrl('a'), &platform);
    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::with_modifiers(
            InputKey::F(10),
            InputModifiers::SHIFT,
        )),
        &platform,
    );
    let layout = current_editor_layout(&state);
    assert!(layout.menu_popup.is_some());
    for action in [
        ui::EditorMenuAction::Copy,
        ui::EditorMenuAction::Cut,
        ui::EditorMenuAction::Paste,
    ] {
        let item = layout
            .menu_items
            .iter()
            .find(|item| item.action == action)
            .unwrap();
        assert_eq!(item.enabled, action == ui::EditorMenuAction::Copy);
    }
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
    assert_eq!(state.active_screen(), ShellScreen::Editor);
    assert!(state.to_editor_view_model().open_menu.is_none());
    assert_eq!(state.to_editor_view_model().source_lines, vec!["read only"]);
}
