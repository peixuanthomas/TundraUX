use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app::explorer_tasks::{
    ExplorerCollisionPolicy, ExplorerCollisionResolution, ExplorerDeletePlan, ExplorerTaskEngine,
    ExplorerTaskError, ExplorerTaskEvent, ExplorerTaskPlan, ExplorerTaskSubmitError,
    ExplorerTransferOperation, ExplorerTransferPlan, ExplorerTrash,
};
use platform::{
    AppPaths, Platform, PlatformCapabilities, PlatformError, PlatformKind, ProcessExit,
    ProcessSpec, UserDirs, default_file_attributes, default_rename_path,
};
use watchdog::{AppWatchdog, WatchdogConfig, WatchdogRuntime};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static TEST_WATCHDOG: OnceLock<AppWatchdog> = OnceLock::new();

struct TempTree {
    root: PathBuf,
}

/// Test-only rollback adapter for transfer replacement tests. Production code has no exported
/// directory-backed Trash implementation and uses the operating-system adapter.
#[derive(Debug)]
struct TestTrash {
    root: PathBuf,
    sequence: AtomicU64,
}

impl TestTrash {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            sequence: AtomicU64::new(0),
        }
    }
}

impl ExplorerTrash for TestTrash {
    fn move_to_trash(
        &self,
        _platform: &dyn Platform,
        path: &Path,
    ) -> Result<PathBuf, ExplorerTaskError> {
        fs::create_dir_all(&self.root).map_err(|error| ExplorerTaskError::Io {
            operation: "create test trash",
            path: self.root.clone(),
            message: error.to_string(),
        })?;
        let name = path
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("item"));
        let target = self.root.join(format!(
            "{}-{}",
            self.sequence.fetch_add(1, Ordering::Relaxed),
            name.to_string_lossy()
        ));
        fs::rename(path, &target).map_err(|error| ExplorerTaskError::Io {
            operation: "move to test trash",
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        Ok(target)
    }
}

impl TempTree {
    fn new(label: &str) -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "tundra-explorer-task-{label}-{}-{millis}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temporary tree");
        Self { root }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[derive(Debug, Default)]
struct TestPlatform {
    cross_device_source_root: Option<PathBuf>,
    create_on_cross_device: Option<PathBuf>,
    #[cfg(target_os = "linux")]
    replace_with_fifo_on_cross_device: bool,
    unsafe_path: Option<PathBuf>,
    system_trash_root: Option<PathBuf>,
}

impl TestPlatform {
    fn cross_device(source_root: PathBuf) -> Self {
        Self {
            cross_device_source_root: Some(source_root),
            ..Self::default()
        }
    }

    fn unsafe_path(path: PathBuf) -> Self {
        Self {
            unsafe_path: Some(path),
            ..Self::default()
        }
    }

    fn with_system_trash(root: PathBuf) -> Self {
        Self {
            system_trash_root: Some(root),
            ..Self::default()
        }
    }

    fn unsupported(capability: &'static str) -> PlatformError {
        PlatformError::Unsupported { capability }
    }
}

impl Platform for TestPlatform {
    fn kind(&self) -> PlatformKind {
        PlatformKind::Unsupported
    }

    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities::unsupported()
    }

    fn user_dirs(&self) -> Result<UserDirs, PlatformError> {
        Err(Self::unsupported("user_dirs"))
    }

    fn app_paths(&self) -> Result<AppPaths, PlatformError> {
        Err(Self::unsupported("app_paths"))
    }

    fn open_path(&self, _path: &Path) -> Result<(), PlatformError> {
        Err(Self::unsupported("open_path"))
    }

    fn open_with(&self, _path: &Path, _application: &Path) -> Result<(), PlatformError> {
        Err(Self::unsupported("open_with"))
    }

    fn open_uri(&self, _uri: &str) -> Result<(), PlatformError> {
        Err(Self::unsupported("open_uri"))
    }

    fn spawn_detached(&self, _spec: &ProcessSpec) -> Result<(), PlatformError> {
        Err(Self::unsupported("spawn_detached"))
    }

    fn spawn_wait(&self, _spec: &ProcessSpec) -> Result<ProcessExit, PlatformError> {
        Err(Self::unsupported("spawn_wait"))
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), PlatformError> {
        let root = self
            .system_trash_root
            .as_ref()
            .ok_or_else(|| Self::unsupported("trash.move"))?;
        fs::create_dir_all(root).map_err(|error| PlatformError::Io {
            operation: "create simulated system Trash",
            path: Some(root.clone()),
            message: error.to_string(),
        })?;
        for (index, path) in paths.iter().enumerate() {
            let name = path
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("item"));
            let target = root.join(format!("{index}-{}", name.to_string_lossy()));
            fs::rename(path, &target).map_err(|error| PlatformError::Io {
                operation: "move to simulated system Trash",
                path: Some(path.clone()),
                message: error.to_string(),
            })?;
        }
        Ok(())
    }

    fn file_attributes(&self, path: &Path) -> Result<platform::FileAttributes, PlatformError> {
        let mut attributes = default_file_attributes(path)?;
        if self
            .unsafe_path
            .as_ref()
            .is_some_and(|unsafe_path| path == unsafe_path || path.starts_with(unsafe_path))
        {
            attributes.reparse_point = true;
        }
        Ok(attributes)
    }

    fn rename_path(&self, source: &Path, target: &Path) -> Result<(), PlatformError> {
        if self
            .cross_device_source_root
            .as_ref()
            .is_some_and(|root| source.starts_with(root))
        {
            if let Some(path) = &self.create_on_cross_device {
                // The worker has finished planning but has not begun its
                // cross-volume copy. This reproduces a concurrent addition
                // without depending on thread timing or file size.
                fs::write(path, b"created after planning").unwrap();
            }
            #[cfg(target_os = "linux")]
            if self.replace_with_fifo_on_cross_device {
                fs::remove_file(source).unwrap();
                make_fifo(source);
            }
            return Err(PlatformError::CrossDevice {
                source: source.to_path_buf(),
                target: target.to_path_buf(),
                message: "injected cross-device rename".to_string(),
            });
        }
        default_rename_path(source, target)
    }

    fn rename_path_no_replace(&self, source: &Path, target: &Path) -> Result<(), PlatformError> {
        if self
            .cross_device_source_root
            .as_ref()
            .is_some_and(|root| source.starts_with(root))
        {
            self.rename_path(source, target)
        } else {
            platform::rename_path_no_replace(source, target)
        }
    }
}

fn finished(
    engine: &ExplorerTaskEngine,
) -> (
    Vec<ExplorerTaskEvent>,
    app::explorer_tasks::ExplorerTaskSummary,
) {
    let mut events = Vec::new();
    loop {
        let event = engine
            .recv_timeout(Duration::from_secs(10))
            .expect("task should finish");
        if let ExplorerTaskEvent::Finished { summary, .. } = &event {
            let summary = summary.clone();
            events.push(event);
            return (events, summary);
        }
        events.push(event);
    }
}

fn engine(platform: Arc<dyn Platform>, trash: PathBuf) -> ExplorerTaskEngine {
    ExplorerTaskEngine::new_managed(platform, Arc::new(TestTrash::new(trash)), test_watchdog())
        .expect("managed Explorer test worker")
}

#[cfg(target_os = "linux")]
fn make_fifo(path: &Path) {
    use rustix::fs::{CWD, Mode, mkfifoat};

    mkfifoat(CWD, path, Mode::RUSR | Mode::WUSR).unwrap();
}

#[cfg(target_os = "linux")]
fn assert_worker_stops(run: impl FnOnce() + Send + 'static) {
    use std::sync::mpsc::{self, RecvTimeoutError};

    let (done, completion) = mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        run();
        drop(done);
    });
    // A regression can block both the copy and the engine's join on drop.
    assert_eq!(
        completion.recv_timeout(Duration::from_secs(15)),
        Err(RecvTimeoutError::Disconnected),
        "Explorer worker did not stop"
    );
    thread.join().unwrap();
}

fn test_watchdog() -> AppWatchdog {
    TEST_WATCHDOG
        .get_or_init(|| {
            let root = std::env::temp_dir().join(format!(
                "tundra-explorer-watchdog-tests-{}",
                std::process::id()
            ));
            let config = WatchdogConfig::new(
                root.join("reports"),
                root.join("fallback"),
                root.join("state"),
                "tundra-app-tests",
                env!("CARGO_PKG_VERSION"),
            );
            let (runtime, process) = WatchdogRuntime::start(config).expect("test watchdog");
            let _runtime = Box::leak(Box::new(runtime));
            process
                .register_app(app::explorer_tasks::explorer_watchdog_descriptor())
                .expect("Explorer test watchdog registration")
        })
        .clone()
}

#[test]
fn copy_keep_both_is_staged_and_reports_monotonic_progress() {
    let tree = TempTree::new("keep-both");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("notes.txt");
    fs::write(&source, b"new contents").unwrap();
    fs::write(destination.join("notes.txt"), b"old contents").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let plan = ExplorerTransferPlan::new(
        ExplorerTransferOperation::Copy,
        vec![source.clone()],
        &destination,
    );
    engine
        .submit(ExplorerTaskPlan::Transfer(plan))
        .expect("submit copy");
    let (events, summary) = finished(&engine);

    assert_eq!(summary.failed_items, 0, "{summary:#?}");
    assert!(summary.fatal_error.is_none(), "{summary:#?}");
    assert_eq!(
        fs::read(destination.join("notes.txt")).unwrap(),
        b"old contents"
    );
    assert_eq!(
        fs::read(destination.join("notes (2).txt")).unwrap(),
        b"new contents"
    );
    assert!(source.exists());
    assert_eq!(
        summary.succeeded_sources,
        vec![fs::canonicalize(&source).unwrap()]
    );
    assert_eq!(summary.processed_bytes, summary.total_bytes);

    let progress: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ExplorerTaskEvent::Progress { progress, .. } => Some(progress),
            _ => None,
        })
        .collect();
    assert!(!progress.is_empty());
    assert!(progress.windows(2).all(|pair| {
        pair[0].processed_items <= pair[1].processed_items
            && pair[0].processed_bytes <= pair[1].processed_bytes
    }));
    assert!(fs::read_dir(&destination).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".tundra-stage-")
    }));
}

#[test]
fn collision_cancel_is_resolved_before_any_mutation() {
    let tree = TempTree::new("cancel-conflict");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("same.txt");
    let target = destination.join("same.txt");
    fs::write(&source, b"source").unwrap();
    fs::write(&target, b"target").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let mut plan = ExplorerTransferPlan::new(
        ExplorerTransferOperation::Copy,
        vec![source.clone()],
        &destination,
    );
    plan.collisions.default = ExplorerCollisionResolution::Cancel;
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert_eq!(fs::read(&source).unwrap(), b"source");
    assert_eq!(fs::read(&target).unwrap(), b"target");
    assert!(matches!(
        summary.fatal_error,
        Some(ExplorerTaskError::CollisionCancelled { .. })
    ));
    assert!(!tree.path("trash").exists());
}

#[test]
fn collision_skip_preserves_both_paths_and_reports_skip() {
    let tree = TempTree::new("skip-conflict");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("same.txt");
    let target = destination.join("same.txt");
    fs::write(&source, b"source").unwrap();
    fs::write(&target, b"target").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let mut plan = ExplorerTransferPlan::new(
        ExplorerTransferOperation::Copy,
        vec![source.clone()],
        &destination,
    );
    plan.collisions.default = ExplorerCollisionResolution::Skip;
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert_eq!(summary.skipped_items, 1);
    assert_eq!(fs::read(source).unwrap(), b"source");
    assert_eq!(fs::read(target).unwrap(), b"target");
}

#[test]
fn directory_collisions_merge_and_resolve_children() {
    let tree = TempTree::new("merge");
    let source_parent = tree.path("source");
    let source = source_parent.join("project");
    let destination = tree.path("destination");
    let target = destination.join("project");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::write(source.join("readme.md"), b"source readme").unwrap();
    fs::write(source.join("new.txt"), b"new").unwrap();
    fs::write(target.join("readme.md"), b"target readme").unwrap();
    fs::write(target.join("kept.txt"), b"kept").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let plan =
        ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![source], &destination);
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(summary.fatal_error.is_none());
    assert_eq!(
        fs::read(target.join("readme.md")).unwrap(),
        b"target readme"
    );
    assert_eq!(
        fs::read(target.join("readme (2).md")).unwrap(),
        b"source readme"
    );
    assert_eq!(fs::read(target.join("new.txt")).unwrap(), b"new");
    assert_eq!(fs::read(target.join("kept.txt")).unwrap(), b"kept");
}

#[test]
fn replace_moves_old_target_to_injected_trash() {
    let tree = TempTree::new("replace");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    let trash = tree.path("trash");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("data.bin");
    let target = destination.join("data.bin");
    fs::write(&source, b"replacement").unwrap();
    fs::write(&target, b"original").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), trash.clone());
    let mut plan =
        ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![source], &destination);
    plan.collisions = ExplorerCollisionPolicy::replace();
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(summary.failures.is_empty());
    assert_eq!(fs::read(&target).unwrap(), b"replacement");
    let trashed: Vec<_> = fs::read_dir(trash)
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(trashed.len(), 1);
    assert_eq!(fs::read(trashed[0].path()).unwrap(), b"original");
}

#[test]
fn same_volume_move_returns_history_that_the_file_service_can_undo() {
    let tree = TempTree::new("move-undo");
    let source_root = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_root).unwrap();
    fs::create_dir(&destination).unwrap();
    let source = source_root.join("note.txt");
    fs::write(&source, "preserved").unwrap();
    let platform = Arc::new(TestPlatform::default());
    let engine = engine(platform.clone(), tree.path("trash"));
    engine
        .submit(ExplorerTaskPlan::Transfer(ExplorerTransferPlan::new(
            ExplorerTransferOperation::Move,
            vec![source.clone()],
            &destination,
        )))
        .unwrap();
    let (_, summary) = finished(&engine);
    assert_eq!(summary.undo_moves.as_ref().map(Vec::len), Some(1));
    let files = app::explorer::ExplorerFileService::default();
    files.record_moves(summary.undo_moves).unwrap();
    let controller = app::explorer::ExplorerController::new(files);
    let mut state = app::explorer::ExplorerState::new(&destination, true);
    let storage = storage::StorageManager::open(
        platform::build_windows_app_paths(
            tree.path("Roaming"),
            tree.path("Local"),
            tree.path("Temp"),
        )
        .unwrap(),
    )
    .unwrap()
    .manager;
    let actor = identity::AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: "undo-test".into(),
        user_id: "admin".into(),
        username: "admin".into(),
        role: identity::UserRole::Admin,
        started_at_epoch_ms: 0,
    };
    controller.apply(
        &mut state,
        app::explorer::ExplorerCommand::Undo,
        Some(&actor),
        platform.as_ref(),
        &storage,
    );
    assert!(state.error.is_none(), "{:?}", state.error);
    assert_eq!(fs::read_to_string(source).unwrap(), "preserved");
    assert!(!destination.join("note.txt").exists());
}

#[test]
fn merged_or_replaced_moves_do_not_offer_incomplete_undo() {
    for directory in [false, true] {
        let tree = TempTree::new("move-undo-unavailable");
        let source_root = tree.path("source");
        let destination = tree.path("destination");
        fs::create_dir_all(&source_root).unwrap();
        fs::create_dir(&destination).unwrap();
        let source = source_root.join("item");
        let target = destination.join("item");
        if directory {
            fs::create_dir(&source).unwrap();
            fs::create_dir(&target).unwrap();
            fs::write(source.join("new.txt"), "new").unwrap();
            fs::write(target.join("existing.txt"), "existing").unwrap();
        } else {
            fs::write(&source, "new").unwrap();
            fs::write(&target, "existing").unwrap();
        }
        let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
        let mut plan =
            ExplorerTransferPlan::new(ExplorerTransferOperation::Move, vec![source], &destination);
        plan.collisions = ExplorerCollisionPolicy::replace();
        engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
        let (_, summary) = finished(&engine);
        assert!(summary.failures.is_empty(), "{:?}", summary.failures);
        assert!(summary.undo_moves.is_none());
    }
}

#[test]
fn move_uses_cross_device_copy_commit_delete_fallback() {
    let tree = TempTree::new("cross-device");
    let source_root = tree.path("source");
    let source = source_root.join("folder");
    let destination = tree.path("destination");
    fs::create_dir_all(source.join("nested")).unwrap();
    fs::create_dir_all(&destination).unwrap();
    fs::write(source.join("nested/item.txt"), b"cross volume").unwrap();

    let platform = Arc::new(TestPlatform::cross_device(
        fs::canonicalize(&source_root).unwrap(),
    ));
    let engine = engine(platform, tree.path("trash"));
    let plan = ExplorerTransferPlan::new(
        ExplorerTransferOperation::Move,
        vec![source.clone()],
        &destination,
    );
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(summary.failures.is_empty(), "{:?}", summary.failures);
    assert!(summary.undo_moves.is_none());
    assert!(!source.exists());
    assert_eq!(
        fs::read(destination.join("folder/nested/item.txt")).unwrap(),
        b"cross volume"
    );
    assert_eq!(summary.processed_bytes, summary.total_bytes);
}

#[test]
fn cross_device_move_preserves_source_files_added_after_planning() {
    for added_relative in ["new.txt", "nested/new.txt"] {
        let tree = TempTree::new("cross-device-new-child");
        let source_root = tree.path("source");
        let source = source_root.join("folder");
        let destination = tree.path("destination");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::create_dir_all(&destination).unwrap();
        fs::write(source.join("nested/item.txt"), b"copied bytes").unwrap();
        let added = source.join(added_relative);

        let platform = Arc::new(TestPlatform {
            cross_device_source_root: Some(fs::canonicalize(&source_root).unwrap()),
            create_on_cross_device: Some(added.clone()),
            ..TestPlatform::default()
        });
        let engine = engine(platform, tree.path("trash"));
        let plan = ExplorerTransferPlan::new(
            ExplorerTransferOperation::Move,
            vec![source.clone()],
            &destination,
        );
        engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
        let (_, summary) = finished(&engine);

        assert_eq!(fs::read(&added).unwrap(), b"created after planning");
        assert_eq!(
            fs::read(destination.join("folder/nested/item.txt")).unwrap(),
            b"copied bytes"
        );
        assert!(!destination.join("folder").join(added_relative).exists());
        assert!(summary.succeeded_sources.is_empty());
        assert_eq!(
            summary.failed_sources,
            vec![fs::canonicalize(&source).unwrap()]
        );
        assert!(!summary.failures.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn staged_copy_preserves_final_source_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let tree = TempTree::new("copy-permissions");
    let source = tree.path("private.txt");
    let destination = tree.path("destination");
    fs::write(&source, b"private bytes").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o640)).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let plan =
        ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![source], &destination);
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(summary.failures.is_empty(), "{:?}", summary.failures);
    let target = destination.join("private.txt");
    assert_eq!(fs::read(&target).unwrap(), b"private bytes");
    assert_eq!(
        fs::metadata(target).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn descendant_destination_is_rejected_without_creating_children() {
    let tree = TempTree::new("descendant");
    let source = tree.path("source");
    let destination = source.join("nested");
    fs::create_dir_all(&destination).unwrap();
    fs::write(source.join("item.txt"), b"data").unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let plan =
        ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![source], &destination);
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(matches!(
        summary.fatal_error,
        Some(ExplorerTaskError::InvalidPlan { .. })
    ));
    assert!(!destination.join("source").exists());
}

#[test]
fn copy_preflight_blocks_reparse_points_without_following_them() {
    let tree = TempTree::new("unsafe-link");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("unsafe-link");
    fs::write(&source, b"must not be copied").unwrap();
    let unsafe_path = fs::canonicalize(&source).unwrap();

    let engine = engine(
        Arc::new(TestPlatform::unsafe_path(unsafe_path)),
        tree.path("trash"),
    );
    let plan =
        ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![source], &destination);
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);

    assert!(matches!(
        summary.fatal_error,
        Some(ExplorerTaskError::UnsafeLink { .. })
    ));
    assert!(!destination.join("unsafe-link").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn copy_preflight_rejects_nested_fifos_and_sockets() {
    use std::os::unix::net::UnixListener;

    assert_worker_stops(|| {
        let tree = TempTree::new("special-copy");
        let source = tree.path("folder");
        let destination = tree.path("destination");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::create_dir(&destination).unwrap();
        let regular = source.join("file.txt");
        fs::write(&regular, b"regular contents").unwrap();
        let special = source.join("nested/special");
        let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));

        for fifo in [true, false] {
            let _socket = if fifo {
                make_fifo(&special);
                None
            } else {
                Some(UnixListener::bind(&special).unwrap())
            };
            let plan = ExplorerTransferPlan::new(
                ExplorerTransferOperation::Copy,
                vec![source.clone()],
                &destination,
            );
            engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
            let (_, summary) = finished(&engine);

            assert_eq!(
                summary.fatal_error,
                Some(ExplorerTaskError::UnsupportedCopySource {
                    path: special.clone(),
                })
            );
            assert!(fs::read_dir(&destination).unwrap().next().is_none());
            fs::remove_file(&special).unwrap();
        }

        let plan =
            ExplorerTransferPlan::new(ExplorerTransferOperation::Copy, vec![regular], &destination);
        engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
        let (_, summary) = finished(&engine);
        assert_eq!(summary.succeeded_items, 1);
        assert_eq!(
            fs::read(destination.join("file.txt")).unwrap(),
            b"regular contents"
        );
    });
}

#[cfg(target_os = "linux")]
#[test]
fn copy_fallback_does_not_block_when_a_planned_file_becomes_a_fifo() {
    use std::os::unix::fs::FileTypeExt;

    assert_worker_stops(|| {
        let tree = TempTree::new("copy-fifo-race");
        let source = tree.path("file.txt");
        let destination = tree.path("destination");
        fs::create_dir(&destination).unwrap();
        fs::write(&source, b"original contents").unwrap();
        let platform = Arc::new(TestPlatform {
            cross_device_source_root: Some(fs::canonicalize(&source).unwrap()),
            replace_with_fifo_on_cross_device: true,
            ..TestPlatform::default()
        });
        let engine = engine(platform, tree.path("trash"));
        let plan = ExplorerTransferPlan::new(
            ExplorerTransferOperation::Move,
            vec![source.clone()],
            &destination,
        );
        engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
        let (_, summary) = finished(&engine);

        assert!(matches!(
            &summary.failures[..],
            [failure] if failure.error == (ExplorerTaskError::UnsupportedCopySource { path: source.clone() })
        ));
        assert!(fs::symlink_metadata(&source).unwrap().file_type().is_fifo());
        assert!(fs::read_dir(&destination).unwrap().next().is_none());
    });
}

#[test]
fn a_second_mutation_is_rejected_and_cancelled_plan_leaves_no_stage() {
    let tree = TempTree::new("busy-cancel");
    let source_dir = tree.path("source");
    let destination = tree.path("destination");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let source = source_dir.join("large.bin");
    fs::write(&source, vec![0x5a; 8 * 1024 * 1024]).unwrap();

    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let mut plan = ExplorerTransferPlan::new(
        ExplorerTransferOperation::Copy,
        vec![source.clone()],
        &destination,
    );
    plan.chunk_size = 4096;
    let handle = engine
        .submit(ExplorerTaskPlan::Transfer(plan.clone()))
        .unwrap();
    assert!(matches!(
        engine.submit(ExplorerTaskPlan::Transfer(plan.clone())),
        Err(ExplorerTaskSubmitError::Busy { active }) if active == handle.id
    ));
    handle.cancellation.cancel();
    let (_, summary) = finished(&engine);

    assert!(summary.cancelled);
    assert!(!destination.join("large.bin").exists());
    assert!(fs::read_dir(&destination).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".tundra-stage-")
    }));

    plan.chunk_size = 256 * 1024;
    engine.submit(ExplorerTaskPlan::Transfer(plan)).unwrap();
    let (_, summary) = finished(&engine);
    assert_eq!(summary.succeeded_items, 1);
    assert_eq!(
        fs::read(destination.join("large.bin")).unwrap(),
        fs::read(source).unwrap()
    );
}

#[test]
fn delete_plan_moves_each_path_to_trash() {
    let tree = TempTree::new("delete");
    let source = tree.path("delete-me.txt");
    let private_trash = tree.path("private-trash-must-not-be-used");
    let system_trash = tree.path("simulated-system-trash");
    fs::write(&source, b"recoverable").unwrap();

    let engine = engine(
        Arc::new(TestPlatform::with_system_trash(system_trash.clone())),
        private_trash.clone(),
    );
    engine
        .submit(ExplorerTaskPlan::DeleteToTrash(ExplorerDeletePlan::new(
            vec![source.clone()],
        )))
        .unwrap();
    let (_, summary) = finished(&engine);

    assert!(summary.failures.is_empty());
    assert!(!source.exists());
    assert!(
        !private_trash.exists(),
        "DeleteToTrash must bypass the legacy rollback adapter"
    );
    let trashed: Vec<_> = fs::read_dir(system_trash)
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(trashed.len(), 1);
    assert_eq!(fs::read(trashed[0].path()).unwrap(), b"recoverable");
}

#[cfg(target_os = "linux")]
#[test]
fn linux_trash_undo_preserves_conflicts_and_restores_only_this_batch() {
    use app::explorer::{ExplorerFileService, ExplorerSharedRequest};

    // Give native Trash a private data directory without mutating other test threads.
    if std::env::var_os("TUNDRA_TEST_TRASH").is_none() {
        let tree = TempTree::new("trash-undo");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "linux_trash_undo_preserves_conflicts_and_restores_only_this_batch",
            ])
            .env("TUNDRA_TEST_TRASH", &tree.root)
            .env("XDG_DATA_HOME", &tree.root)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let data = PathBuf::from(std::env::var_os("TUNDRA_TEST_TRASH").unwrap());
    assert!(data.is_absolute());
    assert_eq!(std::env::var_os("XDG_DATA_HOME").unwrap(), data.as_os_str());
    let tree = TempTree::new("trash-batch");
    let platform = Arc::new(platform::linux::LinuxPlatform);
    let first = tree.path("photo.png");
    let second = tree.path("folder");
    fs::write(&first, "older").unwrap();
    platform
        .move_to_trash(std::slice::from_ref(&first))
        .unwrap();
    fs::write(&first, "newer").unwrap();
    fs::create_dir(&second).unwrap();
    fs::write(second.join("note"), "nested").unwrap();
    let engine = engine(platform.clone(), tree.path("unused"));
    engine
        .submit(ExplorerTaskPlan::DeleteToTrash(ExplorerDeletePlan::new(
            vec![first.clone(), second.clone()],
        )))
        .unwrap();
    let (_, summary) = finished(&engine);
    assert_eq!(summary.succeeded_items, 2, "{:?}", summary.failures);
    assert_eq!(summary.undo_moves.as_ref().map(Vec::len), Some(2));
    let files = ExplorerFileService::default();
    let actor = identity::AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: "trash-undo".into(),
        user_id: "admin".into(),
        username: "admin".into(),
        role: identity::UserRole::Admin,
        started_at_epoch_ms: 0,
    };
    let request = ExplorerSharedRequest::RecordMoves(summary.undo_moves);
    let encoded = serde_json::to_vec(&request).unwrap();
    let apply = |request| files.apply_shared_request(request, Some(&actor), platform.as_ref());
    assert!(
        apply(serde_json::from_slice(&encoded).unwrap())
            .unwrap()
            .can_undo
    );
    fs::write(&first, "occupied").unwrap();
    assert!(apply(ExplorerSharedRequest::Undo).is_err());
    assert_eq!(fs::read_to_string(&first).unwrap(), "occupied");
    assert!(!second.exists());
    fs::remove_file(&first).unwrap();
    let result = apply(ExplorerSharedRequest::Undo).unwrap();
    assert_eq!(result.undone, 2);
    assert!(!result.can_undo);
    assert_eq!(fs::read_to_string(&first).unwrap(), "newer");
    assert_eq!(fs::read_to_string(second.join("note")).unwrap(), "nested");
    assert_eq!(
        fs::read_to_string(data.join("Trash/files/photo.png")).unwrap(),
        "older"
    );
    assert_eq!(fs::read_dir(data.join("Trash/info")).unwrap().count(), 1);

    engine
        .submit(ExplorerTaskPlan::DeleteToTrash(ExplorerDeletePlan::new(
            vec![first.clone(), second.clone()],
        )))
        .unwrap();
    let (_, summary) = finished(&engine);
    apply(ExplorerSharedRequest::RecordMoves(summary.undo_moves)).unwrap();
    let folder = platform
        .list_trash()
        .unwrap()
        .into_iter()
        .find(|item| item.original_path.as_ref() == Some(&second))
        .unwrap();
    platform
        .restore_trash_item(&folder.id, platform::TrashRestoreTarget::OriginalLocation)
        .unwrap();
    assert!(
        apply(ExplorerSharedRequest::ForgetTrash(Some(folder.id)))
            .unwrap()
            .can_undo
    );
    let item = data.join("Trash/files/photo.png.1");
    fs::rename(&item, data.join("moved")).unwrap();
    fs::write(&item, "replacement").unwrap();
    assert!(apply(ExplorerSharedRequest::Undo).is_err());
    assert!(!first.exists());
    assert_eq!(fs::read_to_string(item).unwrap(), "replacement");
    assert!(
        !apply(ExplorerSharedRequest::ForgetTrash(None))
            .unwrap()
            .can_undo
    );
}

#[test]
fn archive_task_stages_replacements_and_preserves_existing_output_on_error() {
    use app::explorer::archive::ArchiveFormat;
    use app::explorer_tasks::{ArchiveInputs, ExplorerArchivePlan};

    let tree = TempTree::new("archive-conflicts");
    let source = tree.path("资料.txt");
    fs::write(&source, "第一行\n🙂").unwrap();
    let target = tree.path("backup.tar.gz");
    fs::write(&target, "previous").unwrap();
    let engine = engine(Arc::new(TestPlatform::default()), tree.path("trash"));
    let mut plan = ExplorerArchivePlan {
        inputs: ArchiveInputs::Create(vec![source.clone()]),
        format: ArchiveFormat::TarGz,
        target: target.clone(),
        password: None,
        collision: ExplorerCollisionResolution::KeepBoth,
        replace_identity: None,
    };
    engine
        .submit(ExplorerTaskPlan::Archive(plan.clone()))
        .unwrap();
    let (events, summary) = finished(&engine);
    assert_eq!(summary.succeeded_items, 1, "{summary:?}");
    assert!(events.iter().any(|event| matches!(event, ExplorerTaskEvent::Progress { progress, .. } if progress.processed_bytes > 0)));
    assert!(tree.path("backup (2).tar.gz").is_file());
    assert_eq!(fs::read(&target).unwrap(), b"previous");

    plan.collision = ExplorerCollisionResolution::Replace;
    plan.replace_identity = Some(platform::file_identity(&target).unwrap());
    engine
        .submit(ExplorerTaskPlan::Archive(plan.clone()))
        .unwrap();
    assert_eq!(finished(&engine).1.succeeded_items, 1);

    engine.submit(ExplorerTaskPlan::Archive(plan)).unwrap();
    assert!(matches!(
        finished(&engine).1.fatal_error,
        Some(ExplorerTaskError::DestinationChanged { .. })
    ));

    let destination = tree.path("restored");
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("original"), "keep me").unwrap();
    let damaged = tree.path("damaged.tar.gz");
    fs::write(&damaged, b"not an archive").unwrap();
    let mut extract = ExplorerArchivePlan {
        inputs: ArchiveInputs::Extract(damaged),
        format: ArchiveFormat::TarGz,
        target: destination.clone(),
        password: None,
        collision: ExplorerCollisionResolution::Replace,
        replace_identity: Some(platform::file_identity(&destination).unwrap()),
    };
    engine
        .submit(ExplorerTaskPlan::Archive(extract.clone()))
        .unwrap();
    assert!(finished(&engine).1.fatal_error.is_some());
    assert_eq!(fs::read(destination.join("original")).unwrap(), b"keep me");
    assert!(!fs::read_dir(&tree.root).unwrap().flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".tundra-stage-")
    }));

    extract.inputs = ArchiveInputs::Extract(target);
    engine.submit(ExplorerTaskPlan::Archive(extract)).unwrap();
    assert_eq!(finished(&engine).1.succeeded_items, 1);
    assert_eq!(
        fs::read(destination.join("资料.txt")).unwrap(),
        fs::read(source).unwrap()
    );
    assert!(!destination.join("original").exists());
}
