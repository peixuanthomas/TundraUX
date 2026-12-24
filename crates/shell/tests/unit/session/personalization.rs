use super::*;

struct PersonalizationTempGuard(PathBuf);

impl Drop for PersonalizationTempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture(pending: bool) -> (PersonalizationTempGuard, StorageManager, AuthSession) {
    static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "tundra-personalization-{sequence}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = platform::build_linux_app_paths(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("state"),
        root.join("temp"),
    )
    .unwrap();
    let manager = StorageManager::open(paths).unwrap().manager;
    let session = AuthSession {
        source: identity::IdentitySource::LinuxCurrentProcess,
        session_id: "linux-session".into(),
        user_id: "linux-uid-1000".into(),
        username: "peixuan".into(),
        role: UserRole::Admin,
        started_at_epoch_ms: 1,
    };
    if !pending {
        manager.update_profile(&session.username, |_| {}).unwrap();
    }
    (PersonalizationTempGuard(root), manager, session)
}

fn copy_assets(source: &std::path::Path, destination: &std::path::Path) {
    std::fs::create_dir_all(destination).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_assets(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn linux_state(manager: &StorageManager, images: bool) -> ShellSession {
    let mut startup = ShellStartupState::clean(
        PlatformKind::Linux,
        PlatformCapabilities::native_supported(),
    );
    startup.storage_manager = Some(manager.clone());
    // Keep language loading and resource repair isolated from other fixtures.
    let assets = manager
        .layout()
        .config_path
        .parent()
        .unwrap()
        .join("test-assets");
    copy_assets(
        std::path::Path::new(ascii_assets::CANONICAL_ASSETS_DIR),
        &assets,
    );
    let (store, _) = ui::AsciiAssetStore::load_default_with_root_and_recovery(&assets).unwrap();
    let mut state = ShellSession::new_with_runtime_services(
        ShellLaunchConfig::default(),
        (120, 40),
        startup,
        ui::RuntimeAsciiAssets::from_store(store),
        ShellRuntimeServices {
            window_owner: Default::default(),
            window_session: None,
            language: None,
            terminal_capabilities: ui::RenderCapabilities {
                image_protocol: images,
                ..Default::default()
            },
            explorer: None,
            diagnostics: None,
            editor: ShellEditorTaskRuntime::unavailable(),
            settings: ShellSettingsTaskRuntime::unavailable(),
        },
        None,
    );
    // Resource normalization can report a startup repair; acknowledge it just
    // as the terminal user does before entering the onboarding flow.
    if state.app.notification_center().active_modal().is_some() {
        state.apply_input(InputEvent::from_key_label("Enter"));
    }
    state
}

fn advance_to_theme(state: &mut ShellSession) {
    assert_eq!(state.to_setup_view_model().page.step, "language-time");
    assert_eq!(
        state.focused_component(),
        ShellComponent::Wizard("SetupLanguage")
    );
    state.apply_input(InputEvent::from_key_label("Down"));
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
    assert!(state.auth_session().is_none());
}

fn focus_setup(state: &mut ShellSession, component: ShellComponent) {
    for _ in state.focus_order() {
        if state.focused_component() == component {
            return;
        }
        state.apply_input(InputEvent::from_key_label("Tab"));
    }
    panic!("missing setup focus for {component:?}");
}

fn advance_to_icons(state: &mut ShellSession) {
    assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.to_setup_view_model().page.step, "icons-motion");
}

#[test]
fn enter_advances_while_space_activates_the_current_field() {
    use tundra_sdk::wizard::Event;

    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, true);
    state.set_setup_graphics_support(&ui::TerminalGraphicsProbeStatus::Verified(
        ui::EditorGraphicsProtocol::Kitty,
    ));
    state.attach_system_session(session);
    let language = state.to_setup_view_model();
    assert_eq!(language.interaction.focused, Some("SetupLanguage"));
    state.apply_input(InputEvent::key(InputKey::Space));
    assert_eq!(
        state.to_setup_view_model().page.selection("SetupLanguage"),
        language.page.selection("SetupLanguage")
    );
    state.apply_input(InputEvent::key(InputKey::Enter));
    assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
    focus_setup(&mut state, ShellComponent::Wizard("SetupBorder"));
    let before = state.to_setup_view_model();
    state.apply_input(InputEvent::key(InputKey::Char(' ')));
    assert_ne!(
        state.to_setup_view_model().page.selection("SetupBorder"),
        before.page.selection("SetupBorder")
    );
    advance_to_icons(&mut state);
    focus_setup(&mut state, ShellComponent::Wizard("SetupIcons"));
    state.apply_input(InputEvent::key(InputKey::Space));
    let mut model = state.to_setup_view_model();
    assert_eq!(model.page.selection("SetupIcons"), Some("image"));
    for id in [
        "SetupReviewLanguageTime",
        "SetupReviewThemeFrame",
        "SetupDefaults",
        "SetupBack",
        "SetupNext",
    ] {
        model.interaction.focused = Some(id);
        for enter in [true, false] {
            assert_eq!(model.activate_focus(enter), Some(Event::Invoke(id)));
        }
    }
}

#[test]
fn linux_first_login_requires_personalization_and_persists_terminal_safe_choices() {
    for images in [false, true] {
        let (_guard, manager, session) = fixture(true);
        let mut expected_config = manager.load_config().unwrap();
        let mut state = linux_state(&manager, images);
        assert!(!state.graphical_icons_enabled());
        state.attach_system_session(session.clone());
        assert_eq!(state.active_screen(), ShellScreen::FirstRunSetup);
        assert!(matches!(
            state.to_setup_view_model().page.preview,
            tundra_sdk::wizard::Preview::Clock { system: true, .. }
        ));
        assert!(
            !state
                .focus_order()
                .contains(&ShellComponent::Wizard("SetupTimezone"))
        );
        advance_to_theme(&mut state);
        expected_config.language = state.selected_setup_language_value();
        assert!(state.auth_session().is_none());
        assert!(state.app.active_appearance().is_none());
        assert!(state.clock_scheduler.is_none());
        // Home shortcuts cannot bypass setup. Appearance input uses existing routing.
        state.apply_input(InputEvent::from_key_label("e"));
        assert_eq!(state.active_screen(), ShellScreen::FirstRunSetup);
        focus_setup(&mut state, ShellComponent::Wizard("SetupBorder"));
        state.apply_input(InputEvent::from_key_label("Right"));
        advance_to_icons(&mut state);
        assert!(manager.load_profile(&session.username).unwrap().is_none());
        state.apply_input(InputEvent::from_key_label("Enter"));
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert_eq!(state.auth_session(), Some(&session));
        assert!(state.pending_personalization_session.is_none());
        let record = manager.load_profile(&session.username).unwrap().unwrap();
        assert_eq!(record.appearance.border_shape, storage::BorderShape::Square);
        assert_eq!(
            record.appearance.icon_display_mode,
            storage::IconDisplayMode::Ascii
        );
        assert_eq!(state.app.active_appearance(), Some(&record.appearance));
        assert!(!state.graphical_icons_enabled());
        assert_eq!(manager.load_config().unwrap(), expected_config);
        // Completion survives a new shell process/session.
        let mut reopened = linux_state(&manager, images);
        reopened.attach_system_session(session);
        assert_eq!(reopened.active_screen(), ShellScreen::Home);
        assert!(!reopened.graphical_icons_enabled());
        assert_eq!(reopened.app.active_appearance(), Some(&record.appearance));
    }
}

#[test]
fn setup_image_icons_accept_only_verified_terminal_graphics() {
    use ratatui::{Terminal, backend::TestBackend};
    use shell_control::{Action, Button, Target};
    use storage::IconDisplayMode;
    use ui::{SetupIconSupport, TerminalGraphicsProbeStatus};

    let cases = [
        (
            TerminalGraphicsProbeStatus::Verified(ui::EditorGraphicsProtocol::Kitty),
            SetupIconSupport::Available,
        ),
        (
            TerminalGraphicsProbeStatus::Unsupported,
            SetupIconSupport::Unsupported,
        ),
        (
            TerminalGraphicsProbeStatus::NoResponse {
                reason: "timeout".into(),
            },
            SetupIconSupport::Unresponsive,
        ),
    ];
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    for (probe, support) in cases {
        let images = support == SetupIconSupport::Available;
        let (_guard, manager, session) = fixture(true);
        let mut state = linux_state(&manager, images);
        state.set_setup_graphics_support(&probe);
        state.attach_system_session(session.clone());
        advance_to_theme(&mut state);
        advance_to_icons(&mut state);
        let model = state.to_setup_view_model();
        assert_eq!(state.setup_icon_support(), support);
        assert!(!(model.page.selection("SetupIcons") == Some("image")));
        assert!(!state.notification_has_active_modal());
        assert_eq!(
            model.page.field("SetupIcons").unwrap().choices[0].enabled,
            images
        );

        let _language = i18n::enter_snapshot(state.language.clone());
        let mut compositor = ScreenCompositor::default();
        compositor.capture_enabled = true;
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let now = Instant::now();
        let prepared = compositor.prepare(
            &state,
            &host,
            now,
            Default::default(),
            ui::RenderContext::default(),
            None,
        );
        terminal
            .draw(|frame| {
                compositor.render(frame, &mut state, &prepared, None, None);
            })
            .unwrap();
        let snapshot = compositor.snapshot.as_ref().unwrap();
        let image = snapshot
            .nodes
            .iter()
            .find(|node| node.id == "page/setup.icons.image")
            .expect("the image option stays visible");
        assert_eq!(image.enabled, images);
        assert!(!image.selected);
        assert!(image.rect.width > 0 && image.rect.height > 0);
        let screen_text = snapshot.lines.join("\n");
        let unsupported = i18n::tr!("app-setup-images-unsupported");
        let unresponsive = i18n::tr!("app-setup-images-unresponsive");
        assert_eq!(
            screen_text.contains(&unsupported),
            support == SetupIconSupport::Unsupported
        );
        assert_eq!(
            screen_text.contains(&unresponsive),
            support == SetupIconSupport::Unresponsive
        );

        let click = |target| Action::Click {
            target,
            button: Button::Left,
            double: false,
        };
        let action = click(Target::Id {
            id: image.id.clone(),
        });
        let events = if images {
            super::automation::action_events(&action, snapshot).unwrap()
        } else {
            assert_eq!(
                super::automation::action_events(&action, snapshot),
                Err("target_unavailable")
            );
            let x = image.rect.x + image.rect.width / 2;
            let y = image.rect.y + image.rect.height / 2;
            super::automation::action_events(&click(Target::Position { x, y }), snapshot).unwrap()
        };
        let platform = platform::mock::UnsupportedPlatform;
        for (delay, event) in events {
            let at = now + delay;
            let input = crate::crossterm_event_to_input(event);
            if let Some(input) = compositor.prepare_input(&mut state, input, &platform, at) {
                compositor.dispatch_input(&mut state, input, &platform, at);
            }
            if delay.is_zero() {
                assert!(
                    !(state.to_setup_view_model().page.selection("SetupIcons") == Some("image"))
                );
            }
        }
        assert_eq!(
            (state.to_setup_view_model().page.selection("SetupIcons") == Some("image")),
            images
        );
        if !images {
            focus_setup(&mut state, ShellComponent::Wizard("SetupIcons"));
            for key in ["Left", "Right", " "] {
                state.apply_input(InputEvent::from_key_label(key));
                assert!(
                    !(state.to_setup_view_model().page.selection("SetupIcons") == Some("image"))
                );
            }
        }
        focus_setup(&mut state, ShellComponent::Wizard("SetupMotion"));
        state.apply_input(InputEvent::from_key_label("Right"));
        assert!((state.to_setup_view_model().page.selection("SetupMotion") == Some("reduced")));
        state.apply_input(InputEvent::from_key_label("Enter"));
        assert_eq!(state.active_screen(), ShellScreen::Home);

        let appearance = manager
            .load_profile(&session.username)
            .unwrap()
            .unwrap()
            .appearance;
        assert_eq!(
            appearance.icon_display_mode,
            if images {
                IconDisplayMode::Image
            } else {
                IconDisplayMode::Ascii
            }
        );
        assert_eq!(
            appearance.motion_preference,
            storage::MotionPreference::Reduced
        );
        assert_eq!(state.graphical_icons_enabled(), images);
    }
}

#[test]
fn finishing_setup_shows_the_guide_immediately_and_returns_focus_to_home_on_close() {
    use ratatui::{Terminal, backend::TestBackend};
    use storage::MotionPreference::{Full, Reduced};

    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    let platform = platform::mock::UnsupportedPlatform;
    for (finish_key, draft_motion, saved_motion) in [
        (InputKey::Enter, Full, Full),
        (InputKey::Enter, Reduced, Reduced),
        (InputKey::F(9), Reduced, Full),
    ] {
        let (_guard, manager, session) = fixture(true);
        let mut state = linux_state(&manager, false);
        state.terminal_size = (108, 20);
        state.attach_system_session(session);
        advance_to_theme(&mut state);
        advance_to_icons(&mut state);
        focus_setup(&mut state, ShellComponent::Wizard("SetupMotion"));
        if draft_motion == Reduced {
            state.apply_input(InputEvent::key(InputKey::Right));
        }
        assert_eq!(
            (state.to_setup_view_model().page.selection("SetupMotion") == Some("reduced")),
            draft_motion == Reduced
        );

        let context = |state: &ShellSession| {
            ui::RenderContext::from_theme(
                &ui::TundraTheme::default_dark(),
                ui::MotionFrame {
                    reduced_motion: super::runtime::reduced_motion_enabled(state),
                    ..Default::default()
                },
                state.render_capabilities(),
            )
        };
        let now = Instant::now();
        let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
        let mut draw = |compositor: &mut ScreenCompositor, state: &mut ShellSession| {
            let _language = i18n::enter_snapshot(state.language.clone());
            let prepared =
                compositor.prepare(state, &host, now, Default::default(), context(state), None);
            let mut running = false;
            terminal
                .draw(|frame| running = compositor.render(frame, state, &prepared, None, None))
                .unwrap();
            running
        };
        let mut compositor = ScreenCompositor::default();
        draw(&mut compositor, &mut state);
        let finish = compositor
            .prepare_input(&mut state, InputEvent::key(finish_key), &platform, now)
            .unwrap();
        assert!(
            !compositor
                .dispatch_input(&mut state, finish, &platform, now)
                .1
        );
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert_eq!(
            state.app.active_appearance().unwrap().motion_preference,
            saved_motion
        );
        compositor.synchronize_after_input(&state, &context(&state));

        assert!(!draw(&mut compositor, &mut state));
        assert_eq!(compositor.next_redraw_in(), None);
        assert_eq!(state.focused_component(), ShellComponent::FirstRunGuide);
        state.apply_input(InputEvent::key(InputKey::Enter));
        assert_eq!(state.focused_component(), ShellComponent::Home);
        draw(&mut compositor, &mut state);
        let target = state
            .button_regions
            .iter()
            .find(|region| region.id.as_str() == "home.entry.1" && !region.disabled)
            .expect("Home shortcuts are clickable as soon as the guide closes")
            .area;
        let point = (target.x + target.width / 2, target.y + target.height / 2);
        assert_eq!(state.selected_home_entry_index(), 0);
        for input in [
            InputEvent::mouse_down(PointerButton::Left, point),
            InputEvent::mouse_up(PointerButton::Left, point),
        ] {
            if let Some(input) = compositor.prepare_input(&mut state, input, &platform, now) {
                assert!(
                    !compositor
                        .dispatch_input(&mut state, input, &platform, now)
                        .1
                );
            }
        }
        assert_eq!(state.selected_home_entry_index(), 1);
    }
}

#[test]
fn setup_f9_keeps_locale_and_saves_default_appearance() {
    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, true);
    state.attach_system_session(session.clone());
    advance_to_theme(&mut state);
    let language = state.selected_setup_language_value();
    assert_ne!(language, manager.load_config().unwrap().language);
    focus_setup(&mut state, ShellComponent::Wizard("SetupTheme"));
    state.apply_input(InputEvent::from_key_label("Right"));
    assert_ne!(
        state
            .to_setup_view_model()
            .page
            .field("SetupTheme")
            .unwrap()
            .selected_index(),
        Some(0)
    );
    focus_setup(&mut state, ShellComponent::Wizard("SetupColorMode"));
    state.apply_input(InputEvent::from_key_label("Right"));
    assert!(
        !state
            .to_setup_view_model()
            .page
            .appearance
            .unwrap()
            .full_color
    );
    focus_setup(&mut state, ShellComponent::Wizard("SetupBorder"));
    state.apply_input(InputEvent::from_key_label("Right"));
    assert!(state.to_setup_view_model().page.appearance.unwrap().square);
    advance_to_icons(&mut state);
    focus_setup(&mut state, ShellComponent::Wizard("SetupIcons"));
    state.apply_input(InputEvent::from_key_label("Right"));
    assert!((state.to_setup_view_model().page.selection("SetupIcons") == Some("image")));
    focus_setup(&mut state, ShellComponent::Wizard("SetupMotion"));
    state.apply_input(InputEvent::from_key_label("Right"));
    assert!((state.to_setup_view_model().page.selection("SetupMotion") == Some("reduced")));

    state.apply_input(InputEvent::key(InputKey::F(9)));
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert_eq!(manager.load_config().unwrap().language, language);
    let appearance = manager
        .load_profile(&session.username)
        .unwrap()
        .unwrap()
        .appearance;
    assert_eq!(
        appearance,
        storage::AppearanceConfig {
            icon_display_mode: storage::IconDisplayMode::Ascii,
            color_scheme: Some(ascii_assets::color_schemes()[0].id.clone()),
            ..Default::default()
        }
    );
}

#[test]
fn color_mode_switches_live_and_an_ansi_terminal_preserves_the_preference() {
    use storage::ColorMode;
    use ui::ColorCapability::{Ansi, TrueColor};
    let (_guard, manager, session) = fixture(false);
    manager
        .update_profile(&session.username, |profile| {
            profile.appearance.icon_display_mode = storage::IconDisplayMode::Image;
            profile.appearance.accent_color = storage::BorderColor::Magenta;
            profile.appearance.border_color = storage::BorderColor::Blue;
        })
        .unwrap();
    let mut state = linux_state(&manager, true);
    state.attach_system_session(session.clone());
    state.open_settings();
    let item = |state: &ShellSession| {
        state
            .to_settings_view_model()
            .unwrap()
            .cards
            .into_iter()
            .flat_map(|card| card.items)
            .find(|item| item.field == ui::SettingsField::ColorMode)
            .unwrap()
    };
    let index = state
        .to_settings_view_model()
        .unwrap()
        .cards
        .iter()
        .flat_map(|card| &card.items)
        .position(|item| item.field == ui::SettingsField::ColorMode)
        .unwrap();
    state.select_settings_field_at(index);
    for (key, expected, color) in [
        ("Enter", ColorMode::Classic, Ansi),
        (" ", ColorMode::Full, TrueColor),
    ] {
        state.apply_input(InputEvent::from_key_label(key));
        assert_eq!(state.render_capabilities().color, color);
        assert_eq!(state.graphical_icons_enabled(), expected == ColorMode::Full);
        assert!(item(&state).enabled);
        let saved = manager
            .load_profile(&session.username)
            .unwrap()
            .unwrap()
            .appearance;
        assert_eq!(saved.color_mode, expected);
        assert_eq!(saved.accent_color, storage::BorderColor::Magenta);
        assert_eq!(saved.border_color, storage::BorderColor::Blue);
        assert_eq!(saved.icon_display_mode, storage::IconDisplayMode::Image);
        state.warn_if_full_color_unavailable();
        assert!(state.to_notification_view_model().is_none());
    }
    state.terminal_capabilities.color = Ansi;
    assert_eq!(state.render_capabilities().color, Ansi);
    assert!(!state.graphical_icons_enabled());
    let disabled = item(&state);
    assert!(!disabled.enabled);
    assert_eq!(disabled.value, i18n::tr!("settings-color-classic"));
    state.apply_input(InputEvent::from_key_label("Enter"));
    state.apply_input(InputEvent::from_key_label(" "));
    assert_eq!(
        manager
            .load_profile(&session.username)
            .unwrap()
            .unwrap()
            .appearance
            .color_mode,
        ColorMode::Full
    );
    state.warn_if_full_color_unavailable();
    assert_eq!(
        state.to_notification_view_model().unwrap().title,
        i18n::tr!("shell-terminal-full-color-unavailable")
    );
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert!(state.to_notification_view_model().is_none());
}

#[test]
fn interrupted_linux_personalization_resumes_and_existing_profiles_skip_it() {
    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, false);
    state.attach_system_session(session.clone());
    drop(state);
    assert!(manager.load_profile("peixuan").unwrap().is_none());
    let mut reopened = linux_state(&manager, false);
    reopened.attach_system_session(session.clone());
    assert_eq!(reopened.active_screen(), ShellScreen::FirstRunSetup);
    // A saved profile for another username with the same UID is not inherited.
    manager.update_profile(&session.username, |_| {}).unwrap();
    let mut renamed = linux_state(&manager, false);
    let mut session = session;
    session.username = "renamed-user".into();
    renamed.attach_system_session(session);
    assert_eq!(renamed.active_screen(), ShellScreen::FirstRunSetup);
    assert!(renamed.auth_session().is_none());
}

#[test]
fn save_failure_keeps_linux_personalization_pending_and_allows_retry() {
    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, false);
    let original_config = manager.load_config().unwrap();
    state.attach_system_session(session);
    advance_to_theme(&mut state);
    focus_setup(&mut state, ShellComponent::Wizard("SetupBorder"));
    state.apply_input(InputEvent::from_key_label("Right"));
    advance_to_icons(&mut state);
    let profiles_path = &manager.layout().profiles_path;
    let backup = profiles_path.with_extension("test-backup");
    std::fs::rename(profiles_path, &backup).unwrap();
    std::fs::create_dir(profiles_path).unwrap();
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.active_screen(), ShellScreen::FirstRunSetup);
    assert_eq!(state.to_setup_view_model().page.step, "icons-motion");
    assert!(state.auth_session().is_none());
    assert!(state.pending_personalization_session.is_some());
    let failed = state.to_setup_view_model();
    assert!(failed.page.error.is_some());
    assert!(!failed.page.saving);
    assert!(failed.page.appearance.unwrap().square);
    assert_eq!(manager.load_config().unwrap(), original_config);
    std::fs::remove_dir(profiles_path).unwrap();
    std::fs::rename(backup, profiles_path).unwrap();
    assert!(manager.load_profile("peixuan").unwrap().is_none());
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.active_screen(), ShellScreen::Home);
    let saved = manager.load_profile("peixuan").unwrap().unwrap();
    assert_eq!(saved.appearance.border_shape, storage::BorderShape::Square);
}

#[test]
fn config_save_failure_keeps_linux_setup_pending_and_allows_retry() {
    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, false);
    state.attach_system_session(session);
    advance_to_theme(&mut state);
    advance_to_icons(&mut state);
    let config_path = &manager.layout().config_path;
    let backup = config_path.with_extension("test-backup");
    std::fs::rename(config_path, &backup).unwrap();
    std::fs::create_dir(config_path).unwrap();
    let saved_timezone = state.app.storage_config().timezone.clone();
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.active_screen(), ShellScreen::FirstRunSetup);
    assert!(state.auth_session().is_none());
    let failed = state.to_setup_view_model();
    assert!(failed.page.error.is_some());
    assert!(!failed.page.saving);
    assert!(manager.load_profile("peixuan").unwrap().is_none());
    std::fs::remove_dir(config_path).unwrap();
    std::fs::rename(backup, config_path).unwrap();
    state.apply_input(InputEvent::from_key_label("Enter"));
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert_eq!(manager.load_config().unwrap().timezone, saved_timezone);
    assert!(manager.load_profile("peixuan").unwrap().is_some());
}

#[test]
fn linux_ignores_existing_independent_time_preferences() {
    let (_guard, manager, _) = fixture(false);
    let mut saved = manager.load_config().unwrap();
    saved.timezone = "Pacific/Honolulu".into();
    saved.time_sync.source = storage::TimeSyncSource::NetworkServer;
    saved.time_sync.server_url = Some("https://old-clock.example".into());
    manager.save_config(&saved).unwrap();
    let state = linux_state(&manager, false);
    assert!(state.app.snapshot().clock_timezone_id.is_none());
    assert_eq!(
        state.app.storage_config().time_sync.source,
        storage::TimeSyncSource::OperatingSystem
    );
    assert!(state.app.storage_config().time_sync.server_url.is_none());
    assert_eq!(manager.load_config().unwrap(), saved);
}

#[test]
fn linux_ascii_runtime_fallback_applies_to_each_existing_user_login() {
    let (_guard, manager, session) = fixture(false);
    manager
        .update_profile(&session.username, |profile| {
            profile.appearance.icon_display_mode = storage::IconDisplayMode::Image;
        })
        .unwrap();
    let mut state = linux_state(&manager, false);
    for _ in 0..2 {
        state.attach_system_session(session.clone());
        assert_eq!(state.active_screen(), ShellScreen::Home);
        assert_eq!(
            state.app.active_appearance().unwrap().icon_display_mode,
            storage::IconDisplayMode::Ascii
        );
        assert!(!state.graphical_icons_enabled());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_auto_login_preserves_saved_image_icons_on_a_supported_terminal() {
    let (_guard, manager, _) = fixture(false);
    let session = AuthSession::current(platform::native_platform().as_ref()).unwrap();
    manager
        .update_profile(&session.username, |profile| {
            profile.appearance.icon_display_mode = storage::IconDisplayMode::Image;
        })
        .unwrap();
    let mut state = linux_state(&manager, true);
    state.attach_system_session(session.clone());
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert!(state.graphical_icons_enabled());
    assert_eq!(
        manager
            .load_profile(&session.username)
            .unwrap()
            .unwrap()
            .appearance
            .icon_display_mode,
        storage::IconDisplayMode::Image
    );
}

#[test]
fn authenticated_setup_does_not_reload_a_profile_before_it_is_saved() {
    let (_guard, manager, session) = fixture(true);
    let mut state = linux_state(&manager, false);
    state.window_owner = window_launch::WindowOwner::Shell;
    state.attach_system_session(session);
    assert!(state.auth_session().is_some());
    assert_eq!(state.content_screen(), ShellScreen::FirstRunSetup);
    let mut theme = ui::TundraTheme::default_dark();
    let now = Instant::now();
    let mut reload = UserThemeReloader::new(Some(manager), now);
    assert!(!reload.poll_at(now + Duration::from_secs(5), &mut theme, &mut state));
    assert!(state.notification_active_modal_view_model().is_none());
}
