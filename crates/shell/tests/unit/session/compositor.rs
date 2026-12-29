use super::*;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

fn session() -> ShellSession {
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (120, 40),
        ShellHomeMode::User,
    );
    while state.notification_dismiss_active_modal_without_response() {}
    state.set_navigation_path(vec![ShellScreen::Home]);
    state.refresh_hit_map();
    state
}

fn home_frame(state: &ShellSession, millis: u64, reduced: bool) -> PreparedFrame {
    PreparedFrame {
        layout: ui::TemplateLayout::new(state.shell_frame_layout_for(Rect::new(0, 0, 120, 40))),
        page: Box::new(state.to_home_view_model()),
        chrome: state.to_shell_chrome_view_model(),
        context: ui::RenderContext::from_theme(
            &ui::TundraTheme::default_dark(),
            ui::MotionFrame {
                now: Duration::from_millis(millis),
                delta: Duration::from_millis(50),
                reduced_motion: reduced,
                animation_speed_percent: 100,
            },
            Default::default(),
        ),
        help: None,
        time_sync: None,
        progress_running: false,
    }
}

fn draw(
    compositor: &mut ScreenCompositor,
    terminal: &mut Terminal<TestBackend>,
    state: &mut ShellSession,
    frame: &PreparedFrame,
) -> bool {
    let mut running = false;
    terminal
        .draw(|target| running = compositor.render(target, state, frame, None, None))
        .unwrap();
    running
}

fn text(buffer: &Buffer, area: Rect) -> String {
    (area.y..area.bottom())
        .map(|y| {
            let mut row = String::new();
            let mut x = area.x;
            // TestBackend can retain old symbols in wide-character continuation cells.
            while x < area.right() {
                let symbol = buffer[(x, y)].symbol();
                row.push_str(symbol);
                x += ratatui::text::Span::raw(symbol).width().max(1) as u16;
            }
            row
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn setup_images_use_native_pixels_and_clear_on_resize_modal_and_ascii_mode() {
    let mut state = session();
    state.set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    state.pages.setup.update(tundra_sdk::wizard::Event::Load(
        tundra_sdk::wizard::Environment {
            default_images: true,
            ..Default::default()
        },
    ));
    state.pages.setup.set_step("icons-motion");
    state.terminal_capabilities.color = ui::ColorCapability::TrueColor;
    let probe = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Kitty,
        8,
        16,
        false,
        false,
    );
    state.set_setup_graphics_support(probe.status());
    let mut compositor = ScreenCompositor::default();
    compositor.set_terminal_image_picker(probe.picker().cloned());
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    let paint = |state: &mut ShellSession,
                 compositor: &mut ScreenCompositor,
                 terminal: &mut Terminal<TestBackend>| {
        let prepared = compositor.prepare(
            state,
            &host,
            Instant::now(),
            Default::default(),
            home_frame(state, 0, true).context,
            None,
        );
        let mut uploads = 0;
        terminal
            .draw(|frame| {
                compositor.render(frame, state, &prepared, None, None);
                uploads = frame
                    .buffer_mut()
                    .content()
                    .iter()
                    .filter(|cell| cell.symbol().contains("a=T,U=1,f=32,t=d,s=64,v=64,"))
                    .count();
            })
            .unwrap();
        uploads
    };
    let removals = |compositor: &mut ScreenCompositor| {
        String::from_utf8(compositor.take_terminal_image_cleanup())
            .unwrap()
            .matches("\x1b_Ga=d,d=I,i=")
            .count()
    };
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 2);
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 0);
    assert_eq!(removals(&mut compositor), 0);

    state.terminal_size = (132, 40);
    terminal.backend_mut().resize(132, 40);
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 2);
    assert_eq!(removals(&mut compositor), 2);

    state.help_open = true;
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 0);
    assert_eq!(removals(&mut compositor), 2);
    state.help_open = false;
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 2);

    state.pages.setup.update(tundra_sdk::wizard::Event::Choose {
        field: "SetupIcons",
        value: "ascii".into(),
    });
    assert_eq!(paint(&mut state, &mut compositor, &mut terminal), 0);
    assert_eq!(removals(&mut compositor), 2);
    assert!(text(terminal.backend().buffer(), Rect::new(0, 0, 132, 40)).contains("|_____|"));
}

#[test]
fn settled_frames_do_not_schedule_themselves_when_hit_maps_refresh() {
    for screen in [ShellScreen::Home, ShellScreen::CommandLine] {
        let mut state = session();
        state.enter_screen(screen);
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut compositor = ScreenCompositor::default();
        let mut prepared = home_frame(&state, 0, true);
        if screen == ShellScreen::CommandLine {
            prepared.page = Box::new(ui::CommandLineViewModel::new(
                ui::CommandLineTerminalSnapshot::blank(116, 30),
            ));
        }
        draw(&mut compositor, &mut terminal, &mut state, &prepared);

        for _ in 0..3 {
            let generation = state.hit_map().generation();
            assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
            assert!(state.hit_map().generation() > generation);
        }
    }
}

#[test]
fn vim_buttons_keep_pointer_presses_during_document_synchronization() {
    let platform = platform::mock::UnsupportedPlatform;
    for installing in [false, true] {
        let mut state = session();
        state.open_editor();
        assert!(state.set_editor_vim_enabled(true));
        if installing {
            state.editor_vim_install = Some((
                state.content_page_id(),
                ui::EditorVimInstallViewModel {
                    progress: Default::default(),
                    cancelling: false,
                },
            ));
        } else {
            state.editor_vim_terminal =
                Some(Arc::new(ui::CommandLineTerminalSnapshot::blank(116, 30)));
        }
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut prepared = home_frame(&state, 0, true);
        prepared.page = Box::new(state.to_editor_view_model());
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let id = if installing {
            "editor.vim-install.cancel"
        } else {
            "editor.vim-toggle"
        };
        let area = state
            .button_regions
            .iter()
            .find(|region| region.id.as_str() == id)
            .unwrap()
            .area;
        let point = (area.x + area.width / 2, area.y + area.height / 2);
        let now = Instant::now();
        assert!(
            compositor
                .prepare_input(
                    &mut state,
                    InputEvent::mouse_down(PointerButton::Left, point),
                    &platform,
                    now,
                )
                .is_none()
        );
        if !installing {
            state.activate_editor_document_page(state.content_page_id());
        }
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let released = now + Duration::from_millis(16);
        let input = compositor
            .prepare_input(
                &mut state,
                InputEvent::mouse_up(PointerButton::Left, point),
                &platform,
                released,
            )
            .expect("matching release activates the button");
        compositor.dispatch_input(&mut state, input, &platform, released);
        if installing {
            assert!(state.current_vim_install().unwrap().cancelling);
        } else {
            assert!(state.editor_vim_toggle_requested);
        }
    }
}

fn animation_settings_session() -> ShellSession {
    let mut state = session();
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetActiveAppearance(Some(Default::default())),
        Instant::now(),
    );
    state.enter_screen(ShellScreen::Settings);
    state.pages.settings.settings_state = Some(SettingsState {
        focus: Default::default(),
        form_selected: 0,
        form_interaction: Default::default(),
        application: Default::default(),
        system_time: Default::default(),
        animation_editor: Some(SettingsAnimationEditorState {
            form: ui::components::FormDialog::new(
                "animation",
                "Animation timing",
                vec![ui::components::FormField::text(
                    "phase-0",
                    "Page acceleration",
                    "55",
                )],
            ),
            reset_speed: false,
        }),
        number_editor: None,
        category: ui::SettingsCategory::Appearance,
        selected_field: ui::SettingsField::AnimationAdvanced,
        scroll_offset: 0,
        picker: None,
        color_editor: None,
        weather_location_editor: None,
        default_apps: None,
        time_sync_server_editor: None,
        time_sync_validation_request_id: None,
    });
    state
}

fn open_test_number_editor(state: &mut ShellSession) {
    let mut input = ui::components::TextInput::new("settings.number.input");
    input.set_value("55");
    input.set_focused(true);
    state
        .pages
        .settings
        .settings_state
        .as_mut()
        .unwrap()
        .number_editor = Some(SettingsNumberEditorState {
        field: ui::SettingsField::PageAcceleration,
        title: "Page acceleration".into(),
        input,
        minimum: 1,
        maximum: 2000,
        step: 1,
        error: None,
        selected_index: 0,
    });
    state.refresh_hit_map();
}

#[test]
fn settings_number_dialog_captures_only_its_buttons_and_waits_for_release() {
    let platform = platform::mock::UnsupportedPlatform;
    let mut state = animation_settings_session();
    let saved_timings = state.app.active_appearance().unwrap().animation_timings;
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut prepared = home_frame(&state, 0, true);
    prepared.page = Box::new(state.to_settings_view_model().unwrap());
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let point = (1, 1);
    open_test_number_editor(&mut state);
    let layout = state.current_settings_layout().unwrap();
    let number = layout.number_editor.unwrap();
    assert!(!rect_contains(number.dialog, point));
    assert!(state.button_at(point).is_none());
    prepared.page = Box::new(state.to_settings_view_model().unwrap());
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert!(state.button_at(point).is_none());
    let point = (number.increase.x, number.increase.y);
    let now = Instant::now();
    assert!(
        compositor
            .prepare_input(
                &mut state,
                InputEvent::mouse_down(PointerButton::Left, point),
                &platform,
                now
            )
            .is_none()
    );
    assert_eq!(
        state
            .to_settings_view_model()
            .unwrap()
            .number_editor
            .unwrap()
            .input
            .value(),
        "55"
    );
    let released = now + Duration::from_millis(16);
    let input = compositor
        .prepare_input(
            &mut state,
            InputEvent::mouse_up(PointerButton::Left, point),
            &platform,
            released,
        )
        .unwrap();
    compositor.dispatch_input(&mut state, input, &platform, released);
    assert_eq!(
        state
            .to_settings_view_model()
            .unwrap()
            .number_editor
            .unwrap()
            .input
            .value(),
        "56"
    );
    state.handle_settings_key(&KeyInput::new(InputKey::Escape), &platform);
    let model = state.to_settings_view_model().unwrap();
    assert!(model.number_editor.is_none());
    assert_eq!(model.animation_editor.unwrap().selected, 0);
    assert_eq!(
        state.app.active_appearance().unwrap().animation_timings,
        saved_timings
    );
}

#[test]
fn settings_nested_dialogs_keep_parents_visible_when_opening_and_closing() {
    for deferred in [false, true] {
        let platform = platform::mock::UnsupportedPlatform;
        let mut state = animation_settings_session();
        state.interaction.pointer_motion = true;
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut millis = 0;
        let mut render = |compositor: &mut ScreenCompositor,
                          terminal: &mut Terminal<TestBackend>,
                          state: &mut ShellSession,
                          delta| {
            millis += delta;
            let mut prepared = home_frame(state, millis, false);
            prepared.context.motion.delta = Duration::from_millis(delta);
            prepared.page = Box::new(state.to_settings_view_model().unwrap());
            prepared.help = state.help_open.then(|| state.to_page_help_view_model());
            draw(compositor, terminal, state, &prepared)
        };
        render(&mut compositor, &mut terminal, &mut state, 0);
        assert!(!render(&mut compositor, &mut terminal, &mut state, 180));
        let parent = state
            .current_settings_layout()
            .unwrap()
            .animation_editor
            .unwrap()
            .form;
        let corner = (parent.x, parent.y);
        let border = terminal.backend().buffer()[corner].symbol().to_owned();
        open_test_number_editor(&mut state);
        assert_eq!(
            state
                .interactive_overlays()
                .iter()
                .map(|overlay| overlay.id.as_str())
                .collect::<Vec<_>>(),
            ["settings-editor:animation", "settings-editor:number"]
        );
        assert!(render(&mut compositor, &mut terminal, &mut state, 0));
        assert!(render(&mut compositor, &mut terminal, &mut state, 90));
        assert_eq!(terminal.backend().buffer()[corner].symbol(), border);
        assert!(
            !render(&mut compositor, &mut terminal, &mut state, 90),
            "only the number dialog enters"
        );

        state.help_open = true;
        state.refresh_hit_map();
        assert_eq!(state.interactive_overlays().len(), 3);
        render(&mut compositor, &mut terminal, &mut state, 0);
        assert!(!render(&mut compositor, &mut terminal, &mut state, 180));
        state.help_open = false;
        state.refresh_hit_map();
        render(&mut compositor, &mut terminal, &mut state, 0);
        assert!(
            !render(&mut compositor, &mut terminal, &mut state, 180),
            "closing Help does not reenter the number dialog"
        );

        if deferred {
            let close = state
                .clone()
                .route_input_at(InputEvent::from_key_label("Esc"), Instant::now());
            assert_eq!(
                compositor.motion.intercept_input(&close),
                MotionInputDisposition::Defer
            );
            render(&mut compositor, &mut terminal, &mut state, 0);
            render(&mut compositor, &mut terminal, &mut state, 180);
            assert!(compositor.motion.take_deferred_close(&state).is_some());
        }
        state.handle_settings_key(&KeyInput::new(InputKey::Escape), &platform);
        render(&mut compositor, &mut terminal, &mut state, 0);
        assert_eq!(terminal.backend().buffer()[corner].symbol(), border);
        assert!(
            !render(&mut compositor, &mut terminal, &mut state, 180),
            "the existing parent does not enter again"
        );
        let model = state.to_settings_view_model().unwrap();
        assert!(model.number_editor.is_none());
        assert_eq!(model.animation_editor.unwrap().selected, 0);
    }
}

#[test]
fn keyboard_and_pointer_open_the_same_readable_transition_and_navigation_interrupts_it() {
    let platform = platform::mock::UnsupportedPlatform;
    for (pointer, aa) in [(false, false), (true, false), (true, true)] {
        let mut state = session();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let frame = home_frame(&state, 0, false);
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        let send = |state: &mut ShellSession, compositor: &mut ScreenCompositor, input| {
            let now = Instant::now();
            if let Some(input) = compositor.prepare_input(state, input, &platform, now) {
                compositor.dispatch_input(state, input, &platform, now);
            }
        };
        if aa {
            state.apply_input(InputEvent::mouse_moved((0, 0)));
            let (tx, _rx) = mpsc::channel();
            state
                .begin_auto_admin("Keyboard interruption".into(), false, tx)
                .unwrap();
        } else if pointer {
            let area = state.frame_layout.unwrap().title;
            let point = (area.x + 1, area.y);
            send(
                &mut state,
                &mut compositor,
                InputEvent::mouse_down(PointerButton::Left, point),
            );
            send(
                &mut state,
                &mut compositor,
                InputEvent::mouse_up(PointerButton::Left, point),
            );
        } else {
            send(
                &mut state,
                &mut compositor,
                InputEvent::key(InputKey::Escape),
            );
        }
        if aa {
            assert!(state.auto_admin_visible());
        } else {
            assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
        }
        let frame = home_frame(&state, 1, false);
        assert_eq!(
            draw(&mut compositor, &mut terminal, &mut state, &frame),
            true
        );
        send(&mut state, &mut compositor, InputEvent::key(InputKey::Tab));
        send(&mut state, &mut compositor, InputEvent::mouse_moved((1, 0)));
        let frame = home_frame(&state, 2, false);
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &frame));
        assert!(!compositor.motion.is_running());
        send(
            &mut state,
            &mut compositor,
            InputEvent::key(if aa {
                InputKey::F(12)
            } else {
                InputKey::Escape
            }),
        );
        compositor
            .motion
            .finish_before_input(&InputEvent::key(InputKey::Tab));
        if let Some(close) = compositor.take_deferred_close(&state) {
            state.apply_routed_event(close, &platform, Instant::now());
        }
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert!(!state.auto_admin_visible());
        assert_eq!(state.notification_has_active_modal(), aa);
        assert!(!compositor.motion.is_running());
    }
}

#[test]
fn aa_keyboard_keeps_background_layout_and_places_one_global_launcher_on_every_page() {
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    for screen in [
        ShellScreen::Home,
        ShellScreen::FirstRunSetup,
        ShellScreen::Explorer,
        ShellScreen::Launcher,
        ShellScreen::CommandLine,
        ShellScreen::Editor,
        ShellScreen::Settings,
        ShellScreen::Logs,
        ShellScreen::Management,
        ShellScreen::Diagnostics,
        ShellScreen::SystemStatus,
        ShellScreen::Clock,
    ] {
        for (width, height) in [(120, 40), (108, 20), (80, 24), (60, 23), (49, 11)] {
            let mut state = session();
            state.terminal_size = (width, height);
            state.app.dispatch_at(
                crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
                    source: identity::IdentitySource::SystemCurrentProcess,
                    session_id: "layout".into(),
                    user_id: "layout".into(),
                    username: "layout".into(),
                    role: UserRole::Admin,
                    started_at_epoch_ms: 1,
                })),
                Instant::now(),
            );
            state.enter_screen(screen);
            state.app.dispatch_at(
                crate::host_state::SessionCommand::SetActiveAppearance(Some(Default::default())),
                Instant::now(),
            );
            if screen == ShellScreen::Settings {
                state.pages.settings.settings_state = Some(SettingsState {
                    focus: Default::default(),
                    form_selected: 0,
                    form_interaction: Default::default(),
                    application: Default::default(),
                    system_time: Default::default(),
                    animation_editor: None,
                    number_editor: None,
                    category: ui::SettingsCategory::Appearance,
                    selected_field: ui::SettingsField::Theme,
                    scroll_offset: 0,
                    picker: None,
                    color_editor: None,
                    weather_location_editor: None,
                    default_apps: None,
                    time_sync_server_editor: None,
                    time_sync_validation_request_id: None,
                });
            }
            let (tx, _rx) = mpsc::channel();
            state
                .begin_auto_admin("Keyboard layout".into(), false, tx)
                .unwrap();
            let mut prepared = home_frame(&state, 0, true);
            prepared.page = bind_template(&state, &host, Instant::now(), Default::default());
            let mut compositor = ScreenCompositor::default();
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            let original = state.frame_layout.unwrap();
            let launcher = state
                .keyboard_launcher_area()
                .expect("AA shares the global launcher");
            assert_eq!(original.keyboard_launcher, Some(launcher));
            assert_eq!((launcher.right(), launcher.bottom()), (width, height));
            assert!(launcher.intersection(original.main).is_empty());
            let aa = ui::auto_admin_layout_in(
                state.auto_admin_available_area(),
                &state.auto_admin_view().unwrap(),
            );
            assert!(!aa.dialog.is_empty());
            assert!(aa.dialog.intersection(launcher).is_empty());
            assert!(
                !state
                    .button_regions
                    .iter()
                    .any(|r| r.id.as_str() == "aa.keyboard")
            );
            state.toggle_input_keyboard();
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            let layout = state.frame_layout.unwrap();
            let keyboard = state.input_keyboard_layout();
            let launcher = state.keyboard_launcher_area().unwrap();
            assert_eq!(layout, original);
            if !layout.has_chrome() && !keyboard.usable {
                assert_eq!(Some(launcher), original.keyboard_launcher);
            } else {
                assert_eq!(launcher.bottom(), height);
            }
            let aa = ui::auto_admin_layout_in(
                state.auto_admin_available_area(),
                &state.auto_admin_view().unwrap(),
            );
            assert!(!aa.dialog.is_empty());
            assert!(aa.dialog.intersection(keyboard.keyboard).is_empty());
            assert!(aa.dialog.intersection(launcher).is_empty());
            state.toggle_input_keyboard();
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            assert_eq!(state.frame_layout.unwrap(), original);
        }
    }
}

#[test]
fn page_keyboard_animates_chrome_and_content_together_and_restores_them() {
    for screen in [ShellScreen::CommandLine, ShellScreen::Management] {
        let mut state = session();
        state.enter_screen(screen);
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let original = state.frame_layout.unwrap();
        let original_launcher = state.keyboard_launcher_area().unwrap();
        assert_eq!(
            (original_launcher.right(), original_launcher.bottom()),
            (120, 40)
        );
        assert_eq!(original.keyboard_launcher, Some(original_launcher));
        state.toggle_input_keyboard();
        for millis in [0, 55, 110, 165, 220] {
            let prepared = home_frame(&state, millis, false);
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            let layout = state.frame_layout.unwrap();
            let ui::ShellLayout::Full { top, main, bottom } = layout.shell else {
                panic!("full layout");
            };
            assert_eq!(main, layout.main);
            assert_eq!(top.height, 1);
            let launcher = state.keyboard_launcher_area().unwrap();
            if let Some(hide) = state
                .input_keyboard_layout()
                .buttons
                .iter()
                .find(|button| button.action == ui::ScreenKeyboardAction::ToggleKeyboard)
            {
                assert_eq!(launcher, hide.area);
            } else {
                assert_eq!(launcher.height, 1);
            }
            assert!(main.bottom() <= state.input_keyboard_layout().keyboard.y);
            assert!(launcher.bottom() <= layout.bounds.bottom());
            assert!(launcher.intersection(main).is_empty());
            if state.screen_keyboard.visibility > 0 {
                assert_eq!(bottom.height, 0);
                assert_eq!(main.bottom(), state.input_keyboard_layout().keyboard.y);
            }
        }
        let layout = state.frame_layout.unwrap();
        assert_eq!(layout.title.height, 1);
        assert_eq!(
            layout.status_message.unwrap().right(),
            layout.help_button.or(layout.time_button).unwrap().x
        );
        assert_eq!(
            layout.time_button.unwrap().width,
            original.time_button.unwrap().width
        );
        assert_eq!(layout.main.y, 1);
        assert_eq!(state.keyboard_launcher_area().unwrap().bottom(), 40);
        assert!(text(terminal.backend().buffer(), Rect::new(0, 0, 120, 1)).contains("TundraUX"));
        state.toggle_input_keyboard();
        if screen == ShellScreen::Management {
            state.apply_input(InputEvent::key(InputKey::Escape));
        }
        let prepared = home_frame(&state, 500, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        assert_eq!(state.frame_layout.unwrap(), original);
    }
}

#[test]
fn status_details_capture_the_drawn_text_before_click_diagnostics_change() {
    let mut state = session();
    state.home_mode = ShellHomeMode::Debug;
    state.last_key_event = Some("original key".into());
    state.notify_status("Status with 中文 and 👩‍💻\noriginal second line".repeat(20));
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut compositor = ScreenCompositor::default();
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let expected = state.displayed_status.clone().unwrap();
    let area = state.frame_layout.unwrap().status_message.unwrap();
    let point = (area.x + 1, area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(
        state.to_notification_view_model().unwrap().message,
        expected
    );
    assert_eq!(
        expected.contains("Mouse position: none"),
        cfg!(debug_assertions)
    );
    assert_eq!(
        state
            .to_shell_chrome_view_model()
            .status
            .full_message()
            .contains(&format!("Mouse position: {},{}", point.0, point.1)),
        cfg!(debug_assertions)
    );
}

#[test]
fn status_details_keep_a_toast_visible_during_its_exit_animation() {
    let mut state = session();
    state.interaction.pointer_motion = true;
    state.notify_toast("Read this disappearing toast 中文");
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut compositor = ScreenCompositor::default();
    let prepared = home_frame(&state, 0, false);
    compositor.synchronize_toast(&prepared.chrome, prepared.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let mut expired = home_frame(&state, 100, false);
    expired.chrome.status.toast = None;
    compositor.synchronize_toast(&expired.chrome, expired.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &expired);
    state.open_status_details();
    assert_eq!(
        state.to_notification_view_model().unwrap().message,
        "Read this disappearing toast 中文"
    );
}

#[test]
fn floating_toast_blocks_covered_buttons_until_its_exit_finishes() {
    let platform = platform::mock::UnsupportedPlatform;
    let mut state = session();
    state.enter_screen(ShellScreen::Launcher);
    let mut compositor = ScreenCompositor::default();
    compositor.capture_enabled = true;
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let frame = |state: &ShellSession, millis| {
        let mut prepared = home_frame(state, millis, false);
        prepared.page = Box::new(state.to_launcher_view_model());
        prepared
    };
    let initial = frame(&state, 0);
    draw(&mut compositor, &mut terminal, &mut state, &initial);
    let mut shown = frame(&state, 10);
    shown.chrome.status.toast = Some("Saved changes\nSecond line\nThird line".into());
    compositor.synchronize_toast(&shown.chrome, shown.context.motion);
    let toast_area = compositor
        .toast
        .as_ref()
        .unwrap()
        .layout(state.frame_layout.unwrap().main);
    let button = compositor
        .snapshot
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|node| {
            node.actionable
                && node.id.starts_with("page/launcher.item.")
                && toast_area.contains(
                    (
                        node.rect.x + node.rect.width / 2,
                        node.rect.y + node.rect.height / 2,
                    )
                        .into(),
                )
        })
        .expect("the toast must overlap the center of a visible launcher card");
    let id = button.id.clone();
    let point = (
        button.rect.x + button.rect.width / 2,
        button.rect.y + button.rect.height / 2,
    );
    let control = |compositor: &ScreenCompositor| {
        compositor
            .snapshot
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap()
            .clone()
    };
    let now = Instant::now();
    let down = || InputEvent::mouse_down(PointerButton::Left, point);
    let up = || InputEvent::mouse_up(PointerButton::Left, point);
    let focus = state.focused_component();
    let press = compositor
        .prepare_input(&mut state, down(), &platform, now)
        .unwrap();
    let routed = state.route_input_at(press, now);
    state.apply_routed_event(routed, &platform, now);
    assert!(state.interaction.button_capture.is_some());

    draw(&mut compositor, &mut terminal, &mut state, &shown);
    assert!(compositor.toast_area.unwrap().contains(point.into()));
    assert!(!control(&compositor).actionable);
    assert!(control(&compositor).actions.is_empty());
    assert!(
        compositor
            .prepare_input(&mut state, up(), &platform, now)
            .is_none()
    );
    assert!(state.interaction.button_capture.is_none());
    assert!(
        compositor
            .prepare_input(&mut state, down(), &platform, now)
            .is_none()
    );
    assert!(
        compositor
            .prepare_input(&mut state, up(), &platform, now)
            .is_none()
    );
    assert!(
        compositor
            .prepare_input(&mut state, down(), &platform, now)
            .is_none()
    );
    assert_eq!(state.focused_component(), focus);
    assert!(
        compositor
            .prepare_input(&mut state, InputEvent::key(InputKey::Tab), &platform, now)
            .is_some()
    );

    let leaving = frame(&state, 240);
    compositor.synchronize_toast(&leaving.chrome, leaving.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &leaving);
    assert!(!control(&compositor).actionable);
    let hidden = frame(&state, 500);
    compositor.synchronize_toast(&hidden.chrome, hidden.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &hidden);
    assert!(compositor.toast_area.is_none());
    assert!(control(&compositor).actionable);
    assert!(
        compositor
            .prepare_input(&mut state, up(), &platform, now)
            .is_none()
    );
    assert!(state.interaction.button_capture.is_none());

    let press = compositor
        .prepare_input(&mut state, down(), &platform, now)
        .unwrap();
    let routed = state.route_input_at(press, now);
    state.apply_routed_event(routed, &platform, now);
    let click = compositor
        .prepare_input(&mut state, up(), &platform, now)
        .unwrap();
    assert!(matches!(
        state.route_input_at(click, now).command,
        ShellCommand::LauncherActivate
    ));
}

#[test]
fn auto_admin_keeps_shell_title_and_status_visible_after_resize() {
    for (width, height) in [(180, 55), (80, 24), (120, 40)] {
        let mut state = session();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut compositor = ScreenCompositor::default();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let ui::ShellLayout::Full { bottom, main, .. } =
            ui::compute_shell_layout(Rect::new(0, 0, width, height))
        else {
            panic!("full shell layout expected");
        };
        let original = state.frame_layout.unwrap();
        let title_before = text(terminal.backend().buffer(), original.title);
        let status_before = text(
            terminal.backend().buffer(),
            original.status_message.unwrap(),
        );
        let clock_before = text(terminal.backend().buffer(), original.time_button.unwrap());
        let (responses, _inputs) = mpsc::channel();
        state
            .begin_auto_admin("Remove neofetch".into(), false, responses)
            .unwrap();
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let layout = state.frame_layout.unwrap();
        assert_eq!(
            text(terminal.backend().buffer(), layout.title),
            title_before
        );
        let message = layout.status_message.unwrap();
        assert_eq!(
            text(terminal.backend().buffer(), message).trim(),
            status_before.trim()
        );
        let clock = layout.time_button.unwrap();
        assert!(clock.right() <= layout.back_button.unwrap().x);
        assert_eq!(text(terminal.backend().buffer(), clock), clock_before);
        let keyboard = layout.keyboard_launcher.unwrap();
        assert!(message.intersection(keyboard).is_empty());
        assert!(keyboard.intersection(clock).is_empty());
        assert!(text(terminal.backend().buffer(), keyboard).contains("Show keyboard"));
        assert_eq!(keyboard.intersection(bottom), keyboard);
        assert!(text(terminal.backend().buffer(), main).contains("AutoAdmin (AA)"));
    }
}

#[test]
fn live_aa_keyboard_keeps_dialog_buttons_visible_and_uses_one_layout_for_input() {
    for (width, height) in [(120, 40), (108, 24), (80, 24), (60, 23), (49, 11), (20, 8)] {
        let mut state = session();
        state.terminal_size = (width, height);
        let (responses, inputs) = mpsc::channel();
        state
            .begin_auto_admin("Live input".into(), false, responses)
            .unwrap();
        state.toggle_input_keyboard();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut compositor = ScreenCompositor::default();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let model = state.auto_admin_view().unwrap();
        let aa = ui::auto_admin_layout_in(state.auto_admin_available_area(), &model);
        let keyboard = state.input_keyboard_layout();
        let bounds = Rect::new(0, 0, width, height);
        assert_eq!(aa.dialog.intersection(bounds), aa.dialog);
        assert!(aa.dialog.intersection(keyboard.keyboard).is_empty());
        assert!(aa.buttons[0].is_empty());
        assert!(
            state
                .button_regions
                .iter()
                .any(|button| Some(button.area) == state.keyboard_launcher_area()
                    && state.button_at((button.area.x, button.area.y)).as_ref() == Some(button))
        );
        if keyboard.usable {
            assert!(text(terminal.backend().buffer(), keyboard.keyboard).contains("CapsLock"));
            assert!(text(terminal.backend().buffer(), aa.dialog).contains("AutoAdmin"));
            let region = keyboard
                .buttons
                .iter()
                .find(|b| b.action == ui::ScreenKeyboardAction::Letter('y'))
                .unwrap()
                .region();
            let point = (region.area.x, region.area.y);
            state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            let theme = prepared.context.compatibility_theme();
            for y in region.area.y..region.area.bottom() {
                for x in region.area.x..region.area.right() {
                    assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme.accent_color);
                }
            }
            state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
            assert!(inputs.try_iter().any(|input| matches!(input, platform::management::OperationInput::Terminal { bytes } if bytes == b"y")));
        } else {
            assert!(keyboard.keyboard.is_empty());
        }
    }
}

#[test]
fn command_line_keyboard_render_and_pty_viewport_agree_and_restore() {
    let mut state = session();
    state.enter_screen(ShellScreen::CommandLine);
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut compositor = ScreenCompositor::default();
    let mut prepared = home_frame(&state, 0, true);
    prepared.page = Box::new(ui::CommandLineViewModel::new(
        ui::CommandLineTerminalSnapshot::blank(120, 40),
    ));
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let original = state.command_line_input_area().unwrap();
    assert!(
        text(
            terminal.backend().buffer(),
            terminal.backend().buffer().area
        )
        .contains(&i18n::tr!("screen-keyboard-show"))
    );
    state.toggle_input_keyboard();
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert_eq!(
        ui::command_line_terminal_area_in(&state.frame_layout.unwrap()),
        state.command_line_input_area()
    );
    assert!(state.command_line_input_area().unwrap().height < original.height);
    assert!(
        text(
            terminal.backend().buffer(),
            state.input_keyboard_layout().keyboard
        )
        .contains("CapsLock")
    );
    state.toggle_input_keyboard();
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert_eq!(state.command_line_input_area(), Some(original));
    assert!(
        !text(
            terminal.backend().buffer(),
            terminal.backend().buffer().area
        )
        .contains("CapsLock")
    );
}

#[test]
fn live_keyboard_animation_keeps_aa_and_cli_content_above_visible_keys() {
    for aa in [false, true] {
        let mut state = session();
        state.interaction.pointer_motion = true;
        if aa {
            let (tx, _rx) = mpsc::channel();
            state
                .begin_auto_admin("Keyboard animation".into(), false, tx)
                .unwrap();
        } else {
            state.enter_screen(ShellScreen::CommandLine);
        }
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut compositor = ScreenCompositor::default();
        let original = state.command_line_input_area();
        state.toggle_input_keyboard();
        for millis in [0, 1, 55, 110, 220, 300, 355, 410, 510, 520] {
            if millis == 300 {
                state.toggle_input_keyboard();
            }
            let mut prepared = home_frame(&state, millis, false);
            if !aa {
                prepared.page = Box::new(ui::CommandLineViewModel::new(
                    ui::CommandLineTerminalSnapshot::blank(120, 40),
                ));
            }
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            let keyboard = state.input_keyboard_layout();
            if aa {
                let shell_main = ui::ShellFrameLayout::new(
                    terminal.backend().buffer().area,
                    None,
                    &prepared.context,
                )
                .main;
                assert!(state.auto_admin_available_area().bottom() <= shell_main.bottom());
                let dialog = ui::auto_admin_layout_in(
                    state.auto_admin_available_area(),
                    &state.auto_admin_view().unwrap(),
                )
                .dialog;
                assert_eq!(
                    dialog.intersection(terminal.backend().buffer().area),
                    dialog
                );
                assert!(dialog.intersection(keyboard.keyboard).is_empty());
            } else {
                assert!(
                    state.command_line_input_area().unwrap().height <= original.unwrap().height
                );
                assert_eq!(
                    ui::command_line_terminal_area_in(&state.frame_layout.unwrap()),
                    state.command_line_input_area()
                );
                if !keyboard.keyboard.is_empty() {
                    assert!(
                        state.command_line_input_area().unwrap().bottom() <= keyboard.keyboard.y
                    );
                }
            }
            for key in &keyboard.buttons {
                assert_eq!(key.area.intersection(keyboard.keyboard), key.area);
                assert_eq!(
                    state.button_regions.contains(&key.region()),
                    keyboard.content_visible
                );
            }
            if millis == 355 {
                assert!(!state.input_keyboard_open());
                assert!(
                    state.screen_keyboard.visibility > 0
                        && state.screen_keyboard.visibility < 1_000
                );
                assert!(
                    !keyboard.keyboard.is_empty(),
                    "closing panel must remain visible"
                );
            }
        }
        assert!(state.input_keyboard_layout().keyboard.is_empty());
        assert_eq!(state.command_line_input_area(), original);
    }
}

#[test]
fn auto_admin_entry_and_exit_honor_motion_speed_without_hiding_text() {
    for (speed, reduced) in [(50, false), (100, false), (200, false), (100, true)] {
        let mut state = session();
        state.interaction.pointer_motion = true;
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut prepared = home_frame(&state, 0, reduced);
        prepared.context.motion.animation_speed_percent = speed;
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let base = terminal.backend().buffer().clone();
        let main = state.frame_layout.unwrap().main;
        let (responses, _inputs) = mpsc::channel();
        state
            .begin_auto_admin("Review target".into(), true, responses)
            .unwrap();
        let dialog = ui::auto_admin_layout_in(
            state.auto_admin_available_area(),
            &state.auto_admin_view().unwrap(),
        )
        .dialog;
        assert_eq!(
            draw(&mut compositor, &mut terminal, &mut state, &prepared),
            !reduced
        );
        let entering = terminal.backend().buffer().clone();
        assert!(text(&entering, dialog).contains("Review target"));
        let mut frames = 0;
        while compositor.motion.is_running() {
            frames += 1;
            assert!(frames <= 10, "AA animation must stop requesting redraws");
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
        }
        if reduced {
            assert_eq!(frames, 0);
        } else {
            assert_eq!(frames, (18000_u32).div_ceil(50 * u32::from(speed)));
            assert_ne!(
                entering[(dialog.x, dialog.y)],
                terminal.backend().buffer()[(dialog.x, dialog.y)]
            );
        }
        let settled = terminal.backend().buffer().clone();
        for position in base.area.positions().filter(|p| !main.contains(*p)) {
            assert_eq!(
                entering[position], settled[position],
                "AA motion changed Shell chrome"
            );
        }
        // Ordinary repainting does not replay the entry effect or delay input.
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
        state.apply_input(InputEvent::key(InputKey::F(12)));
        assert!(!state.auto_admin_visible());
        assert_eq!(
            draw(&mut compositor, &mut terminal, &mut state, &prepared),
            !reduced
        );
        if !reduced {
            assert!(text(terminal.backend().buffer(), dialog).contains("Review target"));
        }
        let mut exit_frames = 0;
        while compositor.motion.is_running() {
            exit_frames += 1;
            assert!(exit_frames <= 10);
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
        }
        assert_eq!(
            exit_frames,
            if reduced {
                0
            } else {
                (18000_u32).div_ceil(50 * u32::from(speed))
            }
        );
        assert_eq!(
            terminal.backend().buffer(),
            &base,
            "AA exit must restore the page"
        );
    }
}

#[test]
fn pointer_input_hides_home_focus_but_keeps_launcher_selection() {
    for mode in 0..3 {
        let launcher = mode != 0;
        let mut state = session();
        if launcher {
            state.enter_screen(ShellScreen::Launcher);
            if mode == 2 {
                state.pages.launcher.launcher_view_mode = ui::LauncherViewMode::Details;
            }
            state.refresh_hit_map();
        }
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let render = |state: &mut ShellSession,
                      compositor: &mut ScreenCompositor,
                      terminal: &mut Terminal<TestBackend>| {
            let mut prepared = home_frame(state, 0, true);
            if launcher {
                prepared.page = Box::new(state.to_launcher_view_model());
            }
            draw(compositor, terminal, state, &prepared);
        };
        render(&mut state, &mut compositor, &mut terminal);
        assert!(state.interaction.keyboard_focus_visible());
        if launcher {
            state.apply_input(InputEvent::key(InputKey::Tab));
            assert!(!state.pages.launcher.search.state.focused);
        }
        state.apply_input(InputEvent::key(InputKey::Home));
        assert!(state.interaction.keyboard_focus_visible());
        render(&mut state, &mut compositor, &mut terminal);
        let id = if launcher {
            let model = state.to_launcher_view_model();
            let selected = model.selected_index.unwrap();
            format!("launcher.item.{}", model.items[selected].id)
        } else {
            "home.entry.0".to_string()
        };
        let area = if mode == 2 {
            let ui::ShellLayout::Full { main, .. } =
                state.shell_layout_for(Rect::new(0, 0, 120, 40))
            else {
                panic!("full layout required");
            };
            let model = state.to_launcher_view_model();
            ui::launcher_layout(main, &model)
                .items
                .iter()
                .find(|item| Some(item.index) == model.selected_index)
                .unwrap()
                .area
        } else {
            state
                .button_regions
                .iter()
                .find(|region| region.id.as_str() == id)
                .unwrap()
                .area
        };
        let point = area
            .positions()
            .find(|position| {
                terminal.backend().buffer()[*position]
                    .modifier
                    .contains(ratatui::style::Modifier::UNDERLINED)
            })
            .unwrap_or_else(|| panic!("selected label has keyboard focus in mode {mode}"));
        let focused_cell = terminal.backend().buffer()[point].clone();
        assert!(
            focused_cell
                .modifier
                .contains(ratatui::style::Modifier::UNDERLINED)
        );
        let item_text = text(terminal.backend().buffer(), area);
        let selection = if launcher {
            state.to_launcher_view_model().selected_index.unwrap()
        } else {
            state.selected_home_entry_index()
        };
        for pointer in [
            InputEvent::mouse_moved((0, 39)),
            InputEvent::mouse_down(PointerButton::Left, (0, 39)),
        ] {
            state.apply_input(pointer);
            assert!(!state.interaction.keyboard_focus_visible());
            render(&mut state, &mut compositor, &mut terminal);
            let current_cell = &terminal.backend().buffer()[point];
            assert_eq!(current_cell.bg, focused_cell.bg);
            assert!(
                !current_cell
                    .modifier
                    .contains(ratatui::style::Modifier::UNDERLINED)
            );
            assert_eq!(text(terminal.backend().buffer(), area), item_text);
            assert_eq!(
                if launcher {
                    state.to_launcher_view_model().selected_index.unwrap()
                } else {
                    state.selected_home_entry_index()
                },
                selection
            );
            for ignored in [
                InputEvent::Key(KeyInput::new(InputKey::Home).released()),
                InputEvent::key(InputKey::Char('z')),
                InputEvent::Tick,
                InputEvent::FocusGained,
            ] {
                state.apply_input(ignored);
                assert!(!state.interaction.keyboard_focus_visible());
            }
            state.apply_input(InputEvent::key(InputKey::Home));
            render(&mut state, &mut compositor, &mut terminal);
            let restored = &terminal.backend().buffer()[point];
            assert_eq!(restored.fg, focused_cell.fg);
            assert_eq!(restored.bg, focused_cell.bg);
            assert!(
                restored
                    .modifier
                    .contains(ratatui::style::Modifier::UNDERLINED)
            );
        }
        state.apply_input(InputEvent::FocusLost);
        assert!(!state.interaction.keyboard_focus_visible());
    }
}

#[test]
fn pointer_power_title_does_not_restore_keyboard_focus() {
    let mut state = session();
    state.apply_input(InputEvent::key(InputKey::Home));
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let area = state
        .button_regions
        .iter()
        .find(|region| region.id.as_str() == "shell.power")
        .unwrap()
        .area;
    let point = (area.x, area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(!state.interaction.keyboard_focus_visible());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
    assert!(!state.interaction.keyboard_focus_visible());
}

#[test]
fn compact_power_title_and_cancel_button_respond_only_on_matching_release() {
    for (width, height) in [(49, 11), (30, 8)] {
        let mut state = session();
        state.apply_input(InputEvent::Resize { width, height });
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let layout = state.frame_layout.unwrap();
        assert_eq!(
            layout.back_action,
            Some(workspace_protocol::BackAction::PowerMenu)
        );
        assert!(text(terminal.backend().buffer(), layout.title).contains("TundraUX"));
        let title = (layout.title.x, layout.title.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, title));
        assert_eq!(state.active_screen(), ShellScreen::Home);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, title));
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let layout = state.frame_layout.unwrap();
        let back = layout.back_button.unwrap();
        assert!(
            text(terminal.backend().buffer(), back).contains(&i18n::tr!("ui-shell-back-cancel"))
        );
        assert!(back.intersection(layout.main).is_empty());
        let point = (back.x + back.width / 2, back.y);
        assert_eq!(
            state.hit_map().target_at(point),
            Some(ShellComponent::BackButton)
        );
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert!(!state.shutdown_requested());
    }
}

#[test]
fn alert_preempts_an_exiting_toast_and_reduced_motion_has_no_animation_demand() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut prepared = home_frame(&state, 0, false);
    prepared.chrome.status.toast = Some("Saved changes".into());
    compositor.synchronize_toast(&prepared.chrome, prepared.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    prepared.context.motion.now = Duration::from_millis(100);
    prepared.chrome.status.toast = None;
    compositor.synchronize_toast(&prepared.chrome, prepared.context.motion);
    assert!(compositor.toast.is_some());
    prepared.chrome.status.error = Some("Disk is full".into());
    prepared.context.motion = ui::MotionFrame::reduced(Duration::from_millis(150));
    compositor.synchronize_toast(&prepared.chrome, prepared.context.motion);
    assert!(compositor.toast.is_none());
    assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
    let output = text(
        terminal.backend().buffer(),
        state.frame_layout.unwrap().status_message.unwrap(),
    );
    assert!(output.contains("Disk is full"));
    assert!(!output.contains("Saved changes"));
}

#[test]
fn compositor_resize_uses_actual_frame_geometry_for_chrome_and_hit_map() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    terminal.backend_mut().resize(90, 25);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let layout = state.frame_layout.unwrap();
    assert_eq!(layout.bounds, Rect::new(0, 0, 90, 25));
    assert_eq!(state.hit_map().terminal_size(), (90, 25));
    assert_eq!(layout.main, Rect::new(0, 1, 90, 23));
    assert!(text(terminal.backend().buffer(), Rect::new(0, 0, 90, 1)).contains("TundraUX"));
    for region in state.hit_map().regions() {
        assert_eq!(region.area.intersection(layout.bounds), region.area);
    }
    terminal.backend_mut().resize(49, 11);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert!(state.frame_layout.unwrap().is_compact());
    assert!(state.hit_map().regions().iter().all(|region| !matches!(
        region.component,
        ShellComponent::StatusBar | ShellComponent::ClockButton
    )));
}

#[test]
fn first_run_setup_uses_full_terminal_then_restores_desktop_chrome() {
    let mut state = session();
    let mut compositor = ScreenCompositor {
        capture_enabled: true,
        ..Default::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
    state.set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    let mut setup = home_frame(&state, 0, true);
    setup.page = Box::new(state.to_setup_view_model());
    draw(&mut compositor, &mut terminal, &mut state, &setup);

    let layout = state.frame_layout.unwrap();
    let bounds = Rect::new(0, 0, 108, 20);
    assert!(!layout.has_chrome());
    assert_eq!(layout.bounds, bounds);
    assert_eq!(layout.main, Rect::new(0, 0, 108, 19));
    assert_eq!(state.touch_main(), layout.main);
    assert_eq!(layout.modal_area(), state.shell_modal_area());
    assert!(
        state
            .hit_map()
            .regions()
            .iter()
            .all(|region| region.layer != crate::ShellHitLayer::ShellChrome)
    );
    let snapshot = compositor.snapshot.as_ref().unwrap();
    assert!(
        snapshot
            .nodes
            .iter()
            .any(|node| node.id == "keyboard/input.keyboard" && node.actionable)
    );
    assert!(
        snapshot
            .nodes
            .iter()
            .all(|node| !node.id.starts_with("chrome"))
    );

    state.set_navigation_path(vec![ShellScreen::Home]);
    let home = home_frame(&state, 50, true);
    draw(&mut compositor, &mut terminal, &mut state, &home);
    let layout = state.frame_layout.unwrap();
    assert!(layout.has_chrome());
    assert_eq!(layout.main, Rect::new(0, 1, 108, 18));
    assert!(
        compositor
            .snapshot
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .any(|node| node.id == "chrome/shell.power")
    );
}

#[test]
fn first_run_guide_opens_each_top_bar_action_on_release() {
    for (id, screen) in [
        ("chrome/shell.power", ShellScreen::ExitConfirm),
        ("chrome/shell.status", ShellScreen::Home),
        ("chrome/shell.status.time", ShellScreen::Clock),
    ] {
        let mut state = session();
        state.pages.common.first_run_guide = true;
        let mut compositor = ScreenCompositor {
            capture_enabled: true,
            ..Default::default()
        };
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let frame = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        let snapshot = compositor.snapshot.as_ref().unwrap();
        let node = snapshot.nodes.iter().find(|node| node.id == id).unwrap();
        assert!(node.actionable, "{id}");
        let point = (node.rect.x + node.rect.width / 2, node.rect.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert!(state.pages.common.first_run_guide, "{id}");
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(!state.pages.common.first_run_guide, "{id}");
        assert_eq!(state.active_screen(), screen);
        assert_eq!(state.status_details_visible(), id == "chrome/shell.status");
        if screen == ShellScreen::Clock {
            state.close_clock();
        } else {
            state.apply_input(InputEvent::key(InputKey::Escape));
        }
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert_eq!(state.focused_component(), ShellComponent::Home);
    }
}

#[test]
fn first_run_guide_follows_the_header_and_dims_only_home() {
    use ratatui::style::Modifier;
    use ui::ColorCapability::{Ansi, TrueColor};

    for language in ["zh-CN", "en-US"] {
        let mut state = session();
        state.language = Arc::new(
            i18n::LanguageSnapshot::load(ascii_assets::CANONICAL_ASSETS_DIR, language, 1)
                .unwrap()
                .snapshot,
        );
        let _language = i18n::enter_snapshot(state.language.clone());
        let mut compositor = ScreenCompositor {
            capture_enabled: true,
            ..Default::default()
        };
        let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
        for color in [TrueColor, Ansi] {
            for (width, height) in [(108, 20), (120, 36), (180, 50)] {
                terminal.backend_mut().resize(width, height);
                state.pages.common.first_run_guide = true;
                let mut frame = home_frame(&state, 0, true);
                frame.context = ui::RenderContext::from_theme(
                    &ui::TundraTheme::default_dark(),
                    frame.context.motion,
                    ui::RenderCapabilities {
                        color,
                        ..Default::default()
                    },
                );
                draw(&mut compositor, &mut terminal, &mut state, &frame);
                let layout = state.frame_layout.unwrap();
                let buffer = terminal.backend().buffer();
                let snapshot = compositor.snapshot.as_ref().unwrap();
                let node = |id: &str| snapshot.nodes.iter().find(|node| node.id == id).unwrap();
                let lines = snapshot.lines.join("\n");
                for (target, label) in [
                    (layout.title, i18n::tr!("ui-shell-guide-power")),
                    (
                        layout.status_message.unwrap(),
                        i18n::tr!("ui-shell-guide-notifications"),
                    ),
                    (
                        layout.time_button.unwrap(),
                        i18n::tr!("ui-shell-guide-clock"),
                    ),
                ] {
                    assert!(lines.contains(&label), "{label}");
                    let x = target.x + target.width / 2;
                    assert_eq!(buffer[(x, target.bottom())].symbol(), "↑");
                }
                let close = node("modal/first-run-guide.close");
                assert!(close.actionable && close.focused);
                assert_eq!(close.name, i18n::tr!("shell-close"));
                assert!(
                    !snapshot
                        .nodes
                        .iter()
                        .any(|node| node.id.starts_with("page/") && node.actionable)
                );
                let entry = node("page/home.entry.1");
                let point = (entry.rect.x, entry.rect.y);
                state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
                state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
                assert_eq!(state.focused_component(), ShellComponent::FirstRunGuide);
                assert_eq!(state.selected_home_entry_index(), 0);
                let dimmed = buffer[(0, height - 2)].clone();
                let header = buffer[(0, 0)].clone();
                state.apply_input(InputEvent::key(InputKey::Escape));
                draw(&mut compositor, &mut terminal, &mut state, &frame);
                let restored = terminal.backend().buffer();
                assert_eq!(restored[(0, 0)], header);
                if color == Ansi {
                    assert!(dimmed.modifier.contains(Modifier::DIM));
                    assert!(!restored[(0, height - 2)].modifier.contains(Modifier::DIM));
                } else {
                    assert_ne!(restored[(0, height - 2)].bg, dimmed.bg);
                }
            }
        }
    }
}

#[test]
fn show_back_button_controls_the_visible_escape_key_at_the_settings_root() {
    let mut state = animation_settings_session();
    let settings = state.pages.settings.settings_state.as_mut().unwrap();
    settings.animation_editor = None;
    settings.category = ui::SettingsCategory::System;
    settings.selected_field = ui::SettingsField::TopBarEsc;
    let mut compositor = ScreenCompositor {
        capture_enabled: true,
        ..Default::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
    for visible in [true, false, true] {
        let mut config = state.app.storage_config().clone();
        config.top_bar.show_esc = visible;
        state.replace_storage_config(config);
        let mut prepared = home_frame(&state, 0, true);
        prepared.page = Box::new(state.to_settings_view_model().unwrap());
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let back = compositor
            .snapshot
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|node| node.id == "chrome/shell.back");
        assert_eq!(back.is_some(), visible);
        if let Some(back) = back {
            assert_eq!(back.rect.x + back.rect.width, 108);
            assert_eq!(back.rect.y, 0);
            assert!(back.name.contains("Esc"));
            assert!(!back.enabled && !back.actionable);
            let point = (back.rect.x, back.rect.y);
            state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
            state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
            assert_eq!(state.active_screen(), ShellScreen::Settings);
        }
    }
}

#[test]
fn header_uses_all_free_space_and_aligns_status_in_the_painted_hit_region() {
    let mut state = session();
    let mut compositor = ScreenCompositor {
        capture_enabled: true,
        ..Default::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    state.notify_status("就绪");
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let default = state.frame_layout.unwrap();
    assert!(default.help_button.is_some());
    assert!(default.time_button.is_some());
    assert_eq!(
        default.back_action,
        Some(workspace_protocol::BackAction::PowerMenu)
    );

    let mut config = state.app.storage_config().clone();
    config.top_bar.show_time = false;
    config.top_bar.show_help = false;
    config.top_bar.show_esc = false;
    for alignment in [
        storage::StatusTextAlignment::Left,
        storage::StatusTextAlignment::Center,
        storage::StatusTextAlignment::Right,
    ] {
        config.top_bar.status_alignment = alignment;
        state.replace_storage_config(config.clone());
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let layout = state.frame_layout.unwrap();
        let area = layout.status_message.unwrap();
        assert_eq!(area.x, layout.title.right() + 1);
        assert_eq!(area.right(), layout.bounds.right());
        assert!(area.width > default.status_message.unwrap().width);
        assert_eq!(text(terminal.backend().buffer(), layout.title), "TundraUX");
        let remaining = area.width - 4;
        let offset = match alignment {
            storage::StatusTextAlignment::Left => 0,
            storage::StatusTextAlignment::Center => remaining / 2,
            storage::StatusTextAlignment::Right => remaining,
        };
        assert_eq!(
            terminal.backend().buffer()[(area.x + offset, area.y)].symbol(),
            "就"
        );
        assert_eq!(
            state.hit_map().target_at((area.right() - 1, area.y)),
            Some(ShellComponent::StatusBar)
        );
        let snapshot = compositor.snapshot.as_ref().unwrap();
        for id in [
            "shell.help",
            "shell.status.time",
            "shell.back",
            "shell.tasks",
        ] {
            assert!(
                !snapshot
                    .nodes
                    .iter()
                    .any(|node| node.id == format!("chrome/{id}")),
                "{id}"
            );
        }
        for component in [ShellComponent::ClockButton, ShellComponent::HelpButton] {
            assert!(!state.focus_order().contains(&component));
        }
    }
}

#[test]
fn global_notification_is_the_only_shell_modal_visual() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut prepared = home_frame(&state, 0, true);
    state.notify_modal(
        "Confirm operation",
        "Keep this dialog visible",
        ui::NotificationTone::Warning,
        vec![],
    );
    prepared.time_sync = Some(ui::TimeSyncDialogViewModel::new());
    prepared.chrome.status.toast = Some("Background toast".into());
    compositor.synchronize_toast(&prepared.chrome, prepared.context.motion);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let output = text(terminal.backend().buffer(), Rect::new(0, 0, 120, 40));
    assert!(output.contains("Keep this dialog visible"));
    assert!(!output.contains(&ui::TimeSyncDialogViewModel::new().message()));
}

#[test]
fn exit_dialog_round_trip_with_keyboard_mouse_or_touch_alone() {
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };

    // Touch uses the terminal's left-button stream with no hover event.
    for input_mode in ["keyboard", "mouse", "touch"] {
        let mut state = session();
        let original_page = state.active_page_id();
        let original_focus = state.focused_component();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let tap = |state: &mut ShellSession, area: Rect| {
            let point = (area.x + area.width / 2, area.y + area.height / 2);
            let kinds = if input_mode == "mouse" {
                vec![
                    MouseEventKind::Moved,
                    MouseEventKind::Down(MouseButton::Left),
                    MouseEventKind::Up(MouseButton::Left),
                ]
            } else {
                vec![
                    MouseEventKind::Down(MouseButton::Left),
                    MouseEventKind::Up(MouseButton::Left),
                ]
            };
            let at = Instant::now();
            for (index, kind) in kinds.into_iter().enumerate() {
                state.apply_input_at(
                    crossterm_event_to_input(Event::Mouse(MouseEvent {
                        kind,
                        column: point.0,
                        row: point.1,
                        modifiers: KeyModifiers::NONE,
                    })),
                    at + Duration::from_millis(index as u64 * 10),
                );
            }
        };
        if input_mode == "keyboard" {
            state.apply_input(crossterm_event_to_input(Event::Key(KeyEvent::new(
                KeyCode::Esc,
                KeyModifiers::NONE,
            ))));
        } else {
            let title = state.frame_layout.unwrap().title;
            tap(&mut state, title);
        }
        assert!(state.notification_has_active_modal(), "{input_mode}");
        assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
        let prepared = home_frame(&state, 50, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        if input_mode == "keyboard" {
            state.apply_input(crossterm_event_to_input(Event::Key(KeyEvent::new(
                KeyCode::Esc,
                KeyModifiers::NONE,
            ))));
        } else {
            let cancel = state
                .button_regions
                .iter()
                .find(|region| region.id.as_str().ends_with(".action.cancel"))
                .unwrap()
                .area;
            tap(&mut state, cancel);
        }
        assert!(!state.notification_has_active_modal(), "{input_mode}");
        assert!(!state.shutdown_requested());
        assert_eq!(state.active_page_id(), original_page);
        assert_eq!(state.focused_component(), original_focus);
        assert_eq!(
            state.interaction.keyboard_focus_visible(),
            input_mode == "keyboard"
        );
        assert!(state.interaction.button_capture.is_none());
    }
}

#[test]
fn rendered_chrome_buttons_hover_press_and_activate_only_on_release() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut prepared = home_frame(&state, 0, true);
    prepared.chrome.status.time_button_label = Some("12:00".into());
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let back = state
        .button_regions
        .iter()
        .find(|r| r.id.as_str() == "shell.power")
        .unwrap()
        .clone();
    let point = (back.area.x + 3, back.area.y);
    let theme = prepared.context.compatibility_theme();
    state.apply_input(InputEvent::mouse_moved(point));
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert_eq!(
        terminal.backend().buffer()[point].fg,
        theme.button_hover_color()
    );
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert_eq!(state.active_screen(), ShellScreen::Home);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert_eq!(
        terminal.backend().buffer()[point].fg,
        theme.button_pressed_color()
    );
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
    assert!(state.interaction.button_capture.is_none());
}

#[test]
fn newly_drawn_modal_button_highlights_without_a_previous_button_region() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);

    let id = state.notify_modal(
        "Review",
        "Body",
        ui::NotificationTone::Info,
        vec![ShellNotificationAction::new("ok", "OK")],
    );
    let ui::NotificationLayout::Dialog(dialog) = ui::notification_layout(
        state.frame_layout.unwrap().modal_area(),
        &state.to_notification_view_model().unwrap(),
    ) else {
        panic!("expected modal dialog");
    };
    let area = dialog.actions[0].area;
    let point = (area.x + area.width / 2, area.y);
    let button_id = format!("notification.{id}.action.ok");
    assert!(
        !state
            .button_regions
            .iter()
            .any(|region| region.id.as_str() == button_id)
    );

    state.apply_input(InputEvent::mouse_moved(point));
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let hovered = terminal.backend().buffer()[point].bg;
    state.apply_input(InputEvent::mouse_moved((0, 0)));
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    assert_ne!(terminal.backend().buffer()[point].bg, hovered);
}

#[test]
fn button_capture_cancels_outside_on_focus_loss_resize_and_page_change() {
    for cancel in 0..5 {
        let mut state = session();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let back = state
            .button_regions
            .iter()
            .find(|r| r.id.as_str() == "shell.power")
            .unwrap()
            .area;
        let point = (back.x + 3, back.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        match cancel {
            0 => {
                state.apply_input(InputEvent::mouse_up(PointerButton::Left, (0, 1)));
            }
            1 => {
                state.apply_input(InputEvent::FocusLost);
            }
            2 => {
                state.apply_input(InputEvent::Resize {
                    width: 130,
                    height: 42,
                });
            }
            3 => {
                state.enter_screen(ShellScreen::Clock);
            }
            _ => {
                state.apply_input(InputEvent::mouse_drag(PointerButton::Left, point));
            }
        }
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_ne!(state.active_screen(), ShellScreen::ExitConfirm);
        assert!(state.interaction.button_capture.is_none());
    }
}

#[test]
fn button_click_allows_short_presses_but_rejects_holds_over_500_ms() {
    for kind in 0..4 {
        for millis in [0, 1, 499, 500, 501, 2_000] {
            let mut state = session();
            if kind == 1 || kind == 2 {
                state.enter_screen(ShellScreen::Launcher);
                if kind == 2 {
                    state.pages.launcher.launcher_view_mode = ui::LauncherViewMode::Details;
                }
                state.refresh_hit_map();
            } else if kind == 3 {
                state.apply_input(InputEvent::key(InputKey::Escape));
            }
            let mut compositor = ScreenCompositor::default();
            let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
            let mut prepared = home_frame(&state, 0, true);
            let point = if kind == 1 || kind == 2 {
                let model = state.to_launcher_view_model();
                let ui::ShellLayout::Full { main, .. } =
                    state.shell_layout_for(Rect::new(0, 0, 120, 40))
                else {
                    panic!("full layout required");
                };
                let layout = ui::launcher_layout(main, &model);
                let editor = model
                    .items
                    .iter()
                    .position(|item| item.id == launch_service::EDITOR_ID)
                    .unwrap();
                let area = layout
                    .items
                    .iter()
                    .find(|item| item.index == editor)
                    .unwrap()
                    .area;
                prepared.page = Box::new(model);
                draw(&mut compositor, &mut terminal, &mut state, &prepared);
                (area.x + 1, area.y)
            } else {
                draw(&mut compositor, &mut terminal, &mut state, &prepared);
                let area = state
                    .button_regions
                    .iter()
                    .find(|region| {
                        if kind == 0 {
                            region.id.as_str() == "shell.power"
                        } else {
                            region.id.as_str().starts_with("notification.")
                        }
                    })
                    .unwrap()
                    .area;
                (area.x, area.y)
            };
            let now = Instant::now();
            let before = state.active_screen();
            let modal_before = state.notification_active_modal_id();
            state.apply_input_at(InputEvent::mouse_down(PointerButton::Left, point), now);
            assert_eq!(state.active_screen(), before);
            state.apply_input_at(
                InputEvent::mouse_up(PointerButton::Left, point),
                now + Duration::from_millis(millis),
            );
            let activated = match kind {
                0 => state.active_screen() == ShellScreen::ExitConfirm,
                1 | 2 => state.active_screen() == ShellScreen::Editor,
                _ => state.notification_active_modal_id() != modal_before,
            };
            assert_eq!(activated, millis <= 500, "kind={kind}, millis={millis}");
            assert!(state.interaction.button_capture.is_none());
            if millis > 500 {
                // A late extra release must not resurrect a cancelled click.
                state.apply_input_at(
                    InputEvent::mouse_up(PointerButton::Left, point),
                    now + Duration::from_millis(millis + 1),
                );
                assert_eq!(state.active_screen(), before);
                assert!(!state.shutdown_requested());
            }
        }
    }
}

#[test]
fn language_change_cancels_a_press_and_leaves_other_templates_alone() {
    let mut state = session();
    state.open_clock();
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut prepared = home_frame(&state, 0, true);
    prepared.page = Box::new(state.to_clock_view_model());
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let button = state
        .button_regions
        .iter()
        .find(|region| region.id.as_str() == "clock.new")
        .unwrap()
        .area;
    let point = (button.x + button.width / 2, button.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.interaction.button_capture.is_some());
    let dashboard = state.pages.system_status.clone();
    let settings = state.pages.settings.clone();
    let code = if state.language_code() == "zh-CN" {
        "en-US"
    } else {
        "zh-CN"
    };
    let (catalog, loaded) = state.prepare_language(code).unwrap();
    state.publish_language(catalog, loaded);
    assert_eq!(state.language_code(), code);
    assert!(state.interaction.button_capture.is_none());
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(state.pages.clock.clock_create_state.is_none());
    assert_eq!(state.pages.system_status, dashboard);
    assert_eq!(state.pages.settings, settings);
}

#[test]
fn clock_create_cancel_closes_on_release_with_or_without_hover() {
    for hover in [false, true] {
        let mut state = session();
        state.enter_screen(ShellScreen::Clock);
        state.restore_clock_profile(Default::default());
        state.open_clock_create_dialog();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut prepared = home_frame(&state, 0, true);
        prepared.page = Box::new(state.to_clock_view_model());
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let cancel = state
            .button_regions
            .iter()
            .find(|region| region.id.as_str() == "management.cancel.clock.create")
            .unwrap()
            .area;
        let point = (cancel.x + cancel.width / 2, cancel.y);
        if hover {
            state.apply_input(InputEvent::mouse_moved(point));
        }
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert!(state.pages.clock.clock_create_state.is_some());
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, (0, 0)));
        assert!(state.pages.clock.clock_create_state.is_some());
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(state.pages.clock.clock_create_state.is_none());
    }
}

#[test]
fn launcher_click_launches_only_after_matching_release_in_both_views() {
    for view in [
        ui::LauncherViewMode::LargeIcons,
        ui::LauncherViewMode::Details,
    ] {
        for cancel in 0..5 {
            let mut state = session();
            state.enter_screen(ShellScreen::Launcher);
            state.pages.launcher.launcher_view_mode = view;
            state.refresh_hit_map();
            let mut compositor = ScreenCompositor::default();
            let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
            let mut prepared = home_frame(&state, 0, true);
            let model = state.to_launcher_view_model();
            let ui::ShellLayout::Full { main, .. } =
                state.shell_layout_for(Rect::new(0, 0, 120, 40))
            else {
                panic!("full layout required");
            };
            let layout = ui::launcher_layout(main, &model);
            let editor = model
                .items
                .iter()
                .position(|item| item.id == launch_service::EDITOR_ID)
                .unwrap();
            let area = layout
                .items
                .iter()
                .find(|item| item.index == editor)
                .unwrap()
                .area;
            let point = (area.x + 1, area.y);
            prepared.page = Box::new(model);
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
            state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
            assert_eq!(state.active_screen(), ShellScreen::Launcher);
            match cancel {
                1 => {
                    state.apply_input(InputEvent::mouse_up(PointerButton::Left, (0, 0)));
                }
                2 => {
                    state.apply_input(InputEvent::FocusLost);
                }
                3 => {
                    state.apply_input(InputEvent::mouse_drag(PointerButton::Left, point));
                }
                4 => {
                    state.apply_input(InputEvent::Resize {
                        width: 130,
                        height: 42,
                    });
                }
                _ => {}
            }
            state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
            assert_eq!(
                state.active_screen(),
                if cancel == 0 {
                    ShellScreen::Editor
                } else {
                    ShellScreen::Launcher
                },
                "view={view:?}, cancel={cancel}"
            );
        }
    }
}

#[test]
fn home_entry_single_click_shows_complete_page_immediately_and_returns_without_morph() {
    struct StorageFixtureGuard(PathBuf);
    impl Drop for StorageFixtureGuard {
        fn drop(&mut self) {
            let _ = platform::cleanup_temp_path(&self.0);
        }
    }

    let root = platform::create_temp_dir(
        &std::env::temp_dir().join("TundraUX-shell-tests"),
        "home-launcher-click",
    )
    .expect("create private Launcher storage fixture");
    let _storage_guard = StorageFixtureGuard(root.clone());
    let paths = platform::build_linux_app_paths(
        root.join("Config"),
        root.join("Data"),
        root.join("Cache"),
        root.join("State"),
        root.join("Temp"),
    )
    .unwrap();
    let manager = StorageManager::open(paths.clone()).unwrap().manager;
    let user_dirs = platform::UserDirs::new(
        root.join("Desktop"),
        root.join("Documents"),
        root.join("Downloads"),
        root.join("Pictures"),
        root.join("Videos"),
        root.join("Music"),
        root.join("UserData"),
    )
    .unwrap();
    let platform = platform::mock::MockPlatform::new(user_dirs, paths);
    let launcher_session = || {
        let mut state = session();
        state.storage_manager = Some(manager.clone());
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
                source: identity::IdentitySource::SystemCurrentProcess,
                session_id: "click-session".into(),
                user_id: "click-user".into(),
                username: "click-user".into(),
                role: UserRole::User,
                started_at_epoch_ms: 1,
            })),
            Instant::now(),
        );
        state.refresh_hit_map();
        state
    };
    // Check the storage and authorization prerequisites through the real
    // keyboard path before testing pointer activation on an independent session.
    let mut keyboard_state = launcher_session();
    let launcher_index = keyboard_state
        .user_home_entries()
        .iter()
        .position(|entry| entry.icon_identity() == "launcher")
        .unwrap();
    keyboard_state.select_home_entry(launcher_index);
    keyboard_state.apply_input_with_platform(InputEvent::key(InputKey::Enter), &platform);
    assert_eq!(keyboard_state.active_screen(), ShellScreen::Launcher);
    assert!(keyboard_state.pages.common.error_message.is_none());

    for hover in [false, true] {
        let mut state = launcher_session();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, false);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let launcher_id = format!("home.entry.{launcher_index}");
        let area = state
            .button_regions
            .iter()
            .find(|r| r.id.as_str() == launcher_id)
            .unwrap()
            .area;
        let point = (area.x + 1, area.y);
        assert_eq!(state.home_entry_index_at(point), Some(launcher_index));
        if hover {
            state.apply_input_with_platform(InputEvent::mouse_moved(point), &platform);
        }
        let pressed_at = Instant::now();
        state.apply_input_with_platform_at(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
            pressed_at,
        );
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert_eq!(
            state
                .interaction
                .button_capture
                .as_ref()
                .map(|capture| capture.region.id.as_str()),
            Some(launcher_id.as_str())
        );
        state.apply_input_with_platform_at(
            InputEvent::mouse_up(PointerButton::Left, point),
            &platform,
            pressed_at + Duration::from_millis(10),
        );
        assert_eq!(state.active_screen(), ShellScreen::Launcher);
        assert!(state.pages.common.error_message.is_none());
        assert_eq!(state.content_opening_button(), Some(area));
        let mut prepared = home_frame(&state, 1, false);
        prepared.page = Box::new(state.to_launcher_view_model());
        assert!(draw(&mut compositor, &mut terminal, &mut state, &prepared));
        let first_main = state.frame_layout.unwrap().main;
        let first_text = text(terminal.backend().buffer(), first_main);
        assert!(first_text.chars().any(char::is_alphanumeric));
        prepared.context.motion.delta = ui::MotionTimings::PAGE;
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
        let main = state.frame_layout.unwrap().main;
        assert!(
            main.inner(ratatui::layout::Margin::new(1, 1))
                .positions()
                .any(|position| terminal.backend().buffer()[position]
                    .symbol()
                    .chars()
                    .any(char::is_alphanumeric))
        );
        let back = state.frame_layout.unwrap().back_button.unwrap();
        let point = (back.x + 1, back.y);
        state.apply_input_with_platform(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
        );
        state
            .apply_input_with_platform(InputEvent::mouse_up(PointerButton::Left, point), &platform);
        assert_eq!(state.active_screen(), ShellScreen::Home);
        let mut prepared = home_frame(&state, 2, false);
        assert!(draw(&mut compositor, &mut terminal, &mut state, &prepared));
        prepared.context.motion.delta = ui::MotionTimings::PAGE / 2;
        assert!(draw(&mut compositor, &mut terminal, &mut state, &prepared));
        assert_eq!(state.frame_layout.unwrap().main, main);
        assert!(
            text(terminal.backend().buffer(), main)
                .chars()
                .any(char::is_alphanumeric)
        );
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
        let text = area
            .positions()
            .map(|position| terminal.backend().buffer()[position].symbol())
            .collect::<String>();
        assert!(text.contains(&i18n::tr!("shell-launcher")));
    }
}

#[test]
fn exit_buttons_activate_on_first_release_across_ticks_and_redraws() {
    let root = std::env::temp_dir().join("tundra-exit-click-test");
    let user_dirs = platform::UserDirs::new(
        root.join("Desktop"),
        root.join("Documents"),
        root.join("Downloads"),
        root.join("Pictures"),
        root.join("Videos"),
        root.join("Music"),
        root.join("AppData"),
    )
    .unwrap();
    let paths = platform::build_windows_app_paths(
        root.join("Roaming"),
        root.join("Local"),
        root.join("Temp"),
    )
    .unwrap();
    let platform = platform::mock::MockPlatform::new(user_dirs, paths);
    for (id, expected, restart) in [
        ("restore-terminal", ShellAction::Exit, false),
        ("restart", ShellAction::Exit, true),
        ("reboot", ShellAction::Reboot, false),
        ("poweroff", ShellAction::PowerOff, false),
        ("cancel", ShellAction::Redraw, false),
    ] {
        let mut state = session();
        state.apply_input_with_platform(InputEvent::key(InputKey::Escape), &platform);
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let area = state
            .button_regions
            .iter()
            .find(|region| region.id.as_str().ends_with(&format!(".action.{id}")))
            .unwrap()
            .area;
        let point = (area.x, area.y);
        let pressed_at = Instant::now();
        state.apply_input_with_platform_at(
            InputEvent::mouse_down(PointerButton::Left, point),
            &platform,
            pressed_at,
        );
        assert!(!state.shutdown_requested());
        for millis in [50, 100] {
            state.apply_input_with_platform_at(
                InputEvent::Tick,
                &platform,
                pressed_at + Duration::from_millis(millis),
            );
            draw(&mut compositor, &mut terminal, &mut state, &prepared);
        }
        assert_eq!(
            state.apply_input_with_platform_at(
                InputEvent::mouse_up(PointerButton::Left, point),
                &platform,
                pressed_at + Duration::from_millis(150),
            ),
            expected,
            "first click on {id}",
        );
        assert_eq!(state.restart_requested, restart, "{id}");
        assert!(!state.notification_has_active_modal(), "{id}");
    }
}

#[test]
fn notification_button_release_after_focus_loss_does_not_activate() {
    let mut state = session();
    state.apply_input(InputEvent::key(InputKey::Escape));
    assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let prepared = home_frame(&state, 0, true);
    draw(&mut compositor, &mut terminal, &mut state, &prepared);
    let area = state
        .button_regions
        .iter()
        .find(|region| region.id.as_str().starts_with("notification."))
        .unwrap()
        .area;
    let point = (area.x, area.y);
    state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert!(state.notification_pointer_capture.is_some());
    state.apply_input(InputEvent::FocusLost);
    state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(!state.shutdown_requested());
    assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
}

#[test]
fn scrolling_or_leaving_a_pressed_modal_button_cancels_the_click() {
    for wheel in [false, true] {
        let mut state = session();
        state.apply_input(InputEvent::key(InputKey::Escape));
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, true);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let area = state
            .button_regions
            .iter()
            .find(|region| region.id.as_str().ends_with(".action.restore-terminal"))
            .unwrap()
            .area;
        let point = (area.x, area.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert!(state.interaction.button_capture.is_some());
        state.apply_input(if wheel {
            InputEvent::mouse_scroll(ScrollDirection::Down, point)
        } else {
            InputEvent::mouse_moved((0, 0))
        });
        state.apply_input(InputEvent::mouse_moved(point));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert!(!state.shutdown_requested());
        assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
        assert!(state.interaction.button_capture.is_none());
    }
}

#[test]
fn animation_form_screen_keyboard_targets_the_current_numeric_field() {
    let mut state = animation_settings_session();
    assert_eq!(
        state.page_keyboard_identity().as_deref(),
        Some("settings-editor:animation")
    );
    assert!(state.keyboard_launcher_area().is_some());
    state.toggle_input_keyboard();
    assert!(state.input_keyboard_open());
    state
        .pages
        .settings
        .settings_state
        .as_mut()
        .unwrap()
        .animation_editor
        .as_mut()
        .unwrap()
        .form
        .selected = 1;
    assert!(state.sync_input_keyboard());
    state.toggle_input_keyboard();
    state.toggle_input_keyboard();
    assert_eq!(
        state
            .pages
            .settings
            .settings_state
            .as_ref()
            .unwrap()
            .animation_editor
            .as_ref()
            .unwrap()
            .form
            .selected,
        0
    );
}

#[test]
fn closing_modal_keeps_next_text_input_and_ignores_the_old_mouse_release() {
    let platform = platform::mock::UnsupportedPlatform;
    for input in [
        InputEvent::key(InputKey::Char('7')),
        InputEvent::Paste("7".into()),
    ] {
        let mut state = session();
        state.set_navigation_path(vec![ShellScreen::Launcher]);
        state.pages.launcher.search.set_focused(true);
        state.refresh_hit_map();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut frame = home_frame(&state, 0, false);
        frame.page = Box::new(state.to_launcher_view_model());
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        state.notify_modal("Review", "Body", ui::NotificationTone::Info, Vec::new());
        state.refresh_hit_map();
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        let now = Instant::now();
        let cancel = compositor
            .prepare_input(
                &mut state,
                InputEvent::key(InputKey::Escape),
                &platform,
                now,
            )
            .unwrap();
        assert!(
            compositor
                .dispatch_input(&mut state, cancel, &platform, now)
                .1
        );
        assert!(state.notification_has_active_modal());
        assert!(
            compositor
                .prepare_input(
                    &mut state,
                    InputEvent::mouse_up(PointerButton::Left, (40, 20)),
                    &platform,
                    now
                )
                .is_none()
        );
        assert_eq!(state.pages.launcher.search.value(), "");
        let prepared = compositor
            .prepare_input(&mut state, input, &platform, now)
            .expect("new text remains routable");
        compositor.dispatch_input(&mut state, prepared, &platform, now);
        assert!(!state.notification_has_active_modal());
        assert_eq!(state.pages.launcher.search.value(), "7");
        assert!(compositor.take_deferred_close(&state).is_none());
    }
}

#[test]
fn word_preview_animates_until_the_document_is_visible() {
    use ui::ColorCapability::{Ansi, TrueColor};

    let mut state = session();
    state.open_editor();
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/editor/preview.docx");
    assert!(state.open_editor_path(path));
    let mut compositor = ScreenCompositor::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    for language in ["zh-CN", "en-US"] {
        state.language = Arc::new(state.prepare_language(language).unwrap().1.snapshot);
        let _language = i18n::enter_snapshot(state.language.clone());
        let label = i18n::tr!("shell-loading-document");
        for (width, height) in [(108, 20), (120, 36), (180, 50)] {
            terminal.backend_mut().resize(width, height);
            for (ms, color, reduced, interval) in [
                (0, TrueColor, false, Some(50)),
                (80, Ansi, false, Some(80)),
                (160, TrueColor, true, None),
            ] {
                let mut frame = home_frame(&state, ms, reduced);
                frame.context.capabilities.color = color;
                frame.page = Box::new(state.to_editor_view_model());
                draw(&mut compositor, &mut terminal, &mut state, &frame);
                let canvas = state.editor_current_layout().canvas;
                let symbol = ui::BusyIndicator::from_motion(frame.context.motion).symbol();
                let body = text(terminal.backend().buffer(), canvas);
                assert!(body.contains(&format!("{symbol} {label}")), "{body}");
                assert_eq!(
                    compositor.next_redraw_in(),
                    interval.map(Duration::from_millis)
                );
            }
        }
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    while state.pages.editor.editor_load_state.is_some()
        || state.editor_read_only_layout_has_background_work()
    {
        state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let mut frame = home_frame(&state, 240, false);
    frame.page = Box::new(state.to_editor_view_model());
    draw(&mut compositor, &mut terminal, &mut state, &frame);
    let body = text(
        terminal.backend().buffer(),
        state.editor_current_layout().canvas,
    );
    assert!(body.contains("巡检报告"), "{body}");
    assert_eq!(compositor.next_redraw_in(), None);
}

#[test]
fn visible_busy_state_requests_only_its_shared_interval_and_reduced_motion_is_static() {
    for reduced in [false, true] {
        let mut state = session();
        state.set_navigation_path(vec![ShellScreen::Diagnostics]);
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut frame = home_frame(&state, 0, reduced);
        let mut diagnostics = state.to_diagnostics_view_model();
        diagnostics.scanning = true;
        frame.page = Box::new(diagnostics);
        assert_eq!(
            draw(&mut compositor, &mut terminal, &mut state, &frame),
            !reduced
        );
        assert_eq!(
            compositor.next_redraw_in(),
            (!reduced).then_some(Duration::from_millis(50))
        );
        frame.page = Box::new(state.to_diagnostics_view_model());
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &frame));
        assert_eq!(compositor.next_redraw_in(), None);
    }
}

#[test]
fn shell_modal_dims_the_page_while_the_first_frame_exposes_its_actions() {
    let mut state = session();
    let mut compositor = ScreenCompositor::default();
    compositor.capture_enabled = true;
    let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
    let frame = home_frame(&state, 0, true);
    assert!(!draw(&mut compositor, &mut terminal, &mut state, &frame));
    let point = (0, 3);
    let background = terminal.backend().buffer()[point].bg;
    state.help_open = true;
    state.refresh_hit_map();
    let mut frame = home_frame(&state, 0, true);
    frame.help = Some(state.to_page_help_view_model());
    assert!(!draw(&mut compositor, &mut terminal, &mut state, &frame));
    assert_ne!(terminal.backend().buffer()[point].bg, background);
    let snapshot = compositor.snapshot.as_ref().unwrap();
    let close = snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with("/notification.page-help.action.close"))
        .unwrap();
    assert!(close.actionable);
    assert!(
        snapshot
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("page/"))
            .all(|node| !node.actionable)
    );
}

#[test]
fn auto_admin_entry_accepts_keyboard_and_pointer_operations_on_its_first_frame() {
    for keyboard in [false, true] {
        let mut state = session();
        let mut compositor = ScreenCompositor::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let prepared = home_frame(&state, 0, false);
        draw(&mut compositor, &mut terminal, &mut state, &prepared);
        let (responses, _inputs) = mpsc::channel();
        state
            .begin_auto_admin("Immediate operation".into(), true, responses)
            .unwrap();
        assert!(draw(&mut compositor, &mut terminal, &mut state, &prepared));
        let dialog = ui::auto_admin_layout_in(
            state.auto_admin_available_area(),
            &state.auto_admin_view().unwrap(),
        )
        .dialog;
        let point = (dialog.x + 1, dialog.y + 1);
        let input = if keyboard {
            InputEvent::key(InputKey::Tab)
        } else {
            InputEvent::mouse_down(PointerButton::Left, point)
        };
        compositor.prepare_input(
            &mut state,
            input,
            &platform::mock::UnsupportedPlatform,
            Instant::now(),
        );
        assert!(!compositor.motion.is_running());
        assert!(state.auto_admin_visible());
        if !keyboard {
            assert_eq!(state.interaction.pointer_position, Some(point));
        }
        assert!(!draw(&mut compositor, &mut terminal, &mut state, &prepared));
        assert!(text(terminal.backend().buffer(), dialog).contains("Immediate operation"));
    }
}

#[test]
fn notification_panel_automation_renders_both_languages_and_scrolls_at_minimum_size() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for (language, clear, source) in [
        ("en-US", "Clear all", "Desktop"),
        ("zh-CN", "全部清除", "桌面"),
    ] {
        let mut state = session();
        state.terminal_size = (108, 20);
        state.language = Arc::new(
            i18n::LanguageSnapshot::load(&assets, language, 1)
                .unwrap()
                .snapshot,
        );
        let _language = i18n::enter_snapshot(state.language.clone());
        state.notify_status("Full header");
        state.notify_alert_with_tone(
            format!("{}END_OF_REPORT", "长报告👩‍💻 ".repeat(160)),
            ui::NotificationTone::Error,
        );
        state.clear_notification_alert();
        state.open_status_details();
        let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
        let mut compositor = ScreenCompositor {
            capture_enabled: true,
            ..Default::default()
        };
        let frame = home_frame(&state, 500, true);
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        let snapshot = compositor.snapshot.as_ref().unwrap();
        let has_text = |snapshot: &shell_control::Snapshot, text: &str| {
            snapshot.lines.iter().any(|line| line.contains(text))
        };
        assert!(has_text(snapshot, "Full header"));
        assert!(has_text(snapshot, source));
        assert!(
            snapshot
                .nodes
                .iter()
                .any(|n| n.actionable && n.id.ends_with(".action.clear") && n.name == clear)
        );
        assert!(
            snapshot
                .nodes
                .iter()
                .any(|n| n.actionable && n.id.contains(".action.dismiss-"))
        );
        let panel_id = state.notification_active_modal_id();
        state.notify_status("Updated status\n完整详情");
        let frame = home_frame(&state, 600, true);
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        let snapshot = compositor.snapshot.as_ref().unwrap();
        assert!(snapshot.lines[0].contains("Updated status"));
        assert!(
            snapshot.lines[1..]
                .iter()
                .any(|line| line.contains("Updated status"))
        );
        assert!(
            snapshot.lines[1..]
                .iter()
                .any(|line| line.contains("完整详情"))
        );
        assert!(!has_text(snapshot, "Full header"));
        assert_eq!(state.notification_active_modal_id(), panel_id);
        state.apply_input(InputEvent::key(InputKey::End));
        draw(&mut compositor, &mut terminal, &mut state, &frame);
        assert!(has_text(
            compositor.snapshot.as_ref().unwrap(),
            "END_OF_REPORT"
        ));
        assert!(state.status_details_visible());
    }
}
