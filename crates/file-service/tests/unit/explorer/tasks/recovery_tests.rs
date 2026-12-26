use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[test]
fn oversized_move_receipt_discards_the_entire_undo_batch() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let source = root.join("文件.txt");
    let target = root.join("moved.txt");
    fs::write(&source, "move").unwrap();
    let movement = crate::ExplorerUndoMove::prepare(&source, &target).unwrap();
    let paths = [source.as_path(), source.as_path(), target.as_path()];
    let mut summary = ExplorerTaskSummary::empty();
    let mut bytes = 512;
    summary.record_move(Some(movement.clone()), &mut bytes, paths);
    assert_eq!(
        summary.undo_moves.as_deref(),
        Some(std::slice::from_ref(&movement))
    );
    let request = crate::ExplorerSharedRequest::Batch(vec![
        crate::ExplorerSharedRequest::RecordMoves(summary.undo_moves.clone()),
        crate::ExplorerSharedRequest::ConsumeCutPaths(vec![source.clone()]),
        crate::ExplorerSharedRequest::SetBusy(false),
    ]);
    assert!(serde_json::to_vec(&request).unwrap().len() <= bytes);

    bytes = workspace_protocol::MAX_SERVICE_FRAME_BYTES - 1;
    summary.record_move(Some(movement), &mut bytes, paths);
    assert!(summary.undo_moves.is_none());
}

fn fixture(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "tundra-explorer-recovery-{label}-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn record(phase: &str, payload: serde_json::Value) -> OperationRecord {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "run_id": "test-run",
        "app_id": "explorer",
        "component": "explorer/filesystem",
        "operation_id": "test-operation",
        "kind": "explorer.filesystem.v1",
        "replay_safety": {
            "kind": "checkpointed",
            "operation": "explorer.filesystem.v1"
        },
        "recovery_handler_version": "1",
        "summary": "test",
        "checkpoint_sequence": 2,
        "checkpoint": {
            "phase": phase,
            "payload": payload
        },
        "status": "active",
        "started_at": "2026-07-12T00:00:00Z",
        "updated_at": "2026-07-12T00:00:01Z"
    }))
    .unwrap()
}

#[test]
fn explorer_io_metadata_retains_native_code_and_sanitizes_causes() {
    let error = io_error(
        "copy",
        Path::new("/source"),
        std::io::Error::from_raw_os_error(13),
    );
    let mut event = RuntimeLogEvent::new(
        LogContext::default(),
        LogLevel::Error,
        LogPhase::Failed,
        "copy failed",
    );
    fill_task_error(&mut event, &error);
    assert_eq!(event.os_error_code, Some(13));
    assert_eq!(event.error_code.as_deref(), Some("EXPLORER_IO"));
    assert!(!event.error_chain.is_empty());
    assert_eq!(error.raw_os_error(), Some(13));
}

#[test]
fn recovery_commits_a_synced_stage_after_destination_was_trashed() {
    let root = fixture("forward-commit");
    let target = root.join("target.txt");
    let staging = root.join(".tundra-stage-test-target.txt");
    fs::write(&staging, b"new").unwrap();
    let outcome = ExplorerRecoveryHandler.recover(&record(
        "destination_trashed",
        serde_json::json!({
            "target": target.display().to_string(),
            "staging": staging.display().to_string()
        }),
    ));

    assert!(outcome.is_recovered());
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert!(!staging.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn recovery_preserves_both_cross_volume_copies_for_manual_review() {
    let root = fixture("cross-volume");
    let source = root.join("source.txt");
    let target = root.join("target.txt");
    fs::write(&source, b"data").unwrap();
    fs::write(&target, b"data").unwrap();
    let outcome = ExplorerRecoveryHandler.recover(&record(
        "cross_volume_target_committed",
        serde_json::json!({
            "source": source.display().to_string(),
            "target": target.display().to_string()
        }),
    ));

    assert!(matches!(outcome, RecoveryOutcome::ManualActionRequired(_)));
    assert!(source.exists());
    assert!(target.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn recovery_removes_only_an_exact_uncommitted_stage_path() {
    let root = fixture("stage-cleanup");
    let staging = root.join(".tundra-stage-test-target.txt");
    fs::write(&staging, b"partial").unwrap();
    let outcome = ExplorerRecoveryHandler.recover(&record(
        "copy_staging_writing",
        serde_json::json!({ "staging": staging.display().to_string() }),
    ));
    assert!(outcome.is_recovered());
    assert!(!staging.exists());

    let ordinary = root.join("ordinary.txt");
    fs::write(&ordinary, b"keep").unwrap();
    let outcome = ExplorerRecoveryHandler.recover(&record(
        "copy_staging_writing",
        serde_json::json!({ "staging": ordinary.display().to_string() }),
    ));
    assert!(matches!(outcome, RecoveryOutcome::ManualActionRequired(_)));
    assert!(ordinary.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn recovery_preserves_a_partially_created_directory_for_manual_review() {
    let root = fixture("partial-directory");
    let target = root.join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("completed-child.txt"), b"keep").unwrap();

    let outcome = ExplorerRecoveryHandler.recover(&record(
        "directory_target_created",
        serde_json::json!({
            "target": target.display().to_string(),
            "replaced": false
        }),
    ));

    assert!(matches!(outcome, RecoveryOutcome::ManualActionRequired(_)));
    assert_eq!(
        fs::read(target.join("completed-child.txt")).unwrap(),
        b"keep"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn recovery_forward_commits_when_trash_move_finished_before_its_checkpoint() {
    let root = fixture("trash-checkpoint-gap");
    let target = root.join("target.txt");
    let staging = root.join(".tundra-stage-gap-target.txt");
    fs::write(&staging, b"new").unwrap();

    let outcome = ExplorerRecoveryHandler.recover(&record(
        "destination_trash_pending",
        serde_json::json!({
            "target": target.display().to_string(),
            "staging": staging.display().to_string(),
            "replace": true
        }),
    ));

    assert!(outcome.is_recovered());
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert!(!staging.exists());
    let _ = fs::remove_dir_all(root);
}
