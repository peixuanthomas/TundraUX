#[path = "explorer_service/associations.rs"]
mod associations;
#[path = "explorer_service/localization.rs"]
mod localization;
#[path = "explorer_service/shared_operations.rs"]
mod shared_operations;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use file_service::{
    ExplorerCommand, ExplorerConflictAction, ExplorerController, ExplorerSortDirection,
    ExplorerSortField, ExplorerState, FileSelection,
};
use identity::{AuthSession, UserRole};
use platform::mock::{MockCall, MockPlatform};
use platform::{
    FileAttributes, Platform, PlatformError, PlatformKind, UserDirs, build_windows_app_paths,
    cleanup_temp_path,
};
use storage::StorageManager;

#[test]
fn html_opens_in_a_web_view_unless_source_is_requested() {
    use file_service::{ExplorerEffect, ExplorerOpenTarget};
    let fixture = Fixture::new("html-open");
    let name = "网页 #1.HTML";
    let path = fixture.documents.join(name);
    fs::write(&path, "<h1>Title</h1>").unwrap();
    let storage = fixture.storage();
    let actor = session();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let default = ExplorerController::default();
    let custom = ExplorerController::default().with_editor_extensions(vec!["html".into()]);
    default.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    for (controller, command, expected) in [
        (
            &default,
            ExplorerCommand::OpenSelected,
            ExplorerOpenTarget::Html,
        ),
        (
            &default,
            ExplorerCommand::OpenSelectedInEditor,
            ExplorerOpenTarget::Editor,
        ),
        (
            &custom,
            ExplorerCommand::OpenSelected,
            ExplorerOpenTarget::Editor,
        ),
    ] {
        select_name(&mut state, name);
        let result = controller.apply(
            &mut state,
            command,
            Some(&actor),
            &fixture.platform,
            &storage,
        );
        assert!(
            matches!(result, ExplorerEffect::OpenRequested(request) if request.target == expected && request.path == path)
        );
    }
}

#[test]
fn explicit_selection_mode_never_uses_the_unchecked_focused_file() {
    let fixture = Fixture::new("visible-selection");
    for name in ["a.txt", "b.txt", "中文.txt"] {
        fs::write(fixture.documents.join(name), name).unwrap();
    }
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    ExplorerController::default().apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &fixture.storage(),
    );
    state.selection_mode = true;
    assert!(state.effective_selected_paths().is_empty());
    assert!(
        state
            .entries
            .iter()
            .all(|entry| !state.is_selected(&entry.path))
    );
    state.update_browser(ExplorerCommand::Select(FileSelection::Toggle(
        state.entries[1].path.clone(),
    )));
    assert_eq!(
        state.effective_selected_paths(),
        vec![state.entries[1].path.clone()]
    );
    assert_eq!(
        state.effective_selected_paths(),
        vec![state.entries[1].path.clone()]
    );
    state.update_browser(ExplorerCommand::Select(FileSelection::Toggle(
        state.entries[1].path.clone(),
    )));
    assert!(state.effective_selected_paths().is_empty());
    let next = fixture.documents.join("next");
    fs::create_dir(&next).unwrap();
    for name in ["first.txt", "second.txt"] {
        fs::write(next.join(name), name).unwrap();
    }
    ExplorerController::default().apply(
        &mut state,
        ExplorerCommand::Navigate(next),
        Some(&session()),
        &fixture.platform,
        &fixture.storage(),
    );
    assert!(state.selection_mode);
    assert!(state.effective_selected_paths().is_empty());
    assert!(state.effective_selected_paths().is_empty());
}

#[test]
fn refresh_keeps_search_and_selection_while_reloading_metadata() {
    let fixture = Fixture::new("refresh-context");
    for name in ["a.txt", "b.txt", "other.md"] {
        fs::write(fixture.documents.join(name), name).unwrap();
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let actor = session();
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    state.query = ".txt".into();
    state.apply_projection();
    state.select_path(state.entries[1].path.clone());
    let selected = state.selected_path();
    fs::write(fixture.documents.join("b.txt"), "updated document").unwrap();

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );

    assert_eq!(state.query, ".txt");
    assert_eq!(state.entries.len(), 2);
    assert_eq!(state.selected_path(), selected);
    assert_eq!(
        state.effective_selected_paths(),
        selected.into_iter().collect::<Vec<_>>()
    );
    assert_eq!(state.selected_entry().unwrap().size, 16);
}

#[test]
fn refresh_lists_directory_entries_and_filters_hidden_files() {
    let fixture = Fixture::new("refresh-hidden");
    fs::write(fixture.documents.join("visible.txt"), "visible").expect("visible fixture");
    fs::write(fixture.documents.join("secret.txt"), "hidden").expect("hidden fixture");
    fixture.platform.set_file_attributes(
        fixture.documents.join("secret.txt"),
        file_attributes(fixture.documents.join("secret.txt"), true, false),
    );
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, false, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert!(state.error.is_none(), "refresh failed: {:?}", state.error);
    assert!(
        state
            .entries
            .iter()
            .any(|entry| entry.name == "visible.txt")
    );
    assert!(!state.entries.iter().any(|entry| entry.name == "secret.txt"));

    controller.apply(
        &mut state,
        ExplorerCommand::ToggleHidden,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert!(state.entries.iter().any(|entry| entry.name == "secret.txt"));
}

#[test]
fn file_operations_create_rename_copy_cut_paste_and_trash() {
    let fixture = Fixture::new("file-ops");
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let actor = session();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::NewFolder("folder".to_string()),
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(fixture.documents.join("folder").is_dir());

    controller.apply(
        &mut state,
        ExplorerCommand::NewTextFile("note.txt".to_string()),
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(fixture.documents.join("note.txt").is_file());

    select_name(&mut state, "note.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::Rename("renamed.txt".to_string()),
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(fixture.documents.join("renamed.txt").is_file());

    select_name(&mut state, "renamed.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::Copy,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    let paste_target = fixture.documents.join("folder");
    state.current_path = paste_target.clone();
    controller.apply(
        &mut state,
        ExplorerCommand::Paste,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(paste_target.join("renamed.txt").is_file());

    state.current_path = fixture.documents.clone();
    controller.apply(
        &mut state,
        ExplorerCommand::NewTextFile("move.txt".to_string()),
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "move.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::Cut,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    state.current_path = paste_target.clone();
    controller.apply(
        &mut state,
        ExplorerCommand::Paste,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(paste_target.join("move.txt").is_file());
    assert!(!fixture.documents.join("move.txt").exists());

    state.current_path = fixture.documents.clone();
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "renamed.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::DeleteToTrash,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    assert!(state.pending_dialog.is_some());
    controller.apply(
        &mut state,
        ExplorerCommand::ConfirmDelete,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    // MockPlatform records the native system call without touching the host's real Recycle Bin.
    assert!(fixture.documents.join("renamed.txt").exists());
    assert!(fixture.platform.calls().iter().any(|call| {
        matches!(
            call,
            MockCall::MoveToTrash(paths)
                if paths == &vec![fixture.documents.join("renamed.txt")]
        )
    }));
    assert_eq!(
        storage.load_trash().expect("trash manifest").records.len(),
        0,
        "system Trash operations must never write the legacy private manifest"
    );
}

#[test]
fn guest_permissions_are_denied_without_mutating_files() {
    let fixture = Fixture::new("permission-denied");
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::NewTextFile("denied.txt".to_string()),
        None,
        &fixture.platform,
        &storage,
    );

    assert!(!fixture.documents.join("denied.txt").exists());
    assert!(
        state
            .error
            .as_ref()
            .map(i18n::LocalizedText::render_current)
            .unwrap_or_default()
            .contains("not_authenticated")
    );
}

#[test]
fn lnk_files_require_launcher_before_platform_open() {
    let fixture = Fixture::new("blocked-lnk");
    let shortcut = fixture.documents.join("tool.lnk");
    fs::write(&shortcut, "shortcut").expect("shortcut fixture");
    fixture
        .platform
        .set_file_attributes(shortcut.clone(), file_attributes(shortcut, true, true));
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "tool.lnk");
    controller.apply(
        &mut state,
        ExplorerCommand::OpenSelected,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert!(
        state
            .error
            .as_ref()
            .map(i18n::LocalizedText::render_current)
            .unwrap_or_default()
            .contains("must be opened through Launcher")
    );
    assert!(
        !fixture
            .platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(_)))
    );
}

#[test]
fn windows_executables_are_blocked_by_platform_open_policy() {
    let fixture = Fixture::new("blocked-exe");
    let program = fixture.documents.join("tool.exe");
    fs::write(&program, "program").expect("program fixture");
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "tool.exe");
    controller.apply(
        &mut state,
        ExplorerCommand::OpenSelected,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert!(
        state
            .error
            .as_ref()
            .map(i18n::LocalizedText::render_current)
            .unwrap_or_default()
            .contains("Windows")
    );
    assert!(
        !fixture
            .platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(_)))
    );
}

#[test]
fn editor_open_intent_reads_scripts_without_changing_native_or_blocked_routes() {
    use file_service::{ExplorerEffect, ExplorerOpenTarget};
    use platform::{ExecutableKind, FileOpenPolicy};

    let fixture = Fixture::new("script-open-intent");
    for name in [
        "script.sh",
        "script.bash",
        "script.zsh",
        "script.ksh",
        "script.py",
        "without-suffix",
        "native.sh",
        "blocked.sh",
    ] {
        let path = fixture.documents.join(name);
        fs::write(&path, "#!/bin/bash\necho ok\n").unwrap();
        let policy = match name {
            "native.sh" => {
                FileOpenPolicy::launcher_required(ExecutableKind::NativeBinary, "native")
            }
            "blocked.sh" => FileOpenPolicy::Blocked {
                reason: "blocked".into(),
            },
            _ => FileOpenPolicy::launcher_required(ExecutableKind::Script, "script"),
        };
        fixture.platform.set_file_open_policy(path, policy);
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default().with_editor_extensions(
        ["sh", "bash", "zsh", "ksh", "py"]
            .map(str::to_owned)
            .to_vec(),
    );
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let actor = session();
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    for (name, explicit, target) in [
        ("script.sh", false, Some(ExplorerOpenTarget::Editor)),
        ("script.bash", false, Some(ExplorerOpenTarget::Editor)),
        ("script.zsh", false, Some(ExplorerOpenTarget::Editor)),
        ("script.ksh", false, Some(ExplorerOpenTarget::Editor)),
        ("script.py", false, Some(ExplorerOpenTarget::Launcher)),
        ("script.py", true, Some(ExplorerOpenTarget::Editor)),
        ("without-suffix", false, Some(ExplorerOpenTarget::Launcher)),
        ("without-suffix", true, Some(ExplorerOpenTarget::Editor)),
        ("native.sh", true, Some(ExplorerOpenTarget::Launcher)),
        ("blocked.sh", true, None),
    ] {
        select_name(&mut state, name);
        let command = if explicit {
            ExplorerCommand::OpenSelectedInEditor
        } else {
            ExplorerCommand::OpenSelected
        };
        let effect = controller.apply(
            &mut state,
            command,
            Some(&actor),
            &fixture.platform,
            &storage,
        );
        if let Some(target) = target {
            assert!(
                matches!(effect, ExplorerEffect::OpenRequested(request) if request.target == target),
                "wrong route for {name}, explicit={explicit}"
            );
        } else {
            assert_eq!(effect, ExplorerEffect::None);
            assert!(state.error.is_some());
        }
    }
    assert!(
        !fixture
            .platform
            .calls()
            .iter()
            .any(|call| matches!(call, MockCall::OpenPath(_)))
    );
    select_name(&mut state, "script.sh");
    let system_controller = ExplorerController::default().with_editor_extensions(Vec::new());
    assert!(
        matches!(system_controller.apply(&mut state, ExplorerCommand::OpenSelected, Some(&actor), &fixture.platform, &storage), ExplorerEffect::OpenRequested(request) if request.target == ExplorerOpenTarget::Launcher)
    );
    let mut guest = actor;
    guest.role = UserRole::Guest;
    assert_eq!(
        controller.apply(
            &mut state,
            ExplorerCommand::OpenSelectedInEditor,
            Some(&guest),
            &fixture.platform,
            &storage
        ),
        ExplorerEffect::None
    );
    assert!(state.error.is_some());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_executable_bit_preserves_configured_read_only_previews() {
    use file_service::{ExplorerEffect, ExplorerOpenTarget};
    use platform::{ExecutableKind, FileOpenPolicy};
    use std::os::unix::fs::{PermissionsExt, symlink};

    let fixture = Fixture::new("macos-executable-bit-preview");
    let previews = ["report.DOCX", "sheet.Xlsx", "service.LoG.2"];
    for name in previews.into_iter().chain(["executable.txt"]) {
        let path = fixture.documents.join(name);
        fs::write(&path, "fixture").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let attributes = platform::default_file_attributes(&path).unwrap();
        let policy = platform::default_file_open_policy(PlatformKind::Macos, &path, &attributes);
        assert!(
            matches!(
                policy,
                FileOpenPolicy::LauncherRequired {
                    kind: ExecutableKind::NativeBinary,
                    ..
                }
            ),
            "{name}: {policy:?}"
        );
        fixture.platform.set_file_open_policy(path, policy);
    }
    let link = fixture.documents.join("blocked.docx");
    symlink(fixture.documents.join(previews[0]), &link).unwrap();
    let attributes = platform::default_file_attributes(&link).unwrap();
    let policy = platform::default_file_open_policy(PlatformKind::Macos, &link, &attributes);
    assert!(matches!(policy, FileOpenPolicy::Blocked { .. }));
    fixture.platform.set_file_open_policy(link, policy);

    let storage = fixture.storage();
    let actor = session();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let associated = ExplorerController::default()
        .with_editor_extensions(["docx", "xlsx", "log", "txt"].map(str::to_owned).to_vec());
    let unassociated = ExplorerController::default().with_editor_extensions(vec!["txt".into()]);
    associated.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    let mut open = |controller: &ExplorerController, name: &str| {
        select_name(&mut state, name);
        controller.apply(
            &mut state,
            ExplorerCommand::OpenSelected,
            Some(&actor),
            &fixture.platform,
            &storage,
        )
    };
    for (controller, target) in [
        (&associated, ExplorerOpenTarget::Editor),
        (&unassociated, ExplorerOpenTarget::Launcher),
    ] {
        for name in previews {
            let effect = open(controller, name);
            assert!(
                matches!(effect, ExplorerEffect::OpenRequested(request) if request.target == target),
                "{name}: {target:?}"
            );
        }
    }

    assert!(
        matches!(open(&associated, "executable.txt"), ExplorerEffect::OpenRequested(request) if request.target == ExplorerOpenTarget::Launcher)
    );
    assert_eq!(open(&associated, "blocked.docx"), ExplorerEffect::None);
    assert!(state.error.is_some());
}

#[test]
fn explicit_editor_picker_still_navigates_directories() {
    let fixture = Fixture::new("editor-directory-navigation");
    let child = fixture.documents.join("scripts");
    fs::create_dir(&child).unwrap();
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let actor = session();
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "scripts");
    assert_eq!(
        controller.apply(
            &mut state,
            ExplorerCommand::OpenSelectedInEditor,
            Some(&actor),
            &fixture.platform,
            &storage
        ),
        file_service::ExplorerEffect::None
    );
    assert_eq!(state.current_path, child);
    assert!(state.error.is_none());
}

#[test]
fn name_sort_is_natural_and_folders_remain_first() {
    let fixture = Fixture::new("natural-sort");
    fs::create_dir(fixture.documents.join("folder20")).expect("folder fixture");
    for name in ["file10.txt", "file2.txt", "file1.txt"] {
        fs::write(fixture.documents.join(name), name).expect("file fixture");
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert_eq!(
        state
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["folder20", "file1.txt", "file2.txt", "file10.txt"]
    );

    controller.apply(
        &mut state,
        ExplorerCommand::SetSort(ExplorerSortField::Name),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.sort_direction, ExplorerSortDirection::Descending);
    assert_eq!(state.entries[0].name, "folder20");
    assert_eq!(state.entries[1].name, "file10.txt");
}

#[test]
fn ctrl_and_shift_style_selection_drives_batch_clipboard() {
    let fixture = Fixture::new("multi-select");
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(fixture.documents.join(name), name).expect("file fixture");
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    let first = state.entries[0].path.clone();
    controller.apply(
        &mut state,
        ExplorerCommand::Select(FileSelection::Replace(first)),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    let range = state.entries[..3]
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    controller.apply(
        &mut state,
        ExplorerCommand::Select(FileSelection::Range {
            paths: range,
            additive: false,
        }),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    controller.apply(
        &mut state,
        ExplorerCommand::Copy,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert_eq!(state.selected_paths.len(), 3);
    assert_eq!(
        state
            .clipboard
            .as_ref()
            .map(|clipboard| clipboard.paths.len()),
        Some(3)
    );
}

#[test]
fn implicit_selection_toggle_and_repeated_range_keep_expected_paths() {
    let fixture = Fixture::new("selection-regression");
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(fixture.documents.join(name), name).expect("file fixture");
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    state.update_browser(ExplorerCommand::Select(FileSelection::Toggle(
        state.entries[1].path.clone(),
    )));
    assert_eq!(state.effective_selected_paths().len(), 2);
    state.update_browser(ExplorerCommand::Select(FileSelection::Toggle(
        state.entries[0].path.clone(),
    )));
    assert_eq!(
        state.effective_selected_paths(),
        vec![fixture.documents.join("b.txt")]
    );
    state.clear_selection();
    assert!(state.effective_selected_paths().is_empty());

    let mut range_state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut range_state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    for end in [1, 2] {
        let range = range_state.entries[..=end]
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        range_state.update_browser(ExplorerCommand::Select(FileSelection::Range {
            paths: range,
            additive: false,
        }));
    }
    assert_eq!(range_state.effective_selected_paths().len(), 3);
}

#[test]
fn opening_and_inverting_use_the_selected_native_paths() {
    let fixture = Fixture::new("focus-selection");
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        fs::write(fixture.documents.join(name), name).unwrap();
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.effective_selected_count(), 1);
    assert_eq!(state.single_selected_entry().unwrap().name, "a.txt");
    assert_eq!(state.effective_selected_count(), 1);
    assert_eq!(state.single_selected_entry().unwrap().name, "a.txt");
    let effect = controller.apply(
        &mut state,
        ExplorerCommand::OpenSelected,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert!(
        matches!(effect, file_service::ExplorerEffect::OpenRequested(request)
        if request.path == fixture.documents.join("a.txt"))
    );
    state.update_browser(ExplorerCommand::Select(FileSelection::Toggle(
        state.entries[2].path.clone(),
    )));
    let range = state.entries[2..=3]
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    state.update_browser(ExplorerCommand::Select(FileSelection::Range {
        paths: range,
        additive: true,
    }));
    assert_eq!(state.effective_selected_count(), 3);
    assert!(state.single_selected_entry().is_none());
    assert_eq!(
        state.effective_selected_paths(),
        ["a.txt", "c.txt", "d.txt"].map(|name| fixture.documents.join(name))
    );
    controller.apply(
        &mut state,
        ExplorerCommand::InvertSelection,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.single_selected_entry().unwrap().name, "b.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::Search("a".into()),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert!(state.effective_selected_paths().is_empty());
    assert_eq!(state.effective_selected_count(), 0);
    assert!(state.single_selected_entry().is_none());
    controller.apply(
        &mut state,
        ExplorerCommand::InvertSelection,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.single_selected_entry().unwrap().name, "a.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::ClearSelection,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert!(state.effective_selected_paths().is_empty());
    state.invert_selection();
    state.invert_selection();
    assert!(state.effective_selected_paths().is_empty());
}

#[test]
fn type_size_and_modified_sort_keep_unknown_values_last() {
    let fixture = Fixture::new("metadata-sort");
    fs::create_dir(fixture.documents.join("folder")).expect("folder fixture");
    for name in ["alpha.rs", "beta.txt", "unknown.bin"] {
        fs::write(fixture.documents.join(name), name).expect("file fixture");
    }
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    for entry in &mut state.all_entries {
        match entry.name.as_str() {
            "alpha.rs" => {
                entry.size = 10;
                entry.modified = Some(UNIX_EPOCH + Duration::from_secs(20));
            }
            "beta.txt" => {
                entry.size = 2;
                entry.modified = Some(UNIX_EPOCH + Duration::from_secs(10));
            }
            "unknown.bin" => {
                entry.kind = file_service::ExplorerEntryKind::Other;
                entry.type_label = "Other".to_string();
                entry.modified = None;
            }
            _ => {}
        }
    }
    state.apply_projection();

    controller.apply(
        &mut state,
        ExplorerCommand::SetSort(ExplorerSortField::Type),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(
        entry_names(&state),
        vec!["folder", "unknown.bin", "alpha.rs", "beta.txt"]
    );

    controller.apply(
        &mut state,
        ExplorerCommand::SetSort(ExplorerSortField::Size),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(
        entry_names(&state),
        vec!["folder", "beta.txt", "alpha.rs", "unknown.bin"]
    );

    controller.apply(
        &mut state,
        ExplorerCommand::SetSort(ExplorerSortField::Modified),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.sort_direction, ExplorerSortDirection::Descending);
    assert_eq!(
        entry_names(&state),
        vec!["folder", "alpha.rs", "beta.txt", "unknown.bin"]
    );
    controller.apply(
        &mut state,
        ExplorerCommand::SetSort(ExplorerSortField::Modified),
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(
        entry_names(&state),
        vec!["folder", "beta.txt", "alpha.rs", "unknown.bin"]
    );
}

#[test]
fn unreadable_directory_refresh_clears_stale_actionable_rows() {
    let fixture = Fixture::new("unreadable-refresh");
    fs::write(fixture.documents.join("old.txt"), "old").expect("file fixture");
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert_eq!(state.entries.len(), 1);
    fixture.platform.set_directory_error(
        fixture.documents.clone(),
        PlatformError::Io {
            operation: "read directory",
            path: Some(fixture.documents.clone()),
            message: "access denied".to_string(),
        },
    );

    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert!(
        state
            .error
            .as_ref()
            .map(i18n::LocalizedText::render_current)
            .is_some_and(|error| error.contains("access denied"))
    );
    assert!(state.entries.is_empty());
    assert!(state.effective_selected_paths().is_empty());
}

#[test]
fn same_directory_copy_uses_conflict_resolution_and_keep_both_name() {
    let fixture = Fixture::new("keep-both");
    fs::write(fixture.documents.join("note.txt"), "original").expect("file fixture");
    let storage = fixture.storage();
    let controller = ExplorerController::default();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "note.txt");
    controller.apply(
        &mut state,
        ExplorerCommand::Copy,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    controller.apply(
        &mut state,
        ExplorerCommand::Paste,
        Some(&session()),
        &fixture.platform,
        &storage,
    );
    assert!(state.pending_conflict.is_some());

    controller.apply(
        &mut state,
        ExplorerCommand::ResolveConflict {
            action: ExplorerConflictAction::KeepBoth,
            apply_to_all: false,
        },
        Some(&session()),
        &fixture.platform,
        &storage,
    );

    assert!(fixture.documents.join("note (2).txt").is_file());
    assert!(state.pending_conflict.is_none());
}

#[test]
fn explorer_clipboard_is_shared_across_existing_page_instances_and_cleared_after_cut() {
    for cut in [false, true] {
        let fixture = Fixture::new(if cut { "shared-cut" } else { "shared-copy" });
        let source = fixture.documents.join("note.txt");
        let destination = fixture.documents.join("destination");
        fs::write(&source, "shared contents").unwrap();
        fs::create_dir(&destination).unwrap();
        let storage = fixture.storage();
        let mut app = shell::host_state::SessionState::default();
        app.dispatch_at(
            shell::host_state::SessionCommand::SetAuthSession(Some(session())),
            std::time::Instant::now(),
        );
        let first = session_core::PageInstanceId::new();
        let second = session_core::PageInstanceId::new();
        app.register_page(first, shell::host_state::ServiceKind::Explorer);
        app.dispatch_at(
            shell::host_state::SessionCommand::SetExplorerState(Some(ExplorerState::new(
                &fixture.documents,
                true,
                shell::explorer_rules(),
            ))),
            std::time::Instant::now(),
        );
        app.register_page(second, shell::host_state::ServiceKind::Explorer);
        app.dispatch_at(
            shell::host_state::SessionCommand::SetExplorerState(Some(ExplorerState::new(
                &destination,
                true,
                shell::explorer_rules(),
            ))),
            std::time::Instant::now(),
        );
        app.select_page(Some(first), shell::host_state::ServiceKind::Explorer);
        app.dispatch_explorer_at(
            ExplorerCommand::Refresh,
            &fixture.platform,
            &storage,
            std::time::Instant::now(),
        );
        app.dispatch_explorer_at(
            ExplorerCommand::Select(FileSelection::Replace(source.clone())),
            &fixture.platform,
            &storage,
            std::time::Instant::now(),
        );
        app.dispatch_explorer_at(
            if cut {
                ExplorerCommand::Cut
            } else {
                ExplorerCommand::Copy
            },
            &fixture.platform,
            &storage,
            std::time::Instant::now(),
        );
        app.select_page(Some(second), shell::host_state::ServiceKind::Explorer);
        assert_eq!(
            app.explorer_state()
                .unwrap()
                .clipboard
                .as_ref()
                .unwrap()
                .paths,
            [source.clone()]
        );
        app.dispatch_explorer_at(
            ExplorerCommand::Paste,
            &fixture.platform,
            &storage,
            std::time::Instant::now(),
        );
        assert_eq!(
            fs::read_to_string(destination.join("note.txt")).unwrap(),
            "shared contents"
        );
        assert_eq!(source.exists(), !cut);
        app.select_page(Some(first), shell::host_state::ServiceKind::Explorer);
        assert_eq!(app.explorer_state().unwrap().clipboard.is_none(), cut);
        if cut {
            app.dispatch_explorer_at(
                ExplorerCommand::Undo,
                &fixture.platform,
                &storage,
                std::time::Instant::now(),
            );
            assert_eq!(fs::read_to_string(&source).unwrap(), "shared contents");
            assert!(!destination.join("note.txt").exists());
        }
        app.dispatch_at(
            shell::host_state::SessionCommand::SetAuthSession(None),
            std::time::Instant::now(),
        );
        app.select_page(Some(second), shell::host_state::ServiceKind::Explorer);
        assert!(app.explorer_state().unwrap().clipboard.is_none());
    }
}

#[test]
fn explorer_rename_and_directory_move_can_be_undone_without_overwriting() {
    let fixture = Fixture::new("undo-rename-move");
    let source = fixture.documents.join("folder");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("note.txt"), "preserved").unwrap();
    let destination = fixture.documents.join("destination");
    fs::create_dir(&destination).unwrap();
    let storage = fixture.storage();
    let actor = session();
    let controller = ExplorerController::default();
    let apply = |state: &mut ExplorerState, command| {
        controller.apply(state, command, Some(&actor), &fixture.platform, &storage)
    };
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    apply(&mut state, ExplorerCommand::Refresh);
    select_name(&mut state, "folder");
    apply(&mut state, ExplorerCommand::Rename("renamed".into()));
    assert!(state.error.is_none(), "{:?}", state.error);
    apply(&mut state, ExplorerCommand::Undo);
    assert!(state.error.is_none(), "{:?}", state.error);
    assert_eq!(
        fs::read_to_string(source.join("note.txt")).unwrap(),
        "preserved"
    );
    select_name(&mut state, "folder");
    apply(&mut state, ExplorerCommand::Cut);
    apply(&mut state, ExplorerCommand::Navigate(destination.clone()));
    apply(&mut state, ExplorerCommand::Paste);
    assert!(!source.exists());
    apply(&mut state, ExplorerCommand::Undo);
    assert!(state.error.is_none(), "{:?}", state.error);
    assert_eq!(
        fs::read_to_string(source.join("note.txt")).unwrap(),
        "preserved"
    );
    assert!(!destination.join("folder").exists());
    apply(
        &mut state,
        ExplorerCommand::Navigate(fixture.documents.clone()),
    );
    select_name(&mut state, "folder");
    apply(&mut state, ExplorerCommand::Rename("destination".into()));
    assert!(state.error.is_some());
    assert!(source.join("note.txt").exists());
    assert!(destination.is_dir());
}

#[test]
fn explorer_undo_refuses_replaced_or_occupied_paths_without_moving_other_items() {
    for conflict in ["replaced", "occupied"] {
        let fixture = Fixture::new(conflict);
        let first = fixture.documents.join("first.txt");
        let second = fixture.documents.join("second.txt");
        let destination = fixture.documents.join("destination");
        fs::write(&first, "first").unwrap();
        fs::write(&second, "second").unwrap();
        fs::create_dir(&destination).unwrap();
        let storage = fixture.storage();
        let actor = session();
        let controller = ExplorerController::default();
        let apply = |state: &mut ExplorerState, command| {
            controller.apply(state, command, Some(&actor), &fixture.platform, &storage)
        };
        let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
        apply(&mut state, ExplorerCommand::Refresh);
        state.selected_paths = [first.clone(), second.clone()].into_iter().collect();
        apply(&mut state, ExplorerCommand::Cut);
        apply(&mut state, ExplorerCommand::Navigate(destination.clone()));
        apply(&mut state, ExplorerCommand::Paste);
        let moved_first = destination.join("first.txt");
        match conflict {
            "replaced" => {
                fs::rename(&moved_first, destination.join("original.txt")).unwrap();
                fs::write(&moved_first, "first").unwrap();
            }
            "occupied" => fs::write(&first, "new occupant").unwrap(),
            _ => unreachable!(),
        }
        apply(&mut state, ExplorerCommand::Undo);
        assert!(state.error.is_some(), "{conflict} must refuse undo");
        assert!(moved_first.exists());
        assert_eq!(
            fs::read_to_string(destination.join("second.txt")).unwrap(),
            "second"
        );
        assert!(!second.exists());
        if conflict == "occupied" {
            assert_eq!(fs::read_to_string(&first).unwrap(), "new occupant");
        }
    }
}

#[test]
fn unsupported_move_clears_older_undo_history_and_reports_the_limit() {
    let fixture = Fixture::new("undo-cross-device-limit");
    let original = fixture.documents.join("original.txt");
    let renamed = fixture.documents.join("renamed.txt");
    let destination = fixture.documents.join("destination");
    fs::write(&original, "preserved contents").unwrap();
    fs::create_dir(&destination).unwrap();
    let storage = fixture.storage();
    let actor = session();
    let controller = ExplorerController::default();
    let apply = |state: &mut ExplorerState, command| {
        controller.apply(state, command, Some(&actor), &fixture.platform, &storage)
    };
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    apply(&mut state, ExplorerCommand::Refresh);
    select_name(&mut state, "original.txt");
    apply(&mut state, ExplorerCommand::Rename("renamed.txt".into()));
    assert!(state.can_undo);
    fixture.platform.set_cross_device_rename(
        renamed.clone(),
        destination.join("renamed.txt"),
        "test cross-device move",
    );
    select_name(&mut state, "renamed.txt");
    apply(&mut state, ExplorerCommand::Cut);
    apply(&mut state, ExplorerCommand::Navigate(destination.clone()));
    apply(&mut state, ExplorerCommand::Paste);
    assert!(state.error.is_none(), "{:?}", state.error);
    assert!(!state.can_undo);
    assert!(
        state
            .message
            .as_ref()
            .unwrap()
            .render_current()
            .contains("cannot be undone")
    );
    apply(&mut state, ExplorerCommand::Undo);
    assert!(state.error.is_some());
    assert_eq!(
        fs::read_to_string(destination.join("renamed.txt")).unwrap(),
        "preserved contents"
    );
    assert!(!renamed.exists());
    assert!(!original.exists());
}

#[test]
fn explorer_undo_restores_successive_moves_and_renames_in_reverse_order() {
    let fixture = Fixture::new("undo-history");
    let original = fixture.documents.join("original.txt");
    let renamed = fixture.documents.join("renamed.txt");
    let destination = fixture.documents.join("destination");
    fs::write(&original, "original contents").unwrap();
    fs::create_dir(&destination).unwrap();
    let storage = fixture.storage();
    let actor = session();
    let controller = ExplorerController::default();
    let apply = |state: &mut ExplorerState, command| {
        controller.apply(state, command, Some(&actor), &fixture.platform, &storage)
    };
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    apply(&mut state, ExplorerCommand::Refresh);
    select_name(&mut state, "original.txt");
    apply(&mut state, ExplorerCommand::Rename("renamed.txt".into()));
    select_name(&mut state, "renamed.txt");
    apply(&mut state, ExplorerCommand::Cut);
    apply(&mut state, ExplorerCommand::Navigate(destination.clone()));
    apply(&mut state, ExplorerCommand::Paste);
    apply(&mut state, ExplorerCommand::Rename("final.txt".into()));
    fs::write(
        destination.join("final.txt"),
        "edited after all three operations",
    )
    .unwrap();
    for expected in [destination.join("renamed.txt"), renamed, original] {
        apply(&mut state, ExplorerCommand::Undo);
        assert!(state.error.is_none(), "{:?}", state.error);
        assert_eq!(
            fs::read_to_string(expected).unwrap(),
            "edited after all three operations"
        );
    }
    assert!(fs::read_dir(destination).unwrap().next().is_none());
}

#[test]
fn explorer_undo_restores_location_and_preserves_later_content_edits() {
    let fixture = Fixture::new("undo-tree-change");
    let source = fixture.documents.join("folder");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("note.txt"), "before").unwrap();
    let storage = fixture.storage();
    let actor = session();
    let controller = ExplorerController::default();
    let apply = |state: &mut ExplorerState, command| {
        controller.apply(state, command, Some(&actor), &fixture.platform, &storage)
    };
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    apply(&mut state, ExplorerCommand::Refresh);
    apply(&mut state, ExplorerCommand::Rename("renamed".into()));
    let renamed = fixture.documents.join("renamed");
    fs::write(renamed.join("note.txt"), "edited nested document").unwrap();
    apply(&mut state, ExplorerCommand::Undo);
    assert!(state.error.is_none(), "{:?}", state.error);
    assert!(!renamed.exists());
    assert_eq!(
        fs::read_to_string(source.join("note.txt")).unwrap(),
        "edited nested document"
    );
}

fn select_name(state: &mut ExplorerState, name: &str) {
    let index = state
        .entries
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("missing entry {name}; entries: {:?}", state.entries));
    state.select_path(state.entries[index].path.clone());
}

fn entry_names(state: &ExplorerState) -> Vec<&str> {
    state
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect()
}

fn file_attributes(path: PathBuf, hidden: bool, shortcut: bool) -> FileAttributes {
    FileAttributes {
        path,
        is_file: true,
        is_dir: false,
        len: 0,
        readonly: false,
        modified: None,
        hidden,
        system: false,
        archive: false,
        symlink: false,
        junction: false,
        reparse_point: false,
        shortcut,
    }
}

fn session() -> AuthSession {
    AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: "session-1".to_string(),
        user_id: "user-1".to_string(),
        username: "AdminUser".to_string(),
        role: UserRole::Admin,
        started_at_epoch_ms: unix_millis(),
    }
}

struct Fixture {
    root: PathBuf,
    documents: PathBuf,
    platform: MockPlatform,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = unique_temp_root(name);
        let documents = root.join("Documents");
        fs::create_dir_all(&documents).expect("documents fixture");
        let app_paths =
            build_windows_app_paths(root.join("Roaming"), root.join("Local"), root.join("Temp"))
                .expect("app paths");
        let user_dirs = UserDirs::new(
            root.join("Desktop"),
            documents.clone(),
            root.join("Downloads"),
            root.join("Pictures"),
            root.join("Videos"),
            root.join("Music"),
            root.join("Roaming"),
        )
        .expect("user dirs");
        let platform = MockPlatform::new(user_dirs, app_paths).with_kind(PlatformKind::Windows);

        Self {
            root,
            documents,
            platform,
        }
    }

    fn storage(&self) -> StorageManager {
        StorageManager::open(self.platform.app_paths().expect("app paths"))
            .expect("storage")
            .manager
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = cleanup_temp_path(&self.root);
    }
}

fn unique_temp_root(name: &str) -> PathBuf {
    let millis = unix_millis();
    let path = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("tundra-app-{name}-{millis}-{}", std::process::id()));
    fs::create_dir_all(&path).expect("temp root");
    path
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[test]
fn music_respects_editor_overrides_and_queues_in_display_order() {
    use file_service::{ExplorerEffect, ExplorerOpenTarget};
    let fixture = Fixture::new("audio-route");
    let storage = fixture.storage();
    let actor = session();
    for file in ["B.mp3", "A.FLAC", "C.txt"] {
        fs::write(fixture.documents.join(file), []).unwrap();
    }
    fs::create_dir(fixture.documents.join("D.mp3")).unwrap();
    let mut state = ExplorerState::new(&fixture.documents, true, shell::explorer_rules());
    let controller = ExplorerController::default();
    let editor = ExplorerController::default().with_editor_extensions(vec!["mp3".into()]);
    controller.apply(
        &mut state,
        ExplorerCommand::Refresh,
        Some(&actor),
        &fixture.platform,
        &storage,
    );
    select_name(&mut state, "B.mp3");
    let open = |state: &mut ExplorerState, c: &ExplorerController| {
        c.apply(
            state,
            ExplorerCommand::OpenSelected,
            Some(&actor),
            &fixture.platform,
            &storage,
        )
    };
    assert!(matches!(open(&mut state, &controller),
        ExplorerEffect::OpenRequested(r) if r.target == ExplorerOpenTarget::Music));
    assert!(matches!(open(&mut state, &editor),
        ExplorerEffect::OpenRequested(r) if r.target == ExplorerOpenTarget::Editor));
    state.selected_paths = [
        fixture.documents.join("B.mp3"),
        fixture.documents.join("A.FLAC"),
    ]
    .into_iter()
    .collect();
    assert!(controller.can_open_music_queue(&state));
    assert!(!editor.can_open_music_queue(&state));
    assert_eq!(open(&mut state, &editor), ExplorerEffect::None);
    assert_eq!(
        open(&mut state, &controller),
        ExplorerEffect::PlayFiles(vec![
            fixture.documents.join("A.FLAC"),
            fixture.documents.join("B.mp3")
        ])
    );
    for name in ["C.txt", "D.mp3"] {
        let path = fixture.documents.join(name);
        state.selected_paths.insert(path.clone());
        assert!(!controller.can_open_music_queue(&state));
        assert_eq!(open(&mut state, &controller), ExplorerEffect::None);
        state.selected_paths.remove(&path);
    }
}
