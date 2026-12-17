use document_engine::{EditorCommand, EditorState, SourceLineChange, SourceRange};
use std::path::Path;
use tundra_sdk::{
    App, Instance, Launch,
    document::{
        DocumentTemplate, Effect, Event, ScriptEvent as Input,
        script::{ScriptAction, ScriptHeader, ScriptLocation},
    },
};

fn script_path(name: &str) -> std::path::PathBuf {
    std::env::current_dir().unwrap().join(name)
}

fn script() -> Instance<DocumentTemplate> {
    let mut app = crate::process_host::registry::script_editor();
    app.start(Launch::default());
    app
}

fn toggle(app: &mut Instance<DocumentTemplate>, path: &Path, line: usize) {
    app.update(Event::Script(Input::ToggleLine(ScriptLocation {
        path: path.to_owned(),
        line,
    })));
}

fn remap(app: &mut Instance<DocumentTemplate>, path: &Path, changes: Vec<SourceLineChange>) {
    app.update(Event::Script(Input::Remap {
        path: path.to_owned(),
        changes,
    }));
}

#[test]
fn interpreter_arguments_and_working_directory_preserve_script_semantics() {
    let path = script_path("中文 script.sh");
    let mut app = script();
    let args = "'a  b' '$HOME' '$(command)'";
    app.update(Event::Script(Input::Configure(vec![(
        "arguments".into(),
        args.into(),
    )])));
    app.update(Event::Script(Input::Run { debug: true }));
    let effects = app.update(Event::Script(Input::Ready {
        path: path.clone(),
        header: ScriptHeader::parse("#!/usr/bin/env -S bash -eu", |words| {
            shell_words::split(words).ok()
        }),
        interpreter: Some(vec![]),
        arguments: shell_words::split(args).ok(),
        changed: false,
    }));
    let [
        Effect::Launch {
            spec: launch,
            debug: true,
            ..
        },
    ] = effects.as_slice()
    else {
        panic!("missing launch request")
    };
    assert!(launch.is_bash());
    assert_eq!(launch.interpreter, Path::new("bash"));
    assert_eq!(launch.interpreter_args, ["-eu"]);
    assert_eq!(launch.args, ["a  b", "$HOME", "$(command)"]);
    assert_eq!(launch.cwd, path.parent().unwrap());
    assert_eq!(
        ScriptHeader::parse("#!/broken 'quote", |words| shell_words::split(words).ok()),
        ScriptHeader::Invalid
    );
}

#[test]
fn breakpoints_follow_native_edits_undo_redo_and_remove_deleted_lines() {
    let path = script_path("s.sh");
    let mut editor = EditorState::open(&path, b"one\ntwo\nthree\n").unwrap();
    editor.set_source_change_tracking(true);
    let mut state = script();
    toggle(&mut state, &path, 2);
    editor.replace_source_range(SourceRange::new(0, 0), "first\n");
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 3);
    editor.apply(EditorCommand::Undo);
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 2);
    editor.apply(EditorCommand::Redo);
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 3);
    let range = editor.source_line_range(2).unwrap();
    editor.replace_source_range(SourceRange::new(range.start, range.end + 1), "");
    remap(&mut state, &path, editor.take_source_line_changes());
    assert!(state.page().script.unwrap().state.breakpoints.is_empty());
}

#[test]
fn execution_lock_preserves_document_access_and_unmodified_source() {
    let path = script_path("s.sh");
    let mut editor = EditorState::open(&path, b"echo ok\n").unwrap();
    editor.apply(EditorCommand::SetExecutionReadOnly(true));
    editor.apply(EditorCommand::InsertText("changed".into()));
    assert_eq!(editor.source().as_ref(), "echo ok\n");
    assert!(editor.is_read_only());
    editor.apply(EditorCommand::SetExecutionReadOnly(false));
    assert!(!editor.is_read_only());
    let mut protected = EditorState::open_read_only(&path, b"echo ok\n").unwrap();
    protected.apply(EditorCommand::SetExecutionReadOnly(true));
    protected.apply(EditorCommand::SetExecutionReadOnly(false));
    assert!(protected.is_read_only());
}

#[test]
fn vim_deletions_remove_every_deleted_line_and_preserve_following_anchors() {
    let change = SourceLineChange::from_vim(2, 3, -3, 1);
    assert_eq!(change.remap_line(1), Some(1));
    assert_eq!(change.remap_line(2), None);
    assert_eq!(change.remap_line(4), None);
    assert_eq!(change.remap_line(5), Some(2));
    let insert = SourceLineChange::from_vim(2, 2, 2, 1);
    assert_eq!(insert.remap_line(2), Some(4));
}

#[test]
fn joining_lines_merges_breakpoints_instead_of_submitting_duplicates() {
    let path = script_path("s.sh");
    let mut editor = EditorState::open(&path, b"one\ntwo\n").unwrap();
    editor.set_source_change_tracking(true);
    let mut state = script();
    toggle(&mut state, &path, 1);
    toggle(&mut state, &path, 2);
    state.update(Event::Script(Input::Action {
        action: ScriptAction::ToggleBreakpoint,
        index: 0,
        expression: String::new(),
    }));
    editor.replace_source_range(SourceRange::new(3, 4), "");
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints.len(), 1);
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 1);
    assert!(state.page().script.unwrap().state.breakpoints[0].enabled);
}

#[test]
fn multiline_indentation_and_line_ending_changes_keep_breakpoints() {
    let path = script_path("s.sh");
    let mut editor = EditorState::open(&path, b"one\ntwo\nthree\n").unwrap();
    editor.set_source_change_tracking(true);
    let mut state = script();
    toggle(&mut state, &path, 2);
    editor.apply(EditorCommand::NormalizeLineEndings(
        document_engine::LineEnding::CrLf,
    ));
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 2);
    editor.apply(EditorCommand::SelectAll);
    editor.apply(EditorCommand::Indent {
        width: 2,
        tabs: false,
        outdent: false,
    });
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 2);
}

#[test]
fn batch_replacement_keeps_unchanged_middle_breakpoint_and_atomic_undo_redo() {
    use document_engine::search::{SearchEngine, SearchOptions};

    let original = "echo first\necho keep\necho last\n";
    for (query, replacement, expected, expected_line) in [
        ("^echo (first|last)\\n", "", "echo keep\n", 1),
        ("first|last", "x\nx", "echo x\nx\necho keep\necho x\nx\n", 3),
    ] {
        for track_before_replace in [true, false] {
            let path = script_path("batch.sh");
            let mut editor = EditorState::open(&path, original.as_bytes()).unwrap();
            editor.set_source_change_tracking(track_before_replace);
            let mut state = script();
            if track_before_replace {
                toggle(&mut state, &path, 2);
            }
            let engine = SearchEngine::new(
                query,
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let replacements = engine.preview(original, replacement);
            editor.apply(EditorCommand::ReplaceMatches {
                revision: editor.revision(),
                replacements,
            });
            assert_eq!(editor.source().as_ref(), expected);
            assert_eq!(editor.history_depth(), (1, 0));
            if track_before_replace {
                remap(&mut state, &path, editor.take_source_line_changes());
            } else {
                editor.set_source_change_tracking(true);
                toggle(&mut state, &path, expected_line);
            }
            assert_eq!(
                state.page().script.unwrap().state.breakpoints[0].line,
                expected_line
            );
            editor.apply(EditorCommand::Undo);
            remap(&mut state, &path, editor.take_source_line_changes());
            assert_eq!(editor.source().as_ref(), original);
            assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 2);
            editor.apply(EditorCommand::Redo);
            remap(&mut state, &path, editor.take_source_line_changes());
            assert_eq!(editor.source().as_ref(), expected);
            assert_eq!(
                state.page().script.unwrap().state.breakpoints[0].line,
                expected_line
            );
        }
    }
}

#[test]
fn crlf_formed_across_edit_boundaries_keeps_logical_breakpoint_rows() {
    for (original, range, replacement, expected, before_line, after_line) in [
        ("a\rb\nc\n", 2..2, "\n", "a\r\nb\nc\n", 2, 2),
        ("a\rX\nb\n", 2..3, "", "a\r\nb\n", 3, 2),
        ("a\rb\nc\r", 3..3, "\r", "a\rb\r\nc\r", 3, 3),
    ] {
        let path = script_path("mixed.sh");
        let mut editor = EditorState::open(&path, original.as_bytes()).unwrap();
        editor.set_source_change_tracking(true);
        let mut state = script();
        toggle(&mut state, &path, before_line);
        editor.replace_source_range(SourceRange::new(range.start, range.end), replacement);
        remap(&mut state, &path, editor.take_source_line_changes());
        assert_eq!(editor.source().as_ref(), expected);
        assert_eq!(
            state.page().script.unwrap().state.breakpoints[0].line,
            after_line
        );
        editor.apply(EditorCommand::Undo);
        remap(&mut state, &path, editor.take_source_line_changes());
        assert_eq!(editor.source().as_ref(), original);
        assert_eq!(
            state.page().script.unwrap().state.breakpoints[0].line,
            before_line
        );
        editor.apply(EditorCommand::Redo);
        remap(&mut state, &path, editor.take_source_line_changes());
        assert_eq!(editor.source().as_ref(), expected);
        assert_eq!(
            state.page().script.unwrap().state.breakpoints[0].line,
            after_line
        );
    }
}

#[test]
fn adjacent_batch_matches_use_the_previous_matchs_updated_crlf_context() {
    use document_engine::search::{SearchEngine, SearchOptions};
    let path = script_path("adjacent.sh");
    let original = "X\nkeep\n";
    let mut editor = EditorState::open(&path, original.as_bytes()).unwrap();
    editor.set_source_change_tracking(true);
    let mut state = script();
    toggle(&mut state, &path, 2);
    let engine = SearchEngine::new(
        "X|\\n",
        SearchOptions {
            regex: true,
            ..Default::default()
        },
    )
    .unwrap();
    editor.apply(EditorCommand::ReplaceMatches {
        revision: editor.revision(),
        replacements: engine.preview(original, "\r"),
    });
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(editor.source().as_ref(), "\r\rkeep\r");
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 3);
    editor.apply(EditorCommand::Undo);
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(editor.source().as_ref(), original);
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 2);
    editor.apply(EditorCommand::Redo);
    remap(&mut state, &path, editor.take_source_line_changes());
    assert_eq!(state.page().script.unwrap().state.breakpoints[0].line, 3);
}
