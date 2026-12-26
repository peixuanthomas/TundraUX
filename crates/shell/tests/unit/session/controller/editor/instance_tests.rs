use super::*;
use tundra_sdk::{
    App as _,
    document::{Choice, Event as DocumentInput, Next},
};

fn session() -> ShellSession {
    ShellSession::new_for_home_mode(ShellLaunchConfig::default(), (120, 40), ShellHomeMode::User)
}

fn insert(state: &mut ShellSession, text: &str) {
    state.app.dispatch_at(
        crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::InsertText(
            text.into(),
        )),
        Instant::now(),
    );
}

#[test]
fn large_read_only_document_prepares_latest_geometry_without_resetting_scroll() {
    let mut state = session();
    let platform = &platform::mock::UnsupportedPlatform;
    state.open_editor();
    let editor = EditorState::from_read_only_document(document_engine::EditorDocument::from_text(
        Some("large.docx".into()),
        document_engine::DocumentKind::Markdown,
        "文字 preview e\u{301}\n\n".repeat(2_000),
    ));
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetEditorState(Some(editor)),
        Instant::now(),
    );
    state.rebuild_editor_rich_render_cache();
    assert!(state.editor_read_only_layout_has_background_work());
    assert_eq!(state.editor_current_layout().document_line_count, 0);

    let mut viewport = state.app.editor_state().unwrap().viewport;
    viewport.top_line = 1_000;
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetEditorViewport(viewport),
        Instant::now(),
    );
    for (width, height) in [(120, 40), (108, 20), (180, 50)] {
        state.apply_input_with_platform(InputEvent::Resize { width, height }, platform);
        state.poll_editor_background_tasks(platform);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.editor_read_only_layout_has_background_work() {
        state.poll_editor_background_tasks(platform);
        assert!(Instant::now() < deadline, "read-only layout did not settle");
        std::thread::yield_now();
    }

    assert!(matches!(
        state.to_editor_view_model().read_only_layout,
        Some(ui::EditorReadOnlyLayoutState::Ready(_))
    ));
    let layout = state.editor_current_layout();
    assert_eq!(layout.visible_start, 1_000);
    assert!(layout.document_line_count >= 2_000);
    assert_eq!(
        layout.line_areas.first().and_then(|line| line.block_index),
        Some(1_000)
    );
}

#[test]
fn office_text_opens_before_its_graphics_finish() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap().join("preview.xlsx");
    std::fs::write(
        &path,
        include_bytes!("../../../../fixtures/editor/preview.xlsx"),
    )
    .unwrap();
    let mut state = session();
    state.open_editor();
    state.set_terminal_image_support(true);
    state.set_terminal_text_sizing_support(false);
    assert!(state.open_editor_path(path));
    let platform = &platform::mock::UnsupportedPlatform;
    let deadline = Instant::now() + Duration::from_secs(10);
    while state.pages.editor.editor_load_state.is_some() {
        state.poll_editor_background_tasks(platform);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let text = Arc::clone(
        &state
            .pages
            .editor
            .editor_rich_render_cache
            .as_ref()
            .unwrap()
            .blocks,
    );
    assert!(
        text.iter()
            .any(|block| matches!(block, ui::EditorRenderBlock::Heading { .. }))
    );
    assert!(
        text.iter()
            .any(|block| matches!(block, ui::EditorRenderBlock::RichTable { .. }))
    );
    assert!(state.to_editor_view_model().read_only);
    assert_eq!(state.to_editor_view_model().markdown_reading, None);
    state.apply_input_with_platform(
        InputEvent::Resize {
            width: 108,
            height: 20,
        },
        platform,
    );
    while state.pages.editor.editor_office_graphics.busy() {
        state.poll_editor_background_tasks(platform);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let cache = state
        .pages
        .editor
        .editor_rich_render_cache
        .as_ref()
        .unwrap();
    assert!(!Arc::ptr_eq(&text, &cache.blocks));
    assert!(
        cache
            .blocks
            .iter()
            .any(|block| matches!(block, ui::EditorRenderBlock::RichTable { .. }))
    );
}

#[test]
fn managed_save_picker_keeps_its_draft_in_the_editor_and_cancels_a_pending_close() {
    let mut state = session();
    state.open_editor();
    let owner = state.active_page_id();
    state.window_owner = window_launch::WindowOwner::View(window_launch::WindowApplication::Editor);
    insert(&mut state, "untitled draft");
    state.window_close = app_host::WindowClose::Checking;
    state
        .pages
        .editor
        .document_event(DocumentInput::Decide(Next::Close, Choice::Save));
    let root = tempfile::tempdir().unwrap();
    let platform = &state.picker_fixture(root.path());
    state.request_document_save(false, platform);

    assert!(state.window_launches.is_empty());
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.pages.explorer.editor_picker_owner.unwrap().0, owner);
    assert_eq!(state.window_close, app_host::WindowClose::Checking);
    state.apply_input_with_platform(InputEvent::key(InputKey::Escape), platform);

    assert_eq!(state.window_close, app_host::WindowClose::Cancelled);
    assert!(state.pages.explorer.selected_id().is_none());
    assert_eq!(state.active_page_id(), owner);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "untitled draft"
    );
    assert!(state.app.editor_state().unwrap().is_dirty());
}

#[test]
fn a_stale_save_picker_cannot_write_the_replacement_document() {
    for new_document in [false, true] {
        let mut state = session();
        let root = tempfile::tempdir().unwrap();
        let platform = &state.picker_fixture(root.path());
        state.open_editor();
        let owner = state.active_page_id();
        insert(&mut state, "draft");
        state.request_document_save(true, platform);
        assert_eq!(state.active_screen(), ShellScreen::Explorer);
        state.with_page_context(owner, |state| {
            if new_document {
                state.pages.editor.editor_document_generation += 1;
            } else {
                insert(state, "edited");
            }
        });
        let ExplorerPurpose::EditorSaveAs { input, .. } =
            &mut state.pages.explorer.explorer_purpose
        else {
            panic!("expected the save picker");
        };
        input.set_value("stale.txt");
        assert!(state.submit_editor_save_as_from_explorer(platform));
        assert_eq!(state.active_page_id(), owner);
        assert!(state.pages.editor.editor_save_state.is_none());
        assert!(!root.path().join("stale.txt").exists());
    }
}

#[test]
fn cancelling_save_as_cancels_the_window_close_and_keeps_the_draft() {
    let mut state = session();
    state.open_editor();
    let editor = state.active_page_id();
    insert(&mut state, "untitled draft");
    state.window_close = crate::session::app_host::WindowClose::Checking;
    state
        .pages
        .editor
        .document_event(DocumentInput::Decide(Next::Close, Choice::Save));
    state.request_page_close_after_editor_check(editor, false);
    let snapshot = state.app.prepare_editor_save().unwrap();
    state.enter_new_page(ShellScreen::Explorer);
    state.pages.explorer.editor_picker_owner =
        Some((editor, state.pages.editor.editor_document_generation));
    state.pages.explorer.explorer_purpose = ExplorerPurpose::EditorSaveAs {
        snapshot: Some(snapshot),
        input: ui::components::TextInput::new("save.filename"),
    };

    state.apply_input_with_platform(
        InputEvent::Key(KeyInput::new(InputKey::Escape)),
        &platform::mock::UnsupportedPlatform,
    );

    assert_eq!(
        state.window_close,
        crate::session::app_host::WindowClose::Cancelled
    );
    assert!(state.approved_editor_closes.is_empty());
    assert_eq!(state.active_page_id(), editor);
    let document = state.app.editor_state().unwrap();
    assert_eq!(document.export_text(), "untitled draft");
    assert!(document.is_dirty());
    assert!(state.pages.editor.after_save().is_none());
}

#[test]
fn a_busy_save_picker_registers_the_save_to_its_original_editor() {
    let root = std::env::temp_dir().join(format!(
        "tundra-picker-save-owner-{}-{}",
        std::process::id(),
        next_editor_task_id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let path = root.join("original.txt");
    let mut state = session();
    state.open_editor();
    insert(&mut state, "original document");
    let original = state.active_page_id();
    let snapshot = state.app.prepare_editor_save().unwrap();
    state
        .pages
        .editor
        .document_event(DocumentInput::Decide(Next::Open, Choice::Discard));
    state.enter_new_page(ShellScreen::Explorer);
    let picker = state.active_page_id();
    state.pages.explorer.editor_picker_owner =
        Some((original, state.pages.editor.editor_document_generation));
    state.pages.explorer.explorer_purpose = ExplorerPurpose::EditorSaveAs {
        snapshot: Some(snapshot.clone()),
        input: ui::components::TextInput::new("save.filename"),
    };
    state.register_page_task(
        TaskDomain::Explorer,
        704,
        TaskClass::Operation,
        TaskControl::new(|| {}, || false),
    );
    state.open_editor();
    insert(&mut state, "covering document");
    let covering = state.active_page_id();
    state
        .pages
        .editor
        .document_event(DocumentInput::Decide(Next::Open, Choice::Discard));
    let covering_before = state.pages.editor.get(covering).unwrap().clone();

    assert_eq!(
        state.with_page_context(picker, |session| session.save_editor_document(
            path.clone(),
            snapshot,
            &platform::mock::UnsupportedPlatform,
        )),
        Some(true)
    );

    assert_eq!(state.active_page_id(), covering);
    assert!(state.page_screen(picker).is_some());
    assert!(
        state
            .pages
            .explorer
            .get(picker)
            .unwrap()
            .editor_picker_save_submitted
    );
    let save = state
        .pages
        .editor
        .get(original)
        .unwrap()
        .editor_save_state
        .as_ref()
        .unwrap()
        .id;
    assert_eq!(
        state.tasks.owner(TaskDomain::Editor, save),
        Some(TaskOwner::Page(original))
    );
    assert_eq!(state.pages.editor.get(covering), Some(&covering_before));
    state.continue_page_tasks_in_background(picker);
    assert_eq!(state.active_page_id(), covering);
    assert!(state.page_screen(picker).is_none());
    assert!(
        !state
            .pages
            .editor
            .get(original)
            .unwrap()
            .document
            .as_ref()
            .unwrap()
            .page()
            .session
            .discard_for_open
    );
    assert_eq!(state.pages.editor.get(covering), Some(&covering_before));

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
        if !state.tasks.page_running(original)
            && state
                .pages
                .editor
                .get(original)
                .unwrap()
                .editor_save_state
                .is_none()
        {
            break;
        }
        assert!(Instant::now() < deadline, "editor save did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original document");
    assert_eq!(state.active_page_id(), covering);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "covering document"
    );
    assert!(state.app.editor_state().unwrap().is_dirty());
    assert_eq!(state.pages.editor.get(covering), Some(&covering_before));
    state.with_page_context(original, |session| {
        assert!(!session.app.editor_state().unwrap().is_dirty());
    });
    drop(state);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_new_editor_keeps_the_hidden_editors_draft_and_pending_save() {
    let mut state = session();
    state.open_editor();
    let first_page = state.active_page_id();
    insert(&mut state, "first draft");
    let first_recovery = state.pages.editor.editor_recovery_id.clone();
    state.pages.editor.editor_save_state = Some(EditorSaveState {
        id: 91,
        path: PathBuf::from("first.txt"),
        document_generation: 1,
        revision: 1,
        stage: EditorTaskStage::Writing,
    });
    state.enter_screen(ShellScreen::Launcher);
    state.open_editor();
    assert_ne!(state.active_page_id(), first_page);
    assert!(state.app.editor_state().is_some());
    assert_eq!(state.app.editor_state().unwrap().export_text(), "");
    assert_ne!(state.pages.editor.editor_recovery_id, first_recovery);
    assert!(state.pages.editor.editor_save_state.is_none());
    state.finish_editor_close(false);
    state.return_from_screen(ShellScreen::Launcher);
    assert_eq!(state.active_page_id(), first_page);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "first draft"
    );
    assert_eq!(state.pages.editor.editor_recovery_id, first_recovery);
    assert_eq!(
        state.pages.editor.editor_save_state.as_ref().unwrap().id,
        91
    );
}

#[test]
fn failed_load_submission_restores_explorer_without_leaving_a_new_editor() {
    let mut state = session();
    state.enter_screen(ShellScreen::Explorer);
    let pages = state.live_page_ids();
    state.editor_task_runtime = ShellEditorTaskRuntime::unavailable();
    assert!(!state.open_editor_path(PathBuf::from("unavailable.txt")));
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.live_page_ids(), pages);
    assert!(state.app.editor_state().is_none());
    assert!(state.pages.editor.ids().is_empty());
}

#[test]
fn failed_picker_submission_preserves_the_existing_draft_and_recovery_id() {
    let mut state = session();
    state.open_editor();
    insert(&mut state, "original draft");
    let recovery_id = state.pages.editor.editor_recovery_id.clone();
    state.enter_screen(ShellScreen::Explorer);
    state.pages.explorer.explorer_purpose = ExplorerPurpose::EditorOpen;
    let pages = state.live_page_ids();
    state.editor_task_runtime = ShellEditorTaskRuntime::unavailable();
    assert!(!state.open_editor_path(PathBuf::from("unavailable.txt")));
    assert_eq!(state.active_screen(), ShellScreen::Explorer);
    assert_eq!(state.live_page_ids(), pages);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "original draft"
    );
    assert_eq!(state.pages.editor.editor_recovery_id, recovery_id);
}

#[test]
fn failed_external_open_does_not_change_a_hidden_editors_message() {
    let mut state = session();
    state.open_editor();
    insert(&mut state, "hidden draft");
    let first = state.active_page_id();
    state.pages.common.error_message = Some("keep this message".into());
    state.enter_screen(ShellScreen::Explorer);
    let explorer = state.active_page_id();
    state.editor_task_runtime = ShellEditorTaskRuntime::unavailable();
    assert!(!state.open_editor_path(PathBuf::from("unavailable.txt")));
    assert_eq!(state.active_page_id(), explorer);
    assert_eq!(
        state.pages.common.get(first).unwrap().error_message,
        Some("keep this message".into())
    );
    assert!(state.pages.common.error_message.is_some());
}

fn pending_save(state: &mut ShellSession, id: u64, path: PathBuf) {
    state.app.prepare_editor_save().unwrap();
    state.pages.editor.editor_save_state = Some(EditorSaveState {
        id,
        path,
        document_generation: state.pages.editor.editor_document_generation,
        revision: state.app.editor_state().unwrap().revision(),
        stage: EditorTaskStage::Inspecting,
    });
    state.register_page_task(
        TaskDomain::Editor,
        id,
        TaskClass::Operation,
        TaskControl::new(|| {}, || true),
    );
}

fn fingerprint() -> DocumentFingerprint {
    DocumentFingerprint {
        len: 11,
        modified: None,
        content_hash: 42,
    }
}

#[test]
fn hidden_load_failure_belongs_to_its_original_picker_not_the_covering_page() {
    for from_picker in [false, true] {
        for covering_screen in [ShellScreen::Clock, ShellScreen::Editor] {
            let mut state = session();
            if from_picker {
                state.open_editor();
                insert(&mut state, "original draft");
            }
            state.enter_new_page(ShellScreen::Explorer);
            let picker = state.active_page_id();
            if from_picker {
                state.pages.explorer.explorer_purpose = ExplorerPurpose::EditorOpen;
            }
            let rollback = state.begin_editor_navigation(from_picker);
            let loading = state.active_page_id();
            let id = next_editor_task_id();
            state.pages.editor.editor_load_state = Some(EditorLoadState {
                id,
                path: PathBuf::from("missing.txt"),
                stage: EditorTaskStage::Inspecting,
                completed_bytes: 0,
                total_bytes: None,
                operation: EditorLoadOperation::Open {
                    navigation: if from_picker {
                        EditorLoadNavigation::EditorPicker
                    } else {
                        EditorLoadNavigation::Explorer
                    },
                    rollback,
                    reload: None,
                },
            });
            state.register_page_task(
                TaskDomain::Editor,
                id,
                TaskClass::Query,
                TaskControl::new(|| {}, || true),
            );
            state.enter_new_page(covering_screen);
            let covering = state.active_page_id();
            let focus = state.pages.common.focused_component;
            state
                .editor_task_runtime
                .shared
                .event_tx
                .send(EditorTaskEvent::LoadFinished {
                    id,
                    result: Box::new(Err("missing source".into())),
                })
                .unwrap();

            assert!(
                state
                    .poll_background_at(&platform::mock::UnsupportedPlatform, Instant::now())
                    .1
            );

            assert_eq!(state.active_page_id(), covering);
            assert_eq!(state.pages.common.focused_component, focus);
            assert!(state.pages.common.error_message.is_none());
            assert!(
                state
                    .pages
                    .common
                    .get(picker)
                    .unwrap()
                    .error_message
                    .is_some()
            );
            assert!(
                state
                    .app
                    .notification_center()
                    .page_alert_message_for_key(picker, EDITOR_ALERT_KEY)
                    .is_some()
            );
            assert!(
                state
                    .app
                    .notification_center()
                    .page_alert_message_for_key(covering, EDITOR_ALERT_KEY)
                    .is_none()
            );
            if from_picker {
                state.with_page_context(loading, |session| {
                    assert_eq!(
                        session.app.editor_state().unwrap().export_text(),
                        "original draft"
                    );
                    assert!(session.to_editor_view_model().status_message.is_none());
                    let message = session.to_shell_chrome_view_model().status.full_message();
                    assert!(message.contains("missing source"));
                    assert!(session.pages.editor.editor_load_state.is_none());
                });
            } else {
                assert!(state.page_screen(loading).is_none());
            }
            state.close_page_instance(covering);
            assert_eq!(state.active_page_id(), picker);
            assert!(state.page_alert_message_for_key(EDITOR_ALERT_KEY).is_some());
        }
    }
}

#[test]
fn hidden_editor_save_events_only_update_their_owner_and_duplicates_are_ignored() {
    let mut state = session();
    state.open_editor();
    insert(&mut state, "first draft");
    let first = state.active_page_id();
    let id = next_editor_task_id();
    pending_save(&mut state, id, PathBuf::from("first.txt"));
    state.enter_screen(ShellScreen::Launcher);
    state.open_editor();
    insert(&mut state, "second draft");
    let second = state.active_page_id();
    state
        .editor_task_runtime
        .shared
        .event_tx
        .send(EditorTaskEvent::Progress {
            id,
            stage: EditorTaskStage::Writing,
            completed_bytes: 7,
            total_bytes: Some(11),
        })
        .unwrap();
    state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
    assert_eq!(
        state
            .pages
            .editor
            .get(first)
            .unwrap()
            .editor_save_state
            .as_ref()
            .unwrap()
            .stage,
        EditorTaskStage::Writing
    );
    assert!(state.pages.editor.editor_save_state.is_none());
    state
        .editor_task_runtime
        .shared
        .event_tx
        .send(EditorTaskEvent::SaveFinished {
            id,
            result: Ok(fingerprint()),
        })
        .unwrap();
    state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
    assert_eq!(state.active_page_id(), second);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "second draft"
    );
    assert!(state.app.editor_state().unwrap().is_dirty());
    state.with_page_context(first, |session| {
        assert!(!session.app.editor_state().unwrap().is_dirty());
        assert_eq!(
            session.app.editor_state().unwrap().document.path,
            Some(PathBuf::from("first.txt"))
        );
    });
    let first_message = state.pages.common.get(first).unwrap().error_message.clone();
    let second_message = state.pages.common.error_message.clone();
    state
        .editor_task_runtime
        .shared
        .event_tx
        .send(EditorTaskEvent::SaveFinished {
            id,
            result: Err(EditorSaveTaskError::Write("stale duplicate".into())),
        })
        .unwrap();
    state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
    assert_eq!(
        state.pages.common.get(first).unwrap().error_message,
        first_message
    );
    assert_eq!(state.pages.common.error_message, second_message);
}

#[test]
fn a_closed_editors_late_load_cannot_replace_a_new_editor() {
    let mut state = session();
    state.open_editor();
    let first = state.active_page_id();
    let id = next_editor_task_id();
    state.register_page_task(
        TaskDomain::Editor,
        id,
        TaskClass::Query,
        TaskControl::new(|| {}, || true),
    );
    state.tasks.close_queries(first);
    state.close_page_instance(first);
    state.open_editor();
    insert(&mut state, "keep new draft");
    let second = state.active_page_id();
    state
        .editor_task_runtime
        .shared
        .event_tx
        .send(EditorTaskEvent::LoadFinished {
            id,
            result: Box::new(Ok(EditorLoadedTaskDocument {
                state: EditorState::new(),
                pdf: None,
                video: None,
                fingerprint: Some(fingerprint()),
                total_bytes: 0,
                rich_blocks: None,
                office_graphics: None,
            })),
        })
        .unwrap();
    state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
    assert_eq!(state.active_page_id(), second);
    assert_eq!(
        state.app.editor_state().unwrap().export_text(),
        "keep new draft"
    );
}

#[test]
fn detached_save_completion_keeps_the_new_editor_and_preserves_failed_recovery() {
    for (success, cleanup_fails) in [(false, false), (true, false), (true, true)] {
        let root = std::env::temp_dir().join(format!(
            "tundra-detached-editor-save-{}-{}",
            std::process::id(),
            next_editor_task_id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(root).unwrap();
        let paths = platform::AppPaths::from_parts(
            root.join("config"),
            root.join("state"),
            root.join("cache"),
            root.join("logs"),
            root.join("temp"),
        )
        .unwrap();
        let lease = document_engine::recovery::acquire_editor_recovery(
            &paths,
            "alice",
            &Default::default(),
        )
        .unwrap();
        document_engine::recovery::write_editor_recovery_v2(
            &lease,
            &document_engine::recovery::EditorRecoveryRecordV2::source(
                "first draft",
                document_engine::recovery::RecoveryDocumentKind::PlainText,
            ),
        )
        .unwrap();
        let recovery_path = lease.path().to_owned();
        let recovery_bytes = std::fs::read(&recovery_path).unwrap();
        let mut state = session();
        state.open_editor();
        insert(&mut state, "first draft");
        let first = state.active_page_id();
        state.pages.editor.editor_recovery_id = lease.id().clone();
        state.pages.editor.editor_recovery_lease = Some(lease);
        let id = next_editor_task_id();
        pending_save(&mut state, id, root.join("first.txt"));
        assert!(state.prepare_editor_background_close());
        state.tasks.transfer_operations(first);
        state.close_page_instance(first);
        state.open_editor();
        insert(&mut state, "second draft");
        let second = state.active_page_id();
        assert!(
            document_engine::recovery::claim_next_editor_recovery(&paths, "alice")
                .unwrap()
                .is_none()
        );
        if cleanup_fails {
            std::fs::remove_file(&recovery_path).unwrap();
            std::fs::create_dir(&recovery_path).unwrap();
        }
        state.notify_status("Saving previous document");
        state
            .editor_task_runtime
            .shared
            .event_tx
            .send(EditorTaskEvent::SaveFinished {
                id,
                result: if success {
                    Ok(fingerprint())
                } else {
                    Err(EditorSaveTaskError::Write("write failed".into()))
                },
            })
            .unwrap();
        state.poll_editor_background_tasks(&platform::mock::UnsupportedPlatform);
        assert!(!state.status().starts_with("Saving"));
        assert_eq!(state.active_page_id(), second);
        assert_eq!(
            state.app.editor_state().unwrap().export_text(),
            "second draft"
        );
        assert!(state.app.editor_state().unwrap().is_dirty());
        if cleanup_fails {
            assert!(recovery_path.is_dir());
            std::fs::remove_dir(&recovery_path).unwrap();
            std::fs::write(&recovery_path, recovery_bytes).unwrap();
            assert!(
                document_engine::recovery::claim_next_editor_recovery(&paths, "alice")
                    .unwrap()
                    .is_none(),
                "cleanup retries must retain only the closed editor's recovery lease"
            );
            state
                .editor_task_runtime
                .retry_recovery_cleanup(Instant::now() + Duration::from_secs(11));
        }
        assert_eq!(recovery_path.exists(), !success);
        assert_eq!(
            document_engine::recovery::claim_next_editor_recovery(&paths, "alice")
                .unwrap()
                .is_some(),
            !success
        );
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn opening_an_editor_allocates_only_its_document_and_resizing_keeps_its_actions() {
    let mut state = session();
    assert!(state.pages.editor.ids().is_empty());
    assert!(state.pages.editor.document.is_none());
    state.open_editor();
    let platform = &platform::mock::UnsupportedPlatform;
    state.apply_editor_command(
        document_engine::EditorCommand::InsertText("sample".into()),
        platform,
    );
    let document = state.pages.editor.document.clone().unwrap();
    assert_eq!(document.page().id, "editor");
    assert!(document.page().script.is_none());
    assert!(document.page().session.document.actions().can_undo);
    for (width, height) in [(108, 18), (150, 42)] {
        state.apply_input_with_platform(InputEvent::Resize { width, height }, platform);
        let rendered = state.to_editor_view_model();
        assert_eq!(rendered.toolbar, document.page().session.document.actions());
        assert_eq!(state.pages.editor.document.as_ref(), Some(&document));
    }
}
