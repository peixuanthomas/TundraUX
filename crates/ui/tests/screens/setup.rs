use crate::composition as ui;
use crate::support::terminal_output;
use ratatui::{Terminal, backend::TestBackend, layout::Rect, style::Color};
use tundra_sdk::wizard::{
    Action, ActionKind, Choice, Event, Field, FieldKind, Page, Preview, Step,
};
use ui::{ColorCapability, RenderContext, RuntimeAsciiAssets, SetupViewModel, setup_layout};

#[path = "../support/setup.rs"]
mod sample;
use sample::sample_model;

const WINDOW: Rect = Rect::new(0, 0, 108, 20);

fn draw(terminal: &mut Terminal<TestBackend>, area: Rect, model: &SetupViewModel) {
    terminal
        .draw(|frame| ui::render_setup_content(frame, area, model, &RenderContext::default()))
        .unwrap();
}

#[test]
fn setup_rail_automation_shares_the_visible_row_above_the_keyboard() {
    let _messages = crate::role_messages::english();
    let mut model = sample_model("language-time");
    model.page.steps[1].complete = true;
    model.interaction.focused = Some("SetupReviewThemeFrame");
    model.interaction.page_offset = 2;
    let area = Rect::new(0, 1, WINDOW.width, 9);
    let layout = setup_layout(area, &model);
    let row = layout.field("SetupReviewThemeFrame");
    assert_eq!(row.height, 1);
    assert!(row.bottom() <= area.bottom());

    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, area, &model);
    let snapshot = capture.finish(terminal.backend().buffer());
    let mut controls = snapshot
        .nodes
        .iter()
        .filter(|node| node.id.contains("setup.step."));
    let theme = controls.next().unwrap();
    assert!(theme.id.ends_with("setup.step.theme-frame"));
    assert!(theme.actionable && theme.focused);
    assert_eq!(
        (
            theme.rect.x,
            theme.rect.y,
            theme.rect.width,
            theme.rect.height
        ),
        (row.x, row.y, row.width, row.height)
    );
    assert!(controls.next().is_none());
}

#[test]
fn wide_installed_language_names_use_scrollable_rows_at_minimum_size() {
    let _messages = crate::role_messages::english();
    let mut model = sample_model("language-time");
    let layout = setup_layout(WINDOW, &model);
    let bundled = layout.options("SetupLanguage");
    assert_eq!(bundled[0].y, bundled[1].y);

    let language = &mut model.page.fields[0];
    language.choices.extend((0..16).map(|index| Choice {
        value: format!("custom-{index:02}"),
        automation_id: format!("setup.language.{}", index + 2),
        label: format!("自定义界面语言资源包 {index:02}").into(),
        enabled: true,
    }));
    language.selected = language.choices.last().map(|choice| choice.value.clone());
    let layout = setup_layout(WINDOW, &model);
    assert!(layout.viewport.scrollbar.is_some());
    let options = layout.options("SetupLanguage");
    assert_eq!(options[2].y + 1, options[3].y);
    assert!(options.last().unwrap().is_empty());
    let footer = layout.field("SetupNext");
    assert!(footer.y >= layout.viewport.area.bottom());

    let mut interaction = model.interaction.clone();
    layout.ensure_focus_visible(&model, &mut interaction);
    model.interaction = interaction;
    let selected = model.page.fields[0].selected_index().unwrap();
    let layout = setup_layout(WINDOW, &model);
    let expected = layout.options("SetupLanguage")[selected];
    assert_eq!(layout.field("SetupNext"), footer);
    assert!(!expected.is_empty());

    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    let snapshot = capture.finish(terminal.backend().buffer());
    let id = model.page.fields[0].choices[selected]
        .automation_id
        .as_str();
    let language = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(id))
        .unwrap();
    assert_eq!(
        language.name,
        model.page.fields[0].choices[selected]
            .label
            .render_current()
    );
    assert!(language.actionable && language.focused && language.selected);
    assert_eq!(
        (
            language.rect.x,
            language.rect.y,
            language.rect.width,
            language.rect.height
        ),
        (expected.x, expected.y, expected.width, expected.height)
    );
}

#[test]
fn setup_time_shows_selected_zone_and_clock_and_linux_uses_the_system_zone() {
    let _messages = crate::role_messages::english();
    let mut model = sample_model("language-time");
    let layout = setup_layout(WINDOW, &model);
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    draw(&mut terminal, WINDOW, &model);
    let snapshot = capture.finish(terminal.backend().buffer());
    let timezone = model.page.field("SetupTimezone").unwrap();
    let index = timezone.selected_index().unwrap();
    let zone = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(&timezone.choices[index].automation_id))
        .unwrap();
    assert!(zone.selected);
    let field = layout.field_layout(timezone.id).unwrap();
    let expected = field.options[index - field.start];
    assert_eq!(
        (zone.rect.x, zone.rect.y, zone.rect.width, zone.rect.height),
        (expected.x, expected.y, expected.width, expected.height)
    );
    let output = terminal_output(&terminal);
    assert!(output.contains("Asia/Tokyo"));
    assert!(output.contains("16:42"));
    assert!(
        !snapshot
            .nodes
            .iter()
            .any(|node| node.id.ends_with("setup.back"))
    );

    let text = i18n::msg!("app-setup-system-timezone").into();
    if let Preview::Clock { system, zone, .. } = &mut model.page.preview {
        *system = true;
        *zone = text;
    }
    model.page.fields[1].choices.clear();
    assert!(!model.page.fields[1].enabled());
    assert!(
        setup_layout(WINDOW, &model)
            .options("SetupTimezone")
            .is_empty()
    );
    draw(&mut terminal, WINDOW, &model);
    let output = terminal_output(&terminal);
    assert!(output.contains(&i18n::tr!("app-setup-system-timezone")));
    assert!(!output.contains("Asia/Tokyo"));
}

#[test]
fn theme_and_footer_controls_fit_above_the_open_keyboard() {
    let _messages = crate::role_messages::english();
    let area = Rect::new(0, 1, 108, 9);
    let mut model = sample_model("theme-frame");
    let count = ascii_assets::color_schemes().len();
    model.page.fields[1].selected = Some(ascii_assets::color_schemes()[count - 1].id.clone());
    model
        .interaction
        .list_offsets
        .insert("SetupTheme", usize::MAX);
    model.interaction.focused = Some("SetupTheme");
    let layout = setup_layout(area, &model);
    let theme = layout.field_layout("SetupTheme").unwrap();
    assert_eq!(theme.visible_rows, 2);
    assert_eq!(theme.start + theme.visible_rows, count);
    assert!(layout.viewport.scrollbar.is_none());
    let track = theme.scroll.as_ref().unwrap().track;
    assert_eq!(track.height, 2);
    let target = layout.field("SetupNext");
    assert_eq!(target.bottom(), area.bottom());
    let expected = *layout.options("SetupTheme").last().unwrap();
    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, area, &model);
    let id = model.page.fields[1].choices[count - 1]
        .automation_id
        .as_str();
    let snapshot = capture.finish(terminal.backend().buffer());
    let selected = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(id))
        .unwrap();
    assert!(selected.enabled && selected.focused && selected.selected);
    assert_eq!(
        (
            selected.rect.x,
            selected.rect.y,
            selected.rect.width,
            selected.rect.height
        ),
        (expected.x, expected.y, expected.width, expected.height)
    );
    for id in [
        "setup.border.rounded",
        "setup.border.square",
        "setup.defaults",
        "setup.back",
        "setup.continue",
    ] {
        assert!(snapshot.nodes.iter().any(|node| node.id.ends_with(id)));
    }
}

#[test]
fn window_sample_uses_selected_border_and_classic_colors() {
    let _messages = crate::role_messages::english();
    let mut model = sample_model("theme-frame");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains('╭'));
    let appearance = model.page.appearance.as_mut().unwrap();
    appearance.square = true;
    appearance.full_color = false;
    let field = &mut model.page.fields[1];
    field.kind = FieldKind::Summary;
    field.choices.truncate(1);
    field.choices[0].enabled = false;
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains('┌'));
    assert!(!model.page.field("SetupTheme").unwrap().enabled());
    let context = ui::setup_render_context(&model, &RenderContext::default());
    assert_eq!(context.capabilities.color, ColorCapability::Ansi);
    assert!(
        terminal.backend().buffer().content().iter().all(|cell| {
            !matches!(cell.fg, Color::Rgb(..)) && !matches!(cell.bg, Color::Rgb(..))
        })
    );
}

#[test]
fn setup_preview_displays_the_session_colors_and_lock_note() {
    let _messages = crate::role_messages::english();
    let mut model = sample_model("theme-frame");
    model.preview_theme = Some(
        ui::TundraTheme::default_dark()
            .with_border_color(Color::Rgb(0x12, 0x34, 0x56))
            .with_accent_color(Color::Rgb(0xab, 0xcd, 0xef)),
    );
    model.page.fields[2]
        .choices
        .iter_mut()
        .for_each(|choice| choice.enabled = false);
    model.launch_note = Some("Set by launch options".into());
    let area = Rect::new(0, 0, 108, 28);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    draw(&mut terminal, area, &model);
    let output = terminal_output(&terminal);
    for expected in ["#123456", "#ABCDEF", "Set by launch options"] {
        assert!(output.contains(expected), "{expected}");
    }
}

#[test]
fn icon_preview_uses_ascii_without_a_native_renderer_and_keeps_image_choice_in_classic_colors() {
    let _messages = crate::role_messages::english();
    let assets = RuntimeAsciiAssets::load_default().unwrap();
    let mut model = sample_model("icons-motion");
    model.icon_assets = Some(assets);
    assert!(model.native_icon_previews_enabled());
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    assert!(!terminal_output(&terminal).contains('▀'));
    assert!(terminal_output(&terminal).contains("|_____|"));
    model.page.appearance.as_mut().unwrap().full_color = false;
    if let Preview::Icons { images, .. } = &mut model.page.preview {
        *images = false;
    }
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains("|_____|"));
    assert!(!model.native_icon_previews_enabled());
    assert_eq!(model.page.fields[0].selected.as_deref(), Some("image"));
    assert!(model.page.fields[0].choices[0].enabled);

    for message in [
        i18n::tr!("app-setup-images-unsupported"),
        i18n::tr!("app-setup-images-unresponsive"),
    ] {
        let field = &mut model.page.fields[0];
        field.selected = Some("ascii".into());
        field.choices[0].enabled = false;
        field.note = Some(message.clone().into());
        assert!(!model.native_icon_previews_enabled());
        let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
        draw(&mut terminal, WINDOW, &model);
        let snapshot = capture.finish(terminal.backend().buffer());
        let image = snapshot
            .nodes
            .iter()
            .find(|node| node.id.ends_with("setup.icons.image"))
            .unwrap();
        assert!(!image.enabled && !image.selected);
        assert!(terminal_output(&terminal).contains(&message));
    }
}

#[test]
fn a_second_wizard_uses_the_same_keyboard_and_pointer_layout() {
    use tundra_sdk::help::Key;
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let area = Rect::new(0, 0, width, height);
        let mut page = Page::new("backup", "Backup", "destination", "Choose a destination");
        page.steps = vec![
            Step {
                id: "destination",
                label: "Destination".into(),
                complete: false,
                review: None,
            },
            Step {
                id: "schedule",
                label: "Schedule".into(),
                complete: false,
                review: None,
            },
        ];
        page.fields.push(Field {
            id: "disk",
            label: "备份位置".into(),
            kind: FieldKind::List,
            choices: [
                ("local", "本地 e\u{301}"),
                ("offline", "离线"),
                ("archive", "Archive"),
            ]
            .into_iter()
            .map(|(id, label)| Choice {
                value: id.into(),
                label: label.into(),
                enabled: id != "offline",
                automation_id: format!("backup.disk.{id}"),
            })
            .collect(),
            selected: Some("local".into()),
            note: None,
        });
        page.actions.push(Action {
            id: "continue",
            automation_id: "backup.next",
            label: "Continue".into(),
            kind: ActionKind::Primary,
            command: Some("submit"),
            enabled: true,
        });
        let model = SetupViewModel::new(page);
        let layout = setup_layout(area, &model);
        let expected = Event::Choose {
            field: "disk",
            value: "archive".into(),
        };
        assert_eq!(
            model.keyboard_action("list", Key::Down, true, &layout),
            Some(ui::WizardInput::Event(expected.clone())),
        );
        assert_eq!(model.activate_focus(true), Some(Event::Invoke("continue")));
        let archive = layout
            .controls
            .iter()
            .find(|control| control.event == expected)
            .unwrap();
        assert_eq!(
            layout.button_at((archive.area.x, archive.area.y)),
            Some(archive)
        );
        let offline = layout
            .controls
            .iter()
            .find(|control| control.automation_id == "backup.disk.offline")
            .unwrap();
        assert!(!offline.enabled && !model.page.permits(&offline.event));
        let capture = ui::automation::FrameCapture::begin(area, "wizard");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        draw(&mut terminal, area, &model);
        let snapshot = capture.finish(terminal.backend().buffer());
        let node = snapshot
            .nodes
            .iter()
            .find(|node| node.id.ends_with("backup.disk.archive"))
            .unwrap();
        assert_eq!(
            (node.rect.x, node.rect.y, node.rect.width, node.rect.height),
            (
                archive.area.x,
                archive.area.y,
                archive.area.width,
                archive.area.height
            )
        );
    }
}
