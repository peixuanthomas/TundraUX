use app_settings::update::State;
use tundra_sdk::install::{UpdatePhase, UpdateProgress, UpdateProgressDetail};

#[test]
fn update_progress_retains_meters_and_bounds_live_output() {
    let mut state = State::default();
    state.apply_progress(UpdateProgress {
        phase: UpdatePhase::Compiling,
        message: "Compiling".into(),
        detail: UpdateProgressDetail::Compilation {
            completed: 10,
            total: Some(10),
            finished: false,
        },
    });
    assert_eq!(
        state
            .activity
            .as_ref()
            .unwrap()
            .compilation
            .as_ref()
            .unwrap()
            .percent,
        Some(99)
    );
    for n in 0..250 {
        state.apply_progress(UpdateProgress {
            phase: UpdatePhase::Compiling,
            message: format!("output {n}"),
            detail: UpdateProgressDetail::Output,
        });
    }
    app_settings::RESOURCES
        .with_language("en-US", || {
            assert_eq!(state.status.render_current(), "Compiling");
        })
        .unwrap();
    assert_eq!(state.activity.as_ref().unwrap().output.len(), 200);
    assert_eq!(
        state.activity.as_ref().unwrap().output.last().unwrap(),
        "output 249"
    );
    state.append_output("ERROR: compiler failed");
    assert_eq!(
        state
            .activity
            .as_ref()
            .unwrap()
            .compilation
            .as_ref()
            .unwrap()
            .percent,
        Some(99)
    );
    state.apply_progress(UpdateProgress {
        phase: UpdatePhase::Compiling,
        message: "Complete".into(),
        detail: UpdateProgressDetail::Compilation {
            completed: 1,
            total: Some(1),
            finished: true,
        },
    });
    assert_eq!(
        state
            .activity
            .as_ref()
            .unwrap()
            .compilation
            .as_ref()
            .unwrap()
            .percent,
        Some(100)
    );
}

#[test]
fn source_selection_skips_connectors_and_refresh_selects_the_remote_head() {
    use tundra_sdk::{
        help::Key,
        install::{UpdateCheckResult, UpdateGitCommit, UpdateGitRow, UpdateRelation},
    };
    let mut state = State::default();
    let rows = [Some("head"), None, Some("branch"), None, Some("older")].map(|sha| UpdateGitRow {
        graph: String::new(),
        commit: sha.map(|sha| UpdateGitCommit {
            sha: sha.into(),
            branches: String::new(),
            subject: String::new(),
        }),
    });
    state.checked(UpdateCheckResult {
        release: None,
        default_branch: "main".into(),
        head_sha: "head".into(),
        relation: UpdateRelation::Identical,
        commits: vec![],
        git_tree: Some(Ok(rows.into())),
    });
    assert_eq!(state.git_selected, Some(0));
    assert_eq!(state.selected_build(), Some("head"));
    assert_eq!(state.graph_target(Key::Down, 1), Some(2));
    assert_eq!(state.graph_target(Key::PageDown, 3), Some(4));
    state.git_selected = Some(2);
    assert_eq!(state.selected_build(), Some("branch"));
    assert_eq!(state.graph_target(Key::Up, 1), Some(0));
    assert_eq!(state.graph_target(Key::PageUp, 9), Some(0));
    assert!(!state.request_install(true, true, true, true).unwrap());
    assert!(state.request_install(false, true, false, true).is_err());
    assert!(state.request_install(false, true, true, true).unwrap());
    assert!(state.take_confirmed(false).is_err());
    assert_eq!(state.take_confirmed(true).unwrap(), None);
    assert!(state.request_install(false, true, true, true).unwrap());
    assert_eq!(
        state.take_confirmed(true).unwrap().unwrap().head_sha,
        "branch"
    );
    assert_eq!(state.take_confirmed(true).unwrap(), None);
    assert!(state.request_install(false, true, true, true).unwrap());
    state.cancel_confirmation();
    assert_eq!(state.take_confirmed(true).unwrap(), None);
    assert!(state.begin_check(true, false));
    assert!(state.busy());
    assert!(state.selected_build().is_none());
    assert!(!state.graph_focused());
}

#[test]
fn prepared_build_stays_busy_until_cancellation_finishes() {
    let mut state = State::default();
    state.downloading();
    state.apply_progress(UpdateProgress {
        phase: UpdatePhase::Downloading,
        message: String::new(),
        detail: UpdateProgressDetail::Download {
            received: u64::MAX,
            total: Some(u64::MAX),
            finished: false,
        },
    });
    assert_eq!(
        state
            .activity
            .as_ref()
            .unwrap()
            .download
            .as_ref()
            .unwrap()
            .percent,
        Some(99)
    );
    state.prepared();
    assert!(state.busy());
    state.cancelling();
    assert!(state.busy());
    state.cancelled();
    assert_eq!(state.phase, Some(UpdatePhase::Cancelled));
    assert!(!state.busy());
    state.failed("offline".into());
    assert_eq!(state.phase, Some(UpdatePhase::Failed));
    assert_eq!(state.error.unwrap().render_current(), "offline");
    assert_eq!(state.activity.unwrap().output, ["ERROR: offline"]);
}

#[test]
fn release_and_source_comparisons_report_the_right_result_in_both_languages() {
    use tundra_sdk::install::{ReleaseUpdate, UpdateCheckResult, UpdateRelation};
    let mut state = State::default();
    let mut result = UpdateCheckResult {
        release: None,
        default_branch: String::new(),
        head_sha: "head".into(),
        relation: UpdateRelation::Behind { remote_ahead: 7 },
        commits: vec![],
        git_tree: None,
    };
    state.checked(result.clone());
    let source = state.status.clone();
    result.release = Some(ReleaseUpdate {
        version: "1.2.3".into(),
        archive_name: String::new(),
        archive_url: String::new(),
        checksum_url: String::new(),
    });
    state.checked(result.clone());
    let release = state.status.clone();
    result.relation = UpdateRelation::Identical;
    state.checked(result);
    for language in ["en-US", "zh-CN"] {
        app_settings::RESOURCES
            .with_language(language, || {
                assert!(source.render_current().contains('7'));
                assert!(!release.render_current().contains('7'));
                assert_ne!(release.render_current(), state.status.render_current());
            })
            .unwrap();
    }
}
