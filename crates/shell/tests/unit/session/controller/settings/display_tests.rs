use super::*;

const OUTPUT: &str = r#"HDMI-A-1 "Disconnected"
  Enabled: no
  Modes:
    3840x2160 px, 60.000000 Hz (preferred)
Virtual-1 "Virtual display"
  Enabled: yes
  Modes:
    1920x1080 px, 60.000000 Hz (preferred)
    1920x1080 px, 59.939999 Hz
    1280x800 px, 60.000000 Hz (current)
    800x600 px, 60.000000 Hz
    800x600 px, 60.000000 Hz
    640x480 px
  Position: 0,0
Virtual-2 "Second display"
  Enabled: yes
  Modes:
    2560x1440 px, 75.000000 Hz (preferred, current)
"#;

#[test]
fn display_reads_the_first_active_output_and_preserves_distinct_rates() {
    let screen = Screen::parse(OUTPUT).unwrap();
    assert_eq!(screen.output, "Virtual-1");
    assert_eq!(screen.current, 2);
    assert_eq!(screen.modes.len(), 5);
    assert_eq!(screen.modes[0].argument(), "1920x1080@60Hz");
    assert_eq!(screen.modes[1].argument(), "1920x1080@59.94Hz");
    assert_eq!(screen.modes[4].argument(), "640x480");
    assert!(Screen::parse("Virtual-1\n    0x800 px (current)").is_none());
    assert!(Screen::parse("Virtual-1\n    800x600 px, bad Hz (current)").is_none());
    assert!(Screen::parse("Virtual-1\n    800x600 px (preferred)").is_none());
}

#[test]
fn display_picker_search_matches_ascii_dimensions_and_preserves_source_index() {
    let mut session = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (108, 20),
        ShellHomeMode::User,
    );
    assert!(
        !session
            .settings_categories()
            .contains(&ui::SettingsCategory::Display)
    );
    session.pages.settings.display = Some(DisplaySettings::default());
    assert!(
        session
            .settings_categories()
            .contains(&ui::SettingsCategory::Display)
    );
    assert!(session.display_mode_options().is_none());
    session.finish_display_job(Ok(Screen::parse(OUTPUT).unwrap()), false);
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for (language, label) in [
        ("en-US", "Resolution and refresh rate"),
        ("zh-CN", "分辨率和刷新率"),
    ] {
        let snapshot = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(std::sync::Arc::new(snapshot));
        let card = session.pages.settings.display.as_ref().unwrap().card();
        assert_eq!(card.items[0].label, label);
        assert!(card.items[0].value.contains("1280×800"));
        let mut picker = SettingsPickerState {
            editing: Default::default(),
            options: session.display_mode_options().unwrap(),
            kind: ui::SettingsPickerKind::DisplayMode,
            query: "1920x1080".into(),
            selected_index: session.current_display_mode_index(),
            window_start: 0,
            image_icons_supported: false,
        };
        assert_eq!(picker.selected_index, 2);
        assert_eq!(
            super::super::view::settings_picker_options(&picker, &[]).len(),
            2
        );
        picker.query = "59.94".into();
        let options = super::super::view::settings_picker_options(&picker, &[]);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].source_index, Some(1));
    }
    session.finish_display_job(Err("settings-display-unavailable"), false);
    assert!(session.display_mode_options().is_none());
}

#[test]
fn display_applies_the_exact_pair_and_verifies_it_before_saving() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("display-mode");
    let screen = Screen::parse(OUTPUT).unwrap();
    let choice = (screen.output, screen.modes[1].clone());
    let applied = std::cell::Cell::new(false);
    let result = configure(&path, Some(choice.clone()), [10, 19], |args| {
        if args.is_empty() {
            return Some(if applied.get() {
                OUTPUT
                    .replace(" (current)", "")
                    .replace("59.939999 Hz", "59.939999 Hz (current)")
            } else {
                OUTPUT.into()
            });
        }
        assert_eq!(
            args,
            [
                "--output",
                "Virtual-1",
                "--mode",
                "1920x1080@59.94Hz",
                "--scale",
                "1"
            ]
        );
        applied.set(true);
        Some(String::new())
    })
    .unwrap();
    assert_eq!(result.current, 1);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, "Virtual-1 1920x1080@59.94Hz\n");
    let other = ("Virtual-2".into(), choice.1.clone());
    assert!(
        configure(&path, Some(other), [10, 19], |args| {
            assert!(args.is_empty());
            Some(OUTPUT.into())
        })
        .is_err()
    );
    let change = ("Virtual-1".into(), screen.modes[0].clone());
    for rejected in [true, false] {
        assert!(
            configure(&path, Some(change.clone()), [10, 19], |args| {
                (args.is_empty() || !rejected).then(|| OUTPUT.into())
            })
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
    }
}

#[test]
fn display_small_modes_apply_immediately_without_persisting_the_temporary_scale() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("display-mode");
    let screen = Screen::parse(OUTPUT).unwrap();
    let choice = (screen.output, screen.modes[3].clone());
    let applied = std::cell::Cell::new(false);
    let result = configure(&path, Some(choice), [10, 19], |args| {
        if !args.is_empty() {
            assert_eq!(
                args,
                [
                    "--output",
                    "Virtual-1",
                    "--mode",
                    "800x600@60Hz",
                    "--scale",
                    "0.73"
                ]
            );
            applied.set(true);
        }
        if applied.get() {
            Some("Virtual-1\n    800x600 px, 60.000000 Hz (preferred, current)".into())
        } else {
            Some(OUTPUT.into())
        }
    })
    .unwrap();
    assert_eq!(result.modes[result.current].argument(), "800x600@60Hz");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "Virtual-1 800x600@60Hz\n"
    );
}
