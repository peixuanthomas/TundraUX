use app_home::{RESOURCES, create};
use tundra_sdk::{
    App, Instance,
    grid::{Catalog, Effect, Entry, Event, GridTemplate},
};

fn ids(app: &Instance<GridTemplate>) -> Vec<&str> {
    app.page()
        .items
        .iter()
        .map(|item| item.id.as_str())
        .collect()
}

#[test]
fn defaults_preserve_the_launcher_and_ignore_stale_and_duplicate_ids() {
    let mut app = create();
    assert!(app.start(Default::default()).is_empty());
    assert_eq!(
        ids(&app),
        ["explorer", "launcher", "browser", "settings", "packages"]
    );
    app.update(Event::Preferences {
        order: vec!["removed".into(), "editor".into(), "editor".into()],
        shortcuts: Some(vec![
            "launcher.test".into(),
            "missing".into(),
            "editor".into(),
            "editor".into(),
        ]),
    });
    let catalog = |entries: &[&str]| {
        Event::Catalog(Catalog {
            entries: entries
                .iter()
                .map(|id| Entry {
                    id: (*id).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    };
    app.update(catalog(&["launcher", "editor", "launcher.test"]));
    assert_eq!(ids(&app), ["editor", "launcher.test", "launcher"]);
    assert!(
        app.update(Event::Pin {
            id: "launcher".into(),
            show: false
        })
        .is_empty()
    );
    assert!(
        app.update(Event::Pin {
            id: "missing".into(),
            show: false
        })
        .is_empty()
    );
    app.update(catalog(&["launcher", "editor", "launcher.test", "missing"]));
    assert!(ids(&app).contains(&"missing"));
}

#[test]
fn changes_are_visible_only_after_a_successful_service_reply() {
    let mut app = create();
    let change = Event::Move {
        id: "explorer".into(),
        target: tundra_sdk::grid::Placement {
            neighbor: "launcher".into(),
            after: true,
        },
    };
    assert!(app.update(change.clone()).is_empty());
    app.update(Event::Organize(true));
    let Effect::SaveOrder(order) = app.update(change).pop().unwrap() else {
        panic!()
    };
    assert_eq!(ids(&app)[0], "explorer");
    app.update(Event::OrderSaved(order));
    assert_eq!(ids(&app)[0], "launcher");
    let Effect::SaveShortcuts(shortcuts) = app
        .update(Event::Pin {
            id: "settings".into(),
            show: false,
        })
        .pop()
        .unwrap()
    else {
        panic!()
    };
    assert!(ids(&app).contains(&"settings"));
    app.update(Event::ShortcutsSaved(shortcuts));
    assert!(!ids(&app).contains(&"settings"));
    assert!(app.update(Event::Back).is_empty());
    assert!(!app.page().organizing);
    assert_eq!(app.update(Event::Back), [Effect::PowerMenu]);
}

#[test]
fn open_actions_are_by_id_and_suspended_while_reordering() {
    let mut app = create();
    let open = Event::Open {
        id: "explorer".into(),
        new_session: false,
    };
    app.update(Event::Organize(true));
    assert!(app.update(open.clone()).is_empty());
    app.update(Event::Organize(false));
    assert_eq!(
        app.update(open),
        [Effect::Open {
            id: "explorer".into(),
            new_session: false
        }]
    );
    assert!(
        app.update(Event::Open {
            id: "removed".into(),
            new_session: false
        })
        .is_empty()
    );
}

#[test]
fn independent_resources_cover_both_languages() {
    RESOURCES.validate().unwrap();
    let title = |code| {
        RESOURCES
            .with_language(code, || create().page().title.render_current())
            .unwrap()
    };
    assert_ne!(title("zh-CN"), title("en-US"));
}

#[test]
fn initial_order_selects_the_first_item_and_explicit_selection_survives_refresh() {
    let mut app = create();
    let refresh = |first: &str| Event::Preferences {
        order: vec![first.into()],
        shortcuts: None,
    };
    app.update(refresh("settings"));
    assert_eq!(app.page().selected, Some("settings"));
    app.update(Event::Select("browser".into()));
    app.update(refresh("explorer"));
    assert_eq!(app.page().selected, Some("browser"));
    app.update(Event::ShortcutsSaved(vec!["settings".into()]));
    assert_eq!(app.page().selected, Some("settings"));
}
