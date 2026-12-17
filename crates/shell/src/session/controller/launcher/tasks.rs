use crate::session::*;
#[derive(Debug)]
pub(in crate::session) enum LauncherRefreshEvent {
    ItemChecked {
        request_id: u64,
        entry: storage::LauncherEntryRecord,
        result: Result<LauncherItemStatus, i18n::LocalizedText>,
    },
    Finished {
        request_id: u64,
        error: Option<i18n::LocalizedText>,
    },
}

pub(in crate::session) struct ShellLauncherTaskShared {
    pub(in crate::session) platform: std::sync::Arc<dyn Platform>,
    pub(in crate::session) task_group: watchdog::ManagedTaskGroup,
    pub(in crate::session) event_tx: platform::task_events::Sender<LauncherRefreshEvent>,
    pub(in crate::session) event_rx:
        std::sync::Mutex<std::sync::mpsc::Receiver<LauncherRefreshEvent>>,
    pub(in crate::session) workers:
        std::sync::Mutex<std::collections::BTreeMap<u64, watchdog::ManagedThreadHandle<()>>>,
    pub(in crate::session) next_request_id: std::sync::atomic::AtomicU64,
}

impl Drop for ShellLauncherTaskShared {
    fn drop(&mut self) {
        if let Ok(workers) = self.workers.get_mut() {
            for worker in workers.values() {
                worker.cancel();
            }
        }
    }
}

/// Cloneable handle for Launcher target presence checks performed away from the
/// terminal event/render thread.
#[derive(Clone)]
pub(in crate::session) struct ShellLauncherTaskRuntime {
    pub(in crate::session) shared: std::sync::Arc<ShellLauncherTaskShared>,
}

impl std::fmt::Debug for ShellLauncherTaskRuntime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ShellLauncherTaskRuntime")
            .finish_non_exhaustive()
    }
}

impl PartialEq for ShellLauncherTaskRuntime {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ShellLauncherTaskRuntime {}

pub(in crate::session) static NEXT_LAUNCHER_RUNTIME_ID: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);
pub(in crate::session) const MAX_CONCURRENT_LAUNCHER_REFRESHES: usize = 2;

impl ShellLauncherTaskRuntime {
    pub(in crate::session) fn new_managed(
        platform: std::sync::Arc<dyn Platform>,
        watchdog: watchdog::AppWatchdog,
    ) -> Self {
        use std::sync::atomic::Ordering;

        let (event_tx, event_rx) = platform::task_events::channel();
        let runtime_id = NEXT_LAUNCHER_RUNTIME_ID
            .fetch_add(1, Ordering::Relaxed)
            .max(1);
        Self {
            shared: std::sync::Arc::new(ShellLauncherTaskShared {
                platform,
                task_group: watchdog.task_group(&format!("launcher-presence-{runtime_id}")),
                event_tx,
                event_rx: std::sync::Mutex::new(event_rx),
                workers: std::sync::Mutex::new(std::collections::BTreeMap::new()),
                next_request_id: std::sync::atomic::AtomicU64::new(1),
            }),
        }
    }

    pub(in crate::session) fn submit(
        &self,
        entries: Vec<storage::LauncherEntryRecord>,
    ) -> Result<u64, i18n::LocalizedText> {
        use std::sync::atomic::Ordering;

        let mut workers = self.shared.workers.lock().map_err(|_| {
            i18n::LocalizedText::from(i18n::msg!(
                "shell-launcher-refresh-task-registry-is-unavailable"
            ))
        })?;
        if workers.len() >= MAX_CONCURRENT_LAUNCHER_REFRESHES {
            return Err(i18n::LocalizedText::from(i18n::msg!(
                "shell-previous-launcher-refreshes-are-still-finishing"
            )));
        }
        let request_id = self
            .shared
            .next_request_id
            .fetch_add(1, Ordering::Relaxed)
            .max(1);
        let task_id = watchdog::TaskId::new(format!("refresh-{}", request_id % 64))
            .map_err(|error| format!("invalid Launcher refresh task: {error}"))?;
        let platform = std::sync::Arc::clone(&self.shared.platform);
        let events = self.shared.event_tx.clone();
        let worker = self
            .shared
            .task_group
            .spawn_thread_with_cancellation(watchdog::TaskSpec::one_shot(task_id), move |cancel| {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    for entry in &entries {
                        if cancel.is_cancelled() {
                            break;
                        }
                        let result =
                            launch_service::verify_launcher_entry(entry, platform.as_ref())
                                .map_err(|error| {
                                    i18n::LocalizedText::from(error.localized().message)
                                });
                        if events
                            .send(LauncherRefreshEvent::ItemChecked {
                                request_id,
                                entry: entry.clone(),
                                result,
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                }));
                match result {
                    Ok(()) => {
                        let _ = events.send(LauncherRefreshEvent::Finished {
                            request_id,
                            error: None,
                        });
                    }
                    Err(payload) => {
                        let _ = events.send(LauncherRefreshEvent::Finished {
                            request_id,
                            error: Some(i18n::LocalizedText::from(i18n::msg!(
                                "shell-launcher-refresh-worker-panicked"
                            ))),
                        });
                        std::panic::resume_unwind(payload);
                    }
                }
            })
            .map_err(|error| {
                i18n::LocalizedText::from(i18n::msg!(
                    "shell-could-not-start-launcher-refresh-error",
                    error = error.to_string()
                ))
            })?;
        workers.insert(request_id, worker);
        Ok(request_id)
    }

    pub(in crate::session) fn task_control(&self, request: u64) -> TaskControl {
        let cancel = self.clone();
        let finished = self.clone();
        TaskControl::new(
            move || {
                if let Ok(workers) = cancel.shared.workers.lock()
                    && let Some(worker) = workers.get(&request)
                {
                    worker.cancel();
                }
            },
            move || {
                finished.shared.workers.lock().is_ok_and(|workers| {
                    workers
                        .get(&request)
                        .is_none_or(|worker| worker.is_finished())
                })
            },
        )
    }

    pub(in crate::session) fn drain_events(&self) -> Vec<LauncherRefreshEvent> {
        let Ok(receiver) = self.shared.event_rx.lock() else {
            return Vec::new();
        };
        let events = std::iter::from_fn(|| receiver.try_recv().ok()).collect::<Vec<_>>();
        drop(receiver);
        if let Ok(mut workers) = self.shared.workers.lock() {
            workers.retain(|_, worker| !worker.is_finished());
        }
        events
    }
}

impl ShellSession {
    pub(in crate::session) fn poll_launcher_background_tasks(&mut self) -> bool {
        let events = self
            .launcher_task_runtime
            .as_ref()
            .map(ShellLauncherTaskRuntime::drain_events)
            .unwrap_or_default();
        let changed = !events.is_empty();
        for event in events {
            self.deliver_launcher_refresh_event(event);
        }
        changed
    }

    fn deliver_launcher_refresh_event(&mut self, event: LauncherRefreshEvent) {
        let (request, done) = match &event {
            LauncherRefreshEvent::ItemChecked { request_id, .. } => (*request_id, false),
            LauncherRefreshEvent::Finished { request_id, .. } => (*request_id, true),
        };
        if let Some(TaskOwner::Page(owner)) = self.tasks.owner(TaskDomain::Launcher, request) {
            self.with_page_context(owner, |session| session.apply_launcher_refresh_event(event));
        }
        if done {
            self.tasks.complete(TaskDomain::Launcher, request);
        }
    }

    fn apply_launcher_refresh_event(&mut self, event: LauncherRefreshEvent) {
        match event {
            LauncherRefreshEvent::ItemChecked {
                request_id,
                entry,
                result,
            } if self.pages.launcher.launcher_refresh_request == Some(request_id) => {
                self.update_launcher_state(|state| {
                    let unchanged = state
                        .items
                        .iter()
                        .find(|item| item.record.id == entry.id)
                        .is_some_and(|item| {
                            item.record.path == entry.path
                                && item.record.executable_kind == entry.executable_kind
                                && item.record.custom.as_ref().map(|custom| &custom.command)
                                    == entry.custom.as_ref().map(|custom| &custom.command)
                        });
                    if !unchanged {
                        return;
                    }
                    match result {
                        Ok(status) => state.set_item_status(&entry.id, status),
                        Err(error) => {
                            state.set_item_status(&entry.id, LauncherItemStatus::Unsupported);
                            state.error = Some(error);
                        }
                    }
                });
            }
            LauncherRefreshEvent::Finished { request_id, error }
                if self.pages.launcher.launcher_refresh_request == Some(request_id) =>
            {
                self.pages.launcher.launcher_refresh_request = None;
                self.update_launcher_state(|state| {
                    if let Some(error) = error {
                        state.error = Some(error);
                    } else if state.error.is_none() {
                        state.message = Some(i18n::LocalizedText::from(i18n::msg!(
                            "shell-launcher-refresh-complete"
                        )));
                    }
                });
                self.notify_launcher_result();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/launcher/tasks/launcher_task_workflow_tests.rs"]
mod launcher_task_workflow_tests;
