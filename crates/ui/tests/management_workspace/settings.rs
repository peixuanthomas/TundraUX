use crate::composition as ui;

use crate::support::terminal_output;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::CellWidth;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ui::{
    HomeDisplayMode, NotificationTone, SettingsCardViewModel, SettingsCategory,
    SettingsColorEditorViewModel, SettingsControlKind, SettingsField,
    SettingsFileExtensionsEditorViewModel, SettingsHitTarget, SettingsItemViewModel,
    SettingsPickerKind, SettingsPickerOptionViewModel, SettingsPickerViewModel,
    SettingsTimeSyncServerEditorViewModel, SettingsUpdateConfirmationViewModel,
    SettingsUpdatePanel, SettingsUpdateViewModel, SettingsViewModel, ShellChromeViewModel,
    StatusViewModel, TundraTheme, render_settings, settings_hit_test, settings_layout,
};

#[test]
fn slider_options_keep_visible_labels_and_share_rendered_hit_areas() {
    for labels in [
        vec!["Deny all", "Ask every time (default)", "Always allow"],
        vec!["一律禁止", "手动批准（默认）", "一律放行"],
    ] {
        for (width, height) in [(40, 12), (108, 20), (140, 40)] {
            for selected in 0..3 {
                let mut model = sample_model();
                model.selected_category = SettingsCategory::System;
                model.selected_field = SettingsField::AutoAdmin;
                model.cards = vec![SettingsCardViewModel::new(
                    "AutoAdmin (AA)",
                    vec![
                        SettingsItemViewModel::new(
                            SettingsField::AutoAdmin,
                            "AA",
                            labels[selected],
                            "",
                            SettingsControlKind::Slider { selected },
                        )
                        .options(labels.iter().map(|label| (*label).into()).collect()),
                    ],
                )];
                let area = Rect::new(0, 0, width, height);
                let layout = settings_layout(area, &model);
                let buttons =
                    ui::components::ButtonFrame::new(None, None, &TundraTheme::default_dark());
                let theme = TundraTheme {
                    buttons: Some(buttons.clone()),
                    ..TundraTheme::default_dark()
                };
                let context =
                    ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| ui::render_settings_content(frame, &layout, &model, &context))
                    .unwrap();
                let slider = &layout.sliders[0];
                assert_eq!(slider.options.len(), 3);
                let regions: Vec<_> = buttons
                    .regions()
                    .into_iter()
                    .filter(|region| region.id.as_str().starts_with("settings.slider."))
                    .collect();
                for (index, option) in slider.options.iter().enumerate() {
                    assert_eq!(regions[index].area, *option);
                    assert_eq!(option.intersection(layout.detail), *option);
                    let x = option.x + option.width / 2;
                    assert_eq!(
                        terminal.backend().buffer()[(x, option.y)].symbol(),
                        if index == selected { "●" } else { "○" }
                    );
                    for y in option.y..option.bottom() {
                        assert_eq!(
                            settings_hit_test(&layout, (x, y)),
                            Some(SettingsHitTarget::SliderOption(
                                SettingsField::AutoAdmin,
                                index
                            ))
                        );
                    }
                    if width >= 108 {
                        let mut x = option.x;
                        let rendered: String = std::iter::from_fn(|| {
                            if x >= option.right() {
                                return None;
                            }
                            let cell = &terminal.backend().buffer()[(x, option.y + 1)];
                            x += cell.cell_width();
                            Some(cell.symbol())
                        })
                        .collect();
                        assert_eq!(rendered.trim(), labels[index], "{width} × {height}");
                    }
                }
                model.color_editor = Some(SettingsColorEditorViewModel {
                    editing: Default::default(),
                    title: "Color".into(),
                    value: String::new(),
                    error: None,
                });
                let option = slider.options[0];
                assert_ne!(
                    settings_hit_test(&settings_layout(area, &model), (option.x, option.y)),
                    Some(SettingsHitTarget::SliderOption(SettingsField::AutoAdmin, 0))
                );
            }
        }
    }
}

#[test]
fn application_list_stays_left_of_settings_and_uses_the_same_hit_areas() {
    for (width, height) in [(40, 12), (50, 16), (108, 20), (140, 40)] {
        let mut model = sample_model();
        model.selected_category = SettingsCategory::Applications;
        model.applications = vec![
            (
                ui::SettingsApplication::FileExplorer,
                "File Explorer".to_string(),
            ),
            (ui::SettingsApplication::Editor, "Editor".to_string()),
        ];
        model.selected_application = ui::SettingsApplication::Editor;
        model.selected_field = SettingsField::ApplicationList;
        let area = Rect::new(0, 0, width, height);
        let layout = settings_layout(area, &model);
        let applications = layout.applications.as_ref().unwrap();
        assert!(applications.list.right() < layout.detail.x);
        for (application, button) in &applications.options {
            assert!(!button.is_empty());
            assert_eq!(button.intersection(applications.list), *button);
            assert_eq!(
                settings_hit_test(&layout, (button.x, button.y)),
                Some(SettingsHitTarget::Application(*application))
            );
        }
        assert!(
            layout
                .fields
                .iter()
                .all(|field| field.area.x >= layout.detail.x)
        );
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                render_settings(
                    frame,
                    frame.area(),
                    &chrome(),
                    &model,
                    &TundraTheme::default_dark(),
                );
            })
            .unwrap();
        if width >= 108 {
            let output = terminal_output(&terminal);
            assert!(output.contains("File Explorer"));
            assert!(output.contains("Editor"));
        }
        let button = applications.options[0].1;
        model.color_editor = Some(SettingsColorEditorViewModel {
            editing: Default::default(),
            title: "Color".into(),
            value: "#123456".into(),
            error: None,
        });
        assert_ne!(
            settings_hit_test(&settings_layout(area, &model), (button.x, button.y)),
            Some(SettingsHitTarget::Application(
                ui::SettingsApplication::FileExplorer
            ))
        );
    }
}

#[test]
fn settings_navigation_contains_only_the_category_buttons_at_all_sizes() {
    for (width, height) in [(40, 12), (50, 16), (108, 20), (140, 40)] {
        let model = sample_model();
        let buttons = ui::components::ButtonFrame::new(None, None, &TundraTheme::default_dark());
        let theme = TundraTheme {
            buttons: Some(buttons.clone()),
            ..TundraTheme::default_dark()
        };
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                let layout = render_settings(frame, frame.area(), &chrome(), &model, &theme);
                assert_eq!(
                    layout.workspace.navigation.len(),
                    SettingsCategory::ALL.len()
                );
            })
            .unwrap();
        assert!(!terminal_output(&terminal).contains("F8"));
        assert!(
            !buttons
                .regions()
                .iter()
                .any(|r| r.id.as_str() == "settings.operating-system")
        );
    }
}

#[test]
fn settings_switches_use_the_checked_state_in_both_languages() {
    for (checked, value, expected) in [(true, "On", "[x]"), (false, "关", "[ ]")] {
        let mut model = sample_model();
        let toggle = &mut model.cards[1].items[0];
        toggle.checked = Some(checked);
        toggle.value = value.into();
        let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
        terminal
            .draw(|frame| {
                render_settings(
                    frame,
                    frame.area(),
                    &chrome(),
                    &model,
                    &TundraTheme::default_dark(),
                );
            })
            .unwrap();
        let output = terminal_output(&terminal);
        assert!(output.contains(expected), "{output}");
        assert!(!output.contains(value));
    }
}

#[test]
fn unavailable_settings_retain_gray_buttons_and_register_disabled_hit_regions() {
    use ui::components::ButtonFrame;
    for kind in [
        SettingsControlKind::Action,
        SettingsControlKind::Toggle,
        SettingsControlKind::Cycle,
        SettingsControlKind::Picker,
        SettingsControlKind::Palette,
        SettingsControlKind::Stepper,
    ] {
        for enabled in [false, true] {
            let mut model = sample_model();
            model.selected_field = SettingsField::CheckUpdates;
            model.cards = vec![SettingsCardViewModel::new(
                "Actions",
                vec![
                    SettingsItemViewModel::new(
                        SettingsField::CheckUpdates,
                        "Action",
                        "55",
                        "Unavailable while busy",
                        kind,
                    )
                    .enabled(enabled),
                ],
            )];
            let mut theme = TundraTheme {
                muted: Color::Magenta,
                ..TundraTheme::default()
            };
            let buttons = ButtonFrame::new(None, None, &theme);
            theme.buttons = Some(buttons.clone());
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|frame| {
                    render_settings(frame, frame.area(), &chrome(), &model, &theme);
                })
                .unwrap();
            let regions: Vec<_> = buttons
                .regions()
                .into_iter()
                .filter(|region| {
                    region.id.as_str().starts_with("settings.")
                        && !region.id.as_str().starts_with("settings.category.")
                })
                .collect();
            assert_eq!(regions.len(), 1);
            for region in regions {
                assert_eq!(region.disabled, !enabled);
                let label: String = (region.area.x..region.area.right())
                    .map(|x| terminal.backend().buffer()[(x, region.area.y)].symbol())
                    .collect();
                let expected = match (enabled, kind) {
                    (
                        true,
                        SettingsControlKind::Cycle
                        | SettingsControlKind::Picker
                        | SettingsControlKind::Palette,
                    ) => "55 ↵",
                    _ => "55",
                };
                assert_eq!(label.trim(), expected);
                if !enabled {
                    for x in region.area.x..region.area.right() {
                        let cell = &terminal.backend().buffer()[(x, region.area.y)];
                        assert_eq!(cell.fg, Color::DarkGray);
                        assert!(cell.modifier.is_empty());
                    }
                }
            }
        }
    }
}

#[test]
fn full_layout_keeps_categories_and_fields_visible_at_supported_sizes() {
    let model = sample_model();
    for (width, height) in [(80, 24), (120, 32)] {
        let layout = settings_layout(Rect::new(0, 0, width, height), &model);
        assert_eq!(layout.category_cards.len(), SettingsCategory::ALL.len());
        assert_eq!(layout.workspace.vertical, width >= 94);
        for category in &layout.category_cards {
            let index = SettingsCategory::ALL
                .iter()
                .position(|entry| *entry == category.category)
                .unwrap();
            assert_eq!(category.area, layout.workspace.navigation[index]);
        }
        assert!(
            layout
                .fields
                .iter()
                .all(|field| field.area.x == layout.detail.x)
        );
        for expected in [SettingsField::BorderColor, SettingsField::ShowHidden] {
            assert!(layout.fields.iter().any(|field| field.field == expected));
        }
    }
}

#[test]
fn portrait_settings_keep_categories_and_selected_values_visible_and_clickable() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let context = ui::RenderContext::default();
    for language in ["en-US", "zh-CN"] {
        let locale = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _locale = i18n::enter_snapshot(std::sync::Arc::new(locale));
        for (category, field, label, value) in [
            (
                SettingsCategory::Appearance,
                SettingsField::Theme,
                i18n::tr!("settings-theme"),
                i18n::tr!("settings-default-ascii-icons"),
            ),
            (
                SettingsCategory::System,
                SettingsField::AutoAdmin,
                i18n::tr!("aa-policy"),
                i18n::tr!("aa-policy-manual"),
            ),
        ] {
            let mut model = sample_model();
            model.selected_category = category;
            model.selected_field = field;
            model.cards.extend(model.cards.clone());
            let item =
                SettingsItemViewModel::new(field, &label, &value, "", SettingsControlKind::Picker);
            model.cards.push(SettingsCardViewModel::new("", vec![item]));
            for (width, height) in [(46, 16), (46, 44), (106, 16)] {
                let area = Rect::new(0, 0, width, height);
                model.scroll_offset = settings_layout(area, &model).reveal_selection();
                let layout = settings_layout(area, &model);
                assert_eq!(layout.scrollbar.is_some(), (width, height) == (46, 16));
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| ui::render_settings_content(frame, &layout, &model, &context))
                    .unwrap();
                let text = |area: Rect| {
                    area.positions()
                        .map(|point| terminal.backend().buffer()[point].symbol())
                        .collect::<String>()
                        .replace(' ', "")
                };
                assert_eq!(layout.category_cards.len(), SettingsCategory::ALL.len());
                for entry in &layout.category_cards {
                    assert!(text(entry.area).contains(&entry.category.label().replace(' ', "")));
                    assert_eq!(
                        settings_hit_test(&layout, (entry.area.x, entry.area.y)),
                        Some(SettingsHitTarget::Category(entry.category))
                    );
                }
                let target = layout
                    .fields
                    .iter()
                    .find(|row| row.field == field)
                    .unwrap()
                    .area;
                assert_eq!(target.intersection(layout.detail), target);
                for expected in [&label, &value] {
                    assert!(
                        text(target).contains(&expected.replace(' ', "")),
                        "{language} {field:?}: {:?} missing {expected}",
                        text(target)
                    );
                }
                for point in target.positions() {
                    assert_eq!(
                        settings_hit_test(&layout, (point.x, point.y)),
                        Some(SettingsHitTarget::Field(field))
                    );
                }
            }
        }
    }
}

#[test]
fn settings_scrollbar_only_appears_when_content_overflows() {
    let mut model = sample_model();
    model.cards.extend(model.cards.clone());
    model.scroll_offset = u16::MAX;

    let fitting = settings_layout(Rect::new(0, 0, 120, 32), &model);
    assert_eq!(fitting.max_scroll_offset, 0);
    assert_eq!(fitting.scroll_offset, 0);
    assert!(fitting.scrollbar.is_none());

    let no_viewport = settings_layout(Rect::new(0, 0, 80, 1), &model);
    assert_eq!(no_viewport.max_scroll_offset, 0);
    assert_eq!(no_viewport.scroll_offset, 0);
    assert!(no_viewport.scrollbar.is_none());

    let overflowing = settings_layout(Rect::new(0, 0, 80, 6), &model);
    let track = overflowing.scrollbar.expect("settings scrollbar");
    assert!(overflowing.max_scroll_offset > 0);
    assert_eq!(overflowing.scroll_offset, overflowing.max_scroll_offset);
    assert_eq!(track.x, overflowing.detail.right() + 1);
    assert_eq!(track.y, overflowing.detail.y);
    assert_eq!(track.height, overflowing.detail.height);

    let mut terminal = Terminal::new(TestBackend::new(80, 12)).expect("test terminal");
    let mut rendered_layout = None;
    terminal
        .draw(|frame| {
            rendered_layout = Some(render_settings(
                frame,
                frame.area(),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            ));
        })
        .expect("render overflowing settings");
    let rendered_track = rendered_layout
        .expect("rendered settings layout")
        .scrollbar
        .expect("rendered settings scrollbar");
    let buffer = terminal.backend().buffer();
    assert!(
        rendered_track
            .positions()
            .all(|point| matches!(buffer[point].symbol(), "▎" | "▌"))
    );
    assert_eq!(buffer[(rendered_track.x, rendered_track.y)].symbol(), "▎");
    let last_cell = &buffer[(rendered_track.x, rendered_track.bottom() - 1)];
    assert_eq!(last_cell.symbol(), "▌");
    assert_ne!(
        buffer[(rendered_track.x, rendered_track.y)].fg,
        last_cell.fg
    );
}

#[test]
fn settings_save_feedback_appears_only_in_the_header() {
    let mut chrome = chrome();
    chrome.status.status = "Saved".into();
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                render_settings(
                    frame,
                    frame.area(),
                    &chrome,
                    &sample_model(),
                    &TundraTheme::default_dark(),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = buffer
            .area
            .positions()
            .map(|p| buffer[p].symbol())
            .collect();
        assert_eq!(text.matches("Saved").count(), 1, "{width}×{height}");
        assert!(
            text.chars()
                .take(width as usize)
                .collect::<String>()
                .contains("Saved")
        );
    }
}

#[test]
fn system_and_update_settings_use_the_full_content_height() {
    let context = ui::RenderContext::default();
    for category in [SettingsCategory::System, SettingsCategory::Update] {
        let mut model = SettingsViewModel {
            selected_category: category,
            selected_field: SettingsField::SystemLowPercentage,
            cards: vec![SettingsCardViewModel::new(
                "Limits",
                vec![SettingsItemViewModel::new(
                    SettingsField::SystemLowPercentage,
                    "Warning",
                    "15%",
                    "Critical must be below warning. Keep at least 5 percent free for system operation.",
                    SettingsControlKind::ReadOnly,
                )],
            )],
            ..sample_model()
        };
        for (width, height, needs_scroll) in [
            (60, 3, true),
            (60, 5, false),
            (60, 7, false),
            (60, 15, false),
            (108, 18, false),
            (120, 34, false),
            (180, 48, false),
        ] {
            let area = Rect::new(0, 0, width, height);
            model.scroll_offset = 0;
            let layout = settings_layout(area, &model);
            assert_eq!(layout.scrollbar.is_some(), needs_scroll);
            assert_eq!(layout.max_scroll_offset > 0, needs_scroll);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut details = String::new();
            for offset in 0..=layout.max_scroll_offset {
                model.scroll_offset = offset;
                let layout = settings_layout(area, &model);
                terminal
                    .draw(|frame| ui::render_settings_content(frame, &layout, &model, &context))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                let text = |area: Rect| {
                    area.positions()
                        .map(|point| buffer[point].symbol())
                        .collect::<String>()
                };
                details.push_str(&text(layout.detail));
                let output = text(layout.workspace.content);
                assert_eq!(layout.detail.bottom(), layout.workspace.content.bottom());
                assert!(
                    !output.contains("Critical must be below warning"),
                    "{output}"
                );
            }
            assert!(details.contains("Warning"), "{details}");
            assert!(details.contains("15%"), "{details}");
        }
    }
}

#[test]
fn field_and_category_hit_targets_match_their_visible_areas() {
    let model = sample_model();
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);
    let category = layout
        .category_cards
        .iter()
        .find(|entry| entry.category == SettingsCategory::Applications)
        .expect("application settings category");
    let field = layout
        .fields
        .iter()
        .find(|entry| entry.field == SettingsField::ShowHidden)
        .expect("show hidden field");

    assert_eq!(
        settings_hit_test(&layout, (category.area.x, category.area.y)),
        Some(SettingsHitTarget::Category(SettingsCategory::Applications))
    );
    assert_eq!(
        settings_hit_test(&layout, (field.area.x, field.area.y)),
        Some(SettingsHitTarget::Field(SettingsField::ShowHidden))
    );
    assert_eq!(
        settings_hit_test(
            &layout,
            (
                layout.category_cards[0].area.x,
                layout.category_cards[0].area.y
            )
        ),
        Some(SettingsHitTarget::Category(SettingsCategory::Appearance)),
    );
}

#[test]
fn picker_options_take_hit_priority_and_respect_the_visible_window() {
    let mut model = sample_model();
    model.picker = Some(SettingsPickerViewModel {
        editing: Default::default(),
        kind: SettingsPickerKind::Timezone,
        title: "Choose timezone".to_string(),
        query: String::new(),
        options: vec![
            SettingsPickerOptionViewModel::new("UTC", "Coordinated Universal Time"),
            SettingsPickerOptionViewModel::new("Tokyo", "Asia/Tokyo"),
            SettingsPickerOptionViewModel::new("Shanghai", "Asia/Shanghai"),
        ],
        selected_index: 1,
        window_start: 1,
        searchable: true,
    });
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);

    assert_eq!(
        layout
            .picker
            .as_ref()
            .unwrap()
            .options
            .iter()
            .map(|option| option.index)
            .collect::<Vec<_>>(),
        vec![0, 1, 2]
    );

    let picker = model.picker.as_mut().unwrap();
    for index in 3..30 {
        picker.options.push(SettingsPickerOptionViewModel::new(
            format!("Zone {index}"),
            "",
        ));
    }
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);
    assert_eq!(layout.picker.as_ref().unwrap().options[0].index, 1);
    let option = layout.picker.as_ref().unwrap().options[0];
    assert_eq!(
        settings_hit_test(&layout, (option.area.x, option.area.y)),
        Some(SettingsHitTarget::PickerOption(1))
    );
}

#[test]
fn picker_apply_uses_the_same_availability_as_the_selected_option() {
    let mut model = sample_model();
    model.picker = Some(SettingsPickerViewModel {
        editing: Default::default(),
        kind: SettingsPickerKind::DefaultThemeIcons,
        title: "Icons".into(),
        query: String::new(),
        options: vec![
            SettingsPickerOptionViewModel::new("ASCII", ""),
            SettingsPickerOptionViewModel::new("Image", "").enabled(false),
        ],
        selected_index: 0,
        window_start: 0,
        searchable: false,
    });
    for (index, disabled) in [(0, false), (1, true)] {
        model.picker.as_mut().unwrap().selected_index = index;
        let layout = settings_layout(Rect::new(0, 0, 108, 20), &model);
        let row = layout.picker.as_ref().unwrap().options[index].area;
        let apply = layout.overlay_apply.unwrap();
        assert_eq!(
            settings_hit_test(&layout, (apply.x, apply.y)),
            (!disabled).then_some(SettingsHitTarget::OverlayApply)
        );
        for (area, blocked) in [
            (row, disabled),
            (apply, disabled),
            (layout.overlay_cancel.unwrap(), false),
        ] {
            assert_eq!(
                layout.picker_button_at((area.x, area.y)).unwrap().disabled,
                blocked
            );
        }
    }
}

#[test]
fn color_editor_captures_clicks_above_settings_content() {
    let mut model = sample_model();
    model.color_editor = Some(SettingsColorEditorViewModel {
        editing: Default::default(),
        title: "Custom accent".to_string(),
        value: "#00FFFF".to_string(),
        error: Some("Accent must differ from border color.".to_string()),
    });
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);
    let dialog = layout.color_editor.expect("color editor layout");

    assert_eq!(
        settings_hit_test(&layout, (dialog.x, dialog.y)),
        Some(SettingsHitTarget::ColorEditor)
    );

    let mut terminal = Terminal::new(TestBackend::new(120, 32)).expect("test terminal");
    terminal
        .draw(|frame| {
            render_settings(
                frame,
                frame.area(),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render color editor");
    let output = terminal_output(&terminal);
    assert!(output.contains("#00FFFF_"));
    assert!(output.contains("Accent must differ from border color."));
}

#[test]
fn file_extensions_editor_captures_clicks_and_shows_examples() {
    let mut model = sample_model();
    model.file_extensions_editor = Some(SettingsFileExtensionsEditorViewModel {
        editing: Default::default(),
        value: ".md, .rs, .d.ts".to_string(),
        error: None,
    });
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);
    let dialog = layout
        .file_extensions_editor
        .expect("file extensions editor layout");

    assert_eq!(
        settings_hit_test(&layout, (dialog.x, dialog.y)),
        Some(SettingsHitTarget::FileExtensionsEditor)
    );

    let backend = TestBackend::new(120, 32);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            render_settings(
                frame,
                Rect::new(0, 0, 120, 32),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render file extensions editor");
    let output = terminal_output(&terminal);
    assert!(output.contains("Explorer files opened in Editor"));
    assert!(output.contains(".md, .rs, .d.ts_"));
}

#[test]
fn time_sync_server_editor_shows_validation_state_and_captures_clicks() {
    let mut model = sample_model();
    model.time_sync_server_editor = Some(SettingsTimeSyncServerEditorViewModel {
        editing: Default::default(),
        system_server_label: None,
        value: "https://time.example.test/".to_string(),
        error: None,
        validating: true,
    });
    let layout = settings_layout(Rect::new(0, 0, 120, 32), &model);
    let dialog = layout
        .time_sync_server_editor
        .expect("time sync server editor layout");
    assert_eq!(
        settings_hit_test(&layout, (dialog.x, dialog.y)),
        Some(SettingsHitTarget::TimeSyncServerEditor)
    );

    let backend = TestBackend::new(120, 32);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            render_settings(
                frame,
                Rect::new(0, 0, 120, 32),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render time sync server editor");
    let output = terminal_output(&terminal);
    assert!(output.contains("Time synchronization server"));
    assert!(output.contains("https://time.example.test/"));
    assert!(output.contains(&i18n::tr!("ui-settings-synchronizing-with-this-server")));
}

#[test]
fn picker_truncates_wide_labels_by_terminal_columns() {
    let mut model = sample_model();
    model.picker = Some(SettingsPickerViewModel {
        editing: Default::default(),
        kind: SettingsPickerKind::Language,
        title: "Choose language".to_string(),
        query: String::new(),
        options: vec![SettingsPickerOptionViewModel::new("界".repeat(50), "")],
        selected_index: 0,
        window_start: 0,
        searchable: false,
    });
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");

    terminal
        .draw(|frame| {
            render_settings(
                frame,
                frame.area(),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render wide picker label");

    let buffer = terminal.backend().buffer();
    let wide_cells = buffer
        .content()
        .iter()
        .filter(|cell| cell.symbol() == "界")
        .count();
    let ellipsis_cells = buffer
        .content()
        .iter()
        .filter(|cell| cell.symbol() == "…")
        .count();
    let layout = settings_layout(Rect::new(0, 0, 80, 24), &model);
    assert_eq!(
        wide_cells,
        usize::from(
            layout.picker.as_ref().unwrap().options[0]
                .area
                .width
                .saturating_sub(3)
                / 2
        )
    );
    assert_eq!(ellipsis_cells, 1);

    let row = (0..buffer.area.height)
        .find(|y| {
            (0..buffer.area.width).any(|x| {
                buffer
                    .cell((x, *y))
                    .is_some_and(|cell| cell.symbol() == "界")
            })
        })
        .expect("picker row containing the wide label");
    let columns = (0..buffer.area.width)
        .filter(|x| {
            buffer
                .cell((*x, row))
                .is_some_and(|cell| cell.symbol() == "界")
        })
        .collect::<Vec<_>>();
    assert!(
        columns
            .windows(2)
            .all(|columns| columns[1] - columns[0] == 2)
    );
    let ellipsis_column = (0..buffer.area.width)
        .find(|x| {
            buffer
                .cell((*x, row))
                .is_some_and(|cell| cell.symbol() == "…")
        })
        .expect("terminal-width truncation ellipsis");
    assert_eq!(ellipsis_column, columns.last().copied().unwrap() + 2);
}

fn sample_model() -> SettingsViewModel {
    SettingsViewModel {
        focus: Default::default(),
        form_selected: 0,
        form_interaction: Default::default(),
        applications: Vec::new(),
        selected_application: Default::default(),
        selected_category: SettingsCategory::Appearance,
        selected_field: SettingsField::BorderColor,
        cards: vec![
            SettingsCardViewModel::new(
                "Colors and borders",
                vec![
                    SettingsItemViewModel::new(
                        SettingsField::BorderShape,
                        "Border shape",
                        "Rounded",
                        "Choose rounded or square borders.",
                        SettingsControlKind::Cycle,
                    ),
                    SettingsItemViewModel::new(
                        SettingsField::BorderColor,
                        "Border color",
                        "White",
                        "Choose the border color.",
                        SettingsControlKind::Palette,
                    ),
                ],
            ),
            SettingsCardViewModel::new(
                "Display",
                vec![SettingsItemViewModel::new(
                    SettingsField::ShowHidden,
                    "Show hidden files",
                    "On",
                    "Display hidden files in Explorer.",
                    SettingsControlKind::Toggle,
                )],
            ),
        ],
        scroll_offset: 0,
        animation_editor: None,
        number_editor: None,
        picker: None,
        color_editor: None,
        weather_location_editor: None,
        file_extensions_editor: None,
        time_sync_server_editor: None,
        update: None,
    }
}

#[test]
fn release_notes_wrap_and_follow_detail_scroll() {
    let mut model = sample_model();
    model.selected_category = SettingsCategory::Update;
    model.cards.clear();
    model.update = Some(SettingsUpdateViewModel {
        panel: SettingsUpdatePanel::Release {
            notes: format!(
                "First line\nsecond line keeps all of the release notes visible {}",
                "with additional details ".repeat(80)
            ),
            activity: Default::default(),
        },
        action: None,
        confirmation: None,
    });
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
    terminal
        .draw(|frame| {
            render_settings(
                frame,
                frame.area(),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render update commits");
    let output = terminal_output(&terminal);
    assert!(output.contains("First line"));
    let main = match ui::compute_shell_layout(Rect::new(0, 0, 80, 24)) {
        ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
    };
    let detail = settings_layout(main, &model).detail;
    let content = (detail.y..detail.bottom())
        .map(|y| {
            (detail.x..detail.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for part in ["First line", "second line", "release notes visible"] {
        assert!(
            content.contains(part),
            "missing wrapped release notes: {part}: {content}"
        );
    }

    let first_row = terminal
        .backend()
        .buffer()
        .content()
        .chunks(80)
        .position(|row| {
            row.iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
                .contains("First line")
        })
        .expect("commit row");
    model.scroll_offset = 1;
    terminal
        .draw(|frame| {
            render_settings(
                frame,
                frame.area(),
                &chrome(),
                &model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render scrolled commits");
    let second_row = terminal
        .backend()
        .buffer()
        .content()
        .chunks(80)
        .position(|row| {
            row.iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
                .contains("First line")
        })
        .expect("scrolled commit row");
    assert!(second_row < first_row);
}

#[test]
fn update_confirmation_draws_complete_buttons_and_blocks_underlying_hits() {
    for confirm_label in ["Update and restart", "Replace and restart"] {
        for (width, height) in [(50, 12), (80, 24), (120, 32)] {
            let mut model = sample_model();
            model.update = Some(SettingsUpdateViewModel {
                panel: SettingsUpdatePanel::Idle,
                action: None,
                confirmation: Some(SettingsUpdateConfirmationViewModel {
                    title: "Install update?".to_string(),
                    body: "The source will be downloaded and compiled.\nThe app will restart immediately.".to_string(),
                    confirm_label: confirm_label.to_string(),
                    confirm_selected: true,
                }),
            });
            let ui::ShellLayout::Full { main, .. } =
                ui::compute_shell_layout(Rect::new(0, 0, width, height))
            else {
                panic!("supported terminal size")
            };
            let layout = settings_layout(main, &model);
            let dialog = layout.update_confirmation.expect("dialog");
            let confirm = layout.update_confirm_button.expect("confirm button");
            let cancel = layout.update_cancel_button.expect("cancel button");
            assert!(confirm.intersection(cancel).is_empty());
            assert_eq!(confirm.intersection(dialog), confirm);
            assert_eq!(cancel.intersection(dialog), cancel);
            for (button, target) in [
                (confirm, SettingsHitTarget::UpdateConfirm),
                (cancel, SettingsHitTarget::UpdateCancel),
            ] {
                for x in button.x..button.right() {
                    assert_eq!(
                        settings_hit_test(&layout, (x, button.y)).as_ref(),
                        Some(&target)
                    );
                }
            }
            assert_eq!(
                settings_hit_test(&layout, (confirm.right(), confirm.y)),
                None
            );
            assert_eq!(settings_hit_test(&layout, (0, 0)), None);

            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| {
                    render_settings(
                        frame,
                        frame.area(),
                        &chrome(),
                        &model,
                        &TundraTheme::default_dark(),
                    );
                })
                .unwrap();
            for (button, label) in [
                (confirm, confirm_label.to_string()),
                (cancel, "Esc Cancel".into()),
            ] {
                let rendered: String = (button.x..button.right())
                    .map(|x| terminal.backend().buffer()[(x, button.y)].symbol())
                    .collect();
                assert_eq!(rendered.trim(), label, "button clipped at {width}x{height}");
            }
            let output = terminal_output(&terminal);
            assert!(output.contains("Install update?"));
            if height >= 24 {
                assert!(output.contains("The source will be downloaded and compiled."));
                assert!(output.contains("The app will restart immediately."));
            }
        }
    }
}

#[test]
fn release_update_shows_download_and_notes_without_build_panels_or_blank_space() {
    let mut model = sample_model();
    model.selected_category = SettingsCategory::Update;
    model.cards.clear();
    model.update = Some(SettingsUpdateViewModel {
        panel: SettingsUpdatePanel::Release {
            notes: "Update fixes".into(),
            activity: ui::components::UpdateActivityViewModel {
                output: vec!["compiler diagnostic".into()],
                ..Default::default()
            },
        },
        action: Some(SettingsItemViewModel::new(
            SettingsField::StartUpdate,
            "Start update",
            "",
            "",
            SettingsControlKind::Action,
        )),
        confirmation: None,
    });
    for (width, height) in [(120, 40), (108, 20)] {
        let area = Rect::new(0, 0, width, height);
        let main = match ui::compute_shell_layout(area) {
            ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
        };
        let layout = settings_layout(main, &model);
        assert_eq!(layout.max_scroll_offset, 0);
        let action = layout
            .fields
            .iter()
            .find(|row| row.field == SettingsField::StartUpdate)
            .unwrap();
        assert_eq!(action.area.height, 3);
        assert!(action.area.width >= 32);
        assert_eq!(
            settings_hit_test(&layout, (action.area.x, action.area.bottom() - 1)),
            Some(SettingsHitTarget::Field(SettingsField::StartUpdate))
        );
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                render_settings(
                    frame,
                    frame.area(),
                    &chrome(),
                    &model,
                    &TundraTheme::default_dark(),
                );
            })
            .unwrap();
        let output = terminal_output(&terminal);
        assert!(output.contains("Download: waiting"));
        assert!(output.contains("Update notes"));
        assert!(output.contains("Update fixes"));
        assert!(!output.contains("Compilation"));
        assert!(!output.contains("Live output"));
        assert!(!output.contains("compiler diagnostic"));
    }
}

#[test]
fn update_activity_shows_both_meters_and_latest_output_with_page_scrolling() {
    use ui::components::{UpdateActivityViewModel, UpdateMeterViewModel};
    let mut model = sample_model();
    model.selected_category = SettingsCategory::Update;
    model.cards.clear();
    model.update = Some(SettingsUpdateViewModel {
        panel: SettingsUpdatePanel::Source {
            history: tundra_sdk::settings::UpdateHistory {
                rows: Default::default(),
                selected: None,
                unavailable: Some("Checking Git history".into()),
                selection_enabled: false,
            },
            scroll: Default::default(),
            activity: UpdateActivityViewModel {
                show_build_details: true,
                download: UpdateMeterViewModel {
                    percent: Some(100),
                    display_basis_points: None,
                    label: "Download: 100%".into(),
                },
                compilation: UpdateMeterViewModel {
                    percent: Some(42),
                    display_basis_points: Some(1200),
                    label: "Compilation: 42%".into(),
                },
                output: (0..200).map(|n| format!("Compiling crate-{n}")).collect(),
            },
        },
        action: None,
        confirmation: None,
    });
    for theme in [
        TundraTheme::default_dark(),
        TundraTheme {
            accent_color: Color::Yellow,
            ..TundraTheme::default_dark()
        },
    ] {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        terminal
            .draw(|frame| {
                render_settings(frame, frame.area(), &chrome(), &model, &theme);
            })
            .unwrap();
        let output = terminal_output(&terminal);
        for text in [
            "Download: 100%",
            "Compilation: 42%",
            "Live output",
            "Compiling crate-199",
        ] {
            assert!(output.contains(text), "missing {text}");
        }
        assert!(!output.contains("Compiling crate-0"));
        let main = match ui::compute_shell_layout(Rect::new(0, 0, 108, 20)) {
            ui::ShellLayout::Full { main, .. } => main,
            ui::ShellLayout::Compact(main) => main,
        };
        let layout = settings_layout(main, &model);
        let mut small = Terminal::new(TestBackend::new(108, 20)).unwrap();
        model.scroll_offset = layout.max_scroll_offset;
        small
            .draw(|frame| {
                render_settings(frame, frame.area(), &chrome(), &model, &theme);
            })
            .unwrap();
        assert!(terminal_output(&small).contains("Compiling crate-199"));
        model.scroll_offset = 0;
    }
}

#[test]
fn update_git_tree_renders_merge_lines_and_only_targets_commit_rows() {
    use tundra_sdk::install::{UpdateGitCommit, UpdateGitRow};

    let commit = |sha: char, graph: &str, branches: &str, subject: &str| UpdateGitRow {
        graph: graph.to_owned(),
        commit: Some(UpdateGitCommit {
            sha: sha.to_string().repeat(40),
            branches: branches.to_owned(),
            subject: subject.to_owned(),
        }),
    };
    let rows: std::sync::Arc<[_]> = [
        commit('a', "*   ", "master", "合并更新"),
        UpdateGitRow {
            graph: "|\\  ".into(),
            commit: None,
        },
        commit('b', "| * ", "feature", "分支提交"),
    ]
    .into_iter()
    .chain(('c'..='v').map(|sha| commit(sha, "* ", "", "Earlier build")))
    .collect();
    let mut model = sample_model();
    model.cards.clear();
    model.selected_category = SettingsCategory::Update;
    model.update = Some(SettingsUpdateViewModel {
        panel: SettingsUpdatePanel::Source {
            history: tundra_sdk::settings::UpdateHistory {
                rows,
                selected: Some("b".repeat(40)),
                unavailable: None,
                selection_enabled: true,
            },
            scroll: Default::default(),
            activity: ui::components::UpdateActivityViewModel {
                show_build_details: true,
                ..Default::default()
            },
        },
        action: None,
        confirmation: None,
    });
    for (width, height) in [(108, 20), (120, 36), (180, 50), (64, 18)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut layout = None;
        terminal
            .draw(|frame| {
                layout = Some(render_settings(
                    frame,
                    frame.area(),
                    &chrome(),
                    &model,
                    &TundraTheme::default_dark(),
                ));
            })
            .unwrap();
        let layout = layout.unwrap();
        let graph = layout
            .update_content
            .as_ref()
            .unwrap()
            .graph
            .as_ref()
            .unwrap();
        let row = graph.rows;
        assert_eq!(
            settings_hit_test(&layout, (row.x, row.y)),
            Some(SettingsHitTarget::UpdateCommit("a".repeat(40)))
        );
        assert_eq!(settings_hit_test(&layout, (row.x, row.y + 1)), None);
        assert_eq!(
            settings_hit_test(&layout, (row.right() - 1, row.y + 2)),
            Some(SettingsHitTarget::UpdateCommit("b".repeat(40)))
        );
        let movement = |key| graph.key(&ui::KeyEvent::new(key));
        let select = |sha: char| {
            Some(ui::SettingsUpdateHistoryInput::Select(
                sha.to_string().repeat(40),
            ))
        };
        assert_eq!(movement(ui::Key::Up), select('a'));
        assert_eq!(movement(ui::Key::Down), select('c'));
        assert_eq!(movement(ui::Key::End), select('v'));
        let target = (graph.capacity + 2).min(22);
        assert_eq!(
            movement(ui::Key::PageDown),
            select(char::from(b'c' + (target - 3) as u8))
        );
        for text in ["Git tree", "●", "│\\", "bbbbbbbb (feature)"] {
            assert!(terminal_output(&terminal).contains(text), "missing {text}");
        }
        let buffer = terminal.backend().buffer();
        let mut x = row.x;
        let mut line = String::new();
        while x < row.right() {
            let cell = &buffer[(x, row.y + 2)];
            line.push_str(cell.symbol());
            x += cell.cell_width().max(1);
        }
        assert!(line.contains("bbbbbbbb (feature) 分支提交"), "{line}");
    }
    let SettingsUpdatePanel::Source { history, .. } = &mut model.update.as_mut().unwrap().panel
    else {
        unreachable!();
    };
    history.selected = Some("v".repeat(40));
    for (width, height) in [(180, 50), (108, 20), (64, 18)] {
        let layout = settings_layout(Rect::new(0, 0, width, height), &model);
        let graph = layout
            .update_content
            .as_ref()
            .unwrap()
            .graph
            .as_ref()
            .unwrap();
        assert!((graph.offset..graph.offset + graph.capacity).contains(&22));
        assert_eq!(
            graph.key(&ui::KeyEvent::new(ui::Key::End)),
            Some(ui::SettingsUpdateHistoryInput::Reveal),
        );
        let point = (graph.rows.x, graph.rows.y + (22 - graph.offset) as u16);
        assert_eq!(
            settings_hit_test(&layout, point),
            Some(SettingsHitTarget::UpdateCommit("v".repeat(40)))
        );
    }
}

fn chrome() -> ShellChromeViewModel {
    ShellChromeViewModel {
        build_mode: "debug".to_string(),
        display_mode: HomeDisplayMode::User,
        terminal_size: (120, 32),
        back_button_hovered: false,
        help_available: false,
        title_focused: false,
        help_button_hovered: false,
        help_button_focused: false,
        status: StatusViewModel {
            status: "Ready".to_string(),
            toast: None,
            error: None,
            alert_tone: NotificationTone::Info,
            time_button_label: None,
            time_button_selected: false,
        },
    }
}

#[test]
fn scrolled_categories_render_and_hit_the_same_rows() {
    for (width, height) in [(80, 12), (120, 5)] {
        for category in SettingsCategory::ALL {
            let mut model = sample_model();
            model.selected_category = category;
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut layout = None;
            terminal
                .draw(|frame| {
                    layout = Some(render_settings(
                        frame,
                        frame.area(),
                        &chrome(),
                        &model,
                        &TundraTheme::default_dark(),
                    ));
                })
                .unwrap();
            let layout = layout.unwrap();
            assert!(
                layout
                    .category_cards
                    .iter()
                    .any(|entry| entry.category == category)
            );
            for entry in &layout.category_cards {
                assert_eq!(
                    settings_hit_test(&layout, (entry.area.x, entry.area.y)),
                    Some(SettingsHitTarget::Category(entry.category))
                );
                let line = (entry.area.y..entry.area.bottom())
                    .flat_map(|y| (entry.area.x..entry.area.right()).map(move |x| (x, y)))
                    .map(|point| terminal.backend().buffer()[point].symbol())
                    .collect::<String>();
                assert!(
                    line.contains(&entry.category.label()),
                    "{category:?}: {line}"
                );
            }
            if let Some(track) = layout.category_scrollbar {
                assert!(layout.workspace.vertical);
                assert!(layout.category_cards.len() < SettingsCategory::ALL.len());
                assert_eq!(track.intersection(layout.category), track);
            }
        }
    }
}

#[test]
fn animation_form_shows_nine_fields_and_shared_actions_at_supported_sizes() {
    for label in ["Page acceleration", "页面加速时长"] {
        for (width, height) in [(140, 40), (108, 20), (46, 11)] {
            let mut model = sample_model();
            let mut form = ui::components::FormDialog::new(
                "settings.animation",
                "Animation timing",
                (0..9)
                    .map(|index| {
                        let mut field =
                            ui::components::FormField::text(format!("phase-{index}"), label, "55");
                        field.control = ui::components::FormControl::Number {
                            minimum: 1,
                            maximum: 2000,
                            step: 1,
                        };
                        field
                    })
                    .collect(),
            );
            form.columns = 3;
            model.animation_editor = Some(form);
            let area = ui::ShellFrameLayout::new(
                Rect::new(0, 0, width, height),
                None,
                &ui::RenderContext::default(),
            )
            .main;
            let layout = settings_layout(area, &model);
            let editor = layout.animation_editor.as_ref().unwrap();
            assert_eq!(editor.form.intersection(area), editor.form);
            assert!(!editor.fields.is_empty());
            if width >= 108 {
                assert_eq!(editor.fields.len(), 9);
            }
            for (_, field) in &editor.fields {
                assert_eq!(field.intersection(editor.fields_area), *field);
            }
            assert!(!editor.submit.is_empty());
            assert!(!editor.cancel.is_empty());
            assert_eq!(
                settings_hit_test(&layout, (editor.cancel.x, editor.cancel.y)),
                Some(SettingsHitTarget::OverlayCancel)
            );
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| {
                    ui::render_settings_overlay(
                        frame,
                        &layout,
                        &model,
                        &ui::RenderContext::default(),
                    );
                })
                .unwrap();
            assert!(terminal_output(&terminal).contains("55"));
        }
    }
}

#[test]
fn number_dialog_renders_shared_controls_and_blocks_the_underlying_dialog() {
    for title in ["Animation speed (%)", "动画速度（百分比）"] {
        for (width, height) in [(46, 11), (108, 20), (140, 40)] {
            let mut model = sample_model();
            model.animation_editor = Some(ui::components::FormDialog::new(
                "animation",
                "Animation timing",
                vec![ui::components::FormField::text(
                    "phase-0",
                    "Page acceleration",
                    "55",
                )],
            ));
            let mut input = ui::components::TextInput::new("settings.number.input");
            input.set_value("125");
            input.set_focused(true);
            model.number_editor = Some(ui::SettingsNumberEditorViewModel {
                field: SettingsField::AnimationSpeed,
                title: title.into(),
                input,
                minimum: 50,
                maximum: 200,
                error: None,
                selected_index: 0,
            });
            let area = Rect::new(0, 0, width, height);
            let layout = settings_layout(area, &model);
            let number = layout.number_editor.as_ref().unwrap();
            assert_eq!(number.dialog.intersection(area), number.dialog);
            for (button, delta) in [(number.decrease, -1), (number.increase, 1)] {
                assert_eq!(button.intersection(number.dialog), button);
                assert_eq!(
                    settings_hit_test(&layout, (button.x, button.y)),
                    Some(SettingsHitTarget::AdjustField(
                        SettingsField::AnimationSpeed,
                        delta
                    ))
                );
            }
            assert_eq!(
                settings_hit_test(&layout, (number.input.x, number.input.y)),
                Some(SettingsHitTarget::NumberEditor)
            );
            for (button, target) in [
                (
                    layout.overlay_apply.unwrap(),
                    SettingsHitTarget::OverlayApply,
                ),
                (
                    layout.overlay_cancel.unwrap(),
                    SettingsHitTarget::OverlayCancel,
                ),
            ] {
                assert_eq!(button.intersection(number.dialog), button);
                assert_eq!(
                    settings_hit_test(&layout, (button.x, button.y)),
                    Some(target)
                );
            }
            assert_eq!(settings_hit_test(&layout, (area.x, area.y)), None);
            let buttons =
                ui::components::ButtonFrame::new(None, None, &TundraTheme::default_dark());
            let theme = TundraTheme {
                buttons: Some(buttons.clone()),
                ..TundraTheme::default_dark()
            };
            let context =
                ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| ui::render_settings_overlay(frame, &layout, &model, &context))
                .unwrap();
            let output = terminal_output(&terminal);
            let buffer = terminal.backend().buffer();
            let title_visible = (number.dialog.y..number.input.y).any(|y| {
                let mut x = number.dialog.x;
                let mut row = String::new();
                while x < number.dialog.right() {
                    let cell = &buffer[(x, y)];
                    row.push_str(cell.symbol());
                    x += cell.cell_width();
                }
                row.contains(title)
            });
            assert!(title_visible, "{width} × {height}: {output}");
            assert!(output.contains("125"));
            let regions = buttons.regions();
            for (id, rect) in [
                (
                    "management.field.settings.number.number.decrease",
                    number.decrease,
                ),
                (
                    "management.field.settings.number.number.increase",
                    number.increase,
                ),
            ] {
                assert_eq!(
                    regions
                        .iter()
                        .find(|region| region.id.as_str() == id)
                        .unwrap()
                        .area,
                    rect
                );
            }
        }
    }
}

#[test]
fn settings_groups_use_titles_and_spacing_without_page_or_group_frames() {
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let model = sample_model();
        let context = ui::RenderContext::default();
        let main = ui::ShellFrameLayout::new(Rect::new(0, 0, width, height), None, &context).main;
        let layout = settings_layout(main, &model);
        assert_eq!(layout.main, main);
        assert_eq!(
            layout.workspace.navigation[0].y,
            layout.workspace.navigation_area.y + 1
        );
        assert!(
            layout
                .category_cards
                .iter()
                .all(|category| category.area.height == 1)
        );
        assert_eq!(layout.content_height, 6);
        assert_eq!(layout.fields[0].area.y, layout.detail.y + 1);
        assert_eq!(layout.fields[2].area.y, layout.detail.y + 5);
        assert_eq!(layout.max_scroll_offset, 0);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| ui::render_settings_content(frame, &layout, &model, &context))
            .unwrap();
        for point in main.positions() {
            let symbol = terminal.backend().buffer()[point].symbol();
            assert!(!matches!(
                symbol,
                "╭" | "╮" | "╰" | "╯" | "┌" | "┐" | "└" | "┘" | "─" | "│"
            ));
        }
    }
}

#[test]
fn long_chinese_setting_groups_scroll_without_moving_titles_onto_control_rows() {
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let mut model = sample_model();
        let fields = [
            SettingsField::BorderShape,
            SettingsField::BorderColor,
            SettingsField::ShowHidden,
        ];
        model.cards = (0..30)
            .map(|index| {
                SettingsCardViewModel::new(
                    format!("第{index}组设置与中文长标题"),
                    fields
                        .into_iter()
                        .map(|field| {
                            SettingsItemViewModel::new(
                                field,
                                "需要安全截断且不能覆盖右侧值的中文设置选项名称".repeat(4),
                                "确认可见",
                                "",
                                SettingsControlKind::Action,
                            )
                        })
                        .collect(),
                )
            })
            .collect();
        let theme = TundraTheme::default();
        let main = ui::ShellFrameLayout::new(
            Rect::new(0, 0, width, height),
            None,
            &ui::RenderContext::default(),
        )
        .main;
        let max_scroll = settings_layout(main, &model).max_scroll_offset;
        assert!(max_scroll > 0);
        for offset in [0, 1, max_scroll] {
            model.scroll_offset = offset;
            let buttons = ui::components::ButtonFrame::new(None, None, &theme);
            let mut context =
                ui::RenderContext::from_theme(&theme, Default::default(), Default::default());
            context.buttons = Some(buttons.clone());
            let layout = settings_layout(main, &model);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| ui::render_settings_content(frame, &layout, &model, &context))
                .unwrap();
            assert!(!layout.fields.is_empty());
            for field in &layout.fields {
                assert_eq!(field.area.intersection(layout.detail), field.area);
                assert_eq!(
                    settings_hit_test(&layout, (field.area.x, field.area.y)),
                    Some(SettingsHitTarget::Field(field.field))
                );
                let rendered: String = (field.area.x..field.area.right())
                    .map(|x| terminal.backend().buffer()[(x, field.area.y)].symbol())
                    .collect();
                assert!(rendered.replace(' ', "").contains("确认可见"));
                assert!(!rendered.contains("组设置与中文长标题"));
            }
            assert!(
                buttons
                    .regions()
                    .iter()
                    .filter(|region| region.id.as_str().starts_with("settings.field."))
                    .all(|region| {
                        region.area.intersection(layout.detail) == region.area
                            && layout
                                .fields
                                .iter()
                                .any(|field| region.area.intersection(field.area) == region.area)
                    })
            );
        }
    }
}
