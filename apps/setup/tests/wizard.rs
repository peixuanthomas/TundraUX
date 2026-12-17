use app_setup::{RESOURCES, create};
use tundra_sdk::{
    App, Close, Instance,
    wizard::{Choices, Draft, Effect, Event, Field, Step, WizardTemplate},
};

fn wizard() -> Instance<WizardTemplate> {
    let mut app = create();
    assert!(app.start(Default::default()).is_empty());
    app.update(Event::Initialize(Draft::default()));
    app.update(Event::Configure(Choices {
        languages: 2,
        timezones: 4,
        themes: 12,
        full_color: true,
        images: false,
        locked: vec![Field::Border],
    }));
    app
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
            timezone: 3,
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
    assert_eq!(
        app.update(choose(Field::Next, 0)),
        [Effect::Save {
            request: 1,
            draft,
            defaults: false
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
            draft,
            defaults: false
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
        languages: 2,
        themes: 4,
        ..Default::default()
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
            draft: Draft {
                language: 1,
                ..Default::default()
            },
            defaults: true,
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
