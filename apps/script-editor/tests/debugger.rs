use app_script_editor::{RESOURCES, create};
use tundra_sdk::{
    App, Launch,
    document::{
        Effect, Event, ScriptEvent as Input,
        script::{
            ScriptAction as Action, ScriptEvent, ScriptEventKind as Kind, ScriptHeader,
            ScriptLocation, ScriptStatus as Status,
        },
        text::SourceLineChange,
    },
};

fn ready(header: ScriptHeader, changed: bool) -> Event {
    Event::Script(Input::Ready {
        path: std::env::current_dir().unwrap().join("测试.sh"),
        header,
        interpreter: Some(Vec::new()),
        arguments: Some(Vec::new()),
        changed,
    })
}

fn result(session_id: u64, stop_id: u64, kind: Kind) -> Event {
    Event::Script(Input::Result(ScriptEvent {
        session_id,
        stop_id,
        kind,
    }))
}

#[test]
fn only_saved_scripts_are_ready_to_run() {
    let mut app = create();
    app.start(Launch::default());
    for (has_path, dirty, expected) in [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        app.update(Event::Changed(tundra_sdk::document::Snapshot {
            has_path,
            dirty,
            ..Default::default()
        }));
        assert_eq!(app.page().script.unwrap().saved_ready, expected);
    }
}

#[test]
fn script_run_waits_for_a_real_save_and_can_be_cancelled() {
    let mut app = create();
    app.start(Launch::default());
    let tools = app.page().script.unwrap();
    assert_eq!(tools.initial_text, "#!/usr/bin/env bash\n");
    assert_eq!(tools.initial_language, "Shell");
    assert_eq!(tools.extension, "sh");
    app.update(Event::Script(Input::Run { debug: true }));
    let save = Event::Script(Input::Unsaved { active: true });
    assert_eq!(app.update(save.clone()), [Effect::Save]);
    assert!(
        app.update(Event::Script(Input::Unsaved { active: false }))
            .is_empty()
    );
    assert_eq!(app.page().script.unwrap().state.status, Status::Saving);
    assert_eq!(app.update(save.clone()), [Effect::CancelRun]);
    assert!(app.page().script.unwrap().pending.is_none());
    assert_eq!(app.page().script.unwrap().state.status, Status::Idle);
    app.update(Event::Script(Input::Run { debug: false }));
    assert_eq!(app.update(save), [Effect::Save]);
    let saved = ready(ScriptHeader::Missing, false);
    assert!(matches!(
        app.update(saved.clone()).as_slice(),
        [Effect::Launch { debug: false, .. }]
    ));
    assert!(app.update(saved).is_empty());
}

#[test]
fn old_sessions_and_older_stops_cannot_replace_live_debugger_data() {
    let mut app = create();
    app.start(Launch::default());
    for id in 1..=2 {
        app.update(Event::Script(Input::Run { debug: true }));
        app.update(ready(ScriptHeader::Program(vec!["bash".into()]), false));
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
    let actions = app.page().script.unwrap().actions;
    assert!(actions.allows(Action::Next, ""));
    assert!(!actions.allows(Action::Run, ""));
    assert!(!actions.allows(Action::Evaluate, " "));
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
        app.update(Event::Script(Input::Run { debug }));
        let header = ScriptHeader::Program(vec![if bash { "bash" } else { "dash" }.into()]);
        let effects = app.update(ready(header, changed));
        assert_eq!(app.page().script.unwrap().state.status, Status::Failed);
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
    app.update(Event::Script(Input::Run { debug: true }));
    assert!(matches!(
        app.update(ready(ScriptHeader::Program(vec!["bash".into()]), false))
            .as_slice(),
        [Effect::Launch { debug: true, .. }]
    ));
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
    let bindings = app_script_editor::help().bindings();
    let mut app = create();
    app.start(Launch::default());
    let idle = app.page().script.unwrap().actions.primary.actions;
    assert_eq!(idle, &[Action::Run, Action::Debug, Action::Settings]);
    app.update(Event::Script(Input::Run { debug: true }));
    assert_eq!(
        app.page().script.unwrap().actions.primary.actions,
        &[Action::Stop]
    );
    app.update(ready(ScriptHeader::Program(vec!["bash".into()]), false));
    app.update(result(
        1,
        1,
        Kind::Stopped(ScriptLocation {
            path: "script.sh".into(),
            line: 2,
        }),
    ));
    let paused = app.page().script.unwrap().actions.primary.actions;
    assert_eq!(
        paused,
        &[
            Action::Continue,
            Action::Next,
            Action::Step,
            Action::Finish,
            Action::Stop
        ]
    );
    for (ctrl, shift, commands, action) in [
        (false, false, idle, Action::Debug),
        (false, false, paused, Action::Continue),
        (true, false, idle, Action::Run),
        (false, true, paused, Action::Stop),
    ] {
        assert_eq!(Action::function_key(5, ctrl, shift, commands), Some(action));
        let key = action.shortcut().unwrap();
        assert!(action.label(false).contains(&key.label()));
        assert!(bindings.iter().any(|binding| binding.keys.contains(&key)));
    }
    assert_eq!(
        Action::function_key(11, false, true, paused),
        Some(Action::Finish)
    );
    assert_eq!(Action::function_key(8, false, false, idle), None);
    app.update(Event::Script(Input::Action {
        action: Action::Stop,
        index: 0,
        expression: String::new(),
    }));
    assert!(!app.page().script.unwrap().actions.allows(Action::Stop, ""));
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

#[test]
fn settings_control_the_launch_and_stay_locked_until_it_finishes() {
    let mut app = create();
    app.start(Launch::default());
    let action = Event::Script(Input::Action {
        action: Action::Settings,
        index: 0,
        expression: String::new(),
    });
    let effects = app.update(action.clone());
    let [Effect::ScriptSettings(fields)] = effects.as_slice() else {
        panic!("expected script settings")
    };
    assert_eq!(
        fields.iter().map(|field| field.id).collect::<Vec<_>>(),
        ["interpreter", "arguments", "cwd"]
    );
    let folder = std::env::current_dir().unwrap().join("工作");
    app.update(Event::Script(Input::Configure(vec![
        ("interpreter".into(), "bash -x".into()),
        ("arguments".into(), "'a b'".into()),
        ("cwd".into(), folder.display().to_string()),
    ])));
    app.update(Event::Script(Input::Run { debug: true }));
    assert!(app.update(action).is_empty());
    app.update(Event::Script(Input::Configure(vec![(
        "interpreter".into(),
        "dash".into(),
    )])));
    assert_eq!(
        app.page().script.unwrap().state.settings.interpreter,
        "bash -x"
    );
    let effects = app.update(Event::Script(Input::Ready {
        path: folder.join("例子.sh"),
        header: ScriptHeader::Invalid,
        interpreter: Some(vec!["bash".into(), "-x".into()]),
        arguments: Some(vec!["a b".into()]),
        changed: false,
    }));
    let [
        Effect::Launch {
            spec,
            debug: true,
            session_id: 1,
        },
    ] = effects.as_slice()
    else {
        panic!("expected launch")
    };
    assert!(spec.is_bash());
    assert_eq!(spec.interpreter_args, ["-x"]);
    assert_eq!(spec.args, ["a b"]);
    assert_eq!(spec.cwd, folder);
}

#[test]
fn malformed_settings_and_rejected_breakpoints_do_not_survive_a_new_run() {
    let mut app = create();
    app.start(Launch::default());
    let location = ScriptLocation {
        path: "script.sh".into(),
        line: 3,
    };
    app.update(Event::Script(Input::ToggleLine(location.clone())));
    app.update(Event::Script(Input::Run { debug: true }));
    app.update(ready(ScriptHeader::Program(vec!["bash".into()]), false));
    app.update(result(1, 1, Kind::Stopped(location)));
    let mut values = app.page().script.unwrap().state.breakpoints.clone();
    values[0].rejected = true;
    app.update(Event::Script(Input::Breakpoints {
        session_id: 1,
        stop_id: 1,
        values,
    }));
    assert!(app.page().script.unwrap().state.breakpoints[0].rejected);
    app.update(result(1, 1, Kind::Finished(0)));
    app.update(Event::Script(Input::Run { debug: false }));
    assert!(!app.page().script.unwrap().state.breakpoints[0].rejected);
    assert!(matches!(
        app.update(ready(ScriptHeader::Invalid, false)).as_slice(),
        [Effect::Error(_)]
    ));
    app.update(Event::Script(Input::Configure(vec![(
        "cwd".into(),
        "relative".into(),
    )])));
    app.update(Event::Script(Input::Run { debug: false }));
    assert!(matches!(
        app.update(ready(ScriptHeader::Missing, false)).as_slice(),
        [Effect::Error(_)]
    ));
}

#[test]
fn untitled_scripts_suggest_a_shell_extension_before_running() {
    use tundra_sdk::document::Request;
    let mut app = create();
    app.start(Launch::default());
    assert_eq!(
        app.update(Event::Request(Request::Save {
            path: None,
            display_name: "Untitled.txt".into(),
            save_as: false,
        })),
        [Effect::PickSaveLocation("Untitled.sh".into())]
    );
}

#[test]
fn launch_defaults_depend_on_the_suffix_and_malformed_arguments_never_start() {
    let root = std::env::current_dir().unwrap();
    for (name, program) in [("example.sh", "/bin/sh"), ("example.bash", "bash")] {
        let mut app = create();
        app.start(Launch::default());
        app.update(Event::Script(Input::Run { debug: false }));
        let effects = app.update(Event::Script(Input::Ready {
            path: root.join(name),
            header: ScriptHeader::Missing,
            interpreter: Some(vec![]),
            arguments: Some(vec![]),
            changed: false,
        }));
        let [Effect::Launch { spec, .. }] = effects.as_slice() else {
            panic!("expected a launch")
        };
        assert_eq!(spec.interpreter, std::path::Path::new(program));
        assert_eq!(spec.cwd, root);
        app.update(result(1, 0, Kind::Finished(0)));
        app.update(Event::Script(Input::Run { debug: false }));
        assert!(matches!(
            app.update(Event::Script(Input::Ready {
                path: root.join(name),
                header: ScriptHeader::Missing,
                interpreter: Some(vec![]),
                arguments: None,
                changed: false,
            }))
            .as_slice(),
            [Effect::Error(_)]
        ));
    }
}
