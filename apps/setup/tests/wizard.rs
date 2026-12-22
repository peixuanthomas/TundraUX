use app_setup::{RESOURCES, create};
use tundra_sdk::{
    App, Close, Instance,
    wizard::{
        Choices, Draft, Effect, Environment, Event, Field, Preferences, Step, WizardTemplate,
    },
};

fn wizard() -> Instance<WizardTemplate> {
    let mut app = create();
    assert!(app.start(Default::default()).is_empty());
    app.update(Event::Configure(choices()));
    app.update(Event::Load(Environment {
        active_language: "en-US".into(),
        ..Default::default()
    }));
    app
}

fn choices() -> Choices {
    Choices {
        languages: vec!["en-US".into(), "zh-CN".into()],
        themes: (0..12).map(|index| format!("theme-{index}")).collect(),
        full_color: true,
        locked: vec![Field::Border],
        ..Default::default()
    }
}

fn choose(field: Field, index: usize) -> Event {
    Event::Choose { field, index }
}

#[test]
fn choices_preview_and_revisit_are_independent_of_terminal_layout() {
    let mut app = wizard();
    assert_eq!(app.request_close(), Close::Cancel);
    assert_eq!(
        app.update(Event::Adjust(Field::Language, -1)),
        [Effect::PreviewLanguage(1)]
    );
    assert_eq!(app.page().draft.language, 0);
    app.update(Event::LanguageChanged(1));
    app.update(Event::Adjust(Field::Timezone, isize::MAX));
    app.update(choose(Field::Next, 0));
    app.update(choose(Field::ColorMode, 1));
    app.update(choose(Field::Theme, 3));
    app.update(choose(Field::Border, 1));
    assert_eq!(app.page().draft.theme, 0);
    assert!(!app.page().draft.square);
    app.update(choose(Field::ColorMode, 0));
    app.update(choose(Field::Theme, 3));
    app.update(choose(Field::Next, 0));
    assert_eq!(app.page().step, Step::IconsMotion);
    assert_eq!(app.page().actions[Field::Icons as usize], 1..2);
    app.update(choose(Field::Icons, 0));
    app.update(choose(Field::Motion, 1));
    app.update(choose(Field::ReviewLanguageTime, 0));
    assert_eq!(app.page().step, Step::LanguageTime);
    app.update(choose(Field::ReviewThemeFrame, 0));
    assert_eq!(app.page().step, Step::ThemeFrame);
    assert_eq!(
        app.page().draft,
        Draft {
            language: 1,
            timezone: app.page().timezones().len() - 1,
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
        app.update(choose(Field::Next, 0));
    }
    app.update(choose(Field::Motion, 1));
    let draft = app.page().draft;
    let preferences = Preferences {
        language: "en-US".into(),
        timezone: Some("UTC".into()),
        theme: Some("theme-0".into()),
        reduced_motion: true,
        ..Default::default()
    };
    assert_eq!(
        app.update(choose(Field::Next, 0)),
        [Effect::Save {
            request: 1,
            preferences: preferences.clone()
        }]
    );
    assert!(app.update(choose(Field::Next, 0)).is_empty());
    assert_eq!(app.request_close(), Close::Wait);
    app.update(Event::Saved(1, Err("disk full".into())));
    assert!(app.page().error.is_some());
    assert_eq!(app.page().draft, draft);
    assert_eq!(
        app.update(choose(Field::Next, 0)),
        [Effect::Save {
            request: 2,
            preferences
        }]
    );
    assert!(app.update(Event::Saved(1, Ok(()))).is_empty());
    assert!(app.page().saving);
    assert_eq!(app.update(Event::Saved(2, Ok(()))), [Effect::Complete]);
    assert_eq!(app.request_close(), Close::Allow);
    assert!(app.update(Event::Saved(2, Ok(()))).is_empty());
}

#[test]
fn defaults_keep_language_and_capabilities_disable_unsupported_fields() {
    let mut app = wizard();
    app.update(Event::Configure(Choices {
        local_time: true,
        full_color: false,
        ..choices()
    }));
    app.update(Event::LanguageChanged(1));
    app.update(choose(Field::Timezone, 1));
    assert_eq!(app.page().draft.timezone, 0);
    app.update(choose(Field::Next, 0));
    assert_eq!(app.page().actions[Field::ColorMode as usize], 1..2);
    assert!(app.page().actions[Field::Theme as usize].is_empty());
    assert_eq!(
        app.update(choose(Field::Defaults, 0)),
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
    let mut app = create();
    app.update(Event::Configure(Choices {
        local_time: true,
        timezone_override: true,
        locked: vec![Field::Language, Field::Timezone],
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
    let page = app.page();
    assert!(!page.system_timezone);
    assert_eq!(page.draft.language, 1);
    assert_eq!(page.timezones()[page.draft.timezone].id, "Europe/Paris");
    assert!(app.update(choose(Field::Language, 0)).is_empty());
    for _ in 0..2 {
        app.update(choose(Field::Next, 0));
    }
    assert_eq!(
        app.update(choose(Field::Next, 0)),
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
    assert_eq!(app.page().draft.theme, 3);
    assert!(app.page().draft.images);
    app.update(choose(Field::Next, 0));
    app.update(choose(Field::Theme, 5));
    assert_eq!(app.page().draft.theme, 5);
    assert_eq!(
        app.update(choose(Field::Defaults, 0)),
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
fn enter_advances_while_space_activates_the_current_field() {
    use app_setup::activate;
    assert_eq!(activate(Field::Language, false), None);
    assert_eq!(activate(Field::Theme, true), Some(choose(Field::Next, 0)));
    assert_eq!(
        activate(Field::Icons, false),
        Some(Event::Adjust(Field::Icons, 1))
    );
    for button in [
        Field::ReviewLanguageTime,
        Field::ReviewThemeFrame,
        Field::Defaults,
        Field::Back,
        Field::Next,
    ] {
        assert_eq!(activate(button, true), Some(choose(button, 0)));
        assert_eq!(activate(button, false), Some(choose(button, 0)));
    }
    let mut app = wizard();
    app.update(activate(Field::Language, true).unwrap());
    assert_eq!(app.page().step, Step::ThemeFrame);
    app.update(activate(Field::Border, false).unwrap());
    assert!(!app.page().draft.square);
}
