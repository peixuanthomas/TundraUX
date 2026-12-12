use crate::composition as ui;
use crate::support::terminal_output;
use ratatui::{Terminal, backend::TestBackend, layout::Rect, style::Color};
use ui::{
    BorderShape, ColorCapability, RenderContext, RuntimeAsciiAssets, SetupColorMode, SetupField,
    SetupIconSupport, SetupStep, SetupViewModel, setup_language_options, setup_layout,
    setup_timezone_options,
};

const WINDOW: Rect = Rect::new(0, 0, 108, 20);

fn sample_model(step: SetupStep) -> SetupViewModel {
    let timezones = setup_timezone_options();
    let selected_timezone_index = timezones
        .iter()
        .position(|zone| zone.id == "Asia/Tokyo")
        .unwrap();
    SetupViewModel {
        launch_note: None,
        locked_fields: Vec::new(),
        preview_theme: None,
        scroll_offset: 0,
        step,
        last_completed_step: None,
        languages: setup_language_options(),
        timezones,
        selected_language_index: 0,
        selected_timezone_index,
        timezone_window_start: selected_timezone_index.saturating_sub(2),
        focused_field: SetupField::Language,
        create_account: false,
        account_open: false,
        system_timezone: false,
        local_time: "16:42".into(),
        color_mode: SetupColorMode::Full,
        full_color_available: true,
        border_shape: BorderShape::Rounded,
        color_scheme: 0,
        theme_window_start: 0,
        icon_support: SetupIconSupport::Available,
        icon_assets: None,
        image_icons: true,
        reduced_motion: false,
        saving: false,
        error: None,
    }
}

fn draw(terminal: &mut Terminal<TestBackend>, area: Rect, model: &SetupViewModel) {
    terminal
        .draw(|frame| ui::render_setup_content(frame, area, model, &RenderContext::default()))
        .unwrap();
}

#[test]
fn ubuntu_setup_shows_system_timezone_and_both_paths_to_account_creation() {
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    let mut model = sample_model(SetupStep::LanguageTime);
    model.create_account = true;
    draw(&mut terminal, WINDOW, &model);
    let output = terminal_output(&terminal);
    assert!(output.contains(&i18n::tr!("ui-auth-device-timezone")));
    assert!(output.contains(&i18n::tr!("ui-auth-account")));
    assert!(output.contains(&i18n::tr!("ui-auth-default-account")));
    model.step = SetupStep::IconsMotion;
    draw(&mut terminal, WINDOW, &model);
    let output = terminal_output(&terminal);
    assert!(output.contains(&i18n::tr!("ui-auth-next-account")));
    assert!(!output.contains(&i18n::tr!("ui-auth-open-home")));
}

#[test]
fn ubuntu_account_step_highlights_four_and_hides_other_controls() {
    let mut model = sample_model(SetupStep::IconsMotion);
    model.create_account = true;
    model.account_open = true;
    model.icon_assets = Some(RuntimeAsciiAssets::load_default().unwrap());
    assert!(!model.native_icon_previews_enabled());
    let theme = ui::setup_render_context(&model, &RenderContext::default()).theme;
    for area in [WINDOW, Rect::new(0, 0, WINDOW.width, 9)] {
        let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
        let capture = ui::automation::FrameCapture::begin(area, "setup");
        draw(&mut terminal, area, &model);
        let output = terminal_output(&terminal);
        assert!(output.contains("04 "));
        assert!(!output.contains("03 "));
        assert!(!output.contains("F10"));
        assert!(!output.contains("|_____|"));
        let buffer = terminal.backend().buffer();
        let digit = buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "4")
            .unwrap();
        assert_eq!(digit.bg, theme.selected_row_background());
        assert_eq!(digit.fg, theme.accent);
        assert!(
            capture
                .finish(buffer)
                .nodes
                .iter()
                .all(|node| !node.actionable)
        );
    }
}

#[test]
fn setup_rail_automation_shares_the_visible_row_above_the_keyboard() {
    let mut model = sample_model(SetupStep::LanguageTime);
    model.last_completed_step = Some(SetupStep::ThemeFrame);
    model.focused_field = SetupField::ReviewThemeFrame;
    model.scroll_offset = 2;
    let area = Rect::new(0, 1, WINDOW.width, 9);
    let layout = setup_layout(area, &model);
    let row = layout.field(SetupField::ReviewThemeFrame);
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
    let mut model = sample_model(SetupStep::LanguageTime);
    let layout = setup_layout(WINDOW, &model);
    let bundled = layout.options(SetupField::Language);
    assert_eq!(bundled[0].y, bundled[1].y);

    model
        .languages
        .extend((0..16).map(|index| ui::SetupLanguageOption {
            code: format!("custom-{index:02}"),
            label: format!("自定义界面语言资源包 {index:02}"),
        }));
    model.selected_language_index = model.languages.len() - 1;
    let layout = setup_layout(WINDOW, &model);
    assert!(layout.viewport.scrollbar.is_some());
    let options = layout.options(SetupField::Language);
    assert_eq!(options[2].y + 1, options[3].y);
    assert!(options.last().unwrap().is_empty());
    let footer = layout.field(SetupField::Next);
    assert!(footer.y >= layout.viewport.area.bottom());

    let selected = model.selected_language_index;
    let row = layout.unclipped_language_row(selected);
    model.scroll_offset = row.bottom() - layout.viewport.area.height;
    let layout = setup_layout(WINDOW, &model);
    let expected = layout.options(SetupField::Language)[selected];
    assert_eq!(layout.field(SetupField::Next), footer);
    assert!(!expected.is_empty());

    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    let snapshot = capture.finish(terminal.backend().buffer());
    let id = model.button_id(SetupField::Language, selected);
    let language = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(&id))
        .unwrap();
    assert_eq!(language.name, model.languages[selected].label);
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
    let mut model = sample_model(SetupStep::LanguageTime);
    let layout = setup_layout(WINDOW, &model);
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    draw(&mut terminal, WINDOW, &model);
    let snapshot = capture.finish(terminal.backend().buffer());
    let zone = snapshot
        .nodes
        .iter()
        .find(|node| {
            node.id
                .ends_with(&model.button_id(SetupField::Timezone, model.selected_timezone_index))
        })
        .unwrap();
    assert!(zone.selected);
    let expected =
        layout.options(SetupField::Timezone)[model.selected_timezone_index - layout.timezone_start];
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

    model.system_timezone = true;
    assert!(!model.field_enabled(SetupField::Timezone));
    assert!(
        setup_layout(WINDOW, &model)
            .options(SetupField::Timezone)
            .is_empty()
    );
    draw(&mut terminal, WINDOW, &model);
    let output = terminal_output(&terminal);
    assert!(output.contains(&i18n::tr!("ui-auth-system-timezone")));
    assert!(!output.contains("Asia/Tokyo"));
}

#[test]
fn theme_and_footer_controls_fit_above_the_open_keyboard() {
    let area = Rect::new(0, 1, 108, 9);
    let mut model = sample_model(SetupStep::ThemeFrame);
    let count = ascii_assets::color_schemes().len();
    model.color_scheme = count - 1;
    model.theme_window_start = usize::MAX;
    model.focused_field = SetupField::Theme;
    let layout = setup_layout(area, &model);
    assert_eq!(layout.theme_visible_rows, 2);
    assert_eq!(layout.theme_start + layout.theme_visible_rows, count);
    assert!(layout.viewport.scrollbar.is_none());
    let track = layout.theme_scrollbar.unwrap();
    assert_eq!(track.height, 2);
    let target = layout.field(SetupField::Next);
    assert_eq!(target.bottom(), area.bottom());
    let expected = *layout.options(SetupField::Theme).last().unwrap();
    let capture = ui::automation::FrameCapture::begin(WINDOW, "setup");
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, area, &model);
    let id = model.button_id(SetupField::Theme, model.color_scheme);
    let snapshot = capture.finish(terminal.backend().buffer());
    let selected = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(&id))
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
    let mut model = sample_model(SetupStep::ThemeFrame);
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains('╭'));
    model.border_shape = BorderShape::Square;
    model.color_mode = SetupColorMode::Classic;
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains('┌'));
    assert!(!model.field_enabled(SetupField::Theme));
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
    let mut model = sample_model(SetupStep::ThemeFrame);
    model.preview_theme = Some(
        ui::TundraTheme::default_dark()
            .with_border_color(Color::Rgb(0x12, 0x34, 0x56))
            .with_accent_color(Color::Rgb(0xab, 0xcd, 0xef)),
    );
    model.locked_fields = vec![SetupField::Border];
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
    let assets = RuntimeAsciiAssets::load_default().unwrap();
    let mut model = sample_model(SetupStep::IconsMotion);
    model.icon_assets = Some(assets);
    assert!(model.native_icon_previews_enabled());
    let mut terminal = Terminal::new(TestBackend::new(WINDOW.width, WINDOW.height)).unwrap();
    draw(&mut terminal, WINDOW, &model);
    assert!(!terminal_output(&terminal).contains('▀'));
    assert!(terminal_output(&terminal).contains("|_____|"));
    model.color_mode = SetupColorMode::Classic;
    draw(&mut terminal, WINDOW, &model);
    assert!(terminal_output(&terminal).contains("|_____|"));
    assert!(!model.native_icon_previews_enabled());
    assert!(model.image_icons && model.option_enabled(SetupField::Icons, 0));

    for (support, message) in [
        (
            SetupIconSupport::Unsupported,
            i18n::tr!("ui-auth-images-unsupported"),
        ),
        (
            SetupIconSupport::Unresponsive,
            i18n::tr!("ui-auth-images-unresponsive"),
        ),
    ] {
        model.icon_support = support;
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
