mod support;

#[test]
fn vim_install_dialog_shows_download_progress_and_a_visible_cancel_button() {
    let mut model = EditorViewModel::source("sample.txt", "original document");
    model.vim_install = Some(ui::EditorVimInstallViewModel {
        progress: tundra_sdk::install::Progress {
            phase: tundra_sdk::install::Phase::Downloading,
            downloaded: 50,
            total: 100,
        },
        cancelling: false,
    });
    let theme = TundraTheme::default_dark();
    let context = ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
    let mut terminal = Terminal::new(TestBackend::new(108, 30)).unwrap();
    terminal
        .draw(|frame| {
            let layout = ui::render_editor_contextual(frame, frame.area(), &model, &context);
            ui::render_editor_overlay(frame, &layout, &model, &context);
        })
        .unwrap();
    let text = support::terminal_output(&terminal);
    for expected in ["Install Vim engine", "Downloading", "50%", "Esc Cancel"] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let (dialog, cancel) = ui::editor_vim_install_layout(Rect::new(0, 0, 108, 30));
    assert!(dialog.contains((cancel.x, cancel.y).into()));
}

#[test]
fn native_vim_owns_the_canvas_including_mode_commands_and_messages() {
    use ui::{
        CommandLineCell, CommandLineCellStyle, CommandLineColor, CommandLineCursorStyle,
        CommandLineTerminalSnapshot,
    };
    let area = Rect::new(2, 3, 40, 12);
    let canvas = ui::editor_vim_terminal_area(area);
    assert_eq!(canvas, Rect::new(2, 4, 40, 11));
    let mut snapshot = CommandLineTerminalSnapshot::blank(canvas.width, canvas.height);
    snapshot.cursor_style = CommandLineCursorStyle::SteadyBar;
    for (row, text) in [
        (0, "Vim buffer"),
        (canvas.height - 3, "-- INSERT --"),
        (canvas.height - 2, "E486: Pattern not found"),
        (canvas.height - 1, ":%s/old/new/g"),
    ] {
        for (column, character) in text.chars().enumerate() {
            snapshot.set_cell(
                column as u16,
                row,
                CommandLineCell {
                    symbol: character.to_string(),
                    style: CommandLineCellStyle {
                        foreground: CommandLineColor::Indexed(3),
                        italic: row == canvas.height - 1,
                        ..Default::default()
                    },
                    cursor: row == canvas.height - 1 && column == 7,
                    ..Default::default()
                },
            );
        }
    }
    snapshot.set_cell(
        0,
        0,
        CommandLineCell {
            symbol: "V".into(),
            style: CommandLineCellStyle {
                inverse: true,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let mut model = EditorViewModel::source("legacy.txt", "hidden host buffer");
    model.status_message = Some("hidden host status".into());
    model.vim_terminal = Some(std::sync::Arc::new(snapshot));
    let layout = editor_layout(area, &model);
    assert_eq!(layout.canvas, canvas);
    assert!(layout.menus.is_empty() && layout.toolbar_items.is_empty());
    assert!(layout.status_bar.is_empty() && layout.status_items.is_empty());
    assert!(layout.vertical_scrollbar.is_none() && layout.horizontal_scrollbar.is_none());
    assert_eq!(
        layout.hit_test(layout.vim_toggle.x, layout.vim_toggle.y),
        Some(EditorHitTarget::MenuAction(ui::EditorMenuAction::ToggleVim))
    );
    let mut terminal = Terminal::new(TestBackend::new(48, 18)).unwrap();
    terminal
        .draw(|frame| {
            render_editor(frame, area, &model, &TundraTheme::default_dark());
        })
        .unwrap();
    let text = support::terminal_output(&terminal);
    for visible in [
        "F8 VIM mode enabled",
        "Vim buffer",
        "-- INSERT --",
        "E486: Pattern not found",
        ":%s/old/new/g",
    ] {
        assert!(text.contains(visible), "{visible}: {text}");
    }
    for hidden in [
        "File(F)",
        "hidden host buffer",
        "hidden host status",
        "UTF-8",
    ] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    let cell = &terminal.backend().buffer()[(canvas.x + 7, canvas.bottom() - 1)];
    assert!(cell.modifier.contains(Modifier::ITALIC));
    assert!(!cell.modifier.contains(Modifier::REVERSED));
    assert!(
        terminal.backend().buffer()[(canvas.x, canvas.y)]
            .modifier
            .contains(Modifier::REVERSED)
    );
    assert_eq!(
        terminal.get_cursor_position().unwrap(),
        (canvas.x + 7, canvas.bottom() - 1).into()
    );
}

#[test]
fn native_vim_layout_keeps_its_viewport_and_exit_button_inside_resized_panels() {
    let mut model = EditorViewModel::source("note.txt", "unused");
    model.vim_terminal = Some(std::sync::Arc::new(ui::CommandLineTerminalSnapshot::blank(
        120, 40,
    )));
    for (width, height) in [(120, 40), (80, 24), (8, 4), (2, 2), (1, 1), (0, 0)] {
        let area = Rect::new(5, 7, width, height);
        let layout = editor_layout(area, &model);
        assert_eq!(layout.canvas, ui::editor_vim_terminal_area(area));
        for child in [layout.canvas, layout.vim_toggle] {
            assert!(
                child.is_empty()
                    || (child.x >= area.x
                        && child.y >= area.y
                        && child.right() <= area.right()
                        && child.bottom() <= area.bottom())
            );
        }
        assert!(layout.canvas.is_empty() || layout.canvas.y > layout.vim_toggle.y);
    }
}

fn search_bar() -> ui::EditorSearchBar {
    ui::EditorSearchBar::new(tundra_sdk::document::search::Labels {
        match_case: "ui-editor-find",
        whole_word: "ui-editor-replace",
        regex: "ui-editor-search-replace-all",
    })
}

#[test]
fn inline_search_layout_and_hit_targets_stay_inside_resized_editor() {
    use ui::{EditorSearchBar, EditorSearchControl};
    let mut model = EditorViewModel::source("note.txt", "one\ntwo\nthree");
    model.search_bar = Some(EditorSearchBar {
        replace: true,
        ..search_bar()
    });
    for width in [30, 50, 80, 140] {
        for height in [8, 12, 30] {
            for focus in ui::editor_search_controls(true) {
                model.search_bar.as_mut().unwrap().focus = Some(focus);
                let area = Rect::new(3, 4, width, height);
                let layout = editor_layout(area, &model);
                for (control, rect) in &layout.search_items {
                    assert!(rect.x >= area.x && rect.right() <= area.right());
                    assert!(rect.y >= area.y && rect.bottom() <= layout.status_bar.y);
                    assert_eq!(
                        layout.hit_test(rect.x, rect.y),
                        Some(EditorHitTarget::Search(*control))
                    );
                }
                assert!(
                    layout
                        .search_items
                        .iter()
                        .any(|(control, _)| *control == focus),
                    "{width}x{height}: {focus:?}"
                );
                assert!(
                    layout
                        .search_items
                        .iter()
                        .all(|(_, r)| r.bottom() <= layout.canvas_panel.y)
                );
                assert!(
                    layout
                        .search_items
                        .iter()
                        .any(|(c, _)| *c == EditorSearchControl::Query)
                );
            }
        }
    }
}

#[test]
fn short_editor_menu_exposes_a_touch_scroll_track_and_keeps_last_action_visible() {
    let mut model = EditorViewModel::source("note.txt", "text");
    model.open_menu = Some(EditorMenu::File);
    model.selected_menu_action = ui::editor_menu_actions(EditorMenu::File).len() - 1;
    let layout = editor_layout(Rect::new(3, 4, 50, 6), &model);
    let track = layout
        .menu_scrollbar
        .expect("scroll track for clipped menu");
    assert_eq!(
        layout.hit_test(track.x, track.y),
        Some(EditorHitTarget::MenuScroll)
    );
    assert_eq!(
        layout.menu_items.last().unwrap().action,
        *ui::editor_menu_actions(EditorMenu::File).last().unwrap()
    );
    assert!(
        layout
            .menu_items
            .iter()
            .all(|item| item.area.right() <= track.x)
    );
}

#[test]
fn line_number_width_and_scrolling_follow_document_lines() {
    let source = (1..=120)
        .map(|i| format!("text {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut model = EditorViewModel::source("note.txt", source);
    model.scroll_line = 99;
    model.cursor = None;
    let layout = editor_layout(Rect::new(0, 0, 50, 12), &model);
    assert_eq!(layout.gutter.width, 5);
    let terminal = render(&model, 50, 12);
    assert_eq!(
        find_text(&terminal, "100"),
        (layout.gutter.x, layout.gutter.y)
    );
    for width in 1..20 {
        let layout = editor_layout(Rect::new(0, 0, width, 8), &model);
        assert!(layout.canvas.right() <= width);
        let _ = render(&model, width, 8);
    }
}

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;
use support::terminal_output;
use ui::{
    EditorBlockSourceMap, EditorDocumentPosition, EditorFocus, EditorHitTarget, EditorMenu,
    EditorMenuAction, EditorQuickAction, EditorQuickMenuViewModel, EditorRenderBlock,
    EditorRenderSpan, EditorSelection, EditorSettingsViewModel, EditorSourceRange,
    EditorSourceSelection, EditorSourceWindowLine, EditorTableAlignment, EditorTableCell,
    EditorTableEdge, EditorTextPosition, EditorToolbarAction, EditorViewModel, NodeId,
    RichPosition, RichRange, TundraTheme, editor_layout,
};

#[test]
fn wrapped_source_mouse_caret_and_selection_share_byte_mapping() {
    let source = "中e\u{301}👩‍💻abc ".repeat(12) + "\r\nlast";
    let state = document_engine::EditorState::open("note.txt", source.as_bytes()).unwrap();
    let mut model = EditorViewModel::source("note.txt", &source);
    model.soft_wrap = true;
    model.cursor = None;
    for width in [24, 47, 80] {
        let area = Rect::new(0, 0, width, 20);
        // Model production uses the same geometry pass as ShellSession.
        model.wrap_layout = None;
        let canvas_width = editor_layout(area, &model).canvas.width;
        let wrapped = state.source_wrap_layout(canvas_width as usize).unwrap();
        model.wrap_layout = Some(wrapped.clone());
        let layout = editor_layout(area, &model);
        assert!(layout.horizontal_scrollbar.is_none());
        assert_eq!(layout.document_line_count, wrapped.row_count());
        for row in layout.visible_start
            ..(layout.visible_start + layout.visible_capacity).min(wrapped.row_count())
        {
            let range = wrapped.row(row).unwrap().range;
            let hit = layout
                .hit_test_source(
                    layout.canvas.x,
                    layout.canvas.y + (row - layout.visible_start) as u16,
                )
                .unwrap();
            assert_eq!(hit.byte_offset, range.start);
            assert_eq!(
                layout.visual_position_for_source(range.start),
                Some(EditorTextPosition::new(row, 0))
            );
        }
        let row = 1;
        let start = wrapped.row(row).unwrap().range.start;
        model.cursor_offset = Some(start);
        model.selection_offsets = Some(EditorSourceSelection::new(
            start,
            wrapped.row(row).unwrap().range.end,
        ));
        let mut terminal = render(&model, width, 20);
        assert_eq!(
            terminal.get_cursor_position().unwrap(),
            Position::new(layout.canvas.x, layout.canvas.y + row as u16)
        );
        assert_eq!(
            terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y + row as u16)].bg,
            TundraTheme::default_dark().accent_color
        );
        assert!(terminal_output(&terminal).contains('↪'));
    }
    assert_eq!(state.to_bytes(), source.as_bytes());
}

#[test]
fn clipped_c_viewport_retains_comment_colours_and_source_hit_positions() {
    let source = "/* comment starts outside viewport\n0123456789 comment continues here\n*/ int x;";
    let start = source.find("comment continues").unwrap();
    let text = "comment continues here";
    let mut model = EditorViewModel::source_viewport(
        "api.h",
        1,
        3,
        vec![EditorSourceWindowLine::new(
            EditorSourceRange::new(start, start + text.len()),
            11,
            text,
        )],
    );
    model.syntax_highlights = document_engine::syntax::highlight_text("api.h", source);
    model.horizontal_content_width = 100;
    model.horizontal_scroll = 11;
    model.cursor = None;
    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let terminal = render(&model, 50, 8);
    let position = find_text(&terminal, text);
    assert_eq!(
        terminal.backend().buffer()[position].fg,
        TundraTheme::default_dark().muted
    );
    assert_eq!(
        layout
            .hit_test_document(position.0, position.1)
            .unwrap()
            .position,
        EditorDocumentPosition::Source(start)
    );
}

#[test]
fn minimum_editor_layout_keeps_plain_text_controls_canvas_and_status_available() {
    let model = sample_model();
    let layout = editor_layout(Rect::new(0, 0, 50, 12), &model);

    assert_eq!(layout.menu_bar, Rect::new(0, 0, 50, 1));
    assert!(!layout.toolbar.is_empty());
    assert_eq!(layout.status_bar, Rect::new(0, 11, 50, 1));
    assert!(layout.canvas.height >= 5);
    assert!(!layout.toolbar_overflow);
    assert_eq!(layout.toolbar_items.len(), 6);
    assert!(layout.modes.is_empty());
    assert!(layout.markdown_reading_toggle.is_empty());
}

#[test]
fn portrait_editor_keeps_menus_and_file_actions_visible_and_clickable() {
    use EditorMenuAction::{GoToFile, GoToLine};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["en-US", "zh-CN"] {
        let language = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(std::sync::Arc::new(language));
        let mut model = EditorViewModel::source("笔记e\u{301}.md", "hello");
        model.script_available = true;
        model.markdown_reading = Some(false);
        model.status_actions.extend([
            (GoToLine, "Ctrl+G 1:14".into()),
            (GoToFile, format!("Ctrl+P {}", model.file_name)),
        ]);
        for height in [16, 44] {
            let area = Rect::new(1, 2, 46, height);
            let mut terminal = Terminal::new(TestBackend::new(48, height + 4)).unwrap();
            let mut rendered = None;
            terminal
                .draw(|frame| {
                    let capture = ui::automation::FrameCapture::begin(frame.area(), "editor");
                    let layout = render_editor(frame, area, &model, &TundraTheme::default_dark());
                    rendered = Some((layout, capture.finish(frame.buffer_mut())));
                })
                .unwrap();
            let (layout, snapshot) = rendered.unwrap();
            assert_eq!(layout.menus.len(), 5);
            assert_eq!(layout.status_items.len(), model.status_actions.len());
            assert!(layout.canvas.height > 0);
            for menu in &layout.menus {
                assert_eq!(
                    layout.hit_test(menu.area.x, menu.area.y),
                    Some(EditorHitTarget::Menu(menu.menu))
                );
                assert!(!menu.area.intersects(layout.markdown_reading_toggle));
            }
            for (rect, action) in layout
                .status_items
                .iter()
                .map(|item| (item.area, item.action))
                .chain([
                    (layout.vim_toggle, EditorMenuAction::ToggleVim),
                    (
                        layout.markdown_reading_toggle,
                        EditorMenuAction::ToggleMarkdownReading,
                    ),
                ])
            {
                assert_eq!(
                    layout.hit_test(rect.x, rect.y),
                    Some(EditorHitTarget::MenuAction(action))
                );
                assert!(!rect.intersects(layout.canvas_panel));
            }
            let file = snapshot
                .nodes
                .iter()
                .find(|node| node.id.ends_with("editor.status.GoToFile"))
                .unwrap();
            assert!(file.actionable);
            assert!(file.text.contains(&model.file_name), "{}", file.text);
            assert!(snapshot.lines[area.y as usize].contains(&model.file_name));
        }
    }
}

#[test]
fn markdown_reading_button_fits_the_minimum_window_in_both_languages() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let area = Rect::new(1, 2, 106, 16);
    for (language, read, edit) in [
        ("en-US", "Read", "Edit source"),
        ("zh-CN", "阅读", "编辑源码"),
    ] {
        let language = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(std::sync::Arc::new(language));
        let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
        let mut previous_area = None;
        for (reading, focused, label) in
            [(false, true, read), (true, false, edit), (true, true, edit)]
        {
            let mut model = if reading {
                EditorViewModel::new("README.md", Vec::new())
            } else {
                EditorViewModel::source("README.md", "# Markdown")
            };
            model.markdown_reading = Some(reading);
            model.focus = if focused {
                EditorFocus::MarkdownReadingToggle
            } else {
                EditorFocus::Canvas
            };
            let mut rendered = None;
            terminal
                .draw(|frame| {
                    let capture = ui::automation::FrameCapture::begin(frame.area(), "editor");
                    let layout = render_editor(frame, area, &model, &TundraTheme::default_dark());
                    rendered = Some((layout, capture.finish(frame.buffer_mut())));
                })
                .unwrap();
            let (layout, snapshot) = rendered.unwrap();
            let button_area = layout.markdown_reading_toggle;
            assert_eq!(button_area, *previous_area.get_or_insert(button_area));
            assert!(!button_area.is_empty());
            assert_eq!(button_area.height, 1);
            assert_eq!(button_area.x, layout.menus.last().unwrap().area.right());
            assert!(button_area.right() <= layout.vim_toggle.x);
            assert!(layout.modes.is_empty());
            for x in [button_area.x, button_area.right() - 1] {
                assert_eq!(
                    layout.hit_test(x, button_area.y),
                    Some(EditorHitTarget::MenuAction(
                        EditorMenuAction::ToggleMarkdownReading
                    ))
                );
            }
            let mut nodes = snapshot
                .nodes
                .iter()
                .filter(|node| node.id.ends_with("editor.markdown-reading-toggle"));
            let node = nodes.next().unwrap();
            assert!(nodes.next().is_none());
            assert_eq!(node.name, label);
            assert_eq!(node.text.trim(), label);
            assert_eq!(node.role, "button");
            assert_eq!(node.focused, focused);
            assert_eq!(node.selected, reading);
            assert!(node.actionable);
            assert_eq!(
                (node.rect.x, node.rect.y, node.rect.width, node.rect.height),
                (
                    button_area.x,
                    button_area.y,
                    button_area.width,
                    button_area.height
                )
            );
            let buffer = terminal.backend().buffer();
            let underlined = (button_area.x..button_area.right()).any(|x| {
                buffer[(x, button_area.y)]
                    .modifier
                    .contains(Modifier::UNDERLINED)
            });
            assert_eq!(underlined, focused);
        }
    }
}

#[test]
fn markdown_reading_keeps_document_actions_and_disables_source_editing() {
    use EditorMenuAction::{Copy, Cut, GoToFile, GoToLine, Replace, SaveAs, SelectAll, Toolbar};
    use EditorToolbarAction::{Find, Save, Undo};

    let mut model = EditorViewModel::new("README.md", Vec::new());
    model.markdown_reading = Some(true);
    model.toolbar.can_undo = true;
    model.toolbar.can_copy = true;
    model.toolbar.can_cut = true;
    model
        .status_actions
        .extend([(GoToLine, "1:1".into()), (GoToFile, "README.md".into())]);
    let area = Rect::new(0, 0, 106, 16);
    for (menu, actions) in [
        (
            EditorMenu::File,
            &[(Toolbar(Save), true), (SaveAs, true)][..],
        ),
        (
            EditorMenu::Edit,
            &[
                (Toolbar(Undo), false),
                (Toolbar(Find), false),
                (Cut, false),
                (Copy, true),
                (SelectAll, true),
                (Replace, false),
            ],
        ),
        (EditorMenu::View, &[(GoToLine, false), (GoToFile, true)]),
    ] {
        model.open_menu = Some(menu);
        let layout = editor_layout(area, &model);
        for &(action, enabled) in actions {
            let item = layout
                .menu_items
                .iter()
                .find(|item| item.action == action)
                .unwrap();
            assert_eq!(item.enabled, enabled, "{action:?}");
        }
        for (action, enabled) in [(Save, true), (Undo, false), (Find, false)] {
            let item = layout
                .toolbar_items
                .iter()
                .find(|item| item.action == action)
                .unwrap();
            assert_eq!(item.enabled, enabled, "{action:?}");
        }
        assert_eq!(layout.status_items.len(), 1);
        assert_eq!(layout.status_items[0].action, GoToFile);
    }
}

#[test]
fn shell_minimum_main_height_degrades_without_losing_the_editing_canvas() {
    let model = sample_model();
    let layout = editor_layout(Rect::new(0, 0, 50, 6), &model);

    assert!(!layout.canvas_framed);
    assert_eq!(layout.menu_bar.height, 1);
    assert_eq!(layout.toolbar.height, 0);
    assert_eq!(layout.canvas.height, 4);
    assert_eq!(layout.status_bar.height, 1);
    assert!(layout.toolbar_items.is_empty());
    assert!(layout.modes.is_empty());
}

#[test]
fn source_mode_preserves_markdown_and_highlights_the_selection() {
    let mut model =
        EditorViewModel::source("README.md", "# raw **markdown**\n\n- [x] remains source");
    model.focus = EditorFocus::Canvas;
    model.selection = Some(EditorSelection::new(
        EditorTextPosition::new(0, 0),
        EditorTextPosition::new(0, 3),
    ));
    model.cursor = Some(EditorTextPosition::new(0, 3));
    let layout = editor_layout(Rect::new(0, 0, 72, 14), &model);
    let terminal = render(&model, 72, 14);
    let output = terminal_output(&terminal);

    assert!(output.contains("# raw **markdown**"));
    assert!(output.contains("- [x] remains source"));
    let first = &terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y)];
    assert_eq!(first.symbol(), "#");
    assert_eq!(first.bg, TundraTheme::default_dark().accent_color);
    let unselected = &terminal.backend().buffer()[(layout.canvas.x + 4, layout.canvas.y)];
    assert_ne!(unselected.bg, TundraTheme::default_dark().accent_color);

    assert!(layout.modes.is_empty());
}

#[test]
fn open_menu_renders_a_clickable_overlay_above_the_toolbar_and_canvas() {
    let mut model = EditorViewModel::new(
        "menu.md",
        vec![EditorRenderBlock::paragraph("canvas content")],
    );
    model.open_menu = Some(EditorMenu::Edit);
    model.toolbar.can_undo = true;
    let layout = editor_layout(Rect::new(0, 0, 72, 16), &model);
    let popup = layout.menu_popup.expect("Edit popup");
    let undo = layout
        .menu_items
        .iter()
        .find(|item| item.action == EditorMenuAction::Toolbar(EditorToolbarAction::Undo))
        .expect("Undo menu item");

    assert!(popup.height > 2);
    assert_eq!(
        layout.hit_test(undo.area.x, undo.area.y),
        Some(EditorHitTarget::MenuAction(EditorMenuAction::Toolbar(
            EditorToolbarAction::Undo
        )))
    );
    let terminal = render(&model, 72, 16);
    assert!(terminal_output(&terminal).contains("Undo"));
}

#[test]
fn settings_button_opens_a_modal_acceleration_panel_with_clickable_controls() {
    let mut model = EditorViewModel::new(
        "settings.md",
        vec![EditorRenderBlock::paragraph("canvas content")],
    );
    use tundra_sdk::document::cursor::{Action, Form, FormAction, FormField, Value};
    use tundra_sdk::{help::Key as Shortcut, settings::Field};
    use ui::components::FormEvent;

    model.settings = Some(EditorSettingsViewModel {
        interaction: Default::default(),
        selected: 0,
        description: Form {
            title: "Editor Settings".into(),
            message: "Adjust cursor settings.".into(),
            editable: true,
            fields: vec![
                FormField {
                    id: "delay",
                    label: "Start delay".into(),
                    shortcut: None,
                    value: Value::Number {
                        preference: Field::CursorDelay,
                        value: 2_000,
                        limits: (250, 10_000, 250),
                        display: "2000 ms".into(),
                    },
                },
                FormField {
                    id: "enabled",
                    label: "Cursor acceleration".into(),
                    shortcut: Some(Shortcut::letter('v')),
                    value: Value::Enabled(true),
                },
                FormField {
                    id: "horizontal",
                    label: "Horizontal maximum".into(),
                    shortcut: None,
                    value: Value::Number {
                        preference: Field::CursorHorizontalStep,
                        value: 8,
                        limits: (2, 16, 1),
                        display: "8 cells".into(),
                    },
                },
            ],
            actions: vec![
                FormAction {
                    id: "cancel",
                    label: "Cancel".into(),
                    shortcut: Shortcut::Escape,
                    action: Action::Cancel,
                },
                FormAction {
                    id: "save",
                    label: "Save".into(),
                    shortcut: Shortcut::Ctrl('s'),
                    action: Action::Save,
                },
                FormAction {
                    id: "restore",
                    label: "Reset".into(),
                    shortcut: Shortcut::letter('r'),
                    action: Action::RestoreDefaults,
                },
            ],
        },
    });
    let area = Rect::new(0, 0, 100, 24);
    let layout = editor_layout(area, &model);
    assert!(
        layout
            .menus
            .iter()
            .any(|menu| menu.menu == EditorMenu::File)
    );
    let settings = model.settings.as_ref().unwrap();
    let mut form = settings.dialog();
    let form_layout = layout.settings.as_ref().unwrap();
    let id = "management.field.editor.settings.delay.increase";
    let increase = form
        .button_regions_in(form_layout)
        .into_iter()
        .find(|region| region.id.as_str() == id)
        .expect("increase delay control");
    let draw = |width| {
        let context = ui::RenderContext::default();
        let mut terminal = Terminal::new(TestBackend::new(width, area.height)).unwrap();
        terminal
            .draw(|frame| {
                let layout = ui::render_editor_contextual(frame, frame.area(), &model, &context);
                ui::render_editor_overlay(frame, &layout, &model, &context);
            })
            .unwrap();
        terminal
    };
    let snapshot = ui::automation::FrameCapture::begin(area, "Editor Settings");
    let terminal = draw(area.width);
    let snapshot = snapshot.finish(terminal.backend().buffer());
    let node = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(id))
        .unwrap();
    assert!(node.enabled && node.actionable);
    assert_eq!(
        (node.rect.x, node.rect.y),
        (increase.area.x, increase.area.y)
    );
    assert_eq!(
        layout.hit_test(node.rect.x, node.rect.y),
        Some(EditorHitTarget::SettingsDialog)
    );
    let mouse = ui::MouseEvent::down(node.rect.x, node.rect.y, ui::MouseButton::Left);
    assert_eq!(
        form.handle_confirmed_pointer_in(mouse, form_layout),
        FormEvent::Changed
    );
    assert_eq!(form.fields[0].value, "2250");
    assert_eq!(
        settings.activate_shortcut(&mut form, &ui::KeyEvent::new(ui::Key::Char('v'))),
        Some(FormEvent::Changed)
    );
    assert_eq!(form.fields[1].value, "false");
    let mut locked = settings.clone();
    locked.description.editable = false;
    let mut locked_form = locked.dialog();
    assert_eq!(
        locked.activate_shortcut(
            &mut locked_form,
            &ui::KeyEvent::with_modifiers(ui::Key::Char('s'), ui::KeyModifiers::CTRL),
        ),
        Some(FormEvent::None)
    );
    assert_eq!(
        locked.activate_shortcut(&mut locked_form, &ui::KeyEvent::new(ui::Key::Escape)),
        Some(FormEvent::Action(ui::components::FormAction::Cancel))
    );
    assert_eq!(
        layout.hit_test(layout.area.x, layout.area.y),
        Some(EditorHitTarget::SettingsDialog)
    );

    let output = terminal_output(&terminal);
    assert!(output.contains("Editor Settings"));
    assert!(output.contains("Cursor acceleration"));
    assert!(output.contains("2000 ms"));
    assert!(output.contains("Horizontal maximum"));
    for width in [52, 64, 100] {
        let output = terminal_output(&draw(width));
        for hint in ["[On]", "R Reset", "Ctrl+S Save", "Esc Cancel"] {
            assert!(output.contains(hint), "{hint} must fit at width {width}");
        }
    }
}

#[test]
fn quick_menu_orders_actions_renders_last_and_has_highest_hit_priority() {
    let mut model = EditorViewModel::new(
        "quick-menu.md",
        vec![EditorRenderBlock::paragraph("canvas content")],
    );
    model.open_menu = Some(EditorMenu::Format);
    model.quick_menu = Some(EditorQuickMenuViewModel {
        anchor: (10, 5),
        block_actions_enabled: true,
    });
    let layout = editor_layout(Rect::new(0, 0, 40, 14), &model);
    let popup = layout.quick_menu_popup.expect("quick menu popup");
    assert_eq!(popup, Rect::new(10, 6, 28, 3));
    assert_eq!(
        layout
            .quick_menu_items
            .iter()
            .map(|item| item.action)
            .collect::<Vec<_>>(),
        vec![
            EditorQuickAction::Bold,
            EditorQuickAction::Italic,
            EditorQuickAction::Paragraph,
            EditorQuickAction::Heading(1),
            EditorQuickAction::Heading(2),
            EditorQuickAction::Heading(3),
        ]
    );
    assert!(layout.quick_menu_items.iter().all(|item| item.enabled));

    let heading = layout
        .quick_menu_items
        .iter()
        .find(|item| item.action == EditorQuickAction::Heading(1))
        .expect("H1 quick action");
    assert_eq!(
        layout.hit_test(heading.area.x + 1, heading.area.y),
        Some(EditorHitTarget::QuickMenuAction(
            EditorQuickAction::Heading(1)
        ))
    );
    assert_eq!(
        layout.hit_test(popup.x, popup.y),
        Some(EditorHitTarget::QuickMenuPopup)
    );

    let terminal = render(&model, 40, 14);
    let heading_cell = &terminal.backend().buffer()[(heading.area.x + 1, heading.area.y)];
    assert_eq!(heading_cell.symbol(), "H");
    assert_eq!(heading_cell.fg, TundraTheme::default_dark().accent_color);
    assert!(heading_cell.modifier.contains(Modifier::BOLD));

    model.quick_menu = Some(EditorQuickMenuViewModel {
        anchor: (10, 5),
        block_actions_enabled: false,
    });
    let disabled_layout = editor_layout(Rect::new(0, 0, 40, 14), &model);
    let paragraph = disabled_layout
        .quick_menu_items
        .iter()
        .find(|item| item.action == EditorQuickAction::Paragraph)
        .expect("Normal quick action");
    assert!(!paragraph.enabled);
    assert_eq!(
        disabled_layout.hit_test(paragraph.area.x + 1, paragraph.area.y),
        Some(EditorHitTarget::QuickMenuPopup)
    );
    assert!(
        disabled_layout
            .quick_menu_items
            .iter()
            .filter(|item| matches!(
                item.action,
                EditorQuickAction::Bold | EditorQuickAction::Italic
            ))
            .all(|item| item.enabled)
    );
}

#[test]
fn quick_menu_clamps_flips_wraps_and_hides_when_the_border_cannot_fit() {
    let mut model = EditorViewModel::new(
        "quick-menu.md",
        vec![EditorRenderBlock::paragraph("canvas content")],
    );
    model.quick_menu = Some(EditorQuickMenuViewModel {
        anchor: (16, 12),
        block_actions_enabled: true,
    });
    let layout = editor_layout(Rect::new(5, 3, 12, 10), &model);
    let popup = layout.quick_menu_popup.expect("wrapped popup above anchor");
    assert_eq!(popup, Rect::new(5, 6, 12, 6));
    assert_eq!(popup.bottom(), 12);
    assert_eq!(
        layout
            .quick_menu_items
            .iter()
            .map(|item| item.area.y)
            .collect::<Vec<_>>(),
        vec![7, 7, 8, 9, 9, 10]
    );
    assert!(
        layout
            .quick_menu_items
            .iter()
            .all(|item| item.area.x > popup.x && item.area.right() < popup.right())
    );

    model.quick_menu = Some(EditorQuickMenuViewModel {
        anchor: (8, 5),
        block_actions_enabled: true,
    });
    let too_narrow = editor_layout(Rect::new(5, 3, 9, 10), &model);
    assert_eq!(too_narrow.quick_menu_popup, None);
    assert!(too_narrow.quick_menu_items.is_empty());

    let too_short = editor_layout(Rect::new(5, 3, 10, 5), &model);
    assert_eq!(too_short.quick_menu_popup, None);
    assert!(too_short.quick_menu_items.is_empty());
}

#[test]
fn big_heading_rows_share_scaled_rich_hit_mapping() {
    let heading_id = NodeId::new(42);
    let mut model = EditorViewModel::new(
        "heading.md",
        vec![EditorRenderBlock::Heading {
            level: 1,
            spans: vec![
                EditorRenderSpan::plain("AB").with_rich_range(RichRange::between(
                    RichPosition::in_node(heading_id, 0),
                    RichPosition::in_node(heading_id, 2),
                )),
            ],
        }],
    );
    model.text_sizing_protocol = true;
    model.cursor = None;
    let layout = editor_layout(Rect::new(0, 0, 50, 10), &model);

    let middle = RichPosition::in_node(heading_id, 1);
    assert_eq!(
        layout.visual_position_for_rich(middle),
        Some(EditorTextPosition::new(0, 2))
    );
    let top = line_area(&layout, 0).area;
    let bottom_hit = layout
        .hit_test_document(top.x + 2, top.y + 1)
        .expect("bottom row maps to the heading");
    assert_eq!(bottom_hit.position, EditorDocumentPosition::Rich(middle));

    model.rich_cursor = Some(middle);
    let editing_layout = editor_layout(Rect::new(0, 0, 50, 10), &model);
    assert_eq!(editing_layout.document_line_count, 1);
}

#[test]
fn source_horizontal_scroll_keeps_rendered_cells_and_mouse_positions_in_sync() {
    let mut model = EditorViewModel::source("wide.md", "0123456789".repeat(6));
    model.horizontal_scroll = 4;
    model.cursor = Some(EditorTextPosition::new(0, 6));
    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let terminal = render(&model, 50, 8);

    assert_eq!(
        terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y)].symbol(),
        "4"
    );
    assert_eq!(
        layout.hit_test(layout.canvas.x + 2, layout.canvas.y),
        Some(EditorHitTarget::Canvas(EditorTextPosition::new(0, 6)))
    );
}

#[test]
fn wide_source_line_exposes_and_renders_a_proportional_horizontal_scrollbar() {
    let source = (0..100)
        .map(|column| char::from(b'0' + (column % 10) as u8))
        .collect::<String>();
    let mut model = EditorViewModel::source("wide.log", source);
    model.horizontal_scroll = 20;
    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let scrollbar = layout
        .horizontal_scrollbar
        .expect("wide Source line has a horizontal scrollbar");
    let terminal = render(&model, 50, 8);

    assert_eq!(scrollbar.track.y, layout.canvas.bottom());
    assert_eq!(scrollbar.track.width, layout.canvas.width);
    assert!(scrollbar.thumb.width > 0);
    assert!(scrollbar.thumb.width < scrollbar.track.width);
    assert!(scrollbar.thumb.x > scrollbar.track.x);
    assert_eq!(
        layout.hit_test(scrollbar.track.x, scrollbar.track.y),
        Some(EditorHitTarget::HorizontalScrollbar)
    );
    for y in [scrollbar.track.y - 1, scrollbar.track.bottom()] {
        assert_eq!(
            layout.hit_test(scrollbar.thumb.x, y),
            Some(EditorHitTarget::HorizontalScrollbar)
        );
    }
    for (x, y) in [
        (scrollbar.thumb.x, scrollbar.track.y - 2),
        (scrollbar.thumb.x, scrollbar.track.bottom() + 1),
        (scrollbar.track.x - 1, scrollbar.track.y),
        (scrollbar.track.right(), scrollbar.track.y),
    ] {
        assert_ne!(
            layout.hit_test(x, y),
            Some(EditorHitTarget::HorizontalScrollbar)
        );
    }
    assert_eq!(
        terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y)].symbol(),
        "0"
    );
    let buffer = terminal.backend().buffer();
    let track = &buffer[(scrollbar.track.x, scrollbar.track.y)];
    let thumb = &buffer[(scrollbar.thumb.x, scrollbar.thumb.y)];
    assert_eq!(track.symbol(), "▁");
    assert_eq!(thumb.symbol(), "▂");
    assert_ne!(thumb.fg, track.fg);
}

#[test]
fn wide_rich_no_wrap_line_exposes_and_renders_a_horizontal_scrollbar() {
    let raw = (0..100)
        .map(|column| char::from(b'0' + (column % 10) as u8))
        .collect::<String>();
    let mut model = EditorViewModel::new("wide.md", vec![EditorRenderBlock::RawHtml(raw.clone())]);
    model.horizontal_scroll = 20;

    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let scrollbar = layout
        .horizontal_scrollbar
        .expect("wide Rich no-wrap line has a horizontal scrollbar");
    let terminal = render(&model, 50, 8);

    assert_eq!(layout.horizontal_content_width, "HTML ".len() + raw.len());
    assert_eq!(layout.horizontal_scroll, 20);
    assert_eq!(scrollbar.track.y, layout.canvas.bottom());
    assert_eq!(scrollbar.track.width, layout.canvas.width);
    assert!(scrollbar.thumb.width > 0);
    assert!(scrollbar.thumb.width < scrollbar.track.width);
    assert_eq!(
        terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y)].symbol(),
        "5"
    );
    let buffer = terminal.backend().buffer();
    let track = &buffer[(scrollbar.track.x, scrollbar.track.y)];
    let thumb = &buffer[(scrollbar.thumb.x, scrollbar.thumb.y)];
    assert_eq!(track.symbol(), "▁");
    assert_eq!(thumb.symbol(), "▂");
    assert_ne!(thumb.fg, track.fg);
}

#[test]
fn rich_scrollbars_reach_a_fixed_point_without_overlapping() {
    // Six raw lines exactly fill the unreserved canvas. The wide first line
    // adds a horizontal bar, whose row then makes a vertical bar necessary.
    let model = EditorViewModel::new(
        "both.md",
        vec![EditorRenderBlock::RawHtml(format!(
            "{}\nsecond\nthird\nfourth\nfifth\nsixth",
            "x".repeat(50)
        ))],
    );

    let layout = editor_layout(Rect::new(0, 0, 52, 10), &model);
    let vertical = layout.vertical_scrollbar.expect("vertical scrollbar");
    let horizontal = layout.horizontal_scrollbar.expect("horizontal scrollbar");

    assert_eq!(layout.canvas.width, 51);
    assert_eq!(layout.canvas.height, 5);
    assert_eq!(vertical.track.height, layout.canvas.height);
    assert_eq!(horizontal.track.width, layout.canvas.width);
    assert_eq!(vertical.track.bottom(), horizontal.track.y);
    assert_eq!(horizontal.track.right(), vertical.track.x);
}

#[test]
fn source_scrollbars_reach_a_fixed_point_without_overlapping() {
    // Seven lines add a vertical bar to the 49-cell source canvas.
    // The 48-cell first line plus its caret then also needs a horizontal bar.
    let source = format!("{}\na\nb\nc\nd\ne\nf", "x".repeat(48));
    let model = EditorViewModel::source("both.log", source);
    let layout = editor_layout(Rect::new(0, 0, 52, 10), &model);
    let vertical = layout.vertical_scrollbar.expect("vertical scrollbar");
    let horizontal = layout.horizontal_scrollbar.expect("horizontal scrollbar");

    assert_eq!(layout.canvas.width, 48);
    assert_eq!(layout.canvas.height, 5);
    assert_eq!(vertical.track.height, layout.canvas.height);
    assert_eq!(horizontal.track.width, layout.canvas.width);
    assert_eq!(vertical.track.bottom(), horizontal.track.y);
    assert_eq!(horizontal.track.right(), vertical.track.x);
    assert_eq!(
        layout.hit_test(vertical.track.x, vertical.track.y),
        Some(EditorHitTarget::VerticalScrollbar)
    );
    assert_eq!(
        layout.hit_test(horizontal.track.x, horizontal.track.y),
        Some(EditorHitTarget::HorizontalScrollbar)
    );
}

#[test]
fn viewport_only_source_uses_document_width_for_its_horizontal_scrollbar() {
    let mut model = EditorViewModel::source_viewport(
        "window.log",
        0,
        1,
        vec![EditorSourceWindowLine::new(
            EditorSourceRange::new(16, 20),
            16,
            "qrst",
        )],
    );
    model.horizontal_scroll = 16;
    model.horizontal_content_width = 100;
    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let terminal = render(&model, 50, 8);

    assert!(layout.horizontal_scrollbar.is_some());
    assert_eq!(layout.horizontal_scroll, 16);
    assert_eq!(
        terminal.backend().buffer()[(layout.canvas.x, layout.canvas.y)].symbol(),
        "q"
    );
    assert_eq!(
        layout.hit_test(layout.canvas.x + 2, layout.canvas.y),
        Some(EditorHitTarget::Canvas(EditorTextPosition::new(0, 18)))
    );
}

#[test]
fn source_horizontal_layout_handles_unicode_and_tiny_areas() {
    let model = EditorViewModel::source("unicode.log", "好e\u{301}");
    assert_eq!(model.horizontal_content_width, 4);

    let wide = EditorViewModel::source("tiny.log", "x".repeat(100));
    for width in 0..=2 {
        for height in 0..=5 {
            let layout = editor_layout(Rect::new(0, 0, width, height), &wide);
            if let Some(scrollbar) = layout.horizontal_scrollbar {
                assert!(scrollbar.track.width > 0);
                assert_eq!(scrollbar.track.height, 1);
                assert!(scrollbar.thumb.width > 0);
                assert!(scrollbar.thumb.width <= scrollbar.track.width);
            }
        }
    }
}

#[test]
fn end_caret_on_an_exactly_fitting_source_line_remains_visible() {
    let mut model = EditorViewModel::source("exact.log", "x".repeat(49));
    model.horizontal_scroll = 1;
    model.cursor = Some(EditorTextPosition::new(0, 49));
    let layout = editor_layout(Rect::new(0, 0, 52, 10), &model);
    let mut terminal = render(&model, 52, 10);

    assert_eq!(model.horizontal_content_width, 50);
    assert!(layout.horizontal_scrollbar.is_some());
    assert_eq!(layout.horizontal_scroll, 1);
    assert_eq!(
        terminal.get_cursor_position().expect("End cursor position"),
        Position::new(layout.canvas.right().saturating_sub(1), layout.canvas.y)
    );
}

#[test]
fn cursor_left_of_horizontal_viewport_is_not_drawn_at_canvas_origin() {
    let mut model = EditorViewModel::source("wide.log", "x".repeat(100));
    model.horizontal_scroll = 20;
    model.cursor = Some(EditorTextPosition::new(0, 5));
    let layout = editor_layout(Rect::new(0, 0, 50, 8), &model);
    let mut terminal = Terminal::new(TestBackend::new(50, 8)).expect("terminal");
    let sentinel = Position::new(49, 7);
    terminal
        .set_cursor_position(sentinel)
        .expect("seed cursor position");
    terminal
        .draw(|frame| {
            render_editor(frame, frame.area(), &model, &TundraTheme::default_dark());
        })
        .expect("render editor");

    assert_eq!(
        terminal.get_cursor_position().expect("cursor position"),
        sentinel
    );
    assert_ne!(sentinel.x, layout.canvas.x);
}

#[test]
fn editor_never_emits_terminal_control_sequences_from_untrusted_text() {
    let payload = "\u{1b}]52;c;dGVzdA==\u{7}\u{9b}31m\u{202e}";
    let mut source = EditorViewModel::source(format!("evil{payload}.md"), payload);
    source.status_message = Some(payload.to_string());
    let source_terminal = render(&source, 96, 12);
    assert_terminal_output_is_inert(&source_terminal);
    let source_output = terminal_output(&source_terminal);
    assert!(source_output.contains('\u{241b}'));
    assert!(source_output.contains('\u{2407}'));
    assert!(source_output.contains('\u{fffd}'));

    let mut rich = EditorViewModel::new(
        format!("rich{payload}.md"),
        vec![EditorRenderBlock::RawHtml(payload.to_string())],
    );
    rich.status_message = Some(payload.to_string());
    let rich_terminal = render(&rich, 96, 12);
    assert_terminal_output_is_inert(&rich_terminal);
}

#[test]
fn source_mode_splits_all_supported_line_endings_without_rendering_carriage_returns() {
    let model = EditorViewModel::source("mixed.txt", "one\r\ntwo\rthree\nfour");
    let terminal = render(&model, 60, 12);
    let output = terminal_output(&terminal);

    assert!(output.contains("one"));
    assert!(output.contains("two"));
    assert!(output.contains("three"));
    assert!(output.contains("four"));
    assert!(!output.contains('\u{240d}'));
}

#[test]
fn rich_hits_resolve_hidden_heading_markers_and_source_blank_lines() {
    let source = "# Title\n\nParagraph";
    let mut model = EditorViewModel::new(
        "mapped.md",
        vec![
            EditorRenderBlock::Heading {
                level: 1,
                spans: vec![
                    EditorRenderSpan::plain("Title")
                        .with_source_range(EditorSourceRange::new(2, 7)),
                ],
            },
            EditorRenderBlock::Paragraph(vec![
                EditorRenderSpan::plain("Paragraph")
                    .with_source_range(EditorSourceRange::new(9, 18)),
            ]),
        ],
    );
    model.source = Some(source.to_string());
    model.block_sources = vec![
        EditorBlockSourceMap::new(EditorSourceRange::new(0, 7))
            .with_content_range(EditorSourceRange::new(2, 7)),
        EditorBlockSourceMap::new(EditorSourceRange::new(9, 18))
            .with_content_range(EditorSourceRange::new(9, 18)),
    ];
    let layout = editor_layout(Rect::new(0, 0, 60, 12), &model);
    let heading = line_area(&layout, 0);
    let paragraph = line_area(&layout, 1);

    assert_eq!(
        layout
            .hit_test_source(heading.area.x, heading.area.y)
            .expect("mapped heading")
            .byte_offset,
        2
    );
    assert_eq!(
        layout
            .hit_test_source(paragraph.area.x, paragraph.area.y)
            .expect("mapped paragraph")
            .byte_offset,
        9
    );
}

#[test]
fn wrapped_rich_lines_keep_exact_source_offsets() {
    let source = "abcdefghijklmnopqrstuvwx";
    let mut model = EditorViewModel::new(
        "wrapped.md",
        vec![EditorRenderBlock::Paragraph(vec![
            EditorRenderSpan::plain(source)
                .with_source_range(EditorSourceRange::new(0, source.len())),
        ])],
    );
    model.source = Some(source.to_string());
    model.block_sources = vec![
        EditorBlockSourceMap::new(EditorSourceRange::new(0, source.len()))
            .with_content_range(EditorSourceRange::new(0, source.len())),
    ];
    let layout = editor_layout(Rect::new(0, 0, 22, 12), &model);
    let continuation = line_area(&layout, 1);

    assert_eq!(layout.canvas.width, 22);
    assert_eq!(
        layout
            .hit_test_source(continuation.area.x, continuation.area.y)
            .expect("mapped continuation")
            .byte_offset,
        22
    );
    assert_eq!(
        layout
            .hit_test_source(continuation.area.x + 1, continuation.area.y)
            .expect("last source character")
            .byte_offset,
        source.len() - 1
    );
}

#[test]
fn list_and_code_virtual_cells_anchor_to_editable_source_content() {
    let mut list = EditorViewModel::new(
        "list.md",
        vec![EditorRenderBlock::BulletListItem {
            depth: 0,
            checked: None,
            spans: vec![
                EditorRenderSpan::plain("item").with_source_range(EditorSourceRange::new(2, 6)),
            ],
        }],
    );
    list.source = Some("- item".to_string());
    list.block_sources = vec![
        EditorBlockSourceMap::new(EditorSourceRange::new(0, 6))
            .with_content_range(EditorSourceRange::new(2, 6)),
    ];
    let list_layout = editor_layout(Rect::new(0, 0, 60, 10), &list);
    let list_line = line_area(&list_layout, 0);
    assert_eq!(
        list_layout
            .hit_test_source(list_line.area.x, list_line.area.y)
            .expect("mapped bullet")
            .byte_offset,
        2
    );
    assert_eq!(
        list_layout.visual_position_for_source(2),
        Some(EditorTextPosition::new(0, 2))
    );
    assert_eq!(
        list_layout
            .hit_test_source(list_line.area.x + 2, list_line.area.y)
            .expect("mapped item")
            .byte_offset,
        2
    );

    let code_source = "```txt\ncode\n```";
    let mut code = EditorViewModel::new(
        "code.md",
        vec![EditorRenderBlock::CodeBlock {
            language: Some("txt".to_string()),
            lines: vec!["code".to_string()],
        }],
    );
    code.source = Some(code_source.to_string());
    code.block_sources = vec![
        EditorBlockSourceMap::new(EditorSourceRange::new(0, code_source.len()))
            .with_content_range(EditorSourceRange::new(7, 11)),
    ];
    let code_layout = editor_layout(Rect::new(0, 0, 60, 12), &code);
    let header = line_area(&code_layout, 0);
    let content = line_area(&code_layout, 1);
    let footer = line_area(&code_layout, 2);
    assert_eq!(
        code_layout
            .hit_test_source(header.area.x, header.area.y)
            .expect("mapped code header")
            .byte_offset,
        7
    );
    assert_eq!(
        code_layout
            .hit_test_source(content.area.x + 2, content.area.y)
            .expect("mapped code text")
            .byte_offset,
        7
    );
    assert_eq!(
        code_layout
            .hit_test_source(footer.area.x, footer.area.y)
            .expect("mapped code footer")
            .byte_offset,
        11
    );
    assert_eq!(
        code_layout.visual_position_for_source(7),
        Some(EditorTextPosition::new(1, 2))
    );
}

#[test]
fn rich_table_cells_map_to_source_and_expose_draggable_column_edges() {
    let source = "| Name | Value |\n| --- | --- |\n| old | 1 |";
    let name_start = source.find("Name").expect("Name cell");
    let value_start = source.find("Value").expect("Value cell");
    let old_start = source.find("old").expect("old cell");
    let one_start = source.rfind('1').expect("numeric cell");
    let mut model = EditorViewModel::new(
        "table.md",
        vec![EditorRenderBlock::Table {
            header: vec![
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("Name")
                            .with_source_range(EditorSourceRange::new(name_start, name_start + 4)),
                    ],
                },
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("Value").with_source_range(EditorSourceRange::new(
                            value_start,
                            value_start + 5,
                        )),
                    ],
                },
            ],
            rows: vec![vec![
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("old")
                            .with_source_range(EditorSourceRange::new(old_start, old_start + 3)),
                    ],
                },
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("1")
                            .with_source_range(EditorSourceRange::new(one_start, one_start + 1)),
                    ],
                },
            ]],
            alignments: vec![EditorTableAlignment::Left, EditorTableAlignment::Right],
        }],
    );
    model.source = Some(source.to_string());
    model.block_sources = vec![EditorBlockSourceMap::new(EditorSourceRange::new(
        0,
        source.len(),
    ))];
    model.table_column_widths = vec![vec![8, 5]];

    let layout = editor_layout(Rect::new(0, 0, 80, 14), &model);
    let left_edge = layout
        .table_edge_handles
        .iter()
        .find(|handle| handle.edge == EditorTableEdge::Left)
        .expect("left table edge");
    let right_edge = layout
        .table_edge_handles
        .iter()
        .find(|handle| handle.edge == EditorTableEdge::Right)
        .expect("right table edge");
    for edge in [left_edge, right_edge] {
        assert_eq!(
            layout.hit_test(edge.area.x, edge.area.y + 1),
            Some(EditorHitTarget::TableEdge {
                block_index: 0,
                edge: edge.edge,
                source_range: EditorSourceRange::new(0, source.len()),
            })
        );
    }
    let old_end = layout
        .visual_position_for_source(old_start + 3)
        .expect("old cell end maps to the rendered table");
    let old_end_hit = layout
        .hit_test_source(
            layout.canvas.x + old_end.column as u16,
            layout.canvas.y + old_end.line as u16,
        )
        .expect("table content is editable");
    assert!(old_end_hit.editable);
    assert_eq!(old_end_hit.byte_offset, old_start + 3);

    let first_edge = layout
        .table_resize_handles
        .first()
        .expect("first column resize edge");
    assert_eq!(first_edge.width, 8);
    assert_eq!(first_edge.column_index, 0);
    assert_eq!(
        layout.hit_test(first_edge.area.x, first_edge.area.y + 1),
        Some(EditorHitTarget::TableResize {
            block_index: 0,
            column_index: 0,
            width: 8,
        })
    );
}

#[test]
fn source_hits_follow_terminal_cells_but_return_utf8_grapheme_boundaries() {
    let source = "A好e\u{301}🙂";
    let model = EditorViewModel::source("unicode.txt", source);
    let layout = editor_layout(Rect::new(0, 0, 60, 10), &model);
    let line = line_area(&layout, 0);

    assert_eq!(
        layout
            .hit_test_source(line.area.x + 1, line.area.y)
            .expect("before CJK")
            .byte_offset,
        1
    );
    assert_eq!(
        layout
            .hit_test_source(line.area.x + 2, line.area.y)
            .expect("inside CJK")
            .byte_offset,
        4
    );
    assert_eq!(
        layout
            .hit_test_source(line.area.x + 4, line.area.y)
            .expect("after combining grapheme")
            .byte_offset,
        7
    );
    assert_eq!(
        layout
            .hit_test_source(line.area.x + 5, line.area.y)
            .expect("inside emoji")
            .byte_offset,
        source.len()
    );
}

#[test]
fn rich_hits_use_stable_container_ids_and_grapheme_offsets_without_markdown_source() {
    let text = "A好e\u{301}🙂";
    let mut model = EditorViewModel::new(
        "logical.md",
        vec![EditorRenderBlock::Paragraph(vec![
            EditorRenderSpan::plain(text).with_rich_range(RichRange::from_raw(42, 10, 14)),
        ])],
    );
    model.rich_cursor = Some(RichPosition::from_raw(42, 12));
    // Deliberately conflicting legacy offsets must not affect a logical Rich
    // view model.
    model.cursor_offset = Some(0);
    let layout = editor_layout(Rect::new(0, 0, 60, 10), &model);
    let line = line_area(&layout, 0);

    assert_eq!(
        layout
            .hit_test_document(line.area.x, line.area.y)
            .expect("logical start")
            .position,
        EditorDocumentPosition::Rich(RichPosition::from_raw(42, 10))
    );
    assert_eq!(
        layout
            .hit_test_document(line.area.x + 2, line.area.y)
            .expect("inside wide grapheme")
            .position,
        EditorDocumentPosition::Rich(RichPosition::from_raw(42, 12))
    );
    assert_eq!(
        layout.visual_position_for_rich(RichPosition::from_raw(42, 13)),
        Some(EditorTextPosition::new(0, 4))
    );
    assert_eq!(
        layout.visual_position_for_document(EditorDocumentPosition::Source(0)),
        None
    );
}

#[test]
fn rich_virtual_list_marker_maps_to_nearest_logical_boundary_not_source() {
    let model = EditorViewModel::new(
        "list.md",
        vec![EditorRenderBlock::BulletListItem {
            depth: 0,
            checked: None,
            spans: vec![
                EditorRenderSpan::plain("item").with_rich_range(RichRange::from_raw(7, 0, 4)),
            ],
        }],
    );
    let layout = editor_layout(Rect::new(0, 0, 60, 10), &model);
    let line = line_area(&layout, 0);
    let marker_hit = layout
        .hit_test_document(line.area.x, line.area.y)
        .expect("virtual marker resolves to item start");

    assert_eq!(
        marker_hit.position,
        EditorDocumentPosition::Rich(RichPosition::from_raw(7, 0))
    );
    assert!(marker_hit.editable);
    assert!(layout.source_line_maps.is_empty());
    assert!(layout.hit_test_source(line.area.x, line.area.y).is_none());
    assert_eq!(
        layout.visual_position_for_rich(RichPosition::from_raw(7, 0)),
        Some(EditorTextPosition::new(0, 2))
    );
}

#[test]
fn rich_table_cells_and_virtual_borders_use_cell_logical_ranges() {
    let mut model = EditorViewModel::new(
        "table.md",
        vec![EditorRenderBlock::Table {
            header: vec![
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("Name")
                            .with_rich_range(RichRange::from_raw(100, 0, 4)),
                    ],
                },
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("值")
                            .with_rich_range(RichRange::from_raw(101, 0, 1)),
                    ],
                },
            ],
            rows: vec![vec![
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("e\u{301}")
                            .with_rich_range(RichRange::from_raw(200, 0, 1)),
                    ],
                },
                EditorTableCell {
                    spans: vec![
                        EditorRenderSpan::plain("🙂")
                            .with_rich_range(RichRange::from_raw(201, 0, 1)),
                    ],
                },
            ]],
            alignments: vec![EditorTableAlignment::Left, EditorTableAlignment::Right],
        }],
    );
    model.table_column_widths = vec![vec![6, 4]];
    let layout = editor_layout(Rect::new(0, 0, 80, 14), &model);

    let second_header = layout
        .visual_position_for_rich(RichPosition::from_raw(101, 0))
        .expect("second header cell");
    assert_eq!(second_header.line, 1);
    let content_hit = layout
        .hit_test_document(
            layout.canvas.x + second_header.column as u16,
            layout.canvas.y + second_header.line as u16,
        )
        .expect("header content hit");
    assert_eq!(
        content_hit.position,
        EditorDocumentPosition::Rich(RichPosition::from_raw(101, 0))
    );
    assert!(content_hit.editable);

    // The top border is synthetic, but each column segment carries its cell's
    // logical anchor and resolves to the nearest editable cell boundary.
    let border_hit = layout
        .hit_test_document(
            layout.canvas.x + second_header.column as u16,
            layout.canvas.y,
        )
        .expect("virtual border hit");
    assert_eq!(
        border_hit.position,
        EditorDocumentPosition::Rich(RichPosition::from_raw(101, 0))
    );
    assert!(border_hit.editable);

    let emoji_end = layout
        .visual_position_for_rich(RichPosition::from_raw(201, 1))
        .expect("emoji cell end");
    assert_eq!(emoji_end.line, 3);
    assert!(layout.source_line_maps.is_empty());
    assert!(
        layout
            .hit_test_source(
                layout.canvas.x + second_header.column as u16,
                layout.canvas.y
            )
            .is_none()
    );
}

#[test]
fn source_document_hits_remain_utf8_byte_offsets() {
    let model = EditorViewModel::source("source.md", "好x");
    let layout = editor_layout(Rect::new(0, 0, 60, 10), &model);
    let line = line_area(&layout, 0);

    assert_eq!(
        layout
            .hit_test_document(line.area.x + 2, line.area.y)
            .expect("source boundary")
            .position,
        EditorDocumentPosition::Source("好".len())
    );
    assert_eq!(
        layout.visual_position_for_document(EditorDocumentPosition::Rich(RichPosition::from_raw(
            1, 0
        ))),
        None
    );
}

#[test]
fn rich_and_source_views_preserve_the_same_cursor_and_selection_offsets() {
    let source = "**bold**";
    let mut rich = EditorViewModel::new(
        "mode.md",
        vec![EditorRenderBlock::Paragraph(vec![
            EditorRenderSpan::strong("bold").with_source_range(EditorSourceRange::new(2, 6)),
        ])],
    );
    rich.source = Some(source.to_string());
    rich.block_sources = vec![
        EditorBlockSourceMap::new(EditorSourceRange::new(0, source.len()))
            .with_content_range(EditorSourceRange::new(2, 6)),
    ];
    rich.cursor_offset = Some(4);
    rich.selection_offsets = Some(EditorSourceSelection::new(2, 6));
    let rich_layout = editor_layout(Rect::new(0, 0, 60, 10), &rich);
    let rich_position = rich_layout
        .visual_position_for_source(4)
        .expect("rich cursor mapping");

    let mut source_model = EditorViewModel::source("mode.md", source);
    source_model.cursor_offset = Some(4);
    source_model.selection_offsets = Some(EditorSourceSelection::new(2, 6));
    let source_layout = editor_layout(Rect::new(0, 0, 60, 10), &source_model);
    let source_position = source_layout
        .visual_position_for_source(4)
        .expect("source cursor mapping");

    assert_eq!(rich_position, EditorTextPosition::new(0, 2));
    assert_eq!(source_position, EditorTextPosition::new(0, 4));
    assert_eq!(
        rich_layout
            .hit_test_source(
                rich_layout.canvas.x + rich_position.column as u16,
                rich_layout.canvas.y,
            )
            .expect("rich round trip")
            .byte_offset,
        4
    );
    assert_eq!(
        source_layout
            .hit_test_source(
                source_layout.canvas.x + source_position.column as u16,
                source_layout.canvas.y,
            )
            .expect("source round trip")
            .byte_offset,
        4
    );

    let terminal = render(&rich, 60, 10);
    let first_selected = &terminal.backend().buffer()[(rich_layout.canvas.x, rich_layout.canvas.y)];
    assert_eq!(first_selected.bg, TundraTheme::default_dark().accent_color);
}

#[test]
fn overflowing_document_exposes_proportional_scrollbar_and_scrolled_hits() {
    let mut model = EditorViewModel::new(
        "long.md",
        (0..40)
            .map(|index| EditorRenderBlock::paragraph(format!("line {index}")))
            .collect(),
    );
    model.scroll_line = 20;
    let layout = editor_layout(Rect::new(0, 0, 72, 14), &model);
    let scrollbar = layout
        .vertical_scrollbar
        .expect("overflowing document scrollbar");

    assert_eq!(layout.visible_start, 20);
    assert!(scrollbar.thumb.height > 0);
    assert!(scrollbar.thumb.height < scrollbar.track.height);
    assert!(scrollbar.thumb.y > scrollbar.track.y);
    assert_eq!(
        layout.hit_test(layout.canvas.x, layout.canvas.y),
        Some(EditorHitTarget::Canvas(EditorTextPosition::new(20, 0)))
    );
    assert_eq!(
        layout.hit_test(scrollbar.track.x, scrollbar.track.y),
        Some(EditorHitTarget::VerticalScrollbar)
    );
    let terminal = render(&model, 72, 14);
    let buffer = terminal.backend().buffer();
    let track = &buffer[(scrollbar.track.x, scrollbar.track.y)];
    let thumb = &buffer[(scrollbar.thumb.x, scrollbar.thumb.y)];
    assert_eq!(track.symbol(), "▎");
    assert_eq!(thumb.symbol(), "▌");
    assert_ne!(thumb.fg, track.fg);
}

#[test]
fn read_only_editor_disables_mutating_toolbar_controls() {
    let mut model = EditorViewModel::source("diagnostics.log", "diagnostic output");
    model.read_only = true;
    for (menu, action) in [
        (EditorMenu::File, EditorToolbarAction::Save),
        (EditorMenu::Edit, EditorToolbarAction::Undo),
    ] {
        model.open_menu = Some(menu);
        let layout = editor_layout(Rect::new(0, 0, 100, 24), &model);
        let item = layout
            .menu_items
            .iter()
            .find(|i| i.action == EditorMenuAction::Toolbar(action))
            .unwrap();
        assert!(!item.enabled);
        assert_eq!(
            layout.hit_test(item.area.x, item.area.y),
            Some(EditorHitTarget::MenuPopup)
        );
    }

    let mut rich = sample_model();
    rich.read_only = true;
    rich.quick_menu = Some(ui::EditorQuickMenuViewModel {
        anchor: (10, 10),
        block_actions_enabled: true,
    });
    let rich_layout = editor_layout(Rect::new(0, 0, 100, 30), &rich);
    assert!(rich_layout.table_edge_handles.is_empty());
    assert!(rich_layout.table_resize_handles.is_empty());
    assert!(rich_layout.quick_menu_items.is_empty());
}

#[test]
fn read_only_tail_editor_renders_access_window_and_reload_metadata() {
    let mut model = EditorViewModel::source("diagnostics.log", "tail content");
    model.read_only = true;
    model.reload_available = true;
    model.read_window = Some(ui::EditorReadWindowViewModel {
        start_byte: 42,
        total_bytes: 100,
    });

    let terminal = render(&model, 120, 24);
    let output = terminal_output(&terminal);

    assert!(output.contains("diagnostics.log [read-only] [tail]"));
    assert!(output.contains("R Reload"));
    let layout = editor_layout(Rect::new(0, 0, 120, 24), &model);
    assert!(!layout.reload_button.is_empty());
    assert_eq!(
        layout.hit_test(layout.reload_button.x, layout.reload_button.y),
        Some(EditorHitTarget::Reload)
    );

    assert!(output.contains("Bytes 43-100 of 100"));

    model.read_window = Some(ui::EditorReadWindowViewModel {
        start_byte: 0,
        total_bytes: 12,
    });
    let output = terminal_output(&render(&model, 120, 24));
    assert!(output.contains("diagnostics.log [read-only]"));
    assert!(!output.contains("[tail]"));
}

fn sample_model() -> EditorViewModel {
    let mut strong = EditorRenderSpan::strong("strong");
    strong.color = ui::EditorSpanColor::Normal;
    let mut struck = EditorRenderSpan::plain("struck");
    struck.strikethrough = true;
    let blocks = vec![
        EditorRenderBlock::heading(1, "Terminal Editor"),
        EditorRenderBlock::Paragraph(vec![
            EditorRenderSpan::plain("Paragraph with "),
            strong,
            EditorRenderSpan::plain(", "),
            EditorRenderSpan::emphasis("emphasis"),
            EditorRenderSpan::plain(", "),
            struck,
            EditorRenderSpan::plain(", "),
            EditorRenderSpan::code("inline_code"),
            EditorRenderSpan::plain(" and "),
            EditorRenderSpan::plain("linked text").with_link(),
        ]),
        EditorRenderBlock::BulletListItem {
            depth: 0,
            checked: Some(true),
            spans: vec![EditorRenderSpan::plain("completed task")],
        },
        EditorRenderBlock::OrderedListItem {
            depth: 0,
            number: 2,
            spans: vec![EditorRenderSpan::plain("ordered item")],
        },
        EditorRenderBlock::Quote {
            depth: 1,
            spans: vec![EditorRenderSpan::plain("quoted text")],
        },
        EditorRenderBlock::CodeBlock {
            language: Some("rust".to_string()),
            lines: vec!["let answer = 42;".to_string()],
        },
        EditorRenderBlock::Table {
            header: vec![
                EditorTableCell::text("Name"),
                EditorTableCell::text("Value"),
            ],
            rows: vec![vec![
                EditorTableCell::text("Tundra"),
                EditorTableCell::text("3"),
            ]],
            alignments: vec![EditorTableAlignment::Left, EditorTableAlignment::Right],
        },
        EditorRenderBlock::HorizontalRule,
        EditorRenderBlock::RawHtml("<details>raw</details>".to_string()),
        EditorRenderBlock::Image {
            markdown: "![Tundra logo](images/tundra.png)".to_string(),
        },
        EditorRenderBlock::Footnote {
            label: "note".to_string(),
            spans: vec![EditorRenderSpan::plain("footnote text")],
        },
    ];
    let mut model = EditorViewModel::new("README.md", blocks);
    model.dirty = true;
    model.word_count = 18;
    model.cursor = Some(EditorTextPosition::new(0, 0));
    model
}

fn render(model: &EditorViewModel, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| {
            render_editor(frame, frame.area(), model, &TundraTheme::default_dark());
        })
        .expect("render editor");
    terminal
}

fn line_area(layout: &ui::EditorLayout, document_line: usize) -> ui::EditorLineLayout {
    layout
        .line_areas
        .iter()
        .copied()
        .find(|line| line.document_line == document_line)
        .expect("visible editor line")
}

fn assert_terminal_output_is_inert(terminal: &Terminal<TestBackend>) {
    for cell in terminal.backend().buffer().content() {
        assert!(
            !cell.symbol().chars().any(char::is_control),
            "terminal control character leaked through rendered cell: {:?}",
            cell.symbol()
        );
    }
}

fn find_text(terminal: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area.height {
        let row = (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>();
        if let Some(byte_index) = row.find(needle) {
            let x = row[..byte_index].chars().count() as u16;
            return (x, y);
        }
    }
    panic!("text not found: {needle}");
}

// Editor fixtures compose content and transient controls in production order.
fn render_editor(
    frame: &mut ratatui::Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    theme: &TundraTheme,
) -> ui::EditorLayout {
    let context = ui::RenderContext::from_theme(theme, Default::default(), Default::default());
    let layout = ui::render_editor_contextual(frame, area, model, &context);
    ui::render_editor_overlay(frame, &layout, model, &context);
    layout
}

#[test]
fn common_toolbar_actions_remain_visible_and_separate_from_search() {
    for (width, height) in [(108, 14), (140, 34)] {
        let mut model = sample_model();
        model.search_bar = Some(search_bar());
        model.toolbar.can_undo = true;
        let layout = editor_layout(Rect::new(0, 0, width, height), &model);
        for action in [
            ui::EditorToolbarAction::Save,
            ui::EditorToolbarAction::Undo,
            ui::EditorToolbarAction::Find,
        ] {
            let button = layout
                .toolbar_items
                .iter()
                .find(|item| item.action == action)
                .unwrap();
            assert_eq!(
                layout.hit_test(button.area.x, button.area.y),
                Some(EditorHitTarget::Toolbar(action))
            );
            assert!(button.area.bottom() <= layout.canvas_panel.y);
            for (_, search) in &layout.search_items {
                assert!(!button.area.intersects(*search));
            }
        }
    }
}

#[test]
fn ordinary_context_menu_clamps_to_small_windows_and_keeps_clipboard_availability() {
    for (width, height) in [(108, 30), (40, 16), (28, 10)] {
        let area = Rect::new(2, 3, width, height);
        let mut model = EditorViewModel::source("note.txt", "selected");
        model.open_menu = Some(EditorMenu::Edit);
        model.context_menu_anchor = Some((area.right() - 1, area.bottom() - 1));
        model.read_only = true;
        model.toolbar.can_copy = true;
        model.toolbar.can_cut = false;
        model.toolbar.can_paste = false;
        let layout = ui::editor_layout(area, &model);
        let popup = layout.menu_popup.unwrap();
        assert_eq!(popup.intersection(area), popup);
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
            assert_eq!(item.area.intersection(popup), item.area);
        }
    }
}
#[test]
fn picture_preview_scroll_crops_pixels_and_native_placement_together() {
    let image = document_engine::PreviewImage::decode(include_bytes!(
        "../../shell/tests/fixtures/editor/red-blue.png"
    ))
    .unwrap();
    let mut blocks = vec![EditorRenderBlock::paragraph("before"); 10];
    blocks.push(EditorRenderBlock::Picture {
        id: 73,
        image: image.clone(),
    });
    blocks.extend(vec![EditorRenderBlock::paragraph("after"); 10]);
    let mut model = EditorViewModel::new("picture.docx", blocks);
    model.read_only = true;
    model.cursor = None;
    let context = ui::RenderContext::from_theme(
        &TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    let mut cache = ui::TerminalImageCache::default();
    for (scroll, w, h) in [(10, 80, 22), (17, 65, 16), (21, 42, 12)] {
        model.scroll_line = scroll;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        let mut capture = Vec::new();
        terminal
            .draw(|frame| {
                let area = frame.area();
                cache.capture_workspace(area);
                ui::render_editor_contextual_with_terminal_images(
                    frame, area, &model, &context, &mut cache, None,
                );
                capture = cache.take_workspace_images();
            })
            .unwrap();
        if scroll == 21 {
            assert!(capture.is_empty());
            continue;
        }
        assert_eq!(capture.len(), 1);
        let placement = &capture[0];
        assert_eq!(placement.image_id, 73);
        assert!(std::sync::Arc::ptr_eq(&image.rgba, &placement.rgba));
        assert_eq!(placement.source[1] > 0, scroll > 10);
        let cell = &terminal.backend().buffer()[(placement.area.x, placement.area.y)];
        let expected = if scroll == 10 {
            ratatui::style::Color::Rgb(255, 0, 0)
        } else {
            ratatui::style::Color::Rgb(0, 0, 255)
        };
        assert_eq!(cell.fg, expected);
    }
}

#[test]
fn magnified_picture_pans_both_axes_in_the_native_and_fallback_previews() {
    let pixels = image::RgbaImage::from_fn(640, 240, |x, y| {
        image::Rgba([(x / 4) as u8, y as u8, 30, 255])
    });
    let mut encoded = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let image = document_engine::PreviewImage::decode(encoded.get_ref()).unwrap();
    let mut model = EditorViewModel::new(
        "picture.png",
        vec![EditorRenderBlock::Picture { id: 84, image }],
    );
    model.read_only = true;
    model.cursor = None;
    model.image_cell_size = [8, 16];
    let mut zoom = ui::EditorPreviewZoom::default();
    for _ in 0..4 {
        zoom.change(true);
    }
    model.picture_zoom = Some(zoom);
    let area = Rect::new(1, 2, 106, 16);
    let layout = editor_layout(area, &model);
    let center = layout.picture_window.unwrap();
    assert_eq!(center.offset, center.limit.map(|limit| limit / 2));
    assert!(center.offset.into_iter().all(|offset| offset > 0));

    let context = ui::RenderContext::from_theme(
        &TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    let mut cache = ui::TerminalImageCache::default();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(108, 20)).unwrap();
    let mut draw = |model: &EditorViewModel| {
        cache.capture_workspace(area);
        terminal
            .draw(|frame| {
                ui::render_editor_contextual_with_terminal_images(
                    frame, area, model, &context, &mut cache, None,
                );
            })
            .unwrap();
        (
            cache.take_workspace_images().pop().unwrap(),
            terminal.backend().buffer().clone(),
        )
    };
    let (first, before) = draw(&model);
    model.picture_zoom.as_mut().unwrap().pan(center, [2, 1]);
    let (panned, after) = draw(&model);
    assert_eq!(panned.image_id, first.image_id);
    assert_eq!(panned.area, first.area);
    assert!(panned.source[0] > first.source[0] && panned.source[1] > first.source[1]);
    let (x, y) = (layout.canvas.x, layout.canvas.y);
    assert_ne!(before[(x, y)], after[(x, y)]);
    assert_eq!(before[(x + 2, y + 1)], after[(x, y)]);
}

#[test]
fn transparent_picture_uses_the_same_canvas_color_in_native_and_text_previews() {
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        16,
        32,
        image::Rgba([255, 0, 0, 128]),
    ))
    .write_to(&mut encoded, image::ImageFormat::Png)
    .unwrap();
    let image = document_engine::PreviewImage::decode(encoded.get_ref()).unwrap();
    let mut model = EditorViewModel::new(
        "transparent.png",
        vec![EditorRenderBlock::Picture { id: 79, image }],
    );
    model.read_only = true;
    model.cursor = None;
    let mut cache = ui::TerminalImageCache::default();
    let mut ids = Vec::new();
    for (background, expected) in [
        ((0, 0, 0), [128, 0, 0, 255]),
        ((255, 255, 255), [255, 127, 127, 255]),
    ] {
        let mut context = ui::RenderContext::from_theme(
            &TundraTheme::default_dark(),
            Default::default(),
            Default::default(),
        );
        context.theme.editor_canvas =
            ratatui::style::Color::Rgb(background.0, background.1, background.2);
        let mut terminal = Terminal::new(TestBackend::new(64, 18)).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                cache.capture_workspace(area);
                ui::render_editor_contextual_with_terminal_images(
                    frame, area, &model, &context, &mut cache, None,
                );
            })
            .unwrap();
        let placements = cache.take_workspace_images();
        assert_eq!(placements.len(), 1);
        let picture = &placements[0];
        assert_eq!(picture.rgba[..4], expected);
        let cell = &terminal.backend().buffer()[(picture.area.x, picture.area.y)];
        assert_eq!(
            cell.bg,
            ratatui::style::Color::Rgb(expected[0], expected[1], expected[2])
        );
        ids.push(picture.image_id);
    }
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn table_drag_preserves_automatic_columns_and_clamps_to_the_renderer_limits() {
    let drag = ui::EditorTableResizeState {
        table_id: ui::NodeId::new(42),
        column_index: 2,
        start_x: 25,
        start_width: 10,
    };
    let mut widths = vec![15];
    assert_eq!(drag.resize(0, &mut widths), 1);
    assert_eq!(widths, [15, 0, 1]);
    assert_eq!(drag.resize(200, &mut widths), 120);
    assert_eq!(widths, [15, 0, 120]);
    assert_eq!(drag.resize(25, &mut widths), 10);
}

#[test]
fn replacement_rows_fit_complete_graphemes_and_escape_embedded_lines() {
    use tundra_sdk::document::search::{Replacement, ReplacementPreview};
    let edits = [Replacement {
        range: 3..4,
        original: format!("{}🇨🇳x", "文".repeat(99)),
        replacement: "first\nsecond".into(),
    }];
    let request = ReplacementPreview {
        summary: "summary".into(),
        edits: &edits,
        notice: Some("notice".into()),
    };
    let message = ui::editor_replacement_message(request, |offset| (offset == 3).then_some(5));
    let lines: Vec<_> = message.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "summary");
    assert!(lines[1].contains("6") && lines[1].contains("🇨🇳"));
    assert!(!lines[1].contains('x'));
    assert!(lines[1].contains("first\\nsecond"));
    assert_eq!(lines[2], "notice");
    assert!(edits[0].original.ends_with('x'));
}
