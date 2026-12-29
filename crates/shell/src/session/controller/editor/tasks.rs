use crate::session::*;
use document_engine::reading_media::ReadingMediaStyle;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc as StdArc, Mutex as StdMutex, mpsc as std_mpsc};

pub(in crate::session) use tundra_sdk::document::files::{
    Access as EditorTaskAccess, SaveError as EditorSaveTaskError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::session) enum EditorTaskStage {
    Inspecting,
    Reading,
    Decoding,
    ConvertingOffice,
    Writing,
}

impl EditorTaskStage {
    pub(in crate::session) fn label(self) -> String {
        match self {
            Self::Inspecting => i18n::tr!("shell-inspecting"),
            Self::Reading => i18n::tr!("shell-reading"),
            Self::Decoding => i18n::tr!("shell-decoding"),
            Self::ConvertingOffice => i18n::tr!("shell-converting-office"),
            Self::Writing => i18n::tr!("shell-writing"),
        }
    }
}

#[derive(Debug)]
pub(in crate::session) struct EditorLoadTaskRequest {
    pub(in crate::session) id: u64,
    pub(in crate::session) path: PathBuf,
    pub(in crate::session) access: EditorTaskAccess,
    media_style: Option<ReadingMediaStyle>,
    native_heading: bool,
    log_context: runtime_log::LogContext,
    failure: StdMutex<Option<EditorFailureMetadata>>,
}

#[derive(Debug)]
pub(in crate::session) struct EditorLoadedTaskDocument {
    pub(in crate::session) state: EditorState,
    pub(in crate::session) pdf: Option<document_engine::PdfPreviewDocument>,
    pub(in crate::session) video: Option<video_runtime::Source>,
    pub(in crate::session) fingerprint: Option<DocumentFingerprint>,
    pub(in crate::session) total_bytes: u64,
    pub(in crate::session) rich_blocks: Option<std::sync::Arc<[ui::EditorRenderBlock]>>,
    pub(in crate::session) office_graphics: Option<document_engine::rich_document::RichProjection>,
}

#[derive(Debug)]
pub(in crate::session) struct EditorSaveTaskRequest {
    pub(in crate::session) id: u64,
    pub(in crate::session) path: PathBuf,
    pub(in crate::session) snapshot: document_engine::SaveSnapshot,
    pub(in crate::session) expected: Option<DocumentFingerprint>,
    log_context: runtime_log::LogContext,
    failure: StdMutex<Option<EditorFailureMetadata>>,
}

#[derive(Debug)]
pub(in crate::session) enum EditorTaskEvent {
    Progress {
        id: u64,
        stage: EditorTaskStage,
        completed_bytes: u64,
        total_bytes: Option<u64>,
    },
    LoadFinished {
        id: u64,
        result: Box<Result<EditorLoadedTaskDocument, String>>,
    },
    SaveFinished {
        id: u64,
        result: Result<DocumentFingerprint, EditorSaveTaskError>,
    },
}

/// Completion data for a save whose editor was closed. The document buffer
/// and page state are not retained.
#[derive(Debug)]
pub(in crate::session) struct EditorDetachedSave {
    pub(in crate::session) path: PathBuf,
    pub(in crate::session) recovery: Option<document_engine::recovery::EditorRecoveryLease>,
    pub(in crate::session) clear_recovery_on_success: bool,
}

pub(in crate::session) struct ShellEditorTaskShared {
    pub(in crate::session) task_group: Option<ManagedTaskGroup>,
    pub(in crate::session) event_tx: platform::task_events::Sender<EditorTaskEvent>,
    pub(in crate::session) event_rx: StdMutex<std_mpsc::Receiver<EditorTaskEvent>>,
    pub(in crate::session) cancelled: StdArc<StdMutex<BTreeSet<u64>>>,
    pub(in crate::session) workers: StdMutex<BTreeMap<u64, ManagedThreadHandle<()>>>,
    save_slots: StdMutex<BTreeMap<usize, u64>>,
    detached_saves: StdMutex<BTreeMap<u64, EditorDetachedSave>>,
    recovery_cleanup: StdMutex<Vec<(document_engine::recovery::EditorRecoveryLease, Instant)>>,
    /// Bitset of occupied load slots, allowing one stale cancelled parser and
    /// one current load to coexist without unbounded resource growth.
    pub(in crate::session) active_loads: StdArc<AtomicUsize>,
    pub(in crate::session) active_load_bytes: StdArc<AtomicU64>,
}

pub(in crate::session) const MAX_CONCURRENT_EDITOR_LOADS: usize = 2;
pub(in crate::session) const EDITOR_WATCHDOG_LOAD_SLOTS: u64 = 64;
pub(in crate::session) const MAX_IN_FLIGHT_EDITOR_LOAD_BYTES: u64 = platform::MAX_DOCUMENT_BYTES;
pub(in crate::session) static NEXT_EDITOR_RUNTIME_ID: AtomicU64 = AtomicU64::new(1);

impl Drop for ShellEditorTaskShared {
    fn drop(&mut self) {
        if let Ok(workers) = self.workers.get_mut() {
            if let Ok(mut cancelled) = self.cancelled.lock() {
                cancelled.extend(workers.keys().copied());
            }
            for worker in workers.values() {
                worker.cancel();
            }
        }
    }
}

/// Cloneable handle for independently managed Editor I/O/parse tasks.
///
/// Runtime infrastructure deliberately compares equal so it can live inside
/// `ShellSession`, whose equality is used by deterministic input tests.
#[derive(Clone)]
pub(in crate::session) struct ShellEditorTaskRuntime {
    pub(in crate::session) shared: StdArc<ShellEditorTaskShared>,
}

impl ShellEditorTaskRuntime {
    #[cfg(test)]
    pub(in crate::session) fn new() -> Self {
        default_editor_watchdog()
            .map(Self::new_managed)
            .unwrap_or_else(Self::unavailable)
    }

    pub(in crate::session) fn unavailable() -> Self {
        let (event_tx, event_rx) = platform::task_events::channel();
        Self {
            shared: StdArc::new(ShellEditorTaskShared {
                task_group: None,
                event_tx,
                event_rx: StdMutex::new(event_rx),
                cancelled: StdArc::new(StdMutex::new(BTreeSet::new())),
                workers: StdMutex::new(BTreeMap::new()),
                save_slots: StdMutex::new(BTreeMap::new()),
                detached_saves: StdMutex::new(BTreeMap::new()),
                recovery_cleanup: StdMutex::new(Vec::new()),
                active_loads: StdArc::new(AtomicUsize::new(0)),
                active_load_bytes: StdArc::new(AtomicU64::new(0)),
            }),
        }
    }

    pub(in crate::session) fn new_managed(watchdog: AppWatchdog) -> Self {
        let (event_tx, event_rx) = platform::task_events::channel();
        let runtime_id = NEXT_EDITOR_RUNTIME_ID
            .fetch_add(1, Ordering::Relaxed)
            .max(1);
        Self {
            shared: StdArc::new(ShellEditorTaskShared {
                task_group: Some(watchdog.task_group(&format!("editor-io-{runtime_id}"))),
                event_tx,
                event_rx: StdMutex::new(event_rx),
                cancelled: StdArc::new(StdMutex::new(BTreeSet::new())),
                workers: StdMutex::new(BTreeMap::new()),
                save_slots: StdMutex::new(BTreeMap::new()),
                detached_saves: StdMutex::new(BTreeMap::new()),
                recovery_cleanup: StdMutex::new(Vec::new()),
                active_loads: StdArc::new(AtomicUsize::new(0)),
                active_load_bytes: StdArc::new(AtomicU64::new(0)),
            }),
        }
    }

    #[cfg(test)]
    pub(in crate::session) fn submit_load(
        &self,
        id: u64,
        path: PathBuf,
        access: EditorTaskAccess,
    ) -> Result<(), String> {
        self.submit_load_with_owner(id, path, access, None, None, false)
    }
    pub(in crate::session) fn submit_load_with_owner(
        &self,
        id: u64,
        path: PathBuf,
        access: EditorTaskAccess,
        owner_id: Option<String>,
        media_style: Option<ReadingMediaStyle>,
        native_heading: bool,
    ) -> Result<(), String> {
        let task_group = self
            .shared
            .task_group
            .clone()
            .ok_or_else(|| "Editor loader worker is unavailable".to_string())?;
        let request = EditorLoadTaskRequest {
            id,
            path,
            access,
            media_style,
            native_heading,
            log_context: editor_log_context(&task_group, id, "load", owner_id),
            failure: StdMutex::new(None),
        };
        let task_group = task_group.with_log_context(
            request.log_context.owner_id.clone(),
            request.log_context.operation_id.clone(),
        );
        let events = self.shared.event_tx.clone();
        let cancelled = StdArc::clone(&self.shared.cancelled);
        let active_load_bytes = StdArc::clone(&self.shared.active_load_bytes);
        let mut workers = self
            .shared
            .workers
            .lock()
            .map_err(|_| "Editor task registry is unavailable".to_string())?;
        let slot = acquire_editor_load_slot(&self.shared.active_loads).ok_or_else(|| {
            "Too many cancelled Editor loads are still finishing; wait for cleanup".to_string()
        })?;
        let slot_bit = 1_usize << slot;
        let watchdog_slot = id % EDITOR_WATCHDOG_LOAD_SLOTS;
        let task_id = match TaskId::new(format!("document-load-{watchdog_slot}")) {
            Ok(task_id) => task_id,
            Err(error) => {
                self.shared
                    .active_loads
                    .fetch_and(!slot_bit, Ordering::AcqRel);
                return Err(format!("invalid Editor load task: {error}"));
            }
        };
        let active_loads = StdArc::clone(&self.shared.active_loads);
        let language = i18n::current_snapshot();
        let worker = match task_group.spawn_thread(TaskSpec::one_shot(task_id), move || {
            let _language = i18n::enter_snapshot(StdArc::clone(&language));
            record_editor_task(
                &request.log_context,
                &request.path,
                runtime_log::LogPhase::Started,
                None,
                None,
            );
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                load_editor_document_task(&request, &events, &cancelled, &active_load_bytes)
            }));
            active_loads.fetch_and(!slot_bit, Ordering::AcqRel);
            if let Ok(mut cancelled) = cancelled.lock() {
                cancelled.remove(&request.id);
            }
            match result {
                Ok(result) => {
                    let phase = match &result {
                        Ok(_) => runtime_log::LogPhase::Succeeded,
                        Err(error) if error == "Editor load cancelled" => {
                            runtime_log::LogPhase::Cancelled
                        }
                        Err(_) => runtime_log::LogPhase::Failed,
                    };
                    record_editor_task(
                        &request.log_context,
                        &request.path,
                        phase,
                        result.as_ref().err().map(String::as_str),
                        request
                            .failure
                            .lock()
                            .ok()
                            .as_deref()
                            .and_then(|value| value.as_ref()),
                    );
                    let _ = events.send(EditorTaskEvent::LoadFinished {
                        id: request.id,
                        result: Box::new(result),
                    });
                }
                Err(payload) => {
                    let _ = events.send(EditorTaskEvent::LoadFinished {
                        id: request.id,
                        result: Box::new(Err("Editor load worker panicked".to_string())),
                    });
                    std::panic::resume_unwind(payload);
                }
            }
        }) {
            Ok(worker) => worker,
            Err(error) => {
                self.shared
                    .active_loads
                    .fetch_and(!slot_bit, Ordering::AcqRel);
                return Err(format!("Could not start Editor load task: {error}"));
            }
        };
        workers.insert(id, worker);
        Ok(())
    }

    pub(in crate::session) fn cancel(&self, id: u64) {
        if let Ok(mut cancelled) = self.shared.cancelled.lock() {
            cancelled.insert(id);
        }
        // Do not cancel the watchdog wrapper here: it checks its flag before
        // invoking the task factory. Skipping the factory would also skip the
        // load permit cleanup and terminal event. The reader uses the shared
        // cancellation set cooperatively and parsing checks it at boundaries.
    }

    pub(in crate::session) fn submit_save_with_owner(
        &self,
        id: u64,
        path: PathBuf,
        snapshot: document_engine::SaveSnapshot,
        expected: Option<DocumentFingerprint>,
        owner_id: Option<String>,
        config_edit: Option<super::config_file::ConfigEdit>,
    ) -> Result<(), String> {
        let task_group = self
            .shared
            .task_group
            .clone()
            .ok_or_else(|| "Editor I/O worker is unavailable".to_string())?;
        let mut workers = self
            .shared
            .workers
            .lock()
            .map_err(|_| "Editor task registry is unavailable".to_string())?;
        let mut save_slots = self
            .shared
            .save_slots
            .lock()
            .map_err(|_| "Editor save slots are unavailable".to_string())?;
        save_slots.retain(|_, id| workers.get(id).is_some_and(|worker| !worker.is_finished()));
        // Watchdog retains completed task names. Reuse only fully stopped
        // slots so its history grows with peak concurrency, not save count.
        let slot = (0..).find(|slot| !save_slots.contains_key(slot)).unwrap();
        let task_name = format!("document-save-{slot}");
        let mut log_context = editor_log_context(&task_group, id, "save", owner_id);
        log_context.task_id = Some(task_name.clone());
        let request = EditorSaveTaskRequest {
            id,
            path,
            snapshot,
            expected,
            log_context,
            failure: StdMutex::new(None),
        };
        let task_group = task_group.with_log_context(
            request.log_context.owner_id.clone(),
            request.log_context.operation_id.clone(),
        );
        let events = self.shared.event_tx.clone();
        let task_id =
            TaskId::new(task_name).map_err(|error| format!("invalid Editor save task: {error}"))?;
        let worker = task_group
            .spawn_thread(TaskSpec::one_shot(task_id), move || {
                record_editor_task(
                    &request.log_context,
                    &request.path,
                    runtime_log::LogPhase::Started,
                    None,
                    None,
                );
                let _ = events.send(EditorTaskEvent::Progress {
                    id: request.id,
                    stage: EditorTaskStage::Writing,
                    completed_bytes: 0,
                    total_bytes: None,
                });
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if let Some(edit) = &config_edit {
                        return edit.save(&request);
                    }
                    platform::atomic_write_document_if_unchanged_with(
                        &request.path,
                        request.expected,
                        |writer| request.snapshot.write_to(writer),
                    )
                    .map_err(|error| {
                        if let Ok(mut failure) = request.failure.lock() {
                            *failure = Some(EditorFailureMetadata::capture(&error));
                        }
                        match error {
                            platform::DocumentWriteError::ExternalModification { .. } => {
                                EditorSaveTaskError::ExternalModification
                            }
                            error => EditorSaveTaskError::Write(error.to_string()),
                        }
                    })
                }));
                match result {
                    Ok(result) => {
                        let reason = result.as_ref().err().map(|error| match error {
                            EditorSaveTaskError::ExternalModification => {
                                "File changed outside Editor".to_string()
                            }
                            EditorSaveTaskError::Write(message) => message.clone(),
                        });
                        record_editor_task(
                            &request.log_context,
                            &request.path,
                            if result.is_ok() {
                                runtime_log::LogPhase::Succeeded
                            } else {
                                runtime_log::LogPhase::Failed
                            },
                            reason.as_deref(),
                            request
                                .failure
                                .lock()
                                .ok()
                                .as_deref()
                                .and_then(|value| value.as_ref()),
                        );
                        let _ = events.send(EditorTaskEvent::SaveFinished {
                            id: request.id,
                            result,
                        });
                    }
                    Err(payload) => {
                        let _ = events.send(EditorTaskEvent::SaveFinished {
                            id: request.id,
                            result: Err(EditorSaveTaskError::Write(
                                "Editor save worker panicked".to_string(),
                            )),
                        });
                        std::panic::resume_unwind(payload);
                    }
                }
            })
            .map_err(|error| format!("Could not start Editor save task: {error}"))?;
        save_slots.insert(slot, id);
        workers.insert(id, worker);
        Ok(())
    }

    pub(in crate::session) fn drain_events(&self) -> Vec<EditorTaskEvent> {
        let Ok(receiver) = self.shared.event_rx.lock() else {
            return Vec::new();
        };
        let events = std::iter::from_fn(|| receiver.try_recv().ok()).collect::<Vec<_>>();
        drop(receiver);
        if let Ok(mut workers) = self.shared.workers.lock() {
            // A terminal event is sent just before the worker returns. Keep
            // its handle until it has actually stopped, including on close.
            workers.retain(|_, worker| !worker.is_finished());
        }
        if let Ok(mut cancelled) = self.shared.cancelled.lock() {
            for event in &events {
                if let EditorTaskEvent::LoadFinished { id, .. } = event {
                    cancelled.remove(id);
                }
            }
        }
        events
    }

    pub(in crate::session) fn task_control(&self, id: u64, cancellable: bool) -> TaskControl {
        let cancel = self.clone();
        let finished = self.clone();
        TaskControl::new(
            move || {
                if cancellable {
                    cancel.cancel(id);
                }
            },
            move || {
                finished
                    .shared
                    .workers
                    .lock()
                    .is_ok_and(|workers| workers.get(&id).is_none_or(|worker| worker.is_finished()))
            },
        )
    }

    pub(in crate::session) fn retain_detached_save(
        &self,
        id: u64,
        save: EditorDetachedSave,
    ) -> Result<(), String> {
        self.shared
            .detached_saves
            .lock()
            .map_err(|_| "Editor save completion registry is unavailable".to_string())?
            .insert(id, save);
        Ok(())
    }

    pub(in crate::session) fn take_detached_save(&self, id: u64) -> Option<EditorDetachedSave> {
        self.shared.detached_saves.lock().ok()?.remove(&id)
    }

    pub(in crate::session) fn defer_recovery_cleanup(
        &self,
        lease: document_engine::recovery::EditorRecoveryLease,
    ) {
        self.shared
            .recovery_cleanup
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((
                lease,
                Instant::now() + crate::components::editor::recovery::INTERVAL,
            ));
    }

    pub(in crate::session) fn recovery_cleanup_poll_timeout(
        &self,
        now: Instant,
        maximum: Duration,
    ) -> Duration {
        self.shared
            .recovery_cleanup
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .map(|(_, at)| at.saturating_duration_since(now))
            .min()
            .unwrap_or(maximum)
            .min(maximum)
    }

    pub(in crate::session) fn retry_recovery_cleanup(&self, now: Instant) {
        self.shared
            .recovery_cleanup
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain_mut(|(lease, retry_at)| {
                if now < *retry_at {
                    return true;
                }
                if document_engine::recovery::clear_editor_recovery(lease).is_ok() {
                    return false;
                }
                *retry_at = now + crate::components::editor::recovery::INTERVAL;
                true
            });
    }
}

pub(in crate::session) fn acquire_editor_load_slot(slots: &AtomicUsize) -> Option<usize> {
    loop {
        let occupied = slots.load(Ordering::Acquire);
        let slot =
            (0..MAX_CONCURRENT_EDITOR_LOADS).find(|slot| occupied & (1_usize << slot) == 0)?;
        let reserved = occupied | (1_usize << slot);
        match slots.compare_exchange_weak(occupied, reserved, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Some(slot),
            Err(_) => continue,
        }
    }
}

pub(in crate::session) struct EditorLoadBytePermit<'a> {
    pub(in crate::session) active: &'a AtomicU64,
    pub(in crate::session) bytes: u64,
}

impl Drop for EditorLoadBytePermit<'_> {
    fn drop(&mut self) {
        self.active.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

pub(in crate::session) fn reserve_editor_load_bytes(
    active: &AtomicU64,
    bytes: u64,
) -> Result<EditorLoadBytePermit<'_>, String> {
    active
        .try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            current
                .checked_add(bytes)
                .filter(|total| *total <= MAX_IN_FLIGHT_EDITOR_LOAD_BYTES)
        })
        .map_err(|_| {
            "Another large Editor document is still being released; wait before opening this file"
                .to_string()
        })?;
    Ok(EditorLoadBytePermit { active, bytes })
}

pub(in crate::session) fn default_editor_watchdog() -> Option<AppWatchdog> {
    if let Some(process) = ProcessWatchdog::global() {
        return process.register_app(shell_watchdog_descriptor()).ok();
    }
    static FALLBACK: std::sync::OnceLock<Option<AppWatchdog>> = std::sync::OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            let root = std::env::temp_dir().join(format!(
                "tundra-shell-editor-watchdog-{}",
                std::process::id()
            ));
            let config = watchdog::WatchdogConfig::new(
                root.join("reports"),
                root.join("fallback"),
                root.join("state"),
                "tundra-shell-editor",
                env!("CARGO_PKG_VERSION"),
            );
            let (runtime, process) = watchdog::WatchdogRuntime::start(config).ok()?;
            let process = process.install_global().ok()?;
            let _runtime = Box::leak(Box::new(runtime));
            process.register_app(shell_watchdog_descriptor()).ok()
        })
        .clone()
}

impl fmt::Debug for ShellEditorTaskRuntime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ShellEditorTaskRuntime")
            .finish_non_exhaustive()
    }
}

impl PartialEq for ShellEditorTaskRuntime {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ShellEditorTaskRuntime {}

pub(in crate::session) fn load_editor_document_task(
    request: &EditorLoadTaskRequest,
    events: &platform::task_events::Sender<EditorTaskEvent>,
    cancelled: &StdArc<StdMutex<BTreeSet<u64>>>,
    active_load_bytes: &AtomicU64,
) -> Result<EditorLoadedTaskDocument, String> {
    let is_cancelled = || {
        cancelled
            .lock()
            .is_ok_and(|cancelled| cancelled.contains(&request.id))
    };
    if is_cancelled() {
        return Err("Editor load cancelled".to_string());
    }

    let _ = events.send(EditorTaskEvent::Progress {
        id: request.id,
        stage: EditorTaskStage::Inspecting,
        completed_bytes: 0,
        total_bytes: None,
    });
    let preview = || {
        EditorState::from_read_only_document(document_engine::EditorDocument::from_text(
            Some(request.path.clone()),
            document_engine::DocumentKind::PlainText,
            "",
        ))
    };
    if document_engine::is_video_path(&request.path) {
        // Videos stream from the file and never occupy the editor's whole-document budget.
        let source = video_runtime::Source::open(&request.path, is_cancelled)
            .map_err(super::video::message)?;
        return Ok(EditorLoadedTaskDocument {
            state: preview(),
            pdf: None,
            video: Some(source),
            fingerprint: None,
            total_bytes: 0,
            rich_blocks: None,
            office_graphics: None,
        });
    }
    let mut last_reported = 0_u64;
    let mut byte_permit = None;
    let mut budget_error = None;
    let loaded = {
        let mut progress = |completed_bytes: u64, total_bytes: u64| {
            if byte_permit.is_none() {
                match reserve_editor_load_bytes(active_load_bytes, total_bytes) {
                    Ok(permit) => byte_permit = Some(permit),
                    Err(error) => {
                        budget_error = Some(error);
                        return false;
                    }
                }
            }
            if completed_bytes == 0
                || completed_bytes == total_bytes
                || completed_bytes.saturating_sub(last_reported) >= 1024 * 1024
            {
                last_reported = completed_bytes;
                let _ = events.send(EditorTaskEvent::Progress {
                    id: request.id,
                    stage: EditorTaskStage::Reading,
                    completed_bytes,
                    total_bytes: Some(total_bytes),
                });
            }
            !is_cancelled()
        };
        if is_log_document_path(&request.path) {
            platform::read_document_prefix_snapshot_limited_with_progress(
                &request.path,
                platform::MAX_DOCUMENT_BYTES,
                &mut progress,
            )
        } else {
            platform::read_document_bytes_limited_with_progress(
                &request.path,
                platform::MAX_DOCUMENT_BYTES,
                &mut progress,
            )
        }
    };
    let loaded = loaded.map_err(|error| {
        if let Some(error) = budget_error.take() {
            error
        } else if matches!(error, platform::PlatformError::Interrupted { .. }) && is_cancelled() {
            "Editor load cancelled".to_string()
        } else {
            if let Ok(mut failure) = request.failure.lock() {
                *failure = Some(EditorFailureMetadata::capture(&error));
            }
            error.to_string()
        }
    })?;
    if is_cancelled() {
        return Err("Editor load cancelled".to_string());
    }
    let loaded_bytes = loaded.bytes.len() as u64;
    let office_format = document_engine::OfficeFormat::from_path(&request.path);
    let _ = events.send(EditorTaskEvent::Progress {
        id: request.id,
        stage: if office_format.is_some() {
            EditorTaskStage::ConvertingOffice
        } else {
            EditorTaskStage::Decoding
        },
        completed_bytes: loaded_bytes,
        total_bytes: Some(loaded_bytes),
    });
    let (state, pdf) = if document_engine::is_pdf_path(&request.path) {
        let pdf = document_engine::PdfPreviewDocument::open(loaded.bytes)
            .map_err(|error| error.render_current())?;
        (preview(), Some(pdf))
    } else if document_engine::is_preview_image_path(&request.path) {
        let decoded =
            EditorState::open_preview_image(request.path.clone(), &loaded.bytes, &is_cancelled);
        if is_cancelled() {
            return Err("Editor load cancelled".to_string());
        }
        let state = decoded
            .map_err(|error| i18n::tr!("shell-image-preview-failed", error = error.to_string()))?;
        (state, None)
    } else if let Some(format) = office_format {
        let state = format
            .open_preview(request.path.clone(), loaded.bytes)
            .map_err(|error| {
                i18n::tr!("shell-office-conversion-failed", error = error.to_string())
            })?;
        (state, None)
    } else {
        let state = match request.access {
            EditorTaskAccess::Editable => {
                EditorState::open_owned(request.path.clone(), loaded.bytes)
            }
            EditorTaskAccess::ReadOnly => {
                EditorState::open_read_only_owned(request.path.clone(), loaded.bytes)
            }
        }
        .map_err(|error| error.to_string())?;
        (state, None)
    };
    if is_cancelled() {
        return Err("Editor load cancelled".to_string());
    }
    let mut office_graphics = None;
    let rich_blocks = state.prepare_rich_projection().map(|projection| {
        let blocks = if office_format.is_some() {
            let (text, has_media) = editor_reading_text_blocks(
                None,
                state.embedded_preview_images(),
                &projection,
                request.media_style,
                request.native_heading,
                is_cancelled,
            );
            if has_media {
                office_graphics = Some(projection);
            }
            text
        } else {
            editor_rich_render_blocks(&state, &projection)
        };
        std::sync::Arc::from(blocks)
    });
    if is_cancelled() {
        return Err("Editor load cancelled".to_string());
    }
    Ok(EditorLoadedTaskDocument {
        state,
        pdf,
        video: None,
        fingerprint: Some(loaded.fingerprint),
        total_bytes: loaded_bytes,
        rich_blocks,
        office_graphics,
    })
}

pub(in crate::session) static NEXT_EDITOR_TASK_ID: AtomicU64 = AtomicU64::new(1);

pub(in crate::session) fn next_editor_task_id() -> u64 {
    NEXT_EDITOR_TASK_ID
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("editor task identifiers exhausted")
}

#[derive(Debug)]
struct EditorFailureMetadata {
    code: Option<i64>,
    chain: Vec<String>,
}
impl EditorFailureMetadata {
    fn capture(error: &(dyn std::error::Error + 'static)) -> Self {
        let mut chain = Vec::new();
        let mut code = None;
        let mut next = Some(error);
        while let Some(error) = next {
            code = code.or_else(|| {
                error
                    .downcast_ref::<std::io::Error>()
                    .and_then(std::io::Error::raw_os_error)
                    .map(i64::from)
            });
            code = code.or_else(|| {
                error
                    .downcast_ref::<platform::CapturedIoError>()
                    .and_then(|e| e.os_error_code)
                    .map(i64::from)
            });
            chain.push(error.to_string());
            if chain.len() >= 16 {
                break;
            }
            next = error.source();
        }
        Self { code, chain }
    }
}
fn editor_log_context(
    group: &ManagedTaskGroup,
    id: u64,
    operation: &str,
    owner_id: Option<String>,
) -> runtime_log::LogContext {
    let mut context = group.new_log_context("ux.editor", operation, owner_id.clone());
    context.app = "editor".into();
    context.module = "ux.editor".into();
    context.operation = operation.into();
    context.owner_id = owner_id;
    context.task_id = Some(if operation == "load" {
        format!("document-load-{}", id % EDITOR_WATCHDOG_LOAD_SLOTS)
    } else {
        "document-save".into()
    });
    context
}
fn record_editor_task(
    context: &runtime_log::LogContext,
    path: &std::path::Path,
    phase: runtime_log::LogPhase,
    reason: Option<&str>,
    failure: Option<&EditorFailureMetadata>,
) {
    let mut event = runtime_log::RuntimeLogEvent::new(
        context.clone(),
        if phase == runtime_log::LogPhase::Failed {
            runtime_log::LogLevel::Error
        } else {
            runtime_log::LogLevel::Info
        },
        phase,
        format!("Editor {} {:?}", context.operation, phase),
    );
    if context.operation == "save" {
        event.target_path = Some(path.to_path_buf());
    } else {
        event.source_path = Some(path.to_path_buf());
    }
    if let Some(failure) = failure {
        event.os_error_code = failure.code;
        event.error_chain = failure.chain.clone();
    } else if let Some(reason) = reason {
        event.error_chain.push(reason.to_string());
    }
    if phase == runtime_log::LogPhase::Failed {
        event.error_code = Some(format!(
            "UX_EDITOR_{}_FAILED",
            context.operation.to_ascii_uppercase()
        ));
    }
    record_shell_runtime_event(event);
}

#[cfg(test)]
mod instance_tests {
    use super::*;

    fn snapshot(text: &str) -> document_engine::SaveSnapshot {
        let mut state = EditorState::new();
        state.apply(document_engine::EditorCommand::InsertText(text.into()));
        state.prepare_save_snapshot().unwrap()
    }

    fn wait_for_worker(runtime: &ShellEditorTaskRuntime, id: u64) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while runtime
            .shared
            .workers
            .lock()
            .unwrap()
            .get(&id)
            .is_some_and(|worker| !worker.is_finished())
        {
            assert!(Instant::now() < deadline, "editor worker did not stop");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn save_workers_use_separate_watchdog_slots_and_reuse_them_after_completion() {
        let runtime = ShellEditorTaskRuntime::new();
        let group = runtime.shared.task_group.as_ref().unwrap();
        let blocker_id = next_editor_task_id();
        let (release, wait) = std_mpsc::channel();
        let blocker = group
            .spawn_thread(
                TaskSpec::one_shot(TaskId::new("document-save-0").unwrap()),
                move || {
                    wait.recv_timeout(Duration::from_secs(10)).unwrap();
                },
            )
            .unwrap();
        runtime
            .shared
            .workers
            .lock()
            .unwrap()
            .insert(blocker_id, blocker);
        runtime
            .shared
            .save_slots
            .lock()
            .unwrap()
            .insert(0, blocker_id);
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let root = temp.join(format!(
            "tundra-editor-save-slots-{}-{blocker_id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let first = next_editor_task_id();
        runtime
            .submit_save_with_owner(
                first,
                root.join("first.txt"),
                snapshot("first"),
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(
            runtime.shared.save_slots.lock().unwrap().get(&1),
            Some(&first)
        );
        wait_for_worker(&runtime, first);
        assert_eq!(std::fs::read(root.join("first.txt")).unwrap(), b"first");
        release.send(()).unwrap();
        wait_for_worker(&runtime, blocker_id);
        let second = next_editor_task_id();
        runtime
            .submit_save_with_owner(
                second,
                root.join("second.txt"),
                snapshot("second"),
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(
            *runtime.shared.save_slots.lock().unwrap(),
            BTreeMap::from([(0, second)])
        );
        wait_for_worker(&runtime, second);
        assert_eq!(std::fs::read(root.join("second.txt")).unwrap(), b"second");
        drop(runtime);
        std::fs::remove_dir_all(root).unwrap();
    }
}
