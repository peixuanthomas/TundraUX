use super::*;

fn session() -> ShellSession {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    while state.notification_dismiss_active_modal_without_response() {}
    state.enter_screen(ShellScreen::CommandLine);
    state
}

#[test]
fn closed_keyboard_entry_uses_bottom_right_without_covering_page_content() {
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let mut state = session();
        state.terminal_size = (width, height);
        let bounds = Rect::new(0, 0, width, height);
        let base = ui::ShellFrameLayout::new(
            bounds,
            state.status_time_button_label().as_deref(),
            &ui::RenderContext::default(),
        )
        .with_back_button(true, state.back_action())
        .with_help_button(state.help_button_available());
        let layout = state.input_keyboard_content_layout(base);
        let launcher = state.keyboard_launcher_area().unwrap();
        assert_eq!(layout.keyboard_launcher, Some(launcher));
        assert_eq!((launcher.right(), launcher.bottom()), (width, height));
        assert!(layout.main.intersection(launcher).is_empty());
        assert_eq!(layout.main, Rect::new(0, 1, width, height - 2));
        assert_eq!(layout.status_message, base.status_message);
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
        let shown = state.input_keyboard_content_layout(base);
        assert_eq!(shown.main.y, 1);
        assert_eq!(
            shown.main.bottom(),
            state.input_keyboard_layout().keyboard.y
        );
        assert!(shown.status_message.is_some());
        assert_eq!(shown.time_button, layout.time_button);
        assert!(
            shown
                .main
                .intersection(state.keyboard_launcher_area().unwrap())
                .is_empty()
        );
    }
}

#[test]
fn first_run_keyboard_navigates_setup_at_minimum_size() {
    let mut state = session();
    state.terminal_size = (108, 20);
    state.set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    state.refresh_hit_map();
    let initial = state.to_setup_view_model();
    assert_eq!(initial.page.step, "language-time");
    assert!(initial.page.field("SetupLanguage").unwrap().choices.len() >= 2);

    let launcher = state.keyboard_launcher_area().unwrap();
    let point = (launcher.x, launcher.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    state.refresh_hit_map();
    assert!(state.input_keyboard_open());
    assert_eq!(
        state.touch_main().bottom(),
        state.input_keyboard_layout().keyboard.y
    );

    assert!(click(&mut state, Action::Functions).is_none());
    let arrow = if initial
        .page
        .field("SetupLanguage")
        .unwrap()
        .selected_index()
        .unwrap()
        == 0
    {
        Action::Down
    } else {
        Action::Up
    };
    let input = click(&mut state, arrow).unwrap();
    state.apply_input(input);
    assert_ne!(
        initial
            .page
            .field("SetupLanguage")
            .unwrap()
            .selected_index()
            .unwrap(),
        state
            .to_setup_view_model()
            .page
            .field("SetupLanguage")
            .unwrap()
            .selected_index()
            .unwrap()
    );
    let input = click(&mut state, Action::Function(10)).unwrap();
    state.apply_input(input);
    assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
    assert!(state.input_keyboard_open());

    assert!(click(&mut state, Action::Letters).is_none());
    assert!(click(&mut state, Action::Shift).is_none());
    let input = click(&mut state, Action::Tab).unwrap();
    state.apply_input(input);
    assert_eq!(
        state.focused_component(),
        ShellComponent::Wizard("SetupReviewLanguageTime")
    );
    assert!(state.screen_keyboard.modifiers.shift);
    assert!(click(&mut state, Action::Shift).is_none());
    let input = click(&mut state, Action::Enter).unwrap();
    state.apply_input(input);
    assert_eq!(state.to_setup_view_model().page.step, "language-time");

    assert!(click(&mut state, Action::ToggleKeyboard).is_none());
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    state.refresh_hit_map();
    assert!(!state.input_keyboard_open());
    assert_eq!(state.touch_main(), Rect::new(0, 0, 108, 19));
}

#[test]
fn app_host_keyboard_keeps_bottom_keys_inside_the_window_content() {
    use super::window_launch::{WindowApplication, WindowOwner};

    for (width, height, authorization) in [
        (46, 16, false),
        (46, 44, false),
        (59, 16, false),
        (46, 16, true),
        (106, 16, false),
        (118, 32, false),
        (178, 46, false),
        (106, 16, true),
    ] {
        let mut state = session();
        state.window_owner = WindowOwner::View(WindowApplication::CommandLine);
        state.terminal_size = (width, height + 2);
        let content = Rect::new(0, 1, width, height);
        let (tx, _rx) = std::sync::mpsc::channel();
        if authorization {
            state
                .begin_auto_admin("Keyboard input".into(), false, tx)
                .unwrap();
        }
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));

        let layout = state.input_keyboard_layout();
        if authorization {
            assert!(!layout.usable);
            assert!(!layout.hint.is_empty());
            assert_eq!(layout.hint.intersection(content), layout.hint);
        } else {
            assert!(layout.usable);
            assert_eq!(layout.keyboard.bottom(), content.bottom());
            assert_eq!(layout.bordered_buttons, height == 46);
            for action in [Action::Paste, Action::Space, Action::ToggleKeyboard] {
                let area = layout
                    .buttons
                    .iter()
                    .find(|key| key.action == action)
                    .unwrap()
                    .area;
                assert_eq!(area.intersection(content), area);
            }
            state.text_clipboard().write("中文".into()).unwrap();
            assert_eq!(
                click(&mut state, Action::Paste),
                Some(InputEvent::Paste("中文".into()))
            );
            assert_eq!(
                click(&mut state, Action::Letter('q')),
                Some(InputEvent::Key(KeyInput::new(InputKey::Char('q'))))
            );
        }
        let hide = state.keyboard_launcher_area().unwrap();
        assert_eq!(hide.bottom(), content.bottom());
        let bottom_right = (hide.right() - 1, hide.bottom() - 1);
        route(
            &mut state,
            InputEvent::mouse_down(PointerButton::Left, bottom_right),
        );
        route(
            &mut state,
            InputEvent::mouse_up(PointerButton::Left, bottom_right),
        );
        assert!(!state.input_keyboard_open());
    }
}

#[test]
fn explorer_and_editor_keyboard_follow_page_and_field_changes() {
    let mut state = session();
    state.enter_screen(ShellScreen::Explorer);
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    assert_eq!(
        state.pages.explorer.explorer_input_mode,
        ExplorerInputMode::Search
    );
    assert!(state.input_keyboard_open());
    state.pages.explorer.explorer_input_mode = ExplorerInputMode::Rename;
    state.sync_input_keyboard();
    assert!(!state.input_keyboard_open());
    state.enter_screen(ShellScreen::Editor);
    assert!(state.keyboard_launcher_area().is_some());
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    let region = state.input_keyboard_layout().buttons[0].region();
    state.screen_keyboard.pressed = Some((region, Instant::now()));
    state.open_edit_search(false);
    state.sync_input_keyboard();
    assert!(state.screen_keyboard.pressed.is_none());
    assert!(state.input_keyboard_open());
    state.help_open = true;
    state.sync_input_keyboard();
    assert!(state.keyboard_launcher_area().is_none());
}

#[test]
fn clock_dialog_focuses_text_when_opening_the_keyboard() {
    let mut state = session();
    state.enter_screen(ShellScreen::Clock);
    state.pages.clock.clock_create_state = Some(ClockCreateState {
        focus: ui::ClockCreateDialogFocus::Cancel,
        ..Default::default()
    });
    state.sync_input_keyboard();
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    let event = click(&mut state, Action::Character('1')).unwrap();
    state.apply_input(event);
    assert_eq!(
        state
            .pages
            .clock
            .clock_create_state
            .as_ref()
            .unwrap()
            .input
            .values[0],
        1
    );
}

#[test]
fn keyboard_reads_custom_page_phase_times() {
    let mut state = session();
    let mut appearance = storage::AppearanceConfig::default();
    appearance.animation_timings.page = [200, 100, 100];
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetActiveAppearance(Some(appearance)),
        Instant::now(),
    );
    state.interaction.pointer_motion = true;
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::default());
    state.advance_input_keyboard(ui::MotionFrame {
        now: Duration::from_millis(100),
        ..Default::default()
    });
    assert_eq!(state.screen_keyboard.visibility, 100);
    assert!(!state.advance_input_keyboard(ui::MotionFrame {
        now: Duration::from_millis(400),
        ..Default::default()
    }));
    assert_eq!(state.screen_keyboard.visibility, 1_000);
}

#[test]
fn keyboard_animation_reverses_without_jumping_and_honors_speed_and_reduced_motion() {
    let frame = |millis, speed| ui::MotionFrame {
        now: Duration::from_millis(millis),
        animation_speed_percent: speed,
        ..Default::default()
    };
    for speed in [50, 100, 200] {
        let mut state = session();
        state.interaction.pointer_motion = true;
        let original = state.command_line_input_area();
        state.toggle_input_keyboard();
        assert!(state.advance_input_keyboard(frame(0, speed)));
        assert_eq!(state.screen_keyboard.visibility, 0);
        let halfway = 110 * 100 / u64::from(speed);
        assert!(state.advance_input_keyboard(frame(halfway, speed)));
        let opening = state.screen_keyboard.visibility;
        assert!(opening > 0 && opening < 1_000);
        let area = state.input_keyboard_layout().buttons[0].region();
        state.toggle_input_keyboard();
        state.advance_input_keyboard(frame(halfway, speed));
        assert_eq!(state.screen_keyboard.visibility, opening);
        state.screen_keyboard.pressed = Some((area, Instant::now()));
        assert!(state.advance_input_keyboard(frame(halfway * 2, speed)));
        let closing = state.screen_keyboard.visibility;
        assert!(closing > 0 && closing < opening);
        assert!(state.screen_keyboard.pressed.is_none());
        state.toggle_input_keyboard();
        state.advance_input_keyboard(frame(halfway * 2, speed));
        assert_eq!(state.screen_keyboard.visibility, closing);
        assert!(!state.advance_input_keyboard(frame(halfway * 4, speed)));
        assert_eq!(state.screen_keyboard.visibility, 1_000);
        state.toggle_input_keyboard();
        assert!(!state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::from_secs(2))));
        assert_eq!(state.screen_keyboard.visibility, 0);
        assert_eq!(state.command_line_input_area(), original);
        assert!(!state.advance_input_keyboard(frame(2_001, speed)));
    }
}

fn route(state: &mut ShellSession, input: InputEvent) -> Option<InputEvent> {
    state.route_screen_keyboard_input(input, Instant::now())
}

#[test]
fn shared_keyboard_launcher_opens_and_closes_with_mouse_or_touch_in_each_input_context() {
    for context in [
        "cli",
        "aa",
        "search",
        "management_form",
        "editor_form",
        "browser",
    ] {
        for hover in [false, true] {
            let mut state = session();
            let (tx, _rx) = std::sync::mpsc::channel();
            match context {
                "aa" => {
                    state
                        .begin_auto_admin("Keyboard input".into(), false, tx)
                        .unwrap();
                }
                "search" | "management_form" => state.enter_screen(ShellScreen::Management),
                "editor_form" => state.enter_screen(ShellScreen::Editor),
                "browser" => {
                    state.enter_screen(ShellScreen::Browser);
                    state
                        .pages
                        .browser
                        .view
                        .panel_to(ui::browser::Panel::Web, ui::browser::Control::Address);
                }
                _ => {}
            }
            if context.ends_with("form") {
                state.config_form(
                    "open",
                    String::new(),
                    vec![platform::management::ManagementField {
                        id: "path".into(),
                        label: "Path".into(),
                        ..Default::default()
                    }],
                );
            }
            for open in [true, false] {
                let area = state.keyboard_launcher_area().unwrap();
                let point = (area.right() - 1, area.bottom() - 1);
                if !open {
                    let keyboard = state.input_keyboard_layout();
                    let hide = keyboard
                        .buttons
                        .iter()
                        .find(|button| button.action == ui::ScreenKeyboardAction::ToggleKeyboard)
                        .unwrap();
                    assert_eq!(area, hide.area);
                    assert_eq!(state.button_at(point), Some(hide.region()));
                    assert_eq!(
                        area.height,
                        keyboard
                            .buttons
                            .iter()
                            .find(|button| button.action == ui::ScreenKeyboardAction::Letter('q'))
                            .unwrap()
                            .area
                            .height
                    );
                }
                if hover {
                    route(&mut state, InputEvent::mouse_moved(point));
                }
                route(
                    &mut state,
                    InputEvent::mouse_down(PointerButton::Left, point),
                );
                assert_ne!(state.input_keyboard_open(), open);
                route(&mut state, InputEvent::mouse_up(PointerButton::Left, point));
                assert_eq!(
                    state.input_keyboard_open(),
                    open,
                    "{context}, hover={hover}"
                );
                state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
            }
        }
    }
}

#[test]
fn rapid_keyboard_clicks_keep_small_movements_inside_each_key() {
    for auto_admin in [false, true] {
        for hover in [false, true] {
            let mut state = session();
            let (responses, inputs) = std::sync::mpsc::channel();
            if auto_admin {
                state
                    .begin_auto_admin("Keyboard input".into(), false, responses)
                    .unwrap();
            }
            state.toggle_input_keyboard();
            state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
            let platform = platform::native_platform();
            let start = Instant::now();
            let mut keys = Vec::new();
            // No redraw or delay between clicks; touch also works without hover.
            for (index, letter) in ['a', 's', 's', 'd'].into_iter().enumerate() {
                let area = state
                    .input_keyboard_layout()
                    .buttons
                    .into_iter()
                    .find(|button| button.action == Action::Letter(letter))
                    .unwrap()
                    .area;
                assert!(area.width > 1);
                let point = (area.x, area.y);
                let moved = (area.x + 1, area.y);
                let at = start + Duration::from_millis(index as u64 * 30);
                let mut events = Vec::new();
                if hover {
                    events.push(InputEvent::mouse_moved(point));
                }
                events.push(InputEvent::mouse_down(PointerButton::Left, point));
                if index > 0 {
                    events.push(InputEvent::mouse_drag(PointerButton::Left, point));
                    events.push(InputEvent::mouse_drag(PointerButton::Left, moved));
                }
                events.push(InputEvent::mouse_up(PointerButton::Left, moved));
                for event in events {
                    if let Some(InputEvent::Key(key)) =
                        state.prepare_input(event, platform.as_ref(), at)
                    {
                        keys.push(key);
                    }
                }
                assert!(state.screen_keyboard.pressed.is_none());
                assert!(state.interaction.button_capture.is_none());
            }
            if auto_admin {
                let bytes: Vec<_> = inputs
                    .try_iter()
                    .flat_map(|input| match input {
                        platform::management::OperationInput::Terminal { bytes } => bytes,
                        _ => Vec::new(),
                    })
                    .collect();
                assert_eq!(bytes, b"assd", "hover={hover}");
                assert!(keys.is_empty());
            } else {
                assert_eq!(
                    keys,
                    ['a', 's', 's', 'd'].map(|letter| KeyInput::new(InputKey::Char(letter))),
                    "hover={hover}"
                );
            }
        }
    }
}

fn click(state: &mut ShellSession, action: Action) -> Option<InputEvent> {
    let area = state
        .input_keyboard_layout()
        .buttons
        .into_iter()
        .find(|button| button.action == action)
        .unwrap()
        .area;
    let point = (area.x, area.y);
    assert!(route(state, InputEvent::mouse_down(PointerButton::Left, point)).is_none());
    route(state, InputEvent::mouse_up(PointerButton::Left, point))
}

#[test]
fn browser_keyboard_types_into_the_address_and_releases_no_key_into_a_new_page() {
    use std::sync::Arc;
    use ui::browser::{Control, Panel};

    for size in [(108, 20), (120, 36), (180, 50)] {
        let mut state = session();
        state.terminal_size = size;
        state.enter_screen(ShellScreen::Browser);
        let view = &mut state.pages.browser.view;
        view.panel_to(Panel::Web, Control::Address);
        view.engine.running = true;
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
        let event = click(&mut state, Action::Letter('q')).unwrap();
        state.apply_input(event);
        assert_eq!(state.pages.browser.view.address.value(), "q");

        for graphics in [false, true] {
            let view = &mut state.pages.browser.view;
            view.image_support = true;
            view.graphics_override = Some(graphics);
            view.focus = if graphics {
                Control::Canvas
            } else {
                Control::Row(0)
            };
            view.editing = (!graphics).then_some(1);
            state.sync_input_keyboard();
            assert!(!state.input_keyboard_open());
            state.toggle_input_keyboard();
            state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
            let button = state
                .input_keyboard_layout()
                .buttons
                .into_iter()
                .find(|b| b.action == Action::Letter('q'))
                .unwrap()
                .area;
            let point = (button.x, button.y);
            assert!(
                route(
                    &mut state,
                    InputEvent::mouse_down(PointerButton::Left, point)
                )
                .is_none()
            );
            assert!(state.input_keyboard_open());
            Arc::make_mut(&mut state.pages.browser.view.page).document += 1;
            state.sync_input_keyboard();
            assert!(!state.input_keyboard_open());
            assert!(state.screen_keyboard.pressed.is_none());
            let release = InputEvent::mouse_up(PointerButton::Left, point);
            assert_eq!(route(&mut state, release.clone()), Some(release));
        }
    }
}

#[test]
fn compact_sections_keep_modifiers_and_emit_navigation_keys_without_typing_the_switch() {
    let mut state = session();
    state.terminal_size = (80, 32);
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    assert!(click(&mut state, Action::LeftCtrl).is_none());
    assert!(click(&mut state, Action::Functions).is_none());
    for (action, key) in [
        (Action::Insert, InputKey::Insert),
        (Action::Delete, InputKey::Delete),
        (Action::Home, InputKey::Home),
        (Action::End, InputKey::End),
        (Action::PageUp, InputKey::PageUp),
        (Action::PageDown, InputKey::PageDown),
        (Action::Up, InputKey::Up),
        (Action::Down, InputKey::Down),
        (Action::Left, InputKey::Left),
        (Action::Right, InputKey::Right),
        (Action::Function(12), InputKey::F(12)),
    ] {
        let Some(InputEvent::Key(event)) = click(&mut state, action) else {
            panic!("{action:?}");
        };
        assert_eq!(event.key, key);
        assert!(event.modifiers.is_control());
    }
    assert!(click(&mut state, Action::Letters).is_none());
    let Some(InputEvent::Key(event)) = click(&mut state, Action::Letter('q')) else {
        panic!();
    };
    assert_eq!(event.key, InputKey::Char('q'));
    assert!(event.modifiers.is_control());
    state.terminal_size = (180, 48);
    assert!(!state.input_keyboard_layout().compact);
    assert!(
        state
            .input_keyboard_layout()
            .buttons
            .iter()
            .any(|key| key.action == Action::Up)
    );
}

#[test]
fn keyboard_paste_reads_shared_text_and_leaves_an_empty_clipboard_untouched() {
    let mut state = session();
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    for _ in 0..3 {
        assert_eq!(click(&mut state, Action::Paste), None);
        assert!(state.status().contains("No text to paste"));
        assert!(state.input_keyboard_open());
    }
    state
        .text_clipboard()
        .write("中文\nnormal text".into())
        .unwrap();
    assert_eq!(
        click(&mut state, Action::Paste),
        Some(InputEvent::Paste("中文\nnormal text".into())),
    );
    assert!(matches!(
        click(&mut state, Action::Letter('a')),
        Some(InputEvent::Key(_))
    ));
}

#[test]
fn command_line_launcher_resizes_content_and_generates_real_modified_keys() {
    let mut state = session();
    let physical = InputEvent::Key(KeyInput::with_modifiers(
        InputKey::Char('K'),
        InputModifiers::CTRL_SHIFT,
    ));
    assert_eq!(route(&mut state, physical.clone()), Some(physical));
    assert!(!state.input_keyboard_open());
    let original = state.command_line_input_area().unwrap();
    let area = state.keyboard_launcher_area().unwrap();
    route(
        &mut state,
        InputEvent::mouse_down(PointerButton::Left, (area.x, area.y)),
    );
    assert!(!state.input_keyboard_open());
    route(
        &mut state,
        InputEvent::mouse_up(PointerButton::Left, (area.x, area.y)),
    );
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    let smaller = state.command_line_input_area().unwrap();
    assert!(smaller.height < original.height);
    assert!(smaller.bottom() <= state.input_keyboard_layout().keyboard.y);
    click(&mut state, Action::Shift);
    assert_eq!(
        click(&mut state, Action::Letter('a')),
        Some(InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Char('A'),
            ui::KeyModifiers::SHIFT
        )))
    );
    assert_eq!(
        click(&mut state, Action::Tab),
        Some(InputEvent::Key(KeyInput::with_modifiers(
            InputKey::BackTab,
            ui::KeyModifiers::SHIFT
        )))
    );
    click(&mut state, Action::Shift);
    click(&mut state, Action::LeftCtrl);
    assert_eq!(
        click(&mut state, Action::Letter('c')),
        Some(InputEvent::Key(KeyInput::with_modifiers(
            InputKey::Char('c'),
            ui::KeyModifiers::CTRL
        )))
    );
    let area = state.keyboard_launcher_area().unwrap();
    route(
        &mut state,
        InputEvent::mouse_down(PointerButton::Left, (area.x, area.y)),
    );
    route(
        &mut state,
        InputEvent::mouse_up(PointerButton::Left, (area.x, area.y)),
    );
    state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
    assert!(!state.input_keyboard_open());
    assert_eq!(state.command_line_input_area().unwrap(), original);
    assert_eq!(
        state.screen_keyboard.modifiers,
        ScreenKeyboardModifiers::default()
    );
}

#[test]
fn keyboard_cancels_clicks_on_drag_resize_focus_loss_timeout_and_page_change() {
    for cancel in 0..9 {
        let mut state = session();
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(std::time::Duration::ZERO));
        let layout = state.input_keyboard_layout();
        let area = layout
            .buttons
            .iter()
            .find(|button| button.action == Action::Letter('a'))
            .unwrap()
            .area;
        route(
            &mut state,
            InputEvent::mouse_down(PointerButton::Left, (area.x, area.y)),
        );
        match cancel {
            0 => {
                route(&mut state, InputEvent::mouse_moved((0, 0)));
            }
            1 => {
                route(
                    &mut state,
                    InputEvent::Resize {
                        width: 100,
                        height: 30,
                    },
                );
            }
            2 => {
                route(&mut state, InputEvent::FocusLost);
            }
            3 => {
                state.poll_input_keyboard(Instant::now() + Duration::from_secs(1));
            }
            4 => {
                state.enter_screen(ShellScreen::Launcher);
                state.sync_input_keyboard();
            }
            5 => {
                route(
                    &mut state,
                    InputEvent::mouse_drag(PointerButton::Left, (0, 0)),
                );
                route(
                    &mut state,
                    InputEvent::mouse_drag(PointerButton::Left, (area.x, area.y)),
                );
            }
            6 => {
                route(
                    &mut state,
                    InputEvent::mouse_scroll(ScrollDirection::Down, (area.x, area.y)),
                );
            }
            7 => {
                route(
                    &mut state,
                    InputEvent::mouse_down(PointerButton::Right, (area.x, area.y)),
                );
            }
            _ => {
                route(
                    &mut state,
                    InputEvent::mouse_drag(PointerButton::Right, (area.x, area.y)),
                );
            }
        }
        let input = route(
            &mut state,
            InputEvent::mouse_up(PointerButton::Left, (area.x, area.y)),
        );
        assert!(!matches!(input, Some(InputEvent::Key(_))));
        assert!(state.screen_keyboard.pressed.is_none());
    }
}

#[test]
fn keyboard_closes_for_an_overlay_and_never_reappears_for_a_different_page() {
    let mut state = session();
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(std::time::Duration::ZERO));
    use tundra_sdk::App;
    let mut command = crate::process_host::registry::Entry::CommandLine
        .model::<tundra_sdk::terminal::TerminalTemplate>();
    command.request_close();
    state.show_command_line_close_confirmation(
        state.active_page_id(),
        command.page().close.unwrap().clone(),
    );
    state.sync_input_keyboard();
    assert!(!state.input_keyboard_open());
    while state.notification_dismiss_active_modal_without_response() {}
    state.sync_input_keyboard();
    assert!(!state.input_keyboard_open());
    state.toggle_input_keyboard();
    state.advance_input_keyboard(ui::MotionFrame::reduced(std::time::Duration::ZERO));
    state.enter_new_page(ShellScreen::CommandLine);
    state.sync_input_keyboard();
    assert!(!state.input_keyboard_open());
}

#[test]
fn physical_f1_opens_help_and_dismisses_the_screen_keyboard() {
    let mut state = session();
    state.enter_screen(ShellScreen::Launcher);
    state.pages.launcher.search.set_focused(true);
    state.toggle_input_keyboard();
    assert!(state.input_keyboard_open());
    state.apply_input(InputEvent::key(InputKey::F(1)));
    state.sync_input_keyboard();
    assert!(!state.input_keyboard_open());
    assert!(state.help_open);
    state.apply_input(InputEvent::key(InputKey::Char('a')));
    state.apply_input(InputEvent::Paste("covered".into()));
    assert_eq!(state.pages.launcher.search.value(), "");
    assert!(state.help_open);
}

#[test]
fn moving_keycaps_do_not_activate_from_a_press_at_their_old_coordinates() {
    let mut state = session();
    state.toggle_input_keyboard();
    let mut frame = ui::MotionFrame::default();
    state.advance_input_keyboard(frame);
    frame.now = Duration::from_millis(60);
    state.advance_input_keyboard(frame);
    let button = state
        .input_keyboard_layout()
        .buttons
        .into_iter()
        .find(|button| matches!(button.action, Action::Letter(_)) && !button.area.is_empty())
        .unwrap();
    let point = (button.area.x, button.area.y);
    assert!(
        route(
            &mut state,
            InputEvent::mouse_down(PointerButton::Left, point)
        )
        .is_none()
    );
    assert!(state.screen_keyboard.pressed.is_some());
    frame.now = Duration::from_millis(90);
    state.advance_input_keyboard(frame);
    assert!(state.screen_keyboard.pressed.is_none());
    assert!(!matches!(
        route(&mut state, InputEvent::mouse_up(PointerButton::Left, point)),
        Some(InputEvent::Key(_))
    ));
}
