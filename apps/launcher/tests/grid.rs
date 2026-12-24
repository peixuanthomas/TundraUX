use app_launcher::{RESOURCES, create};
use tundra_sdk::{
    App, Instance,
    grid::{Catalog, Edit, Effect, Entry, Event, FormKind, GridTemplate, Status, Terminal},
};

#[test]
fn launch_policy_is_identical_with_or_without_a_window() {
    fn plan_launch(target: tundra_sdk::grid::LaunchTarget) -> tundra_sdk::grid::LaunchPlan {
        let mut app = create();
        match app.update(Event::ResolveLaunch(target)).remove(0) {
            Effect::LaunchPlan(plan) => plan,
            other => panic!("unexpected launch decision {other:?}"),
        }
    }
    use tundra_sdk::grid::{LaunchPlan, LaunchTarget, TargetKind};
    let target = LaunchTarget {
        kind: TargetKind::NativeBinary,
        embedded: false,
        confirmed: false,
        separate_shell: false,
    };
    assert_eq!(plan_launch(target), LaunchPlan::System);
    assert_eq!(
        plan_launch(LaunchTarget {
            kind: TargetKind::Unknown,
            ..target
        }),
        LaunchPlan::Unavailable
    );
    assert_eq!(
        plan_launch(LaunchTarget {
            embedded: true,
            ..target
        }),
        LaunchPlan::Embedded
    );
    for kind in [
        TargetKind::Installer,
        TargetKind::Shortcut,
        TargetKind::Script,
    ] {
        let target = LaunchTarget { kind, ..target };
        assert_eq!(plan_launch(target), LaunchPlan::Confirm);
        assert_eq!(
            plan_launch(LaunchTarget {
                confirmed: true,
                ..target
            }),
            LaunchPlan::System
        );
    }
    let script = LaunchTarget {
        kind: TargetKind::Script,
        embedded: true,
        ..target
    };
    assert_eq!(plan_launch(script), LaunchPlan::Confirm);
    assert_eq!(
        plan_launch(LaunchTarget {
            confirmed: true,
            ..script
        }),
        LaunchPlan::Embedded
    );
    for separate_shell in [false, true] {
        assert_eq!(
            plan_launch(LaunchTarget {
                kind: TargetKind::Command,
                separate_shell,
                ..target
            }),
            LaunchPlan::Command { separate_shell }
        );
    }
}

#[test]
fn menu_and_edit_rules_reject_stale_targets_and_keep_command_metadata() {
    use tundra_sdk::grid::{Action, Command};
    let mut app = launcher();
    let mut entries = catalog();
    entries.entries[1].custom_icon = Some("中文x".into());
    app.update(Event::Catalog(entries));
    let edit = |change| Event::Edit {
        id: "custom".into(),
        change,
    };
    for change in [
        Edit::Name("  ".into()),
        Edit::Name("a\nb".into()),
        Edit::Command("".into()),
        Edit::Command("a\0b".into()),
    ] {
        assert!(matches!(
            app.update(edit(change)).as_slice(),
            [Effect::Invalid(_)]
        ));
    }
    assert_eq!(
        app.update(edit(Edit::Command("printf run".into()))),
        [Effect::Edit {
            id: "custom".into(),
            change: Edit::Command(Command {
                name: "Settings export".into(),
                command: "printf run".into(),
                icon: "中文x".into(),
                wait_for_enter: true,
            }),
        }]
    );
    let Effect::Menu(menu) = app
        .update(Event::Context(Some("custom".into())))
        .pop()
        .unwrap()
    else {
        panic!()
    };
    assert!(menu.editable && menu.new_session);
    assert_eq!(menu.toolbar, [(Action::Open, true)]);
    app.update(Event::Filter("missing".into()));
    assert!(app.update(Event::Context(Some("custom".into()))).is_empty());
    app.update(Event::Catalog(Catalog {
        can_execute: false,
        ..catalog()
    }));
    let Effect::Menu(menu) = app.update(Event::Context(None)).pop().unwrap() else {
        panic!()
    };
    assert!(menu.toolbar.contains(&(Action::Add, false)));
    assert!(app.update(edit(Edit::Command("denied".into()))).is_empty());
}

#[test]
fn sorting_uses_cell_values_and_keeps_selection_by_id() {
    use tundra_sdk::grid::Sort;
    let mut app = launcher();
    let mut catalog = catalog();
    catalog.entries[0].name = "10".into();
    catalog.entries[1].name = "2".into();
    catalog.selected = Some("builtin.settings".into());
    for descending in [false, true] {
        catalog.sort = Some(Sort {
            column: 0,
            descending,
        });
        app.update(Event::Catalog(catalog.clone()));
        let page = app.page();
        assert_eq!(page.selected, Some("builtin.settings"));
        let mut names: Vec<_> = page.items.iter().map(|item| item.name.as_str()).collect();
        if descending {
            names.reverse();
        }
        assert_eq!(names, ["2", "10", "Missing"]);
    }
}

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
                kind: tundra_sdk::grid::TargetKind::NativeBinary,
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
fn catalog_refresh_preserves_selection_by_id_until_the_entry_disappears() {
    let mut app = launcher();
    app.update(Event::Select("builtin.settings".into()));
    let mut next = catalog();
    next.order = vec!["missing".into(), "custom".into()];
    app.update(Event::Catalog(next.clone()));
    assert_eq!(app.page().selected, Some("builtin.settings"));
    assert_eq!(app.page().selected_index(), Some(2));
    next.entries.remove(0);
    app.update(Event::Catalog(next));
    assert_eq!(app.page().selected, Some("custom"));
    app.update(Event::Catalog(Catalog {
        selected: Some("missing".into()),
        ..catalog()
    }));
    assert_eq!(app.page().selected, Some("missing"));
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
        selected: Some("custom".into()),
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
    pending.selected = Some("custom".into());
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
        target: tundra_sdk::grid::Placement {
            neighbor: "builtin.settings".into(),
            after: true,
        },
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
        sort: Some(tundra_sdk::grid::Sort {
            column: 0,
            descending: false,
        }),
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
