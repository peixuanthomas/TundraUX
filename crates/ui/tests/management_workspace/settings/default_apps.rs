use super::{sample_model, ui};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use ui::automation::FrameCapture;
use ui::components::{
    FormDialog, FormField, InputEvent, Key, KeyModifiers, MouseButton, MouseInput, MouseKind,
};
use ui::{
    DefaultAppRow, DefaultAppsAction as Action, DefaultAppsLayout, DefaultAppsViewModel,
    RenderContext, SettingsCategory, SettingsField, SettingsHitTarget, SettingsViewModel,
    settings_hit_test, settings_layout,
};

fn page() -> SettingsViewModel {
    let mut model = sample_model();
    model.selected_category = SettingsCategory::DefaultApps;
    model.selected_field = SettingsField::FileAssociations;
    model.cards.clear();
    model.default_apps = Some(DefaultAppsViewModel {
        rows: [
            ("d.ts", "Editor", false),
            ("flac", "Music", false),
            ("html", "Browser", false),
            ("mp3", "mpv --no-video {file}", true),
            ("ts", "Editor", false),
            ("wav", "Music", false),
        ]
        .into_iter()
        .map(|(suffix, handler, modified)| DefaultAppRow {
            suffix: suffix.into(),
            handler: handler.into(),
            modified,
        })
        .collect(),
        writable: true,
        ..Default::default()
    });
    model
}

fn layout(model: &SettingsViewModel) -> DefaultAppsLayout {
    settings_layout(Rect::new(1, 2, 46, 16), model)
        .default_apps
        .unwrap()
}

fn send(model: &mut SettingsViewModel, event: InputEvent) -> Action {
    let layout = layout(model);
    model
        .default_apps
        .as_mut()
        .unwrap()
        .state
        .handle_event(event, &layout)
}

fn key(model: &mut SettingsViewModel, key: Key) -> Action {
    send(model, InputEvent::key(key))
}

fn click(model: &mut SettingsViewModel, id: &str) -> Action {
    let layout = layout(model);
    let action = layout
        .buttons
        .actions
        .iter()
        .find(|b| b.id.as_str() == id)
        .unwrap();
    send(
        model,
        InputEvent::mouse_down(MouseButton::Left, (action.area.x, action.area.y)),
    )
}

fn row(model: &mut SettingsViewModel, index: u16, modifiers: KeyModifiers) -> Action {
    let list = layout(model).list;
    send(
        model,
        InputEvent::mouse(
            MouseInput::down(list.x, list.y + index, MouseButton::Left).with_modifiers(modifiers),
        ),
    )
}

#[test]
fn search_enter_uses_the_exact_extension_then_app_or_command_matches() {
    for (query, expected) in [
        (".TS", "ts"),
        ("bRoWsEr", "html"),
        ("mpv --NO-video", "mp3"),
    ] {
        let mut model = page();
        assert!(model.default_apps.as_ref().unwrap().state.search_focused());
        for c in query.chars() {
            key(&mut model, Key::Char(c));
        }
        assert_eq!(
            key(&mut model, Key::Enter),
            Action::Edit(vec![expected.into()])
        );
    }
    let mut model = page();
    send(&mut model, InputEvent::Paste("none".into()));
    assert_eq!(layout(&model).total, 0);
    assert_eq!(key(&mut model, Key::Enter), Action::None);
    for id in ["select", "edit", "restore"] {
        assert_eq!(click(&mut model, id), Action::None);
    }
    key(&mut model, Key::Tab);
    assert_eq!(key(&mut model, Key::Enter), Action::Add);
    assert_eq!(key(&mut model, Key::Escape), Action::None);
    assert_eq!(layout(&model).total, 6);
    assert_eq!(key(&mut model, Key::BackTab), Action::Categories);
    assert_eq!(key(&mut model, Key::Escape), Action::Close);
}

#[test]
fn multi_selection_uses_suffix_ids_in_display_order_and_clears_on_filter_change() {
    let mut model = page();
    assert_eq!(
        row(&mut model, 1, KeyModifiers::NONE),
        Action::Edit(vec!["flac".into()])
    );
    assert_eq!(click(&mut model, "restore"), Action::None);
    row(&mut model, 3, KeyModifiers::CTRL);
    row(&mut model, 1, KeyModifiers::SHIFT);
    let batch: Vec<String> = ["flac", "html", "mp3"].map(String::from).into();
    assert_eq!(click(&mut model, "restore"), Action::Restore(batch.clone()));
    assert_eq!(click(&mut model, "edit"), Action::Edit(batch));
    let rows = &mut model.default_apps.as_mut().unwrap().rows;
    rows.remove(2);
    rows.reverse();
    assert_eq!(
        click(&mut model, "edit"),
        Action::Edit(vec!["mp3".into(), "flac".into()])
    );
    send(&mut model, InputEvent::Paste("music".into()));
    assert_eq!(layout(&model).total, 2);
    assert_eq!(click(&mut model, "edit"), Action::None);
    assert_eq!(click(&mut model, "restore"), Action::None);
    assert_eq!(row(&mut model, 1, KeyModifiers::NONE), Action::None);
    assert_eq!(click(&mut model, "edit"), Action::Edit(vec!["flac".into()]));
    click(&mut model, "select");
    assert_eq!(
        row(&mut model, 0, KeyModifiers::NONE),
        Action::Edit(vec!["wav".into()])
    );
}

#[test]
fn keyboard_can_reach_the_batch_actions_and_skip_disabled_buttons() {
    let mut model = page();
    send(&mut model, InputEvent::Paste("Music".into()));
    for keycode in [
        Key::Down,
        Key::Space,
        Key::Down,
        Key::Enter,
        Key::Tab,
        Key::Tab,
        Key::Tab,
    ] {
        assert_eq!(key(&mut model, keycode), Action::None);
    }
    assert_eq!(
        key(&mut model, Key::Enter),
        Action::Edit(vec!["flac".into(), "wav".into()])
    );
    key(&mut model, Key::Escape);
    assert_eq!(
        key(&mut model, Key::Enter),
        Action::Edit(vec!["wav".into()])
    );
    model.default_apps.as_mut().unwrap().state.reveal("mp3");
    for _ in 0..3 {
        key(&mut model, Key::Tab);
    }
    assert_eq!(
        key(&mut model, Key::Enter),
        Action::Restore(vec!["mp3".into()])
    );
}

#[test]
fn scroll_changes_the_visible_row_hit_without_retargeting_the_keyboard() {
    let mut model = page();
    model
        .default_apps
        .as_mut()
        .unwrap()
        .rows
        .extend((0..30).map(|i| DefaultAppRow {
            suffix: format!("ext{i}"),
            handler: "Editor".into(),
            modified: false,
        }));
    let before = layout(&model);
    let point = (before.list.x, before.list.y);
    let first_id = before.button_at(point).unwrap().id;
    assert_eq!(first_id.as_str(), "settings.default-apps.row.d.ts");
    send(
        &mut model,
        InputEvent::mouse(MouseInput::new(point.0, point.1, MouseKind::ScrollDown)),
    );
    let after = layout(&model);
    let track = after.scrollbar.unwrap();
    assert!(after.button_at((track.x - 1, track.y)).is_none());
    assert_ne!(after.button_at(point).unwrap().id, first_id);
    assert_eq!(
        key(&mut model, Key::Enter),
        Action::Edit(vec!["d.ts".into()])
    );
    model
        .default_apps
        .as_mut()
        .unwrap()
        .state
        .scroll_to(usize::MAX);
    let last = layout(&model);
    assert_eq!(last.offset + usize::from(last.list.height), last.total);
    assert_eq!(
        row(&mut model, last.list.height - 1, KeyModifiers::NONE),
        Action::Edit(vec!["ext29".into()])
    );
    key(&mut model, Key::Home);
    assert_eq!(layout(&model).offset, 0);
    key(&mut model, Key::PageDown);
    assert_eq!(layout(&model).offset, 1);
}

#[test]
fn read_only_and_open_form_block_all_background_edits() {
    let mut model = page();
    model.default_apps.as_mut().unwrap().writable = false;
    assert!(layout(&model).buttons.actions.iter().all(|a| !a.enabled));
    assert_eq!(key(&mut model, Key::Enter), Action::None);
    assert_eq!(row(&mut model, 3, KeyModifiers::NONE), Action::None);
    let apps = model.default_apps.as_mut().unwrap();
    apps.writable = true;
    let form = FormDialog::new(
        "associations",
        "Edit",
        vec![FormField::text("command", "Command", "mpv {file}")],
    );
    apps.form = Some(form.clone());
    assert_eq!(model.form_dialog().as_ref(), Some(&form));
    let area = Rect::new(1, 2, 46, 16);
    let page = settings_layout(area, &model);
    let list = page.default_apps.as_ref().unwrap();
    assert_eq!(list.form.as_ref().unwrap(), &form.layout(area));
    assert!(list.button_at((list.list.x, list.list.y)).is_none());
    assert_eq!(settings_hit_test(&page, (area.x, area.y)), None);
    let submit = page.overlay_apply.unwrap();
    assert_eq!(
        settings_hit_test(&page, (submit.x, submit.y)),
        Some(SettingsHitTarget::OverlayApply)
    );
    assert_eq!(key(&mut model, Key::Enter), Action::None);
    assert_eq!(click(&mut model, "add"), Action::None);
}

#[test]
fn bilingual_rows_actions_and_automation_share_the_compact_layout() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["en-US", "zh-CN"] {
        let locale = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _locale = i18n::enter_snapshot(std::sync::Arc::new(locale));
        for (width, color) in [46, 106].into_iter().flat_map(|width| {
            [ui::ColorCapability::TrueColor, ui::ColorCapability::Ansi].map(|color| (width, color))
        }) {
            let mut model = page();
            let command = format!("mpv --no-video {{file}} {}", "音乐".repeat(20));
            model.default_apps.as_mut().unwrap().rows[3].handler = command.clone();
            row(&mut model, 3, KeyModifiers::CTRL);
            let bounds = Rect::new(0, 0, width, 16);
            let page = settings_layout(bounds, &model);
            let apps = page.default_apps.as_ref().unwrap();
            assert!(apps.list.height >= 4);
            assert_eq!(apps.buttons.actions.len(), 4);
            let capture = FrameCapture::begin(bounds, "settings");
            capture.set_group("page", "page", bounds, false);
            let mut terminal = Terminal::new(TestBackend::new(width, 16)).unwrap();
            let context = RenderContext::from_theme(
                &ui::TundraTheme::default_dark(),
                Default::default(),
                ui::RenderCapabilities {
                    color,
                    ..Default::default()
                },
            );
            terminal
                .draw(|frame| ui::render_settings_content(frame, &page, &model, &context))
                .unwrap();
            let snapshot = capture.finish(terminal.backend().buffer());
            let node = |role: &str| {
                let suffix = format!("/settings.default-apps.{role}");
                snapshot
                    .nodes
                    .iter()
                    .find(|node| node.id.ends_with(&suffix))
                    .unwrap()
            };
            let selected = node("row.mp3");
            assert!(selected.name.contains(&command));
            assert!(selected.selected && selected.focused);
            assert_eq!(selected.role, "checkbox");
            assert_eq!(node("search").role, "textbox");
            for id in ["row.mp3", "search", "add", "select", "restore", "edit"] {
                let region = node(id);
                assert!(region.enabled);
                let point = (region.rect.x, region.rect.y);
                let button = apps.button_at(point).unwrap();
                assert!(region.id.ends_with(button.id.as_str()));
                assert_eq!(button.area.intersection(apps.area), button.area);
                assert_eq!(
                    settings_hit_test(&page, point),
                    Some(SettingsHitTarget::DefaultApps)
                );
            }
            let output = snapshot.lines.join("\n");
            for text in [
                "[x] .mp3",
                "mpv --no-video",
                "…",
                &i18n::tr!("ui-settings-default-apps-custom"),
                &i18n::tr!("ui-settings-default-apps-add"),
                &i18n::tr!("ui-settings-default-apps-restore"),
                &i18n::tr!("ui-settings-default-apps-edit"),
                &i18n::tr!("selection-count", count = 1),
                &i18n::tr!("selection-finish"),
            ] {
                assert!(output.contains(text), "missing {text:?} in\n{output}");
            }
        }
    }
}
