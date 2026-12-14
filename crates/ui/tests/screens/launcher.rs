use crate::composition as ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ui::{
    HomeDisplayMode, LauncherConfirmationKind, LauncherConfirmationViewModel, LauncherDropSide,
    LauncherDropTarget, LauncherHitTarget, LauncherItemStatus, LauncherItemViewModel,
    LauncherToolbarAction, LauncherViewMode, LauncherViewModel, NotificationTone,
    ShellChromeViewModel, ShellLayout, StatusViewModel, TundraTheme, compute_shell_layout,
    launcher_layout, render_launcher,
};
use unicode_width::UnicodeWidthStr;

#[test]
fn built_in_launcher_tiles_render_theme_art_and_supply_terminal_images() {
    let items = app::BUILT_IN_APPLICATIONS
        .iter()
        .copied()
        .map(LauncherItemViewModel::built_in)
        .collect();
    let model = LauncherViewModel::new(items, Some(0), LauncherViewMode::LargeIcons, false);
    let area = Rect::new(0, 0, 140, 40);
    let layout = launcher_layout(area, &model);
    assert_eq!(layout.items.len(), model.items.len());
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    let context = ui::RenderContext::default();
    terminal
        .draw(|frame| ui::render_launcher_content(frame, area, &model, &context, None))
        .unwrap();

    let graphics = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Iterm2,
        8,
        16,
        false,
        false,
    );
    let picker = graphics.picker().unwrap();
    let buffer = terminal.backend().buffer();
    for tile in &layout.items {
        let item = &model.items[tile.index];
        let icon = model.item_icon(item).unwrap();
        assert_ne!(Some(icon), model.default_app_icon(), "{}", item.id);
        for (y, line) in (tile.icon_area.y..tile.icon_area.bottom()).zip(icon.lines()) {
            let painted: String = (tile.icon_area.x..tile.icon_area.right())
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            assert_eq!(painted.trim(), line.trim(), "{}", item.id);
        }
        let bytes = model
            .item_graphic_bytes(item)
            .unwrap_or_else(|| panic!("missing image for {}", item.id));
        picker
            .prepare_bytes(bytes, tile.icon_area)
            .unwrap_or_else(|error| panic!("invalid image for {}: {error}", item.id));
    }
}

#[test]
fn launcher_marks_only_draggable_tiles_without_using_icon_cells() {
    struct Image;

    impl ui::LauncherIconRenderer for Image {
        fn render_icon(&self, _: &str, frame: &mut ratatui::Frame<'_>, area: Rect) -> bool {
            frame.buffer_mut()[(area.x + area.width / 2, area.y)].set_symbol("@");
            true
        }
    }

    let mut draggable = item(0, LauncherItemStatus::Ready);
    draggable.name = "设置".into();
    let mut fixed = item(1, LauncherItemStatus::Ready);
    fixed.capabilities.reorderable = false;
    let mut model = LauncherViewModel::new(
        vec![draggable, fixed],
        None,
        LauncherViewMode::LargeIcons,
        true,
    );
    let context = ui::RenderContext::default();
    for width in [108, 22, 3] {
        let main = Rect::new(0, 0, width, 30);
        let mut terminal = Terminal::new(TestBackend::new(main.width, main.height)).unwrap();
        for organizing in [false, true] {
            model.set_organizing(organizing, true);
            model.drop_target = (organizing && width > 3).then_some(LauncherDropTarget {
                item_index: 0,
                side: LauncherDropSide::Before,
            });
            let layout = launcher_layout(main, &model);
            assert!(!layout.items.is_empty());
            if width > 3 {
                assert_eq!(layout.items.len(), 2);
            }
            for icons in [None, Some(&Image as &dyn ui::LauncherIconRenderer)] {
                terminal
                    .draw(|frame| ui::render_launcher_content(frame, main, &model, &context, icons))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                if let Some(indicator) = layout.drop_indicator {
                    assert_eq!(buffer[(indicator.x, indicator.bottom() - 1)].symbol(), "┃");
                }
                for tile in &layout.items {
                    let y = tile.icon_area.bottom();
                    let marker =
                        (tile.area.x..tile.area.right()).find(|&x| buffer[(x, y)].symbol() == "#");
                    assert_eq!(marker.is_some(), organizing && tile.index == 0);
                    if let Some(x) = marker {
                        assert_eq!(
                            layout.hit_test(x, y),
                            Some(LauncherHitTarget::Item(tile.index))
                        );
                    }
                    if icons.is_some() && !tile.icon_area.is_empty() {
                        assert_eq!(
                            buffer[(
                                tile.icon_area.x + tile.icon_area.width / 2,
                                tile.icon_area.y
                            )]
                                .symbol(),
                            "@"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn launcher_context_menu_fits_complete_button_labels_in_both_languages() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["en-US", "zh-CN"] {
        let load = i18n::LanguageSnapshot::load(&assets, language, 1).unwrap();
        let _language = i18n::enter_snapshot(std::sync::Arc::new(load.snapshot));
        for (main, wait_for_enter) in [Rect::new(2, 3, 108, 14), Rect::new(2, 3, 42, 9)]
            .into_iter()
            .flat_map(|main| [None, Some(false), Some(true)].map(|wait| (main, wait)))
        {
            let menu = ui::LauncherContextMenu {
                editable: true,
                image_icons: true,
                new_session: wait_for_enter.is_some(),
                move_item: Some(true),
                add_to_home: Some(true),
                toolbar: vec![ui::LauncherToolbarButtonViewModel::new(
                    LauncherToolbarAction::Open,
                    true,
                )],
                anchor: (main.right(), main.bottom()),
                selected: 0,
                command_enabled: true,
                wait_for_enter,
            };
            let mut model =
                LauncherViewModel::new(vec![], None, LauncherViewMode::LargeIcons, true);
            model.context_menu = Some(menu.clone());
            let (area, rows) = ui::launcher_context_menu_layout(main, &menu);
            let mut terminal =
                Terminal::new(TestBackend::new(main.right(), main.bottom())).unwrap();
            let context = ui::RenderContext::from_theme(
                &TundraTheme::default_dark(),
                Default::default(),
                Default::default(),
            );
            terminal
                .draw(|frame| ui::render_launcher_overlay(frame, main, &model, &context))
                .unwrap();
            assert_eq!(area.intersection(main), area);
            assert_eq!(rows.len(), 8 + 2 * usize::from(wait_for_enter.is_some()));
            for (action, row) in menu.actions().zip(rows) {
                if row.is_empty() {
                    continue;
                }
                assert_eq!(row.intersection(area), row);
                let label = if action == ui::LauncherEntryAction::WaitForEnter {
                    format!(
                        "{} [{}]",
                        action.label(),
                        i18n::tr!(if wait_for_enter == Some(true) {
                            "settings-on"
                        } else {
                            "settings-off"
                        })
                    )
                } else {
                    action.label()
                };
                let mut rendered = String::new();
                let mut x = row.x;
                while x < row.right() {
                    let symbol = terminal.backend().buffer()[(x, row.y)].symbol();
                    rendered.push_str(symbol);
                    x += symbol.width().max(1) as u16;
                }
                assert!(rendered.contains(&label), "{language}: {rendered}");
            }
        }
    }
}

#[test]
fn launcher_icon_canvas_shows_all_five_cells_without_a_border() {
    for main in [Rect::new(2, 3, 108, 14), Rect::new(2, 3, 42, 9)] {
        let menu = ui::LauncherContextMenu {
            editable: true,
            image_icons: false,
            new_session: false,
            move_item: None,
            add_to_home: None,
            toolbar: vec![],
            anchor: (main.right(), main.bottom()),
            selected: 0,
            command_enabled: true,
            wait_for_enter: None,
        };
        let (area, rows) = ui::launcher_context_menu_layout(main, &menu);
        assert_eq!(area.intersection(main), area);
        assert!(rows.iter().all(|row| row.intersection(area) == *row));
        let mut inputs = vec![
            ui::components::TextInput::new("first"),
            ui::components::TextInput::new("second"),
        ];
        inputs[1].set_value("中文x");
        let editor = ui::LauncherEntryEditor {
            id: "test".into(),
            action: ui::LauncherEntryAction::Icon,
            inputs,
            selected: 1,
            error: None,
        };
        let layout = ui::launcher_entry_editor_layout(main, &editor);
        assert_eq!(layout.area.intersection(main), layout.area);
        assert_eq!(layout.canvas.unwrap().width, 5);
        assert_eq!(layout.canvas.unwrap().height, 2);
        assert!(layout.inputs.iter().all(|row| row.width == 5
            && row.height == 1
            && row.intersection(layout.canvas.unwrap()) == *row));
        let mut model = LauncherViewModel::new(
            vec![item(0, LauncherItemStatus::Ready)],
            Some(0),
            LauncherViewMode::LargeIcons,
            true,
        );
        model.entry_editor = Some(editor);
        let mut terminal =
            Terminal::new(TestBackend::new(main.right() + 1, main.bottom() + 1)).unwrap();
        let context = ui::RenderContext::from_theme(
            &TundraTheme::default_dark(),
            Default::default(),
            Default::default(),
        );
        terminal
            .draw(|frame| ui::render_launcher_overlay(frame, main, &model, &context))
            .unwrap();
        let row = layout.inputs[1];
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(row.x, row.y)].symbol(), "中");
        assert_eq!(buffer[(row.x + 2, row.y)].symbol(), "文");
        assert_eq!(buffer[(row.x + 4, row.y)].symbol(), "x");
        assert_eq!(buffer[(row.x - 1, row.y)].symbol(), " ");
        assert_eq!(buffer[(row.right(), row.y)].symbol(), " ");
        assert_ne!(buffer[(row.x, row.y)].bg, buffer[(row.x - 1, row.y)].bg);
    }
}

#[test]
fn home_and_launcher_show_the_same_borderless_text_drawing() {
    let drawing = "中文x\n  *";
    let mut entry = ui::ShellEntry::new("Tool", "").with_icon_key("launcher.item-0");
    entry.custom_icon = Some(drawing.into());
    let home = ui::HomeViewModel::user("User", "Now", vec![entry]);
    let mut tool = item(0, LauncherItemStatus::Ready);
    tool.custom_icon = Some(drawing.into());
    let model = LauncherViewModel::new(vec![tool], None, LauncherViewMode::LargeIcons, true);
    let context = ui::RenderContext::default();
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let main = Rect::new(0, 0, width, height);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        for on_home in [false, true] {
            let area = if on_home {
                ui::home_entry_icon_area(ui::home_layout(main, &home).items[0].area)
            } else {
                launcher_layout(main, &model).items[0].icon_area
            };
            terminal
                .draw(|frame| {
                    if on_home {
                        ui::render_home_content(frame, main, &home, &context, None);
                    } else {
                        ui::render_launcher_content(frame, main, &model, &context, None);
                    }
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let x = area.x + (area.width - 5) / 2;
            let y = area.y + (area.height - 2) / 2;
            assert_eq!(buffer[(x, y)].symbol(), "中");
            assert_eq!(buffer[(x + 4, y)].symbol(), "x");
            assert_eq!(buffer[(x + 2, y + 1)].symbol(), "*");
            assert_eq!(buffer[(x - 1, y)].symbol(), " ");
            assert_eq!(buffer[(x, y - 1)].symbol(), " ");
        }
    }
}

#[test]
fn launcher_touch_controls_wrap_in_narrow_layout_and_explain_actions() {
    let model = LauncherViewModel::new(
        (0..30)
            .map(|index| item(index, LauncherItemStatus::Ready))
            .collect(),
        Some(0),
        LauncherViewMode::Details,
        true,
    );
    let main = Rect::new(0, 0, 32, 24);
    let layout = launcher_layout(main, &model);
    assert_eq!(layout.toolbar_buttons.len(), model.toolbar.len());
    assert!(
        model
            .toolbar
            .iter()
            .any(|button| button.action == LauncherToolbarAction::Open)
    );
    assert!(
        model
            .toolbar
            .iter()
            .all(|button| button.action.shortcut() != "Esc")
    );
    assert!(
        layout
            .action_bar
            .actions
            .iter()
            .map(|action| action.area.y)
            .max()
            .unwrap()
            - layout
                .action_bar
                .actions
                .iter()
                .map(|action| action.area.y)
                .min()
                .unwrap()
            > 0,
        "bottom actions wrap; refresh stays above the list"
    );
    assert!(
        model
            .toolbar
            .iter()
            .all(|button| !button.description.is_empty())
    );
    for button in &layout.toolbar_buttons {
        if button.action == LauncherToolbarAction::Refresh {
            assert!(button.area.bottom() <= layout.content.y);
        } else {
            assert!(button.area.y >= layout.content.bottom());
        }
        assert!(button.area.right() <= main.right() && button.area.bottom() <= main.bottom());
        assert_eq!(
            layout.hit_test(button.area.x, button.area.y),
            Some(LauncherHitTarget::Toolbar(button.action))
        );
    }
}

fn item(index: usize, status: LauncherItemStatus) -> LauncherItemViewModel {
    LauncherItemViewModel::new(
        format!("item-{index}"),
        format!("Application {index}"),
        format!("C:/apps/app-{index}.exe"),
        "Native binary",
        status,
    )
}

fn chrome(size: (u16, u16)) -> ShellChromeViewModel {
    ShellChromeViewModel {
        build_mode: "test".into(),
        display_mode: HomeDisplayMode::User,
        terminal_size: size,
        back_button_hovered: false,
        help_available: false,
        title_focused: false,
        help_button_hovered: false,
        help_button_focused: false,
        status: StatusViewModel {
            status: "Ready".into(),
            toast: None,
            error: None,
            alert_tone: NotificationTone::Info,
            time_button_label: None,
            time_button_selected: false,
        },
    }
}

fn render_terminal(model: &LauncherViewModel, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| {
            render_launcher(
                frame,
                frame.area(),
                &chrome((width, height)),
                model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render launcher");
    terminal
}

fn render(model: &LauncherViewModel, width: u16, height: u16) -> String {
    let terminal = render_terminal(model, width, height);
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn focused_command_line_card_underlines_only_the_application_name() {
    use ratatui::style::{Color, Modifier};

    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let load = i18n::LanguageSnapshot::load(&assets, "zh-CN", 1).unwrap();
    let _language = i18n::enter_snapshot(std::sync::Arc::new(load.snapshot));
    let entry = LauncherItemViewModel::command_line();
    let name = entry.name.clone();
    let mut model =
        LauncherViewModel::new(vec![entry], Some(0), LauncherViewMode::LargeIcons, true);
    let main = Rect::new(0, 0, 108, 18);
    let tile = launcher_layout(main, &model).items[0];
    let theme = TundraTheme::default_dark().with_accent_color(Color::Green);
    let mut terminal = Terminal::new(TestBackend::new(main.width, main.height)).unwrap();

    for search_focused in [false, true] {
        model.search.set_focused(search_focused);
        let context = ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
        terminal
            .draw(|frame| ui::render_launcher_content(frame, main, &model, &context, None))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let underlined: String = tile
            .area
            .positions()
            .filter_map(|pos| {
                let cell = &buffer[pos];
                cell.modifier
                    .contains(Modifier::UNDERLINED)
                    .then_some(cell.symbol())
            })
            .collect();
        assert_eq!(underlined, if search_focused { "" } else { &name });
    }
}

#[test]
fn unavailable_launcher_cards_stay_gray_when_selected() {
    use ratatui::style::Color;
    for status in [
        LauncherItemStatus::Checking,
        LauncherItemStatus::NeedsApproval,
        LauncherItemStatus::Changed,
        LauncherItemStatus::Missing,
        LauncherItemStatus::Unsupported,
    ] {
        let model = LauncherViewModel::new(
            vec![item(0, status)],
            Some(0),
            LauncherViewMode::LargeIcons,
            true,
        );
        let terminal = render_terminal(&model, 120, 32);
        let main = match compute_shell_layout(Rect::new(0, 0, 120, 32)) {
            ShellLayout::Full { main, .. } | ShellLayout::Compact(main) => main,
        };
        let area = launcher_layout(main, &model).items[0].area;
        let mut painted = 0;
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &terminal.backend().buffer()[(x, y)];
                if cell.symbol().trim().is_empty() {
                    continue;
                }
                painted += 1;
                assert_eq!(cell.fg, Color::DarkGray, "{status:?}: {cell:?}");
                assert!(cell.modifier.is_empty());
            }
        }
        assert!(painted > 0);
    }
}

#[test]
fn toolbar_management_actions_are_admin_only() {
    let admin = LauncherViewModel::new(
        vec![item(0, LauncherItemStatus::NeedsApproval)],
        Some(0),
        LauncherViewMode::LargeIcons,
        true,
    );
    let user = LauncherViewModel::new(
        vec![item(0, LauncherItemStatus::Ready)],
        None,
        LauncherViewMode::LargeIcons,
        false,
    );

    assert_eq!(
        admin
            .toolbar
            .iter()
            .map(|button| button.action)
            .collect::<Vec<_>>(),
        vec![
            LauncherToolbarAction::Open,
            LauncherToolbarAction::Refresh,
            LauncherToolbarAction::ToggleView,
            LauncherToolbarAction::RunSettings,
            LauncherToolbarAction::Organize,
        ]
    );
    assert!(admin.toolbar[0].enabled);
    assert_eq!(
        user.toolbar
            .iter()
            .map(|button| button.action)
            .collect::<Vec<_>>(),
        vec![
            LauncherToolbarAction::Open,
            LauncherToolbarAction::Refresh,
            LauncherToolbarAction::ToggleView,
            LauncherToolbarAction::RunSettings,
        ]
    );
}

#[test]
fn run_settings_dialog_owns_hit_testing_and_requires_a_configurable_selection() {
    let mut entry = item(0, LauncherItemStatus::Ready);
    entry.capabilities.configurable = true;
    let mut model = LauncherViewModel::new(vec![entry], Some(0), LauncherViewMode::Details, true);
    assert!(
        model
            .toolbar
            .iter()
            .find(|button| button.action == LauncherToolbarAction::RunSettings)
            .unwrap()
            .enabled
    );
    model.run_settings = Some(ui::ManagementForm {
        identity: "run".into(),
        title: "Run settings".into(),
        fields: vec![ui::ManagementFormField {
            label: "Mode".into(),
            value: "Terminal".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    for bounds in [Rect::new(0, 0, 80, 24), Rect::new(0, 0, 32, 14)] {
        let layout = launcher_layout(bounds, &model);
        let form = layout.run_settings.as_ref().unwrap();
        assert_eq!(
            layout.hit_test(form.submit.x, form.submit.y),
            Some(LauncherHitTarget::SettingsSave)
        );
        assert_eq!(
            layout.hit_test(form.cancel.x, form.cancel.y),
            Some(LauncherHitTarget::SettingsCancel)
        );
        assert_eq!(
            layout.hit_test(form.fields[0].1.x, form.fields[0].1.y),
            Some(LauncherHitTarget::SettingsField(0))
        );
        for item in &layout.items {
            if !form.area.contains((item.area.x, item.area.y).into()) {
                assert_ne!(
                    layout.hit_test(item.area.x, item.area.y),
                    Some(LauncherHitTarget::Item(item.index))
                );
            }
        }
    }
}

#[test]
fn built_in_command_line_is_fixed_and_has_no_management_toolbar_actions() {
    let command_line = LauncherItemViewModel::command_line();
    let model = LauncherViewModel::new(
        vec![command_line.clone()],
        Some(0),
        LauncherViewMode::LargeIcons,
        true,
    );

    assert!(command_line.is_builtin());
    assert_eq!(command_line.id, app::COMMAND_LINE_APPLICATION.id);
    assert!(!command_line.capabilities.removable);
    let asset_icon = model
        .item_icon(&command_line)
        .expect("Command Line ASCII Launcher asset");
    assert_eq!(asset_icon.key(), command_line.id);
    let graphic_path = model
        .item_graphic_path(&command_line)
        .expect("Command Line graphical Launcher asset");
    let graphic = image::ImageReader::open(&graphic_path)
        .expect("open generated Command Line icon")
        .decode()
        .expect("decode generated Command Line icon");
    assert_eq!((graphic.width(), graphic.height()), (256, 256));
    assert!(
        model
            .toolbar
            .iter()
            .all(|button| button.action != LauncherToolbarAction::Remove)
    );

    let output = render(&model, 100, 30);
    assert!(output.contains("|cmd>  |"));
}

#[test]
fn layouts_keep_selection_visible_and_hit_test_toolbar_items_and_scrollbar() {
    let model = LauncherViewModel::new(
        (0..20)
            .map(|index| item(index, LauncherItemStatus::Ready))
            .collect(),
        Some(19),
        LauncherViewMode::LargeIcons,
        true,
    );
    let layout = launcher_layout(Rect::new(0, 0, 45, 15), &model);
    assert!(layout.visible_start > 0);
    assert!(layout.items.iter().any(|item| item.index == 19));
    let button = layout.toolbar_buttons[0];
    assert_eq!(
        layout.hit_test(button.area.x, button.area.y),
        Some(LauncherHitTarget::Toolbar(LauncherToolbarAction::Open))
    );
    let visible_item = layout.items[0];
    assert_eq!(
        layout.hit_test(visible_item.area.x, visible_item.area.y),
        Some(LauncherHitTarget::Item(visible_item.index))
    );
    let scrollbar = layout.scrollbar.expect("scrollbar for overflowing grid");
    assert_eq!(
        layout.hit_test(scrollbar.x, scrollbar.y),
        Some(LauncherHitTarget::Scrollbar)
    );
}

#[test]
fn large_icon_drop_target_uses_linear_insertion_boundaries_and_renders_a_vertical_line() {
    let mut model = LauncherViewModel::new(
        (0..3)
            .map(|index| item(index, LauncherItemStatus::Ready))
            .collect(),
        Some(0),
        LauncherViewMode::LargeIcons,
        true,
    );
    let layout = launcher_layout(Rect::new(0, 0, 80, 20), &model);
    let first = layout.items[0];
    let last = layout.items[2];

    assert_eq!(
        layout.large_icon_drop_target(first.area.x, first.area.y.saturating_add(1)),
        Some(LauncherDropTarget {
            item_index: 0,
            side: LauncherDropSide::Before,
        })
    );
    assert_eq!(
        layout.large_icon_drop_target(
            last.area.right().saturating_sub(1),
            last.area.y.saturating_add(1),
        ),
        Some(LauncherDropTarget {
            item_index: 2,
            side: LauncherDropSide::After,
        })
    );

    model.drop_target = Some(LauncherDropTarget {
        item_index: 1,
        side: LauncherDropSide::Before,
    });
    let layout = launcher_layout(Rect::new(0, 0, 80, 20), &model);
    let indicator = layout.drop_indicator.expect("large-icon insertion line");
    assert_eq!(indicator.x, layout.items[1].area.x);
    assert_eq!(indicator.height, layout.items[1].area.height);
    assert!(render(&model, 100, 30).contains('┃'));

    model.view_mode = LauncherViewMode::Details;
    assert!(
        launcher_layout(Rect::new(0, 0, 80, 20), &model)
            .drop_indicator
            .is_none()
    );
}

#[test]
fn confirmation_overlay_takes_precedence_in_hit_testing_and_rendering() {
    let mut model = LauncherViewModel::new(
        vec![item(0, LauncherItemStatus::Ready)],
        None,
        LauncherViewMode::LargeIcons,
        true,
    );
    model.confirmation = Some(LauncherConfirmationViewModel {
        kind: LauncherConfirmationKind::Launch,
        title: "Launch application?".into(),
        message: "Open Application 0 using the system default?".into(),
        confirm_label: "Launch".into(),
        cancel_label: "Cancel".into(),
        confirm_selected: true,
    });
    let layout = launcher_layout(Rect::new(0, 0, 80, 20), &model);
    let dialog = layout.confirmation.expect("confirmation layout");
    assert_eq!(
        layout.hit_test(dialog.confirm.x, dialog.confirm.y),
        Some(LauncherHitTarget::Confirm)
    );
    assert_eq!(
        layout.hit_test(dialog.cancel.x, dialog.cancel.y),
        Some(LauncherHitTarget::Cancel)
    );
    assert_eq!(
        layout.hit_test(dialog.area.x, dialog.area.y),
        Some(LauncherHitTarget::OverlaySurface)
    );
    let output = render(&model, 100, 30);
    assert!(output.contains("Launch application?"));
    for width in [50, 100] {
        let output = render(&model, width, 30);
        assert!(output.contains("Y Launch"));
        assert!(output.contains("Esc Cancel"));
    }
}

#[test]
fn launcher_search_is_always_visible_and_empty_results_do_not_offer_an_unrelated_launch() {
    for width in [40, 64, 108] {
        let main = Rect::new(1, 2, width, 20);
        let mut model = LauncherViewModel::new(vec![], None, LauncherViewMode::LargeIcons, true);
        model.search.set_value("unmatched");
        model.search.set_focused(true);
        let layout = launcher_layout(main, &model);
        assert_eq!(layout.search.intersection(main), layout.search);
        assert!(layout.search.height > 0);
        assert_eq!(
            layout.hit_test(layout.search.x, layout.search.y),
            Some(LauncherHitTarget::Search)
        );
        assert!(
            !layout
                .action_bar
                .actions
                .iter()
                .any(|action| action.id.as_str() == "empty.explorer")
        );
        assert!(layout.content.y >= layout.search.bottom());
    }
}

#[test]
fn overflowing_launcher_rows_do_not_overlap_the_scrollbar_hit_area() {
    for mode in [LauncherViewMode::LargeIcons, LauncherViewMode::Details] {
        let model = LauncherViewModel::new(
            (0..30)
                .map(|index| item(index, LauncherItemStatus::Ready))
                .collect(),
            Some(0),
            mode,
            true,
        );
        let layout = launcher_layout(Rect::new(3, 2, 108, 18), &model);
        let track = layout.scrollbar.expect("overflowing Launcher");
        for item in &layout.items {
            assert_eq!(
                layout.hit_test(item.area.right() - 1, item.area.y),
                Some(LauncherHitTarget::Item(item.index))
            );
        }
        assert_eq!(
            layout.hit_test(track.x - 1, track.y),
            Some(LauncherHitTarget::Scrollbar)
        );
    }
}

#[test]
fn launcher_grid_uses_whole_tiles_and_keeps_one_cell_drop_gaps() {
    let model = LauncherViewModel::new(
        (0..10)
            .map(|index| item(index, LauncherItemStatus::Ready))
            .collect(),
        Some(0),
        LauncherViewMode::LargeIcons,
        true,
    );
    let main = Rect::new(3, 2, 108, 26);
    let layout = launcher_layout(main, &model);
    let refresh = layout
        .toolbar_buttons
        .iter()
        .find(|button| button.action == LauncherToolbarAction::Refresh)
        .unwrap();
    assert_eq!(layout.search.x, layout.content.x);
    assert_eq!(layout.search.y, refresh.area.y);
    assert_eq!(layout.search.right() + 2, refresh.area.x);
    for item in &layout.items {
        assert_eq!(
            (item.icon_area.x, item.icon_area.y, item.icon_area.width),
            (item.area.x, item.area.y, item.area.width)
        );
        assert_eq!(
            layout.hit_test(item.area.x, item.area.y),
            Some(LauncherHitTarget::Item(item.index))
        );
    }
    let first = layout.items[0].area;
    assert_eq!(layout.items[1].area.x - first.right(), 1);
    let next_row = layout
        .items
        .iter()
        .find(|item| item.area.y > first.y)
        .unwrap()
        .area;
    assert_eq!(next_row.y - first.bottom(), 1);
    let target = layout
        .large_icon_drop_target(first.x, first.bottom())
        .unwrap();
    assert_eq!(target.insertion_index(), layout.columns);
}
