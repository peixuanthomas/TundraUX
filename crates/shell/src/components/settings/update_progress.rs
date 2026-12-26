use super::update;
use tundra_sdk::install::{UpdatePhase, UpdateProgress, UpdateProgressDetail};

#[test]
fn update_progress_retains_meters_and_bounds_live_output() {
    let mut state = update::new_state(Default::default());
    update::apply_progress(
        &mut state,
        UpdateProgress {
            phase: UpdatePhase::Compiling,
            message: "Compiling".into(),
            detail: UpdateProgressDetail::Compilation {
                completed: 10,
                total: Some(10),
                finished: false,
            },
        },
    );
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
        update::apply_progress(
            &mut state,
            UpdateProgress {
                phase: UpdatePhase::Compiling,
                message: format!("output {n}"),
                detail: UpdateProgressDetail::Output,
            },
        );
    }
    super::RESOURCES
        .with_language("en-US", || {
            assert_eq!(state.status.render_current(), "Compiling");
        })
        .unwrap();
    assert_eq!(state.activity.as_ref().unwrap().output.len(), 200);
    assert_eq!(
        state.activity.as_ref().unwrap().output.last().unwrap(),
        "output 249"
    );
    update::apply_progress(
        &mut state,
        UpdateProgress {
            phase: UpdatePhase::Compiling,
            message: "ERROR: compiler failed".into(),
            detail: UpdateProgressDetail::Output,
        },
    );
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
    update::apply_progress(
        &mut state,
        UpdateProgress {
            phase: UpdatePhase::Compiling,
            message: "Complete".into(),
            detail: UpdateProgressDetail::Compilation {
                completed: 1,
                total: Some(1),
                finished: true,
            },
        },
    );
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
fn source_installation_uses_the_selected_sha_and_refreshes_the_remote_head() {
    use tundra_sdk::install::{UpdateCheckResult, UpdateGitCommit, UpdateGitRow, UpdateRelation};
    let mut state = update::new_state(Default::default());
    let rows = [Some("head"), None, Some("branch"), None, Some("older")].map(|sha| UpdateGitRow {
        graph: String::new(),
        commit: sha.map(|sha| UpdateGitCommit {
            sha: sha.into(),
            branches: String::new(),
            subject: String::new(),
        }),
    });
    update::checked(
        &mut state,
        UpdateCheckResult {
            release: None,
            default_branch: "main".into(),
            head_sha: "head".into(),
            relation: UpdateRelation::Identical,
            commits: vec![],
            git_tree: Some(Ok(rows.into())),
        },
    );
    assert_eq!(update::selected_build(&state), Some("head"));
    assert!(!update::select_build(&mut state, "missing".into()));
    assert!(update::select_build(&mut state, "branch".into()));
    assert_eq!(update::selected_build(&state), Some("branch"));
    assert!(!update::request_install(&mut state, true, true, true, true).unwrap());
    assert!(update::request_install(&mut state, false, true, false, true).is_err());
    assert!(update::request_install(&mut state, false, true, true, true).unwrap());
    assert!(!update::select_build(&mut state, "older".into()));
    assert!(update::take_confirmed(&mut state, false).is_err());
    assert_eq!(update::take_confirmed(&mut state, true).unwrap(), None);
    assert!(update::request_install(&mut state, false, true, true, true).unwrap());
    assert_eq!(
        update::take_confirmed(&mut state, true)
            .unwrap()
            .unwrap()
            .head_sha,
        "branch"
    );
    assert_eq!(update::take_confirmed(&mut state, true).unwrap(), None);
    assert!(update::request_install(&mut state, false, true, true, true).unwrap());
    update::cancel_confirmation(&mut state);
    assert_eq!(update::take_confirmed(&mut state, true).unwrap(), None);
    assert!(update::begin_check(&mut state, true, false));
    assert!(update::busy(&state));
    assert!(update::selected_build(&state).is_none());
    assert!(!update::select_build(&mut state, "branch".into()));
}

#[test]
fn prepared_build_stays_busy_until_cancellation_finishes() {
    let mut state = update::new_state(Default::default());
    update::downloading(&mut state);
    update::apply_progress(
        &mut state,
        UpdateProgress {
            phase: UpdatePhase::Downloading,
            message: String::new(),
            detail: UpdateProgressDetail::Download {
                received: u64::MAX,
                total: Some(u64::MAX),
                finished: false,
            },
        },
    );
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
    update::prepared(&mut state);
    assert!(update::busy(&state));
    update::cancelling(&mut state);
    assert!(update::busy(&state));
    update::cancelled(&mut state);
    assert_eq!(state.phase, Some(UpdatePhase::Cancelled));
    assert!(!update::busy(&state));
    update::failed(&mut state, "offline".into());
    assert_eq!(state.phase, Some(UpdatePhase::Failed));
    assert_eq!(state.error.unwrap().render_current(), "offline");
    assert_eq!(state.activity.unwrap().output, ["ERROR: offline"]);
}

#[test]
fn release_and_source_comparisons_report_the_right_result_in_both_languages() {
    use tundra_sdk::install::{ReleaseUpdate, UpdateCheckResult, UpdateRelation};
    let mut state = update::new_state(Default::default());
    let mut result = UpdateCheckResult {
        release: None,
        default_branch: String::new(),
        head_sha: "head".into(),
        relation: UpdateRelation::Behind { remote_ahead: 7 },
        commits: vec![],
        git_tree: None,
    };
    update::checked(&mut state, result.clone());
    let source = state.status.clone();
    result.release = Some(ReleaseUpdate {
        version: "1.2.3".into(),
        archive_name: String::new(),
        archive_url: String::new(),
        checksum_url: String::new(),
    });
    update::checked(&mut state, result.clone());
    let release = state.status.clone();
    result.relation = UpdateRelation::Identical;
    update::checked(&mut state, result);
    for language in ["en-US", "zh-CN"] {
        super::RESOURCES
            .with_language(language, || {
                assert!(source.render_current().contains('7'));
                assert!(!release.render_current().contains('7'));
                assert_ne!(release.render_current(), state.status.render_current());
            })
            .unwrap();
    }
}
