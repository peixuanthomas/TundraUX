use super::*;

fn browser() -> Rules {
    rules(FileTypes {
        audio: |path| path.ends_with("song.mp3") || path.ends_with("last.mp3"),
        html: browser_runtime::is_html_path,
        pdf: |path| path.ends_with("paper.pdf"),
        log: |path| path.ends_with("app.log.1"),
        read_only: |path| path.ends_with("photo.png"),
        named_document: |path| path.ends_with("Gemfile"),
    })
}

fn row(name: &str) -> FileRow<'_> {
    FileRow {
        path: Path::new(name),
        name,
        kind: ExplorerEntryKind::File,
        size: 0,
        modified: None,
        type_label: "",
        hidden: false,
        system: false,
        policy: OpenPolicy::System,
    }
}

#[test]
fn picking_and_recursive_search_share_visibility_and_natural_order() {
    let rules = browser();
    let mut state = rules.start("root".into(), ExplorerConfig::default());
    let rows = [
        row("track10.mp3"),
        row("track2.mp3"),
        row("photo.png"),
        FileRow {
            kind: ExplorerEntryKind::Directory,
            ..row("folder")
        },
        FileRow {
            hidden: true,
            ..row("track1.mp3")
        },
        FileRow {
            system: true,
            ..row("track3.mp3")
        },
    ];
    let entries = Directory {
        len: rows.len(),
        get: &|i| rows[i],
    };
    let accepts = |path: &Path| path.extension().is_some_and(|ext| ext == "mp3");
    assert_eq!(
        rules.project(&mut state, entries, None, Some(&accepts)),
        [3, 1, 0]
    );
    assert_eq!(
        rules.project(&mut state, entries, Some(rows[4].path), Some(&accepts)),
        [3, 4, 1, 0]
    );
    rules.update(&mut state, entries, ExplorerCommand::Search("TRACK".into()));
    assert!(rules.recursive_query(&state).is_none());
    rules.update(&mut state, entries, ExplorerCommand::ToggleSubfolders);
    let search = rules.recursive_query(&state).unwrap();
    assert_eq!(
        rules.search_match(&search, "folder", false, false),
        SearchMatch::Traverse
    );
    assert_eq!(
        rules.search_match(&search, "track2.mp3", false, false),
        SearchMatch::Include
    );
    assert_eq!(
        rules.search_match(&search, "track1.mp3", true, false),
        SearchMatch::Skip
    );
    assert_eq!(rules.project(&mut state, entries, None, None), [1, 0]);
    rules.update(
        &mut state,
        entries,
        ExplorerCommand::SetSort(ExplorerSortField::Name),
    );
    assert_eq!(rules.project(&mut state, entries, None, None), [0, 1]);
    assert_eq!(rules.recursive_query(&state), Some(search));
}

#[test]
fn moving_focus_does_not_select_unchecked_files_and_filtering_drops_stale_paths() {
    let rules = browser();
    let mut state = rules.start("root".into(), ExplorerConfig::default());
    let rows = [row("song.mp3"), row("last.mp3"), row("other.txt")];
    let entries = Directory {
        len: rows.len(),
        get: &|i| rows[i],
    };
    rules.update(
        &mut state,
        entries,
        ExplorerCommand::ToggleSelectionMode { current: None },
    );
    assert_eq!(rules.selected(&state), Selected::Empty);
    rules.update(
        &mut state,
        entries,
        ExplorerCommand::Select(FileSelection::Toggle(rows[0].path.to_owned())),
    );
    rules.update(
        &mut state,
        entries,
        ExplorerCommand::Select(FileSelection::Range {
            paths: rows[..2].iter().map(|row| row.path.to_owned()).collect(),
            additive: false,
        }),
    );
    let defaults = Associations {
        extensions: &[],
        defaults: true,
        overrides: &Default::default(),
    };
    assert_eq!(
        rules.batch_target(&state, entries, defaults),
        Some(ExplorerOpenTarget::Music)
    );
    assert_eq!(
        rules.batch_target(
            &state,
            entries,
            Associations {
                extensions: &["mp3".into()],
                defaults: false,
                ..defaults
            }
        ),
        None
    );
    rules.update(&mut state, entries, ExplorerCommand::Search("other".into()));
    assert_eq!(rules.project(&mut state, entries, None, None), [2]);
    assert_eq!(rules.selected(&state), Selected::Empty);
    assert_eq!(
        rules.update(
            &mut state,
            entries,
            ExplorerCommand::TransferSelection {
                sources: vec![rows[0].path.to_owned()],
                destination: "target".into(),
                mode: ExplorerTransferMode::Move,
            }
        ),
        BrowserEffect::None
    );
}

#[test]
fn opening_respects_associations_archives_scripts_and_platform_blocks() {
    let rules = browser();
    let extensions = ["mp3".into(), "sh".into(), "log".into()];
    let file = OpenFile {
        row: row("song.mp3"),
        associations: Associations {
            extensions: &extensions,
            defaults: true,
            overrides: &Default::default(),
        },
        intent: OpenIntent::Default,
        archive: false,
        trash: false,
    };
    use ExplorerOpenTarget::*;
    use OpenDecision::Open;
    assert_eq!(rules.route(file), Open(Editor));
    assert_eq!(
        rules.route(OpenFile {
            archive: true,
            intent: OpenIntent::Editor,
            ..file
        }),
        Open(Archive)
    );
    for name in ["Gemfile", "app.log.1", "paper.pdf"] {
        assert_eq!(
            rules.route(OpenFile {
                row: row(name),
                ..file
            }),
            Open(Editor)
        );
    }
    let script = FileRow {
        policy: OpenPolicy::Script,
        ..row("run.sh")
    };
    assert_eq!(
        rules.route(OpenFile {
            row: script,
            ..file
        }),
        Open(Editor)
    );
    assert_eq!(
        rules.route(OpenFile {
            row: FileRow {
                policy: OpenPolicy::Launcher,
                ..script
            },
            ..file
        }),
        Open(Launcher)
    );
    assert_eq!(
        rules.route(OpenFile {
            row: FileRow {
                policy: OpenPolicy::Blocked,
                ..script
            },
            intent: OpenIntent::Editor,
            ..file
        }),
        OpenDecision::Blocked
    );
}

#[test]
fn settings_and_explorer_share_effective_suffix_handlers() {
    use tundra_sdk::associations::FileHandler::*;
    let mut config = storage::StorageConfig::default();
    let defaults = &config.editor.explorer_open_extensions;
    let suffixes = association_suffixes().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(suffixes.len(), association_suffixes().count());
    for (suffix, expected) in [
        ("txt", Editor),
        ("pdf", Editor),
        ("html", Html),
        ("htm", Html),
        ("mp3", Music),
        ("flac", Music),
        ("mp4", Video),
        ("zip", Archive),
        ("tar.gz", Archive),
    ] {
        assert!(suffixes.contains(suffix));
        assert_eq!(default_handler(suffix, defaults), expected, "{suffix}");
    }
    assert_eq!(default_handler("txt", &[]), SystemDefault);
    assert_eq!(default_handler("html", &["html".into()]), Editor);
    config.file_associations = [
        ("gz".into(), SystemDefault),
        ("tar.gz".into(), Command("list".into())),
        ("log".into(), SystemDefault),
        ("mp3".into(), Editor),
    ]
    .into();
    assert_eq!(
        effective_handler("backup.tar.gz", &config),
        Command("list".into())
    );
    assert_eq!(effective_handler("other.gz", &config), SystemDefault);
    assert_eq!(effective_handler("log.1", &config), SystemDefault);
    assert_eq!(effective_handler("mp3", &config), Editor);
}

#[test]
fn commands_respect_explicit_actions_and_platform_open_policies() {
    use ExplorerOpenTarget::*;
    use OpenDecision::*;
    use tundra_sdk::associations::FileHandler;
    let rules = browser();
    let command = FileHandler::Command("player".into());
    let file = OpenFile {
        row: row("song.mp3"),
        associations: Associations {
            extensions: &["mp3".into()],
            defaults: false,
            overrides: &[("mp3".into(), command.clone()), ("zip".into(), command)].into(),
        },
        intent: OpenIntent::Default,
        archive: false,
        trash: false,
    };
    assert_eq!(rules.route(file), Open(Command("player".into())));
    assert_eq!(
        rules.route(OpenFile {
            intent: OpenIntent::Editor,
            ..file
        }),
        Open(Editor)
    );
    assert_eq!(
        rules.route(OpenFile {
            intent: OpenIntent::Extract,
            ..file
        }),
        Blocked
    );
    assert_eq!(
        rules.route(OpenFile {
            trash: true,
            ..file
        }),
        RestoreFirst
    );
    for (kind, policy, expected) in [
        (ExplorerEntryKind::Directory, OpenPolicy::System, Navigate),
        (
            ExplorerEntryKind::Other,
            OpenPolicy::System,
            Open(SystemDefault),
        ),
        (ExplorerEntryKind::File, OpenPolicy::Blocked, Blocked),
        (ExplorerEntryKind::File, OpenPolicy::Script, Open(Launcher)),
        (
            ExplorerEntryKind::File,
            OpenPolicy::Launcher,
            Open(Launcher),
        ),
    ] {
        assert_eq!(
            rules.route(OpenFile {
                row: FileRow {
                    kind,
                    policy,
                    ..file.row
                },
                ..file
            }),
            expected
        );
    }
    let archive = OpenFile {
        row: row("file.zip"),
        archive: true,
        ..file
    };
    assert_eq!(rules.route(archive), Open(Command("player".into())));
    assert_eq!(
        rules.route(OpenFile {
            intent: OpenIntent::Extract,
            ..archive
        }),
        Open(Archive)
    );
}

#[test]
fn history_changes_after_a_successful_read_and_trash_rejects_transfers() {
    let rules = browser();
    let mut state = rules.start("root".into(), ExplorerConfig::default());
    let entries = Directory {
        len: 1,
        get: &|_| row("file"),
    };
    assert_eq!(
        rules.drop_destination(
            &state,
            DropSite::Item {
                path: Path::new("file"),
                kind: ExplorerEntryKind::File
            }
        ),
        None
    );
    assert_eq!(
        rules.drop_destination(&state, DropSite::Background),
        Some("root".into())
    );
    let effect = rules.update(&mut state, entries, ExplorerCommand::NavigateTrash);
    assert!(state.back_history.is_empty());
    let BrowserEffect::Navigate(location, direction) = effect else {
        panic!()
    };
    rules.arrived(&mut state, location, direction);
    assert_eq!(state.back_history, [ExplorerLocation::directory("root")]);
    assert_eq!(rules.drop_destination(&state, DropSite::Background), None);
    assert_eq!(
        rules.update(&mut state, entries, ExplorerCommand::Paste),
        BrowserEffect::FilesystemRequired
    );
    assert_eq!(rules.deletion(&state), BrowserEffect::FilesystemRequired);
    assert_eq!(
        rules.update(&mut state, entries, ExplorerCommand::OpenBack),
        BrowserEffect::Navigate(ExplorerLocation::directory("root"), Navigation::Back)
    );
    assert!(state.forward_history.is_empty());
}

#[test]
fn conflict_choices_only_apply_to_the_unresolved_targets() {
    use ExplorerConflictAction::*;
    let rules = browser();
    let mut state = rules.start("root".into(), ExplorerConfig::default());
    let targets: Vec<_> = ["one", "two", "three"]
        .into_iter()
        .map(|name| (Path::new("from").join(name), Path::new("to").join(name)))
        .collect();
    assert!(rules.begin_conflicts(&state, vec![]).is_none());
    let (first, mut queue) = rules.begin_conflicts(&state, targets.clone()).unwrap();
    assert_eq!(first.remaining, 3);
    assert_eq!(first.source, targets[0].0);
    assert_eq!(
        rules.resolve_conflict(&mut queue, Skip, false),
        ConflictStep::Prompt(ExplorerConflict {
            source: targets[1].0.clone(),
            target: targets[1].1.clone(),
            remaining: 2,
        })
    );
    assert_eq!(
        rules.resolve_conflict(&mut queue, Replace, true),
        ConflictStep::Ready
    );
    assert_eq!(queue.resolutions[&targets[0].1], Skip);
    assert_eq!(queue.resolutions[&targets[1].1], Replace);
    assert_eq!(queue.resolutions[&targets[2].1], Replace);

    let (_, mut queue) = rules.begin_conflicts(&state, targets.clone()).unwrap();
    assert_eq!(
        rules.resolve_conflict(&mut queue, Cancel, true),
        ConflictStep::Cancel
    );
    assert!(queue.resolutions.is_empty());
    state.confirm_name_conflicts = false;
    assert!(rules.begin_conflicts(&state, targets).is_none());
}
