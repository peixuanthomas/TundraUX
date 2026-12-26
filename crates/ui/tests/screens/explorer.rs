use crate::composition as ui;

use crate::support::terminal_output;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ui::{
    ExplorerBreadcrumbViewModel, ExplorerContextMenuItemViewModel, ExplorerContextMenuViewModel,
    ExplorerEntryViewModel, ExplorerHitTarget, ExplorerNameDialogKind, ExplorerNameDialogViewModel,
    ExplorerOperationProgressViewModel, ExplorerOverlayControl, ExplorerOverlayViewModel,
    ExplorerProgressStage, ExplorerQuickLocationViewModel, ExplorerSortColumn,
    ExplorerToolbarAction, ExplorerViewModel, HomeDisplayMode, RenderContext, ShellChromeViewModel,
    ShellLayout, StatusViewModel, TundraTheme, compute_shell_layout, explorer_layout,
    render_explorer,
};

#[test]
fn ordinary_explorer_keeps_common_actions_and_rows_without_an_outer_box() {
    let model = sample_model();
    let area = Rect::new(0, 0, 108, 20);
    let context = RenderContext::default();
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal
        .draw(|frame| ui::render_explorer_content(frame, area, &model, &context))
        .unwrap();
    let output = terminal_output(&terminal);
    assert!(
        !output
            .chars()
            .any(|character| "╭╮╰╯┌┐└┘│─".contains(character))
    );
    let layout = explorer_layout(area, &model);
    for row in &layout.rows {
        assert_eq!(
            layout.hit_test(row.area.x, row.area.y),
            Some(ExplorerHitTarget::Entry(row.index))
        );
    }
    assert!(
        layout
            .page_actions
            .iter()
            .any(|button| button.action == ExplorerToolbarAction::Undo)
    );
}

#[test]
fn save_picker_shows_browsable_rows_filename_and_actions_together() {
    for (width, height) in [(140, 40), (108, 20), (46, 18), (46, 46)] {
        let mut model = sample_model();
        let mut input =
            ui::components::TextInput::new("save.filename").with_horizontal_scroll(true);
        input.set_value("中文文档.txt");
        model.save_picker = Some(ui::ExplorerSavePickerViewModel { input });
        model.focus = ui::ExplorerFocus::SavePicker(ui::ExplorerSaveFocus::Filename);
        let bounds = Rect::new(0, 0, width, height);
        let ShellLayout::Full { main, .. } = compute_shell_layout(bounds) else {
            panic!("full layout")
        };
        let layout = explorer_layout(main, &model);
        assert!(layout.overlay.is_none());
        assert!(!layout.rows.is_empty());
        assert!(layout.table_body.bottom() <= layout.save_name.y);
        for (area, focus) in [
            (layout.save_name, ui::ExplorerSaveFocus::Filename),
            (layout.save_button, ui::ExplorerSaveFocus::Save),
            (layout.save_cancel, ui::ExplorerSaveFocus::Cancel),
        ] {
            assert!(!area.is_empty());
            assert!(area.bottom() <= main.bottom());
            assert_eq!(
                layout.hit_test(area.x, area.y),
                Some(ExplorerHitTarget::SavePicker(focus))
            );
        }
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                render_explorer(frame, bounds, &chrome(), &model, &TundraTheme::default())
            })
            .unwrap();
        let screen = terminal_output(&terminal);
        assert!(screen.contains("Save"));
        assert!(screen.contains("Cancel"));
        assert!(!screen.contains("F10 Save"));
        assert!(screen.contains("File name"));
    }
}

#[test]
fn quick_access_without_a_current_location_does_not_select_the_trash() {
    let mut model = sample_model();
    let mut missing =
        ExplorerQuickLocationViewModel::new("documents", "Documents", "/missing", "documents");
    missing.enabled = false;
    model.quick_locations = vec![
        missing,
        ExplorerQuickLocationViewModel::new("trash", "Trash", "", "trash"),
    ];
    let bounds = Rect::new(0, 0, 110, 28);
    let layout = explorer_layout(bounds, &model);
    let theme = TundraTheme::default_dark();
    let context = RenderContext::from_theme(&theme, Default::default(), Default::default());
    let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
    terminal
        .draw(|frame| ui::render_explorer_content(frame, bounds, &model, &context))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let documents = layout.quick_locations[0].area;
    let trash = layout.quick_locations[1].area;
    assert_eq!(
        buffer[(documents.x, documents.y)].fg,
        ratatui::style::Color::DarkGray
    );
    assert_eq!(buffer[(trash.x, trash.y)].fg, theme.foreground);
    assert_eq!(buffer[(trash.x, trash.y)].bg, context.theme.raised);
    assert_eq!(buffer[(trash.x, trash.y)].symbol(), " ");
}

#[test]
fn explorer_address_editor_shows_selection_and_scrolls_to_the_cursor() {
    let theme = TundraTheme::default();
    for width in [50, 110] {
        for cursor_at_end in [false, true] {
            let mut model = sample_model();
            model.address_editing = true;
            model.address_value = format!("/{}中文ab", "long-directory/".repeat(12));
            let end = model.address_value.chars().count();
            model.address_cursor = Some(if cursor_at_end { end } else { end - 4 });
            model.address_selection_anchor = Some(if cursor_at_end { end - 4 } else { end });
            let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
            terminal
                .draw(|frame| render_explorer(frame, frame.area(), &chrome(), &model, &theme))
                .unwrap();
            let ShellLayout::Full { main, .. } = compute_shell_layout(Rect::new(0, 0, width, 24))
            else {
                panic!("address test requires full layout");
            };
            let area = explorer_layout(main, &model).address_input;
            let buffer = terminal.backend().buffer();
            let cells: Vec<_> = (area.x..area.right())
                .map(|x| buffer.cell((x, area.y)).unwrap())
                .collect();
            // Wide glyphs occupy a second, blank terminal cell.
            let visible: String = cells
                .iter()
                .filter(|cell| cell.symbol() != " ")
                .map(|cell| cell.symbol())
                .collect();
            assert!(
                cells.iter().any(|cell| cell.symbol() == "_"),
                "caret must remain visible"
            );
            if cursor_at_end {
                assert!(visible.contains("中文ab_"));
            } else {
                assert!(visible.contains("_中文ab"));
            }
            for selected in ["中", "文", "a", "b"] {
                assert_eq!(
                    cells
                        .iter()
                        .rev()
                        .find(|cell| cell.symbol() == selected)
                        .unwrap()
                        .bg,
                    theme.tokens().focus
                );
            }
        }
    }
}

#[test]
fn explorer_quick_access_scrolls_current_location_into_view() {
    let mut model = sample_model();
    model.quick_locations = (0..12)
        .map(|index| {
            let mut location = ExplorerQuickLocationViewModel::new(
                format!("location-{index}"),
                format!("Location {index}"),
                format!("/location/{index}"),
                "folder",
            );
            location.current = index == 10;
            location
        })
        .collect();

    let layout = explorer_layout(Rect::new(0, 0, 96, 14), &model);
    assert!(layout.quick_location_visible_capacity > 0);
    assert_eq!(
        layout.quick_location_visible_start + layout.quick_location_visible_capacity,
        11
    );
    assert!(layout.quick_location_scrollbar.is_some());
    assert_eq!(
        layout
            .quick_locations
            .iter()
            .map(|location| location.index)
            .collect::<Vec<_>>(),
        (layout.quick_location_visible_start..11).collect::<Vec<_>>()
    );
    let last = layout.quick_locations.last().expect("current location row");
    assert_eq!(
        layout.hit_test(last.area.x, last.area.y),
        Some(ExplorerHitTarget::QuickLocation(10))
    );

    model.quick_locations[10].current = false;
    model.quick_locations[0].current = true;
    let first_layout = explorer_layout(Rect::new(0, 0, 96, 14), &model);
    assert_eq!(first_layout.quick_location_visible_start, 0);

    let narrow = explorer_layout(Rect::new(0, 0, 95, 14), &model);
    assert_eq!(narrow.quick_location_visible_capacity, 0);
    assert_eq!(narrow.quick_location_visible_start, 0);
    assert!(narrow.quick_locations.is_empty());

    model.quick_location_viewport_offset = Some(usize::MAX);
    let scrolled = explorer_layout(Rect::new(0, 0, 96, 14), &model);
    assert_eq!(scrolled.quick_locations.last().unwrap().index, 11);
    assert_eq!(
        scrolled.quick_locations[0].area.right(),
        scrolled.quick_location_scrollbar.unwrap().x - 1
    );
}

#[test]
fn explorer_layout_exposes_shared_mouse_hit_geometry() {
    let mut model = sample_model();
    model.toolbar = ui::ExplorerToolbarViewModel::from(&file_page(true, false));
    model.quick_locations = vec![ExplorerQuickLocationViewModel::new(
        "documents",
        "Documents",
        "/Users/strix/Documents",
        "documents",
    )];
    model.breadcrumbs = vec![ExplorerBreadcrumbViewModel::new(
        "projects",
        "projects",
        "/Users/strix/projects",
    )];
    model.operation = Some(ExplorerOperationProgressViewModel {
        phase: ExplorerProgressStage::Copying,
        label: "Copying to Documents".to_string(),
        completed_items: 1,
        total_items: Some(4),
        completed_bytes: 25,
        total_bytes: Some(100),
        cancellable: true,
        cancel_label: "Cancel".to_string(),
    });

    let layout = explorer_layout(Rect::new(0, 0, 110, 28), &model);
    let back = layout
        .toolbar_buttons
        .iter()
        .find(|button| button.action == ExplorerToolbarAction::Back)
        .expect("back button");
    assert_eq!(
        layout.hit_test(back.area.x, back.area.y),
        Some(ExplorerHitTarget::Toolbar(ExplorerToolbarAction::Back))
    );
    let location = layout.quick_locations.first().expect("quick location");
    assert_eq!(
        layout.hit_test(location.area.x, location.area.y),
        Some(ExplorerHitTarget::QuickLocation(0))
    );
    let row = layout.rows.first().expect("entry row");
    assert_eq!(
        layout.hit_test(row.area.x, row.area.y),
        Some(ExplorerHitTarget::Entry(row.index))
    );
    let modified = layout
        .columns
        .iter()
        .find(|column| column.column == ExplorerSortColumn::Modified)
        .expect("modified column");
    assert_eq!(
        layout.hit_test(modified.area.x, modified.area.y),
        Some(ExplorerHitTarget::Column(ExplorerSortColumn::Modified))
    );
    let cancel = layout.cancel_operation.expect("cancel operation");
    assert_eq!(
        layout.hit_test(cancel.x, cancel.y),
        Some(ExplorerHitTarget::CancelOperation)
    );
}

#[test]
fn explorer_breadcrumb_geometry_uses_terminal_columns_for_wide_labels() {
    let mut model = sample_model();
    model.breadcrumbs = vec![ExplorerBreadcrumbViewModel::new(
        "documents",
        "目录",
        "/Users/strix/目录",
    )];

    let layout = explorer_layout(Rect::new(0, 0, 110, 28), &model);
    let breadcrumb = layout.breadcrumbs.first().expect("wide breadcrumb");

    assert_eq!(breadcrumb.area.width, 7);
    assert_eq!(
        layout.hit_test(breadcrumb.area.right().saturating_sub(1), breadcrumb.area.y,),
        Some(ExplorerHitTarget::Breadcrumb(0)),
    );
}

#[test]
fn explorer_layout_keeps_focused_entry_visible_and_adds_scrollbar() {
    let entries = (0..20)
        .map(|index| ExplorerEntryViewModel {
            name: format!("file{index}.txt"),
            kind: "File".to_string(),
            size: Some(format!("{index} B")),
            modified: None,
            attributes: Vec::new(),
            selected: index == 15,
        })
        .collect();
    let mut model = ExplorerViewModel::new("/tmp", entries, Some(15));
    model.toolbar = ui::ExplorerToolbarViewModel::from(&file_page(false, false));
    let layout = explorer_layout(Rect::new(0, 0, 80, 12), &model);

    let scrollbar = layout.scrollbar.expect("overflowing Explorer scrollbar");
    assert_eq!(
        layout.hit_test(scrollbar.thumb.x, scrollbar.thumb.y),
        Some(ExplorerHitTarget::Scrollbar)
    );
    for x in [scrollbar.track.x - 1, scrollbar.track.right()] {
        assert_eq!(
            layout.hit_test(x, scrollbar.thumb.y),
            Some(ExplorerHitTarget::Scrollbar)
        );
    }
    for (x, y) in [
        (scrollbar.track.x - 2, scrollbar.thumb.y),
        (scrollbar.track.right() + 1, scrollbar.thumb.y),
        (scrollbar.track.x, scrollbar.track.y - 1),
        (scrollbar.track.x, scrollbar.track.bottom()),
    ] {
        assert_ne!(layout.hit_test(x, y), Some(ExplorerHitTarget::Scrollbar));
    }
    for row in &layout.rows {
        assert_eq!(
            layout.hit_test(row.area.right() - 1, row.area.y),
            Some(ExplorerHitTarget::Entry(row.index))
        );
    }
    assert!(layout.visible_start > 0);
    assert!(layout.rows.iter().any(|row| row.index == 15));
}

#[test]
fn explorer_toolbar_uses_only_the_commands_supplied_by_the_app() {
    let area = Rect::new(0, 0, 108, 20);
    let mut model = ExplorerViewModel::new("/tmp", Vec::new(), None);
    let empty = explorer_layout(area, &model);
    assert!(empty.toolbar_buttons.is_empty());
    assert!(empty.page_actions.is_empty());

    let mut page = file_page(true, true);
    page.commands
        .retain(|binding| binding.action == ExplorerToolbarAction::Paste);
    let binding = &mut page.commands[0];
    binding.label = "Insert here".into();
    binding.enabled = false;
    binding.disabled_reason = Some("Empty clipboard".into());
    model.toolbar = ui::ExplorerToolbarViewModel::from(&page);
    let layout = explorer_layout(area, &model);
    assert!(layout.toolbar_buttons.is_empty());
    assert_eq!(layout.page_actions.len(), 1);
    assert_eq!(layout.page_actions[0].action, ExplorerToolbarAction::Paste);
    assert!(!layout.page_actions[0].enabled);
    assert!(render_output(&model).contains("Insert here"));
}

#[test]
fn explorer_toolbar_keeps_every_action_at_supported_widths() {
    let model = sample_model();
    for width in [46, 50, 52, 72, 95, 96, 110] {
        let layout = explorer_layout(Rect::new(0, 0, width, 20), &model);
        let toolbar_y = layout.path_bar.bottom();
        assert!(layout.search.y >= toolbar_y);
        assert!(layout.search.width >= 20);
        assert_eq!(
            layout.hit_test(layout.search.x, layout.search.y),
            Some(ExplorerHitTarget::Search)
        );
        assert!(layout.table.y >= layout.search.bottom());
        assert_eq!(
            layout.hit_test(layout.address_button.x, layout.address_button.y),
            Some(ExplorerHitTarget::Address)
        );
        assert_eq!(
            layout
                .toolbar_buttons
                .iter()
                .map(|button| button.action)
                .collect::<Vec<_>>(),
            vec![
                ExplorerToolbarAction::Back,
                ExplorerToolbarAction::Up,
                ExplorerToolbarAction::Forward,
                ExplorerToolbarAction::Refresh,
                ExplorerToolbarAction::Subfolders,
            ],
            "toolbar actions at width {width}"
        );
        assert!(layout.toolbar_buttons.iter().all(|button| {
            if matches!(
                button.action,
                ExplorerToolbarAction::Refresh | ExplorerToolbarAction::Subfolders
            ) {
                button.area.y == toolbar_y
                    && button.area.intersection(layout.search).is_empty()
                    && layout.hit_test(button.area.x, button.area.y)
                        == Some(ExplorerHitTarget::Toolbar(button.action))
            } else {
                button.area.y == layout.path_bar.y && button.area.right() < layout.address_input.x
            }
        }));
    }
}

#[test]
fn explorer_explicit_wheel_viewport_does_not_snap_to_focus() {
    let entries = (0..20)
        .map(|index| ExplorerEntryViewModel {
            name: format!("file{index}.txt"),
            kind: "File".to_string(),
            size: None,
            modified: None,
            attributes: Vec::new(),
            selected: index == 0,
        })
        .collect();
    let mut model = ExplorerViewModel::new("/tmp", entries, Some(0));
    model.toolbar = ui::ExplorerToolbarViewModel::from(&file_page(false, false));
    model.viewport_offset = 8;
    model.viewport_follows_focus = false;

    let layout = explorer_layout(Rect::new(0, 0, 80, 12), &model);
    assert_eq!(layout.visible_start, 8);
    assert!(!layout.rows.iter().any(|row| row.index == 0));

    model.save_picker = Some(ui::ExplorerSavePickerViewModel {
        input: ui::components::TextInput::new("save.filename"),
    });
    model.set_entry_window(8, model.entry_count(), std::iter::empty());
    assert!(model.selected_entry().is_none());
    let picker = explorer_layout(Rect::new(0, 0, 108, 20), &model);
    let primary = picker
        .action_bar
        .actions
        .iter()
        .find(|action| action.emphasis == ui::components::ButtonEmphasis::Primary)
        .unwrap();
    assert_eq!(primary.id.as_str(), "toolbar.Open");
}

#[test]
fn explorer_context_menu_is_modal_and_hit_testable() {
    let mut model = sample_model();
    model.overlay = Some(ExplorerOverlayViewModel::ContextMenu(
        ExplorerContextMenuViewModel {
            x: 20,
            y: 8,
            centered: false,
            title: "File".to_string(),
            items: vec![ExplorerContextMenuItemViewModel {
                id: "open".to_string(),
                label: "Open".to_string(),
                shortcut: None,
                enabled: true,
                dangerous: false,
            }],
            selected_index: Some(0),
        },
    ));
    let layout = explorer_layout(Rect::new(0, 0, 110, 28), &model);
    let overlay = layout.overlay.as_ref().expect("context overlay");
    let item = overlay.controls.first().expect("context item");

    assert_eq!(
        layout.hit_test(item.area.x, item.area.y),
        Some(ExplorerHitTarget::Overlay(
            ExplorerOverlayControl::ContextItem(0)
        ))
    );
    assert_eq!(layout.hit_test(0, 0), None);

    let output = render_output(&model);
    assert!(output.contains("File"));
    assert!(output.contains("Open"));
    assert!(!output.contains("Enter Open"));
}

#[test]
fn explorer_context_menu_and_its_selection_stand_out_from_the_file_list() {
    let mut model = sample_model();
    let area = Rect::new(0, 0, 110, 28);
    let table = explorer_layout(area, &model).table_body;
    model.overlay = Some(ExplorerOverlayViewModel::ContextMenu(
        ExplorerContextMenuViewModel {
            x: table.x + 4,
            y: table.y + 3,
            centered: false,
            title: "文件管理器".into(),
            items: [
                ("new-folder", "新建文件夹", true),
                ("refresh", "刷新", true),
                ("paste", "粘贴", false),
            ]
            .into_iter()
            .map(|(id, label, enabled)| ExplorerContextMenuItemViewModel {
                id: id.into(),
                label: label.into(),
                shortcut: None,
                enabled,
                dangerous: false,
            })
            .collect(),
            selected_index: Some(0),
        },
    ));
    let overlay = explorer_layout(area, &model).overlay.unwrap();
    let panel = overlay.area;
    let header = ui::components::DialogLayout::new(panel, 0, None).header;
    let theme = TundraTheme::default();
    let motion = ui::MotionFrame::default();
    let opening = ui::schedule_motion(
        Default::default(),
        ui::MotionIdentity {
            overlay: Some(ui::MotionOverlayIdentity {
                kind: ui::MotionOverlayKind::Popover,
                id: "explorer-context-menu",
            }),
            ..Default::default()
        },
        motion.now,
        motion,
    )
    .transitions;

    for capabilities in [
        ui::RenderCapabilities::default(),
        ui::RenderCapabilities::ansi(),
    ] {
        for transitions in [opening, Default::default()] {
            let context = RenderContext::from_theme_with_transitions(
                &theme,
                motion,
                transitions,
                capabilities,
            );
            let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
            terminal
                .draw(|frame| {
                    ui::render_explorer_content(frame, area, &model, &context);
                    ui::render_explorer_overlay(frame, area, &model, &context, &theme);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let menu_bg = buffer[(panel.x, panel.y)].bg;
            let classic = capabilities == ui::RenderCapabilities::ansi();
            if classic {
                let edge = &buffer[(panel.x, header.y)];
                assert_eq!(menu_bg, ratatui::style::Color::Black);
                assert_eq!(edge.fg, ratatui::style::Color::White);
                assert!(!edge.symbol().trim().is_empty());
            } else {
                assert_ne!(menu_bg, buffer[(panel.x - 1, panel.y)].bg);
            }
            assert_eq!(buffer[(header.x, header.y)].bg, menu_bg);
            assert_eq!(buffer[(panel.right() - 1, panel.bottom() - 1)].bg, menu_bg);
            for control in &overlay.controls[1..] {
                assert_eq!(buffer[(control.area.x + 2, control.area.y)].bg, menu_bg);
            }
            let selected = overlay.controls[0].area;
            let label = &buffer[(selected.x + 2, selected.y)];
            if classic {
                assert_eq!(label.bg, menu_bg);
                assert_eq!(label.fg, context.theme.focus);
                assert!(
                    label
                        .modifier
                        .contains(ratatui::style::Modifier::UNDERLINED)
                );
            } else {
                assert_ne!(label.bg, menu_bg);
            }
            let refresh = overlay.controls[1].area;
            let paste = overlay.controls[2].area;
            let refresh_cell = (refresh.x + 2, refresh.y);
            let paste_cell = (paste.x + 2, paste.y);
            let idle = buffer[refresh_cell].style();
            let disabled = buffer[paste_cell].style();
            let mut context = context;
            let mut buttons = ui::components::ButtonFrame::new(None, None, &theme);
            for point in [refresh_cell, paste_cell] {
                buttons.set_surface_hover_position(Some(point));
                context.buttons = Some(buttons.clone());
                terminal
                    .draw(|frame| {
                        ui::render_explorer_overlay(frame, area, &model, &context, &theme);
                    })
                    .unwrap();
                let buffer = terminal.backend().buffer();
                assert_eq!(buffer[refresh_cell].style() != idle, point == refresh_cell);
                assert_eq!(buffer[paste_cell].style(), disabled);
            }
        }
    }
}

#[test]
fn explorer_wide_context_labels_and_shortcuts_use_cell_width_hit_geometry() {
    let mut model = sample_model();
    model.overlay = Some(ExplorerOverlayViewModel::ContextMenu(
        ExplorerContextMenuViewModel {
            x: 1,
            y: 1,
            centered: false,
            title: "Wide".to_string(),
            items: vec![ExplorerContextMenuItemViewModel {
                id: "wide".to_string(),
                label: "打开🙂".to_string(),
                shortcut: Some("确认界面".to_string()),
                enabled: true,
                dangerous: false,
            }],
            selected_index: Some(0),
        },
    ));
    let layout = explorer_layout(Rect::new(0, 0, 80, 24), &model);
    let overlay = layout.overlay.as_ref().expect("wide context overlay");
    assert!(overlay.area.width >= 20);
    let row = overlay.controls[0].area;
    assert_eq!(
        layout.hit_test(row.x.saturating_add(row.width - 1), row.y),
        Some(ExplorerHitTarget::Overlay(
            ExplorerOverlayControl::ContextItem(0)
        ))
    );
}

#[test]
fn short_context_menu_keeps_last_keyboard_action_visible_and_clickable() {
    let mut model = sample_model();
    model.overlay = Some(ExplorerOverlayViewModel::ContextMenu(
        ExplorerContextMenuViewModel {
            x: 20,
            y: 8,
            centered: true,
            title: "Selection".into(),
            items: (0..12)
                .map(|index| ExplorerContextMenuItemViewModel {
                    id: format!("item-{index}"),
                    label: format!("Action {index}"),
                    shortcut: None,
                    enabled: true,
                    dangerous: false,
                })
                .collect(),
            selected_index: Some(11),
        },
    ));
    let layout = explorer_layout(Rect::new(0, 0, 80, 8), &model);
    let overlay = layout.overlay.as_ref().unwrap();
    let last = overlay.controls.last().unwrap();
    assert_eq!(last.control, ExplorerOverlayControl::ContextItem(11));
    assert_eq!(
        layout.hit_test(last.area.x, last.area.y),
        Some(ExplorerHitTarget::Overlay(
            ExplorerOverlayControl::ContextItem(11)
        ))
    );
    assert!(last.area.bottom() <= overlay.content.bottom());
}

#[test]
fn explorer_name_dialog_renders_clickable_input_and_actions() {
    let mut model = sample_model();
    model.overlay = Some(ExplorerOverlayViewModel::Name(
        ExplorerNameDialogViewModel {
            kind: ExplorerNameDialogKind::Rename,
            title: "Rename".to_string(),
            prompt: "Enter a new name".to_string(),
            value: "README-new.md".to_string(),
            cursor: 10,
            selection_anchor: Some(0),
            error: None,
            confirm_label: "Save".to_string(),
            cancel_label: "Cancel".to_string(),
        },
    ));
    let layout = explorer_layout(Rect::new(0, 0, 110, 28), &model);
    let controls = &layout.overlay.as_ref().expect("rename dialog").controls;

    assert!(
        controls
            .iter()
            .any(|control| control.control == ExplorerOverlayControl::NameInput)
    );
    assert!(
        controls
            .iter()
            .any(|control| control.control == ExplorerOverlayControl::Confirm)
    );
    assert!(
        controls
            .iter()
            .any(|control| control.control == ExplorerOverlayControl::Cancel)
    );

    let terminal = render_terminal(&model);
    let output = terminal_output(&terminal);
    assert!(output.contains("Rename"));
    assert!(output.contains("Enter a new name"));
    assert!(output.contains("README-new_.md"));
    assert!(output.contains("Save"));
    let input = overlay_control_area(&model, &ExplorerOverlayControl::NameInput);
    let buffer = terminal.backend().buffer();
    let start = input.x;
    let theme = TundraTheme::default_dark();
    assert_eq!(buffer[(start + 10, input.y)].symbol(), "_");
    assert_ne!(buffer[(start + 10, input.y)].bg, theme.tokens().focus);
    for (index, character) in "README-new.md".chars().enumerate() {
        let column = start + index as u16 + u16::from(index >= 10);
        let cell = &buffer[(column, input.y)];
        assert_eq!(cell.symbol(), character.to_string());
        if index < 10 {
            assert_eq!(cell.bg, theme.tokens().focus);
            assert_eq!(
                cell.fg,
                theme
                    .tokens()
                    .filled_style(theme.tokens().focus)
                    .fg
                    .unwrap()
            );
        } else {
            assert_ne!(cell.bg, theme.tokens().focus);
        }
    }
}

#[test]
fn explorer_progress_prefers_byte_percent_and_is_bounded() {
    let progress = ExplorerOperationProgressViewModel {
        phase: ExplorerProgressStage::Moving,
        label: "Moving".to_string(),
        completed_items: 10,
        total_items: Some(20),
        completed_bytes: 125,
        total_bytes: Some(100),
        cancellable: true,
        cancel_label: "Cancel".to_string(),
    };

    assert_eq!(progress.percent(), Some(100));
}

fn file_page(back: bool, forward: bool) -> tundra_sdk::files::Page {
    use tundra_sdk::files::{Action::*, Binding, Page};
    let chinese = i18n::current_snapshot().code() == "zh-CN";
    let commands = [
        (SelectionMode, "Select", "多选", true),
        (Open, "Open", "打开", true),
        (Menu, "More", "更多", true),
        (Back, "Back", "返回", back),
        (Forward, "Forward", "前进", forward),
        (Up, "Up", "上级", true),
        (Refresh, "Refresh", "刷新", true),
        (Subfolders, "Include subfolders", "包含子文件夹", true),
        (New, "New", "新建", true),
        (Cut, "Cut", "剪切", true),
        (Copy, "Copy", "复制", true),
        (Paste, "Paste", "粘贴", true),
        (Rename, "Rename", "重命名", true),
        (Undo, "Undo", "撤销", true),
        (Delete, "Delete", "删除", true),
        (Sort, "Sort", "排序", true),
        (Options, "Options", "选项", true),
    ]
    .into_iter()
    .map(|(action, en, zh, enabled)| Binding {
        action,
        enabled,
        active: false,
        disabled_reason: None,
        label: if chinese { zh } else { en }.into(),
    })
    .collect();
    Page {
        id: "explorer",
        commands,
        records: Default::default(),
        menu: None,
        options: None,
        form: None,
        input_prompt: "".into(),
        trash_available: true,
    }
}

fn sample_model() -> ExplorerViewModel {
    let mut model = ExplorerViewModel::new(
        "/Users/strix/projects",
        vec![
            ExplorerEntryViewModel {
                name: "src".to_string(),
                kind: "Directory".to_string(),
                size: None,
                modified: None,
                attributes: Vec::new(),
                selected: false,
            },
            ExplorerEntryViewModel {
                name: "README.md".to_string(),
                kind: "File".to_string(),
                size: Some("1.2 KB".to_string()),
                modified: Some("2026-07-02 10:15".to_string()),
                attributes: vec!["readonly".to_string()],
                selected: true,
            },
        ],
        Some(1),
    );
    model.toolbar = ui::ExplorerToolbarViewModel::from(&file_page(false, false));
    model
}

fn chrome() -> ShellChromeViewModel {
    ShellChromeViewModel {
        build_mode: "debug".to_string(),
        display_mode: HomeDisplayMode::User,
        terminal_size: (110, 32),
        back_button_hovered: false,
        help_available: false,
        title_focused: false,
        help_button_hovered: false,
        help_button_focused: false,
        status: StatusViewModel {
            status: "Ready".to_string(),
            toast: None,
            error: None,
            alert_tone: ui::NotificationTone::Info,
            time_button_label: None,
            time_button_selected: false,
        },
    }
}

fn render_output(model: &ExplorerViewModel) -> String {
    terminal_output(&render_terminal(model))
}

fn render_terminal(model: &ExplorerViewModel) -> Terminal<TestBackend> {
    let chrome = chrome();
    let mut terminal = Terminal::new(TestBackend::new(110, 32)).expect("test terminal");
    terminal
        .draw(|frame| {
            render_explorer(
                frame,
                frame.area(),
                &chrome,
                model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render explorer");
    terminal
}

fn overlay_control_area(model: &ExplorerViewModel, target: &ExplorerOverlayControl) -> Rect {
    let ShellLayout::Full { main, .. } = compute_shell_layout(Rect::new(0, 0, 110, 32)) else {
        panic!("test terminal must use the full shell layout");
    };
    explorer_layout(main, model)
        .overlay
        .expect("overlay layout")
        .controls
        .iter()
        .find(|control| &control.control == target)
        .expect("overlay control")
        .area
}

#[test]
fn page_actions_keep_primary_and_disabled_targets_visible() {
    let model = sample_model();
    for width in [50, 72, 110] {
        let layout = explorer_layout(Rect::new(0, 0, width, 20), &model);
        let open = layout
            .page_actions
            .iter()
            .find(|b| b.action == ExplorerToolbarAction::Open)
            .unwrap();
        let first = layout
            .page_actions
            .iter()
            .min_by_key(|button| (button.area.y, button.area.x))
            .unwrap();
        assert_eq!(first.action, ExplorerToolbarAction::Open);
        assert_eq!(
            layout.hit_test(open.area.x, open.area.y),
            Some(ExplorerHitTarget::PageAction(ExplorerToolbarAction::Open))
        );
        assert!(
            layout
                .action_bar
                .actions
                .iter()
                .any(|b| b.emphasis == ui::components::ButtonEmphasis::Primary)
        );
    }
    let mut empty = model;
    empty.entries.clear();
    empty.selected_index = None;
    empty
        .toolbar
        .buttons
        .iter_mut()
        .find(|b| b.action == ExplorerToolbarAction::Paste)
        .unwrap()
        .enabled = false;
    let layout = explorer_layout(Rect::new(0, 0, 50, 20), &empty);
    assert!(
        layout
            .page_actions
            .iter()
            .any(|b| b.action == ExplorerToolbarAction::New)
    );
    assert!(
        layout
            .page_actions
            .iter()
            .any(|b| b.action == ExplorerToolbarAction::Paste && !b.enabled)
    );
}

#[test]
fn file_actions_keep_the_same_positions_in_empty_and_nonempty_directories() {
    let model = sample_model();
    let mut empty = model.clone();
    empty.entries.clear();
    empty.selected_index = None;
    for (width, height) in [(108, 14), (140, 34)] {
        let bounds = Rect::new(0, 0, width, height);
        let populated = explorer_layout(bounds, &model);
        let blank = explorer_layout(bounds, &empty);
        for action in [
            ExplorerToolbarAction::Copy,
            ExplorerToolbarAction::Cut,
            ExplorerToolbarAction::Paste,
            ExplorerToolbarAction::Rename,
        ] {
            let button = populated
                .page_actions
                .iter()
                .find(|button| button.action == action)
                .unwrap();
            assert!(!button.area.is_empty());
            assert_eq!(
                blank
                    .page_actions
                    .iter()
                    .find(|button| button.action == action)
                    .unwrap()
                    .area,
                button.area
            );
            assert_eq!(
                populated.hit_test(button.area.x, button.area.y),
                Some(ExplorerHitTarget::PageAction(action))
            );
        }
        assert!(populated.visible_capacity > 0);
    }
}

#[test]
fn minimum_explorer_frame_keeps_both_languages_on_one_action_row() {
    use ui::ExplorerToolbarAction as Action;
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let area = Rect::new(1, 2, 106, 16);
    let bounds = Rect::new(0, 0, 108, 20);
    for language in ["en-US", "zh-CN"] {
        let language = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(std::sync::Arc::new(language));
        let mut model = sample_model();
        model.browse_title_id = None;
        model.focus = ui::ExplorerFocus::Toolbar(Action::Copy);
        let page = file_page(true, true);
        model.toolbar = ui::ExplorerToolbarViewModel::from(&page);
        let layout = explorer_layout(area, &model);
        assert_eq!(layout.footer.height, 1);
        assert!(layout.action_bar.status.is_empty());
        let actions = [
            Action::Open,
            Action::New,
            Action::Copy,
            Action::Cut,
            Action::Paste,
            Action::Rename,
            Action::Undo,
            Action::SelectionMode,
            Action::Delete,
            Action::Menu,
        ];
        let tab_order: Vec<_> = layout
            .focus_targets(&model)
            .into_iter()
            .filter_map(|(focus, _)| match focus {
                ui::ExplorerFocus::Toolbar(action) if actions.contains(&action) => Some(action),
                _ => None,
            })
            .collect();
        assert_eq!(tab_order, actions);
        for caps in [
            ui::RenderCapabilities::default(),
            ui::RenderCapabilities::ansi(),
        ] {
            let context = RenderContext::from_theme(
                &TundraTheme::default(),
                ui::MotionFrame::default(),
                caps,
            );
            let mut terminal =
                Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
            let capture = ui::automation::FrameCapture::begin(bounds, "Explorer");
            terminal
                .draw(|frame| ui::render_explorer_content(frame, area, &model, &context))
                .unwrap();
            let snapshot = capture.finish(terminal.backend().buffer());
            assert_eq!(
                snapshot
                    .lines
                    .iter()
                    .map(|line| line.matches("README.md").count())
                    .sum::<usize>(),
                1
            );
            let mut next_x = area.x;
            for action in actions {
                let id = format!("screen/explorer.toolbar.{action:?}");
                let node = snapshot.nodes.iter().find(|node| node.id == id).unwrap();
                let button = layout
                    .page_actions
                    .iter()
                    .find(|button| button.action == action)
                    .unwrap();
                assert_eq!(button.area.y, area.bottom() - 1, "{}", node.text);
                assert_eq!(node.rect.y, button.area.y);
                assert_eq!(node.rect.x, button.area.x);
                assert!(node.rect.x >= next_x);
                next_x = node.rect.x + node.rect.width;
                let command = page
                    .commands
                    .iter()
                    .find(|command| command.action == action)
                    .unwrap();
                assert!(node.text.contains(&command.label.render_current()));
                assert_eq!(node.focused, action == Action::Copy);
                if action == Action::Delete {
                    assert!(node.text.contains(r"\_/"));
                }
            }
            for (action, symbol) in [
                (Action::Back, "<"),
                (Action::Up, "^"),
                (Action::Forward, ">"),
            ] {
                let id = format!("screen/explorer.toolbar.{action:?}");
                let node = snapshot.nodes.iter().find(|node| node.id == id).unwrap();
                assert_eq!(node.rect.y, layout.path_bar.y);
                assert_eq!(node.text.trim(), symbol);
            }
        }
    }
}
