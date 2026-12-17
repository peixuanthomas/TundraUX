use app_script_editor::{RESOURCES, create};
use tundra_sdk::{
    App, Launch,
    document::{
        Effect, Event, ScriptEvent as Input,
        script::{
            ScriptAction as Action, ScriptEvent, ScriptEventKind as Kind, ScriptLocation,
            ScriptStatus as Status,
        },
        text::SourceLineChange,
    },
};

fn result(session_id: u64, stop_id: u64, kind: Kind) -> Event {
    Event::Script(Input::Result(ScriptEvent {
        session_id,
        stop_id,
        kind,
    }))
}

#[test]
fn script_run_waits_for_a_real_save_and_can_be_cancelled() {
    let mut app = create();
    app.start(Launch::default());
    let tools = app.page().script.unwrap();
    assert_eq!(tools.initial_text, "#!/usr/bin/env bash\n");
    assert_eq!(tools.extension, "sh");
    app.update(Event::Script(Input::Run { debug: true }));
    let save = Event::Script(Input::Ready {
        needs_save: true,
        active: true,
    });
    assert_eq!(app.update(save.clone()), [Effect::Save]);
    assert!(
        app.update(Event::Script(Input::Ready {
            needs_save: true,
            active: false
        }))
        .is_empty()
    );
    assert_eq!(app.page().script.unwrap().state.status, Status::Saving);
    assert_eq!(app.update(save.clone()), [Effect::CancelRun]);
    assert!(app.page().script.unwrap().pending.is_none());
    assert_eq!(app.page().script.unwrap().state.status, Status::Idle);
    app.update(Event::Script(Input::Run { debug: false }));
    assert_eq!(app.update(save), [Effect::Save]);
    assert_eq!(
        app.update(Event::Script(Input::Ready {
            needs_save: false,
            active: true
        })),
        [Effect::Run { debug: false }]
    );
}

#[test]
fn old_sessions_and_older_stops_cannot_replace_live_debugger_data() {
    let mut app = create();
    app.start(Launch::default());
    for id in 1..=2 {
        app.update(Event::Script(Input::Run { debug: true }));
        app.update(Event::Script(Input::Ready {
            needs_save: false,
            active: true,
        }));
        app.update(result(id, 0, Kind::Started));
        if id == 1 {
            app.update(result(id, 1, Kind::Finished(0)));
        }
    }
    let location = ScriptLocation {
        path: "测试.sh".into(),
        line: 7,
    };
    assert_eq!(
        app.update(result(2, 3, Kind::Stopped(location.clone()))),
        [Effect::Locate(location.clone())]
    );
    let snapshot = app.clone();
    app.update(result(1, 9, Kind::Finished(1)));
    app.update(result(2, 2, Kind::Continued));
    app.update(Event::Script(Input::Terminated { session_id: 1 }));
    assert_eq!(app, snapshot);
    let state = app.page().script.unwrap().state;
    assert_eq!(state.status, Status::Paused);
    assert!(state.action_enabled(Action::Next, ""));
    assert!(!state.action_enabled(Action::Run, ""));
    assert!(!state.action_enabled(Action::Evaluate, " "));
    assert_eq!(
        app.update(Event::Script(Input::Action {
            action: Action::Next,
            index: 0,
            expression: String::new()
        })),
        [Effect::Execute(Action::Next)]
    );
    assert_eq!(app.page().script.unwrap().state.status, Status::Running);
}

#[test]
fn breakpoints_follow_vim_edits_and_save_as_and_update_the_running_debugger() {
    let mut app = create();
    app.start(Launch::default());
    let location = ScriptLocation {
        path: "a.sh".into(),
        line: 3,
    };
    app.update(Event::Script(Input::ToggleLine(location.clone())));
    app.update(Event::Script(Input::Remap {
        path: location.path.clone(),
        changes: vec![SourceLineChange::from_vim(1, 1, 2, 1)],
    }));
    app.update(Event::Script(Input::Move {
        from: location.path,
        to: "b.sh".into(),
    }));
    let bp = &app.page().script.unwrap().state.breakpoints[0];
    assert_eq!(bp.line, 5);
    assert_eq!(bp.path.to_str(), Some("b.sh"));
    app.update(Event::Script(Input::Run { debug: true }));
    let action = |action| {
        Event::Script(Input::Action {
            action,
            index: 0,
            expression: String::new(),
        })
    };
    assert_eq!(
        app.update(action(Action::ToggleBreakpoint)),
        [Effect::UpdateBreakpoints]
    );
    assert!(!app.page().script.unwrap().state.breakpoints[0].enabled);
    assert_eq!(
        app.update(action(Action::DeleteBreakpoint)),
        [Effect::UpdateBreakpoints]
    );
    assert!(app.page().script.unwrap().state.breakpoints.is_empty());
}

#[test]
fn invalid_debugger_or_changed_source_does_not_launch() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    for (debug, bash, changed) in [
        (true, false, false),
        (false, true, true),
        (true, true, true),
    ] {
        let effects = app.update(Event::Script(Input::Validate {
            debug,
            bash,
            changed,
        }));
        let [Effect::Error(message)] = effects.as_slice() else {
            panic!()
        };
        for code in ["en-US", "zh-CN"] {
            RESOURCES
                .with_language(code, || {
                    let text = message.render_current();
                    assert!(!text.is_empty() && !text.starts_with("app-script-"));
                })
                .unwrap();
        }
    }
    assert_eq!(
        app.update(Event::Script(Input::Validate {
            debug: true,
            bash: true,
            changed: false
        })),
        [Effect::Launch]
    );
}

#[test]
fn replacing_a_document_invalidates_the_run_and_switches_media_to_preview() {
    use tundra_sdk::document::Content;
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Script(Input::Run { debug: true }));
    let old = app.page().script.unwrap().state.session_id;
    app.update(Event::Replaced(99));
    app.update(result(old, 3, Kind::Finished(1)));
    assert_eq!(app.page().script.unwrap().state.status, Status::Idle);
    assert!(app.page().script.unwrap().pending.is_none());
    assert_eq!(
        app.update(Event::Loaded(Content::Pdf)),
        [Effect::UsePreview]
    );
    assert_eq!(app.page().session.content, Content::Pdf);
}

#[test]
fn function_keys_share_toolbar_and_help_definitions_and_follow_pause_state() {
    use tundra_sdk::document::script::{ScriptAction as Command, ScriptStatus as Status};
    let bindings = app_script_editor::help().bindings();
    for (ctrl, shift, status, action) in [
        (false, false, Status::Idle, Command::Debug),
        (false, false, Status::Paused, Command::Continue),
        (true, false, Status::Idle, Command::Run),
        (false, true, Status::Paused, Command::Stop),
    ] {
        assert_eq!(Command::function_key(5, ctrl, shift, status), Some(action));
        let key = action.shortcut().unwrap();
        assert!(action.label(false).contains(&key.label()));
        assert!(bindings.iter().any(|binding| binding.keys.contains(&key)));
    }
    assert_eq!(
        Command::function_key(11, false, true, Status::Paused),
        Some(Command::Finish)
    );
    assert_eq!(Command::function_key(8, false, false, Status::Idle), None);
}

#[test]
fn document_help_shares_search_and_platform_bindings() {
    use tundra_sdk::{document::commands::EditorMenuAction, help::Key};
    let bindings = app_script_editor::help().bindings();
    for action in [EditorMenuAction::FindNext, EditorMenuAction::FindPrevious] {
        let command = action.command().unwrap();
        let row = bindings.iter().find(|row| row.id == command.id).unwrap();
        assert_eq!(row.keys, command.keys);
    }
    assert_eq!(
        bindings
            .iter()
            .any(|row| row.keys.contains(&Key::CtrlFunction(10))),
        cfg!(target_os = "linux")
    );
}
