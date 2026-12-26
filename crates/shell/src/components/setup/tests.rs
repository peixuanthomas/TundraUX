use super::*;
use tundra_sdk::wizard::SetupLanguageOption;

fn wizard() -> Setup {
    let mut app = Setup::new();
    assert!(app.start(Default::default()).is_empty());
    app.update(Event::Configure(choices()));
    app.update(Event::Load(Environment {
        active_language: "en-US".into(),
        ..Default::default()
    }));
    app
}

fn choices() -> Capabilities {
    Capabilities {
        languages: ["en-US", "zh-CN"]
            .map(|code| SetupLanguageOption {
                code: code.into(),
                label: code.into(),
            })
            .to_vec(),
        themes: (0..12).map(|index| format!("theme-{index}")).collect(),
        full_color: true,
        locked: vec!["appearance.border_shape"],
        ..Default::default()
    }
}

fn choose(app: &Setup, field: Field, index: usize) -> Event {
    if Field::NAVIGATION.contains(&field) {
        Event::Invoke(field.id())
    } else {
        let choice = match field {
            Field::Language => app
                .choices
                .languages
                .get(index)
                .map(|option| option.code.clone()),
            Field::Timezone => app.timezones.get(index).cloned(),
            Field::Theme => app.choices.themes.get(index).cloned(),
            Field::ColorMode => ["full", "classic"].get(index).map(|value| (*value).into()),
            Field::Border => ["rounded", "square"]
                .get(index)
                .map(|value| (*value).into()),
            Field::Icons => ["image", "ascii"].get(index).map(|value| (*value).into()),
            Field::Motion => ["full", "reduced"].get(index).map(|value| (*value).into()),
            _ => None,
        };
        Event::Choose {
            field: field.id(),
            value: choice.unwrap(),
        }
    }
}

#[test]
fn choices_preview_and_revisit_are_independent_of_terminal_layout() {
    let mut app = wizard();
    assert_eq!(app.request_close(), Close::Cancel);
    assert_eq!(
        app.update(choose(&app, Field::Language, 1)),
        [Effect::PreviewLanguage("zh-CN".into())]
    );
    assert_eq!(app.draft.language, 0);
    app.update(Event::LanguageChanged("zh-CN".into()));
    app.update(choose(&app, Field::Timezone, app.timezones.len() - 1));
    app.update(choose(&app, Field::Next, 0));
    app.update(choose(&app, Field::ColorMode, 1));
    app.update(choose(&app, Field::Theme, 3));
    app.update(choose(&app, Field::Border, 1));
    assert_eq!(app.draft.theme, 0);
    assert!(!app.draft.square);
    app.update(choose(&app, Field::ColorMode, 0));
    app.update(choose(&app, Field::Theme, 3));
    app.update(choose(&app, Field::Next, 0));
    assert_eq!(app.step, Step::IconsMotion);
    assert_eq!(app.actions()[Field::Icons as usize], 1..2);
    app.update(choose(&app, Field::Icons, 0));
    app.update(choose(&app, Field::Motion, 1));
    app.update(choose(&app, Field::ReviewLanguageTime, 0));
    assert_eq!(app.step, Step::LanguageTime);
    app.update(choose(&app, Field::ReviewThemeFrame, 0));
    assert_eq!(app.step, Step::ThemeFrame);
    assert_eq!(
        app.draft,
        Draft {
            language: 1,
            timezone: app.timezones.len() - 1,
            theme: 3,
            reduced_motion: true,
            ..Default::default()
        }
    );
}

#[test]
fn save_acknowledgement_is_required_and_failed_draft_survives_retry() {
    let mut app = wizard();
    for _ in 0..2 {
        app.update(choose(&app, Field::Next, 0));
    }
    app.update(choose(&app, Field::Motion, 1));
    let draft = app.draft;
    let preferences = Preferences {
        language: "en-US".into(),
        timezone: Some("UTC".into()),
        theme: Some("theme-0".into()),
        reduced_motion: true,
        ..Default::default()
    };
    assert_eq!(
        app.update(choose(&app, Field::Next, 0)),
        [Effect::Save {
            request: 1,
            preferences: preferences.clone()
        }]
    );
    assert!(app.update(choose(&app, Field::Next, 0)).is_empty());
    assert_eq!(app.request_close(), Close::Wait);
    app.update(Event::Saved(1, Err("disk full".into())));
    assert!(app.page().error.is_some());
    assert_eq!(app.draft, draft);
    assert_eq!(
        app.update(choose(&app, Field::Next, 0)),
        [Effect::Save {
            request: 2,
            preferences
        }]
    );
    assert!(app.update(Event::Saved(1, Ok(()))).is_empty());
    assert!(app.page().saving);
    assert_eq!(
        app.update(Event::Saved(2, Ok(()))),
        [Effect::Complete(msg!("app-setup-complete").into())]
    );
    assert_eq!(app.request_close(), Close::Allow);
    assert!(app.update(Event::Saved(2, Ok(()))).is_empty());
}

#[test]
fn defaults_keep_language_and_capabilities_disable_unsupported_fields() {
    let mut app = wizard();
    app.update(Event::Configure(Capabilities {
        local_time: true,
        full_color: false,
        ..choices()
    }));
    app.update(Event::LanguageChanged("zh-CN".into()));
    app.update(choose(&app, Field::Timezone, 1));
    assert_eq!(app.draft.timezone, 0);
    app.update(choose(&app, Field::Next, 0));
    assert_eq!(app.actions()[Field::ColorMode as usize], 1..2);
    assert!(app.actions()[Field::Theme as usize].is_empty());
    assert_eq!(
        app.update(choose(&app, Field::Defaults, 0)),
        [Effect::Save {
            request: 1,
            preferences: Preferences {
                language: "zh-CN".into(),
                theme: Some("theme-0".into()),
                ..Default::default()
            },
        }]
    );
}

#[test]
fn independent_resources_cover_both_languages() {
    RESOURCES.validate().unwrap();
    let title = |code| {
        RESOURCES
            .with_language(code, || wizard().page().title.render_current())
            .unwrap()
    };
    assert_ne!(title("zh-CN"), title("en-US"));
}

#[test]
fn locked_locale_and_external_theme_are_preserved_when_graphics_are_missing() {
    let mut app = Setup::new();
    app.update(Event::Configure(Capabilities {
        local_time: true,
        timezone_override: true,
        locked: vec!["language", "timezone"],
        ..choices()
    }));
    let current = Preferences {
        language: "zh-CN".into(),
        timezone: Some("Europe/Paris".into()),
        square: true,
        images: true,
        ..Default::default()
    };
    app.update(Event::Load(Environment {
        current: current.clone(),
        active_language: "zh-CN".into(),
        external_config: true,
        ..Default::default()
    }));
    assert!(!app.system_timezone());
    assert_eq!(app.draft.language, 1);
    assert_eq!(app.timezones[app.draft.timezone], "Europe/Paris");
    assert!(app.update(choose(&app, Field::Language, 0)).is_empty());
    for _ in 0..2 {
        app.update(choose(&app, Field::Next, 0));
    }
    assert_eq!(
        app.update(choose(&app, Field::Next, 0)),
        [Effect::Save {
            request: 1,
            preferences: current
        }]
    );
}

#[test]
fn defaults_keep_locale_but_restore_appearance_and_use_safe_icons() {
    let mut app = wizard();
    app.update(Event::Load(Environment {
        current: Preferences {
            theme: Some("theme-3".into()),
            timezone: Some("Asia/Shanghai".into()),
            ..Default::default()
        },
        active_language: "zh-CN".into(),
        default_images: true,
        ..Default::default()
    }));
    assert_eq!(app.draft.theme, 3);
    assert!(app.draft.images);
    app.update(choose(&app, Field::Next, 0));
    app.update(choose(&app, Field::Theme, 5));
    assert_eq!(app.draft.theme, 5);
    assert_eq!(
        app.update(choose(&app, Field::Defaults, 0)),
        [Effect::Save {
            request: 1,
            preferences: Preferences {
                language: "zh-CN".into(),
                theme: Some("theme-3".into()),
                timezone: Some("Asia/Shanghai".into()),
                ..Default::default()
            }
        }]
    );
}

#[test]
fn step_events_use_option_ids_and_reject_stale_inputs() {
    let mut app = wizard();
    let theme = choose(&app, Field::Theme, 3);
    let next = choose(&app, Field::Next, 0);
    assert!(app.update(theme.clone()).is_empty());
    app.update(next);
    assert_eq!(app.step, Step::ThemeFrame);
    app.update(theme);
    assert_eq!(app.draft.theme, 3);
    let square = choose(&app, Field::Border, 1);
    assert!(app.update(square).is_empty());
    assert!(!app.draft.square);
}
