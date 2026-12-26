use super::*;
use std::path::PathBuf;

fn explorer(listing: Listing) -> Instance<FileTemplate> {
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Listing(listing));
    app
}

#[test]
fn paste_explains_an_empty_clipboard_without_starting_a_transfer() {
    let mut app = explorer(Listing::default());
    let paste = app
        .page()
        .commands
        .into_iter()
        .find(|b| b.action == Action::Paste)
        .unwrap();
    assert!(!paste.enabled);
    assert!(paste.disabled_reason.is_some());
    assert!(app.update(Event::Activate(Action::Paste)).is_empty());
    app.update(Event::Listing(Listing {
        busy: true,
        ..Default::default()
    }));
    assert!(
        app.page()
            .commands
            .iter()
            .all(|b| b.disabled_reason.is_none())
    );
}

#[test]
fn commands_use_live_permissions_and_selection() {
    let mut app = explorer(Listing {
        selected: 2,
        clipboard: true,
        ..Default::default()
    });
    for action in [Action::Open, Action::Rename, Action::Restore, Action::Undo] {
        assert!(app.update(Event::Activate(action)).is_empty());
    }
    assert_eq!(
        app.update(Event::Activate(Action::Copy)),
        [Effect::Perform(Action::Copy)]
    );
    app.update(Event::Listing(Listing {
        selected: 2,
        busy: true,
        can_play_selection: true,
        ..Default::default()
    }));
    assert!(app.update(Event::Activate(Action::Copy)).is_empty());
    assert_eq!(
        app.update(Event::Activate(Action::Open)),
        [Effect::Perform(Action::Open)]
    );
    assert_eq!(app.request_close(), Close::Wait);
    app.update(Event::Listing(Listing {
        trash: true,
        selected: 1,
        ..Default::default()
    }));
    assert!(app.update(Event::Activate(Action::Paste)).is_empty());
    assert_eq!(
        app.update(Event::Activate(Action::Restore)),
        [Effect::Begin(tundra_sdk::files::Input::RestoreDestination)]
    );
    assert_eq!(app.request_close(), Close::Allow);
}

#[test]
fn picker_actions_menus_and_forms_only_offer_the_requested_operation() {
    use tundra_sdk::files::{Input, MenuRequest};

    for purpose in [
        Purpose::Edit,
        Purpose::Save,
        Purpose::Folder,
        Purpose::Files { multiple: true },
    ] {
        let listing = Listing {
            purpose,
            selected: 1,
            clipboard: true,
            input: Input::Rename,
            menu: Some(MenuRequest {
                more: false,
                archive: true,
                can_add_launcher: true,
                can_open_terminal: true,
            }),
            settings: Some(Default::default()),
            ..Default::default()
        };
        let mut app = explorer(listing);
        assert!(app.page().options.is_none());
        assert!(!app.page().trash_available);
        assert!(app.update(Event::Activate(Action::Delete)).is_empty());
        assert!(app.update(Event::Submit("name".into())).is_empty());
        for id in [
            "delete",
            "paste",
            "rename",
            "add-to-launcher",
            "compress",
            "extract",
        ] {
            assert!(app.update(Event::Menu(id.into())).is_empty());
        }
        if matches!(purpose, Purpose::Folder | Purpose::Files { .. }) {
            assert_eq!(
                app.update(Event::Menu("open".into())),
                [Effect::ConfirmPicker]
            );
        }
        app.update(Event::Listing(Listing {
            selected: 0,
            input: Input::NewFolder,
            ..listing
        }));
        for id in ["new-text", "open-terminal", "options"] {
            assert!(app.update(Event::Menu(id.into())).is_empty());
        }
        assert_eq!(
            app.update(Event::Submit("new".into())).is_empty(),
            purpose != Purpose::Save
        );
    }
}

#[test]
fn file_and_directory_choices_keep_native_paths_and_reject_stale_selection() {
    let current = PathBuf::from("音乐");
    let selected = vec![current.join("冬天.flac"), current.join("Cafe\u{301}.wav")];
    let choose = Event::Choose {
        current: current.clone(),
        selected: selected.clone(),
    };
    let mut app = explorer(Listing {
        purpose: Purpose::Files { multiple: false },
        selected: 2,
        ..Default::default()
    });
    assert!(matches!(
        app.update(choose.clone()).as_slice(),
        [Effect::InvalidSelection(_)]
    ));
    assert!(
        !app.page()
            .commands
            .iter()
            .any(|binding| binding.action == Action::Delete)
    );
    app.update(Event::Listing(Listing {
        purpose: Purpose::Files { multiple: true },
        selected: 2,
        ..Default::default()
    }));
    assert_eq!(app.update(choose.clone()), [Effect::ReturnPaths(selected)]);
    app.update(Event::Listing(Listing {
        purpose: Purpose::Folder,
        ..Default::default()
    }));
    assert_eq!(
        app.update(choose.clone()),
        [Effect::ReturnPaths(vec![current])]
    );
    app.update(Event::Listing(Listing {
        purpose: Purpose::Folder,
        trash: true,
        ..Default::default()
    }));
    assert!(app.update(choose).is_empty());
}

#[test]
fn opening_a_directory_navigates_instead_of_submitting_a_filename() {
    for (purpose, expected) in [
        (Purpose::Save, vec![Effect::SelectFilename]),
        (
            Purpose::Files { multiple: true },
            vec![Effect::ConfirmPicker],
        ),
        (Purpose::Folder, vec![]),
        (Purpose::Browse, vec![Effect::Open]),
    ] {
        let mut app = explorer(Listing {
            purpose,
            ..Default::default()
        });
        let open = |directory| Event::OpenSelection {
            directory,
            in_editor: false,
        };
        assert_eq!(app.update(open(true)), [Effect::Open]);
        assert_eq!(app.update(open(false)), expected);
    }
}

#[test]
fn translated_actions_remain_bound_to_the_same_commands() {
    RESOURCES.validate().unwrap();
    let app = explorer(Listing {
        purpose: Purpose::Folder,
        ..Default::default()
    });
    for (locale, label) in [("en-US", "Use current folder"), ("zh-CN", "选择当前文件夹")] {
        RESOURCES
            .with_language(locale, || {
                let page = app.page();
                assert_eq!(page.commands[0].action, Action::Open);
                assert!(page.commands[0].label.render_current().contains(label));
            })
            .unwrap();
    }
}

#[test]
fn context_commands_and_forms_recheck_the_live_selection() {
    use tundra_sdk::files::{Input, MenuRequest};
    let mut listing = Listing {
        selected: 1,
        menu: Some(MenuRequest {
            more: true,
            archive: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut app = explorer(listing);
    let menu = app.page().menu.unwrap();
    assert_eq!(menu.items[0].id, "sort");
    assert!(menu.items.iter().any(|item| item.id == "extract"));
    assert!(app.update(Event::Menu("paste".into())).is_empty());
    assert_eq!(
        app.update(Event::Menu("rename".into())),
        [Effect::Begin(Input::Rename)]
    );
    listing.menu = None;
    listing.input = Input::Rename;
    app.update(Event::Listing(listing));
    assert!(app.page().form.is_some());
    let submit = Event::Submit("  资料.txt  ".into());
    assert_eq!(
        app.update(submit.clone()),
        [Effect::Rename("资料.txt".into())]
    );
    listing.selected = 2;
    app.update(Event::Listing(listing));
    assert!(app.update(submit).is_empty());
    assert!(app.update(Event::Menu("copy".into())).is_empty());
    listing.input = Input::Address;
    listing.purpose = Purpose::Folder;
    app.update(Event::Listing(listing));
    assert!(!app.page().trash_available);
    let address = "  https://example.org/  ";
    let mut browse = explorer(Listing {
        input: Input::Address,
        ..Default::default()
    });
    assert_eq!(
        browse.update(Event::Submit(address.into())),
        [Effect::Web("https://example.org/".into())]
    );
    assert_eq!(
        app.update(Event::Submit(address.into())),
        [Effect::Navigate(address.into())]
    );
}

#[test]
fn recursive_results_use_relative_names_without_changing_the_native_target() {
    let root = PathBuf::from("root");
    let path = root.join("folder").join("archive.tar.gz");
    let mut app = explorer(Listing {
        subfolders: true,
        ..Default::default()
    });
    let file = Entry {
        name: "archive.tar.gz".into(),
        path: path.clone(),
        kind: "file".into(),
        size: Some(1),
        modified: None,
        attributes: vec![],
        icon: String::new(),
        directory: false,
        selected: true,
        cut: false,
        metadata_warning: None,
        original: None,
    };
    app.update(Event::Records {
        root,
        entries: vec![file],
        show_extensions: false,
        searching: true,
    });
    let page = app.page();
    assert_eq!(
        page.records[0].name,
        PathBuf::from("folder")
            .join("archive.tar")
            .display()
            .to_string()
    );
    assert_eq!(page.records[0].path, path);
}

#[cfg(unix)]
#[test]
fn non_utf8_picker_targets_are_never_reconstructed_from_display_strings() {
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(vec![b'/', 0xFE, 0xFF]));
    let mut app = explorer(Listing {
        purpose: Purpose::Files { multiple: false },
        selected: 1,
        ..Default::default()
    });
    assert_eq!(
        app.update(Event::Choose {
            current: "/".into(),
            selected: vec![path.clone()]
        }),
        [Effect::ReturnPaths(vec![path])]
    );
}

#[test]
fn file_options_share_the_settings_fields_and_recheck_permissions_on_submit() {
    use tundra_sdk::{files::Settings, settings::Field};
    let mut settings = Settings {
        hidden: (true, false),
        ..Default::default()
    };
    let mut app = explorer(Listing {
        settings: Some(settings),
        ..Default::default()
    });
    let options = app.page().options.unwrap();
    assert!(
        options
            .preferences
            .iter()
            .all(|p| PREFERENCES.fields.contains(&p.field))
    );
    assert!(
        options
            .preferences
            .iter()
            .any(|p| p.field == Field::ShowHidden && p.modified)
    );
    assert!(app.update(Event::Toggle("hidden".into())).is_empty());
    settings.writable = true;
    app.update(Event::Listing(Listing {
        settings: Some(settings),
        ..Default::default()
    }));
    assert_eq!(
        app.update(Event::Toggle("hidden".into())),
        [Effect::Toggle(Field::ShowHidden)]
    );
    assert!(app.update(Event::Toggle("unknown".into())).is_empty());
}

#[test]
fn help_menu_and_buttons_share_the_same_key_role_and_live_action() {
    use tundra_sdk::files::MenuRequest;
    use tundra_sdk::help::Key;
    let bindings = help().bindings();
    for action in Action::ALL {
        assert_eq!(Action::from_id(action.id()), Some(action));
        if action.keys().is_empty() {
            continue;
        }
        let binding = bindings
            .iter()
            .find(|binding| binding.id == action.id())
            .unwrap();
        assert_eq!(binding.keys, action.keys());
        assert_eq!(binding.role, action.role());
    }
    let mut listing = Listing {
        selected: 1,
        menu: Some(MenuRequest::default()),
        ..Default::default()
    };
    let mut app = explorer(listing);
    for trash in [false, true] {
        listing.trash = trash;
        for busy in [false, true] {
            listing.busy = busy;
            app.update(Event::Listing(listing));
            let page = app.page();
            let menu = page.menu.unwrap();
            let command = bindings
                .iter()
                .filter(|binding| binding.keys.contains(&Key::letter('r')))
                .find_map(|binding| menu.items.iter().find(|item| item.id == binding.id))
                .unwrap();
            let action = if trash {
                Action::Restore
            } else {
                Action::Rename
            };
            assert_eq!(command.id, action.id());
            assert_eq!(command.disabled.is_some(), busy);
            for item in menu.items {
                let Some(action) = Action::from_id(&item.id) else {
                    continue;
                };
                if let Some(button) = page.commands.iter().find(|button| button.action == action) {
                    assert_eq!(button.enabled, item.disabled.is_none());
                    assert_eq!(item.role, action.role());
                    assert_eq!(
                        app.update(Event::Menu(item.id)),
                        app.update(Event::Activate(action))
                    );
                }
            }
        }
    }
}
