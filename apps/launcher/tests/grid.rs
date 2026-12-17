use app_launcher::{RESOURCES, create};
use tundra_sdk::{
    App, Instance,
    grid::{Catalog, Edit, Effect, Entry, Event, FormKind, GridTemplate, Status, Terminal},
};

fn catalog() -> Catalog {
    Catalog {
        entries: vec![
            Entry {
                id: "builtin.settings".into(),
                name: "Settings".into(),
                builtin: true,
                category: "Tools".into(),
                ..Default::default()
            },
            Entry {
                id: "custom".into(),
                name: "Settings export".into(),
                description: "/bin/export".into(),
                location: Some("/bin/export".into()),
                category: "Script".into(),
                terminal: true,
                wait_for_enter: Some(true),
                ..Default::default()
            },
            Entry {
                id: "missing".into(),
                name: "Missing".into(),
                status: Status::Missing,
                ..Default::default()
            },
        ],
        order: vec!["custom".into()],
        can_manage: true,
        can_execute: true,
        ..Default::default()
    }
}

fn launcher() -> Instance<GridTemplate> {
    let mut app = create();
    assert!(app.start(Default::default()).is_empty());
    app.update(Event::Catalog(catalog()));
    app
}

#[test]
fn toolbar_keys_match_help_and_keyboard_bindings() {
    use tundra_sdk::grid::Action::*;
    use tundra_sdk::help::Section;
    let help = app_launcher::help();
    let bindings = help.bindings();
    for (action, id, label) in [
        (Open, "open", "Enter"),
        (Refresh, "refresh", "R/F5"),
        (ToggleView, "view", "V"),
        (RunSettings, "settings", "F4"),
        (Organize, "organize", "F2"),
        (Add, "add", "Ins"),
        (Remove, "remove", "Del"),
    ] {
        let binding = bindings.iter().find(|binding| binding.id == id).unwrap();
        assert_eq!(binding.keys.as_slice(), action.keys());
        assert_eq!(action.shortcut(), label);
        let row = help
            .sections
            .iter()
            .find_map(|section| {
                let Section::Group { rows, .. } = section else {
                    return None;
                };
                rows.iter()
                    .find(|row| row.binding.as_ref() == Some(binding))
            })
            .unwrap();
        assert_eq!(row.keys.render_current(), label.replace('/', " / "));
    }
}

#[test]
fn toolbar_follows_permissions_selection_and_organizing() {
    use tundra_sdk::grid::Action::*;
    let mut app = launcher();
    assert_eq!(
        app.page().toolbar,
        [
            (Open, true),
            (Refresh, true),
            (ToggleView, true),
            (RunSettings, true),
            (Organize, true)
        ]
    );
    app.update(Event::Select("builtin.settings".into()));
    assert!(app.page().toolbar.contains(&(RunSettings, false)));
    assert!(
        !app.page()
            .toolbar
            .iter()
            .any(|(action, _)| *action == Remove)
    );
    app.update(Event::Organize(true));
    assert_eq!(
        app.page().toolbar,
        [
            (Refresh, true),
            (Add, true),
            (Remove, false),
            (Organize, true)
        ]
    );
    app.update(Event::Catalog(Catalog {
        can_execute: false,
        ..catalog()
    }));
    assert_eq!(
        app.page().toolbar,
        [
            (Refresh, true),
            (Add, false),
            (Remove, true),
            (Organize, true)
        ]
    );
    app.update(Event::Catalog(Catalog {
        can_manage: false,
        ..catalog()
    }));
    assert_eq!(
        app.page().toolbar,
        [
            (Open, true),
            (Refresh, true),
            (ToggleView, true),
            (RunSettings, false)
        ]
    );
    app.update(Event::Select("missing".into()));
    assert!(app.page().toolbar.contains(&(Open, false)));
    let mut pending = catalog();
    pending.entries[1].status = Status::NeedsApproval;
    app.update(Event::Catalog(pending));
    assert!(app.page().toolbar.contains(&(Open, true)));
}

#[test]
fn search_prefers_exact_names_and_esc_clears_organizing_then_query_then_returns() {
    let mut app = launcher();
    assert_eq!(app.page().selected, Some("custom"));
    app.update(Event::Filter(" SETTINGS ".into()));
    assert_eq!(app.page().selected, Some("builtin.settings"));
    assert_eq!(app.page().items.len(), 2);
    app.update(Event::Organize(true));
    assert!(!app.page().reorderable);
    assert!(app.update(Event::Back).is_empty());
    assert!(!app.page().organizing);
    assert!(!app.page().query.is_empty());
    assert!(app.update(Event::Back).is_empty());
    assert!(app.page().query.is_empty());
    assert_eq!(app.update(Event::Back), [Effect::Return]);
    app.update(Event::Filter("tools".into()));
    assert!(app.page().items.is_empty());
    app.update(Event::Filter("script".into()));
    assert_eq!(app.page().selected, Some("custom"));
}

#[test]
fn open_remove_and_reorder_recheck_visibility_and_permissions() {
    let mut app = launcher();
    assert!(
        app.update(Event::Remove("builtin.settings".into()))
            .is_empty()
    );
    assert!(
        app.update(Event::Open {
            id: "missing".into(),
            new_session: false
        })
        .is_empty()
    );
    assert_eq!(
        app.update(Event::Remove("custom".into())),
        [Effect::ConfirmRemove {
            id: "custom".into(),
            name: "Settings export".into()
        }]
    );
    app.update(Event::Organize(true));
    let change = Event::Move {
        id: "custom".into(),
        destination: 1,
    };
    assert_eq!(
        app.update(change.clone()),
        [Effect::SaveOrder(vec![
            "builtin.settings".into(),
            "custom".into(),
            "missing".into()
        ])]
    );
    app.update(Event::Catalog(Catalog {
        sorted: true,
        ..catalog()
    }));
    assert!(app.update(change).is_empty());
    app.update(Event::Catalog(Catalog {
        can_manage: false,
        ..catalog()
    }));
    assert!(!app.page().organizing);
    assert!(app.update(Event::Remove("custom".into())).is_empty());
    assert!(
        app.update(Event::Edit {
            id: "custom".into(),
            change: Edit::Name("new".into())
        })
        .is_empty()
    );
}

#[test]
fn prefill_is_distinct_from_submission_and_terminal_arguments_are_validated() {
    let mut app = launcher();
    let name = "Test".to_owned();
    let command = "test --help".to_owned();
    assert_eq!(
        app.update(Event::Prefill {
            name: name.clone(),
            command: command.clone()
        }),
        [Effect::Form {
            name: name.clone(),
            command: command.clone()
        }]
    );
    assert!(matches!(
        app.update(Event::Add {
            name: name.clone(),
            command: String::new(),
            wait_for_enter: false
        })
        .as_slice(),
        [Effect::Invalid(_)]
    ));
    assert_eq!(
        app.update(Event::Add {
            name: name.clone(),
            command: command.clone(),
            wait_for_enter: false
        }),
        [Effect::Add {
            name,
            command,
            wait_for_enter: false
        }]
    );
    let run = |arguments| Event::RunSettings {
        id: "custom".into(),
        embedded: true,
        arguments,
        directory: String::new(),
    };
    assert!(matches!(
        app.update(run(None)).as_slice(),
        [Effect::Invalid(_)]
    ));
    assert_eq!(
        app.update(run(Some(vec!["--help".into()]))),
        [Effect::SetTerminal {
            id: "custom".into(),
            settings: Some(Terminal {
                arguments: vec!["--help".into()],
                working_directory: None,
                wait_for_enter: true
            })
        }]
    );
    app.update(Event::Filter("missing".into()));
    app.update(Event::Locate {
        path: "/BIN/EXPORT".into(),
        case_insensitive: true,
    });
    assert_eq!(app.page().selected, Some("custom"));
    assert!(app.page().query.is_empty());
}

#[test]
fn locating_a_file_ignores_matching_command_text_and_keeps_a_failed_search() {
    let mut app = launcher();
    let mut commands = catalog();
    commands.entries[1].location = None;
    app.update(Event::Catalog(commands));
    app.update(Event::Filter("missing".into()));
    let result = app.update(Event::Locate {
        path: "/bin/export".into(),
        case_insensitive: false,
    });
    assert!(matches!(result.as_slice(), [Effect::Invalid(_)]));
    assert_eq!(app.page().selected, Some("missing"));
    assert_eq!(app.page().query, "missing");
}

#[test]
fn independent_resources_cover_both_languages() {
    RESOURCES.validate().unwrap();
    let title = |code| {
        RESOURCES
            .with_language(code, || launcher().page().title.render_current())
            .unwrap()
    };
    assert_ne!(title("zh-CN"), title("en-US"));
}

#[test]
fn form_fields_follow_the_selected_launch_mode() {
    let mut app = launcher();
    for (form, expected) in [
        (FormKind::Command, vec!["name", "command", "exit"]),
        (FormKind::RunSettings { embedded: false }, vec!["mode"]),
        (
            FormKind::RunSettings { embedded: true },
            vec!["mode", "arguments", "directory"],
        ),
    ] {
        app.update(Event::Catalog(Catalog {
            form: Some(form),
            ..catalog()
        }));
        let fields = app.page().form.unwrap().fields;
        assert_eq!(
            fields.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn adding_a_shortcut_waits_for_acknowledgement_and_keeps_the_launcher_item() {
    let mut app = launcher();
    app.update(Event::Preferences {
        order: Vec::new(),
        shortcuts: Some(vec!["browser".into(), "launcher".into()]),
    });
    let pin = Event::Pin {
        id: "custom".into(),
        show: true,
    };
    let Effect::SaveShortcuts(shortcuts) = app.update(pin.clone()).pop().unwrap() else {
        panic!()
    };
    assert_eq!(shortcuts, ["browser", "launcher", "launcher.custom"]);
    assert!(app.page().item("custom").unwrap().actions.pin);
    app.update(Event::ShortcutsSaved(shortcuts));
    assert!(!app.page().item("custom").unwrap().actions.pin);
    assert!(app.update(pin).is_empty());
    assert_eq!(app.page().items.len(), 3);
}

#[test]
fn stale_edits_cannot_mutate_hidden_items_and_icon_paths_accept_quotes() {
    let mut app = launcher();
    let edit = Event::Edit {
        id: "custom".into(),
        change: Edit::IconPath("  \"/icons/tool.ico\" ".into()),
    };
    assert_eq!(
        app.update(edit.clone()),
        [Effect::Edit {
            id: "custom".into(),
            change: Edit::IconPath("/icons/tool.ico".into())
        }]
    );
    app.update(Event::Filter("missing".into()));
    assert!(app.update(edit).is_empty());
    assert!(app.update(Event::Remove("custom".into())).is_empty());
}
