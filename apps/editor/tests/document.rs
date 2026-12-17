use app_editor::{RESOURCES, create};
use tundra_sdk::{
    App, Close, Launch,
    document::{
        Choice, Effect, Event, Next, Snapshot,
        text::{EditorMode, EditorToolbarAction as Action, FormatCommand as Format},
    },
};

#[test]
fn close_waits_for_the_correct_save_and_preserves_new_edits() {
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(app.request_close(), Close::Allow);
    app.update(Event::Replaced(4));
    app.update(Event::Changed(Snapshot {
        dirty: true,
        revision: 12,
        ..Default::default()
    }));
    assert_eq!(app.request_close(), Close::Wait);
    assert_eq!(
        app.update(Event::Decide(Next::Close, Choice::Save)),
        [Effect::Save]
    );
    let before = app.clone();
    assert!(
        app.update(Event::Saved {
            generation: 3,
            revision: 12,
            dirty: false,
            active: true
        })
        .is_empty()
    );
    assert_eq!(app, before);
    let effects = app.update(Event::Saved {
        generation: 4,
        revision: 11,
        dirty: false,
        active: true,
    });
    assert!(matches!(effects.as_slice(), [Effect::Status(_)]));
    assert_eq!(app.request_close(), Close::Wait);
    assert!(app.page().session.after_save.is_none());
    app.update(Event::Decide(Next::Close, Choice::Save));
    assert_eq!(
        app.update(Event::Saved {
            generation: 4,
            revision: 12,
            dirty: false,
            active: true
        }),
        [Effect::Close { discard: false }]
    );
    assert_eq!(app.request_close(), Close::Allow);
}

#[test]
fn background_save_resumes_only_once_and_the_picker_can_be_cancelled() {
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Decide(Next::Open, Choice::Save));
    assert!(
        app.update(Event::Saved {
            generation: 0,
            revision: 0,
            dirty: false,
            active: false
        })
        .is_empty()
    );
    assert_eq!(app.page().session.after_save, Some(Next::Open));
    assert_eq!(app.update(Event::Resume), [Effect::Open]);
    assert!(app.update(Event::Resume).is_empty());
    assert_eq!(
        app.update(Event::Decide(Next::Open, Choice::Discard)),
        [Effect::Open]
    );
    assert!(app.page().session.discard_for_open);
    app.update(Event::PickerClosed);
    assert!(!app.page().session.discard_for_open);
    app.update(Event::Decide(Next::Close, Choice::Save));
    app.update(Event::Failed);
    assert!(app.page().session.after_save.is_none());
    assert!(matches!(
        app.update(Event::Decide(Next::Close, Choice::Cancel))
            .as_slice(),
        [Effect::Cancel(Next::Close, _)]
    ));
}

#[test]
fn document_actions_follow_selection_mode_and_permissions_without_a_renderer() {
    let mut app = create();
    app.start(Launch::default());
    let mut state = Snapshot {
        dirty: true,
        can_undo: true,
        mode: EditorMode::Rich,
        ..Default::default()
    };
    app.update(Event::Changed(state));
    assert!(app.page().session.document.enabled(Action::Save));
    assert!(!app.page().session.document.actions().can_copy);
    assert_eq!(
        app.update(Event::Toolbar {
            action: Action::Undo,
            selection: None
        }),
        [Effect::Undo]
    );
    let bold = Event::Format {
        command: Format::Bold,
        rich_markdown: true,
    };
    assert!(matches!(
        app.update(bold.clone()).as_slice(),
        [Effect::Status(_)]
    ));
    state.selected = true;
    app.update(Event::Changed(state));
    assert_eq!(app.update(bold), [Effect::Format]);
    let effects = app.update(Event::Toolbar {
        action: Action::Image,
        selection: Some("图像 e\u{301}".into()),
    });
    assert!(
        matches!(&effects[1],Effect::ApplyFormat(Format::Image{alt,..}) if alt=="图像 e\u{301}")
    );
    state.mode = EditorMode::Source;
    state.read_only = true;
    state.save_blocked = true;
    app.update(Event::Changed(state));
    let snapshot = &app.page().session.document;
    assert!(!snapshot.enabled(Action::Bold));
    assert!(snapshot.enabled(Action::Find));
    assert!(!snapshot.actions().can_cut);
    assert!(snapshot.actions().can_copy);
    assert!(matches!(
        app.update(Event::Decide(Next::Open, Choice::Save))
            .as_slice(),
        [Effect::Status(_)]
    ));
    assert_eq!(
        app.update(Event::Decide(Next::Close, Choice::Discard)),
        [Effect::Close { discard: true }]
    );
}

#[test]
fn retained_document_notices_render_in_both_languages() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    let effects = app.start(Launch::default());
    let [Effect::Status(message)] = effects.as_slice() else {
        panic!()
    };
    for (code, label) in [("en-US", "New text document"), ("zh-CN", "新建文本文档")] {
        RESOURCES
            .with_language(code, || assert_eq!(message.render_current(), label))
            .unwrap();
    }
}

#[test]
fn document_navigation_and_recovery_are_independent_of_the_viewport() {
    use tundra_sdk::document::Content;
    let mut app = create();
    app.start(Launch::default());
    assert!(!app.page().session.needs_new_page());
    let mut snapshot = Snapshot {
        has_path: true,
        ..Default::default()
    };
    app.update(Event::Changed(snapshot));
    assert!(app.page().session.needs_new_page());
    assert_eq!(
        app.update(Event::Loaded(Content::Log)),
        [Effect::ScrollToEnd]
    );
    assert_eq!(app.page().session.content, Content::Log);
    app.update(Event::Replaced(16));
    assert_eq!(app.page().session.content, Content::Text);
    snapshot.has_path = false;
    snapshot.dirty = true;
    app.update(Event::Changed(snapshot));
    assert!(app.page().session.needs_new_page());
    assert!(matches!(
        app.update(Event::CheckNew { loading: false }).as_slice(),
        [Effect::Error(_)]
    ));
    let effects = app.update(Event::Recovered {
        unbound: true,
        warning: None,
    });
    let [Effect::Status(message)] = effects.as_slice() else {
        panic!()
    };
    RESOURCES
        .with_language("en-US", || {
            assert!(message.render_current().contains("Save As"))
        })
        .unwrap();
    assert_eq!(app.request_close(), Close::Wait);
}

#[test]
fn document_commands_keep_help_keys_and_live_permissions_in_sync() {
    use tundra_sdk::document::commands::{
        COMMANDS, EditorMenuAction as Menu, from_key, primary_action,
    };
    use tundra_sdk::help::Key;

    let help = app_editor::help().bindings();
    for command in COMMANDS {
        for key in command.keys {
            assert_eq!(from_key(*key), Some(command.target));
        }
        if command.target != Menu::Exit {
            let binding = help
                .iter()
                .find(|binding| binding.id == command.id)
                .unwrap();
            assert_eq!(binding.keys, command.keys);
            assert_eq!(binding.role, command.role);
        }
    }
    assert_eq!(primary_action('S', true), Some(Menu::SaveAs));
    assert_eq!(primary_action('Z', true), Some(Menu::Toolbar(Action::Redo)));
    assert_eq!(primary_action('h', false), Some(Menu::Replace));
    assert_eq!(primary_action('x', true), None);
    assert_eq!(from_key(Key::Alt('z')), Some(Menu::ToggleWrap));
    assert_eq!(from_key(Key::function(3)), Some(Menu::FindNext));
    assert_eq!(from_key(Key::ShiftFunction(3)), Some(Menu::FindPrevious));
    assert_eq!(
        from_key(Key::CtrlFunction(10)),
        cfg!(target_os = "linux").then_some(Menu::Config(
            tundra_sdk::document::commands::EditorConfigAction::Menu
        ))
    );

    let mut app = create();
    app.start(Launch::default());
    let mut document = Snapshot {
        selected: true,
        can_undo: true,
        ..Default::default()
    };
    app.update(Event::Changed(document));
    assert!(document.allows(Menu::Cut));
    document.selected = false;
    document.can_undo = false;
    app.update(Event::Changed(document));
    assert!(!app.page().session.document.allows(Menu::Cut));
    assert!(
        app.update(Event::Toolbar {
            action: Action::Undo,
            selection: None
        })
        .is_empty()
    );
}

#[test]
fn save_close_and_clipboard_requests_use_current_document_access() {
    use tundra_sdk::document::Request;
    let mut app = create();
    app.start(Launch::default());
    let mut snapshot = Snapshot {
        dirty: true,
        selected: true,
        ..Default::default()
    };
    app.update(Event::Changed(snapshot));
    let save = |save_as, path| {
        Event::Request(Request::Save {
            save_as,
            path,
            display_name: "草稿.txt".into(),
        })
    };
    let picker = Effect::PickSaveLocation("草稿.txt".into());
    assert_eq!(app.update(save(false, None)), [picker.clone()]);
    let path = std::path::PathBuf::from("草稿.txt");
    snapshot.has_path = true;
    app.update(Event::Changed(snapshot));
    assert_eq!(app.update(save(true, Some(path.clone()))), [picker]);
    assert_eq!(
        app.update(save(false, Some(path.clone()))),
        [Effect::WriteFile(path.clone())]
    );
    assert_eq!(
        app.update(Event::Request(Request::Cut)),
        [Effect::WriteClipboard { cut: true }]
    );
    assert_eq!(
        app.update(Event::Request(Request::Paste)),
        [Effect::ReadClipboard]
    );
    assert_eq!(
        app.update(Event::Request(Request::Close)),
        [Effect::ConfirmClose]
    );
    snapshot.read_only = true;
    snapshot.reading = true;
    app.update(Event::Changed(snapshot));
    assert_eq!(
        app.update(save(false, Some(path.clone()))),
        [Effect::WriteFile(path.clone())]
    );
    snapshot.save_blocked = true;
    snapshot.dirty = false;
    app.update(Event::Changed(snapshot));
    assert!(app.update(save(true, Some(path))).is_empty());
    assert!(app.update(Event::Request(Request::Cut)).is_empty());
    assert!(app.update(Event::Request(Request::Paste)).is_empty());
    assert_eq!(
        app.update(Event::Request(Request::Copy)),
        [Effect::WriteClipboard { cut: false }]
    );
    assert_eq!(
        app.update(Event::Request(Request::Close)),
        [Effect::Close { discard: false }]
    );
}

#[test]
fn editor_offers_script_tools_for_declared_shell_commands_and_extensions() {
    use tundra_sdk::document::script::ScriptHeader;
    let app = create();
    let sources = app.page().script_sources;
    let parse = |line: &str| {
        ScriptHeader::parse(line, |body| {
            Some(body.split_whitespace().map(String::from).collect())
        })
    };
    assert!(sources.accepts(
        Some(std::path::Path::new("示例.sh")),
        &ScriptHeader::Missing
    ));
    assert!(sources.accepts(None, &parse("#!/usr/bin/env -S bash -eu")));
    assert!(!sources.accepts(None, &parse("#!/usr/bin/env -i bash")));
    assert!(!sources.accepts(None, &parse("#!/usr/bin/env python3")));
    assert!(!sources.accepts(None, &ScriptHeader::Invalid));
}

#[test]
fn changed_file_recovery_keeps_the_original_warning_and_requires_save_as() {
    let mut app = create();
    app.start(Launch::default());
    let effects = app.update(Event::Recovered {
        unbound: true,
        warning: Some("Draft version 2".into()),
    });
    let [Effect::Status(message)] = effects.as_slice() else {
        panic!("missing recovery warning")
    };
    for (language, expected) in [("en-US", "Save As"), ("zh-CN", "另存为")] {
        RESOURCES
            .with_language(language, || {
                let text = message.render_current();
                assert!(text.contains(expected) && text.contains("Draft version 2"));
            })
            .unwrap();
    }
}
