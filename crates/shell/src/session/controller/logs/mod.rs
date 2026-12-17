use crate::session::page_state::LogsPageState;
use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use app::runtime_logs::{LogAccess, LogDocumentSelection, LogsSnapshot};
use runtime_log::{LogLevel, LogQuery, LogSource, LogSourceState};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use tundra_sdk::logs::{Effect, Event, Filters, Level, Record, Source};
use tundra_sdk::{App, Launch};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::session) struct LogsUiState {
    editor_source: Option<LogsDocumentSource>,
    pub(super) snapshot: LogsSnapshot,
    pub(super) selected: usize,
    pub(super) scroll: usize,
    pub(super) explicit_scroll: bool,
    detail_scroll: usize,
    detail_scrollbar_grab: Option<u16>,
    last_notice: Option<String>,
    job: Option<LogsJob>,
    pub(super) revision: u64,
    pub(super) scrollbar_grab: Option<u16>,
    last_document: Option<LogDocumentSelection>,
    editor_snapshot: Option<PathBuf>,
    pending_document: Option<PathBuf>,
    refreshing_editor: bool,
    last_refresh: Option<Instant>,
    background_refresh: bool,
    expert_open: bool,
    expert_focus: Option<usize>,
    more_selected: Option<usize>,
    more_scrollbar_grab: Option<u16>,
    pub(in crate::session) filter_form: Option<ui::ManagementForm>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LogsDocumentSource {
    query: LogQuery,
    time_filter: u8,
    selection: Option<LogDocumentSelection>,
}

#[derive(Clone)]
struct LogsJob(Arc<LogsJobShared>);
struct LogsJobShared {
    id: u64,
    cancelled: Arc<AtomicBool>,
    result: Mutex<Option<LogsJobResult>>,
    worker: Mutex<Option<ManagedThreadHandle<()>>>,
    background: bool,
}
enum LogsJobResult {
    Snapshot(LogsSnapshot),
    Document(Result<PathBuf, String>),
}
impl std::fmt::Debug for LogsJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LogsJob")
    }
}
impl PartialEq for LogsJob {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for LogsJob {}
impl LogsJob {
    fn finished(&self) -> bool {
        self.0
            .worker
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .is_none_or(ManagedThreadHandle::is_finished)
    }
}
impl Drop for LogsJobShared {
    fn drop(&mut self) {
        self.cancelled.store(true, AtomicOrdering::Relaxed);
        if let Ok(Some(worker)) = self.worker.get_mut() {
            worker.cancel();
        }
    }
}

impl LogsPageState {
    fn model(&self) -> tundra_sdk::logs::Page<'_> {
        self.logs_app
            .get_or_init(crate::process_host::registry::logs)
            .page()
    }

    fn app_mut(&mut self) -> &mut tundra_sdk::Instance<tundra_sdk::logs::LogTemplate> {
        self.logs_app
            .get_or_init(crate::process_host::registry::logs);
        self.logs_app.get_mut().unwrap()
    }
}

impl ShellSession {
    pub(in crate::session) fn logs_category(&self) -> ui::LogsCategory {
        match self.pages.logs.model().filters.source {
            Source::Ux => ui::LogsCategory::Ux,
            Source::Linux => ui::LogsCategory::Linux,
        }
    }

    fn logs_document_source(&self) -> LogsDocumentSource {
        if let Some(source) = &self.pages.logs.logs_state.editor_source {
            return source.clone();
        }
        let filters = self.pages.logs.model().filters;
        let query = LogQuery {
            source: match filters.source {
                Source::Ux => LogSource::Ux,
                Source::Linux => LogSource::Linux,
            },
            min_level: filters.minimum.map(|level| match level {
                Level::Trace => LogLevel::Trace,
                Level::Debug => LogLevel::Debug,
                Level::Info => LogLevel::Info,
                Level::Warning => LogLevel::Warning,
                Level::Error => LogLevel::Error,
                Level::Critical => LogLevel::Critical,
            }),
            module: filters.module.clone(),
            since: filters
                .since_usec
                .and_then(|value| i64::try_from(value).ok())
                .and_then(chrono::DateTime::from_timestamp_micros),
            incident_id: filters.incident.clone(),
            file_path: filters.file.clone(),
            systemd_unit: filters.unit.clone(),
            systemd_scope: filters.scope.clone(),
            systemd_boot: filters.boot.clone(),
            systemd_invocation: filters.invocation.clone(),
            ..Default::default()
        };
        LogsDocumentSource {
            query,
            time_filter: match filters.hours {
                Some(1) => 1,
                Some(24) => 2,
                Some(168) => 3,
                _ => 0,
            },
            selection: self.pages.logs.logs_state.last_document.clone(),
        }
    }

    pub(in crate::session) fn pause_log_following(&mut self) {
        self.logs_event(Event::Follow(false));
    }

    fn logs_event(&mut self, event: Event) {
        let effects = self.pages.logs.app_mut().update(event);
        self.apply_log_effects(effects);
    }

    fn apply_log_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Query { reset } => {
                    if reset {
                        let state = &mut self.pages.logs.logs_state;
                        state.editor_source = None;
                        state.selected = 0;
                        state.scroll = 0;
                        state.explicit_scroll = false;
                        state.detail_scroll = 0;
                        state.snapshot = LogsSnapshot::default();
                        state.filter_form = None;
                    }
                    self.request_logs_job(None);
                }
                Effect::Invalid(message) => {
                    let message = self.language.render_text(&message);
                    if let Some(form) = &mut self.pages.logs.logs_state.filter_form {
                        form.message = message;
                    } else {
                        self.notify_page_error(message);
                    }
                }
                Effect::FollowLatest => {
                    self.logs_restore_event_order();
                    self.pages.logs.logs_state.selected = 0;
                    self.pages.logs.logs_state.scroll = 0;
                    self.pages.logs.logs_state.explicit_scroll = false;
                }
                Effect::OpenDocument { incident } => {
                    let selection = incident
                        .map_or(LogDocumentSelection::Events, LogDocumentSelection::Incident);
                    self.pages.logs.logs_state.last_document = Some(selection.clone());
                    self.request_logs_job(Some(selection));
                }
                Effect::EditFilters { title, fields } => {
                    self.pages.logs.logs_state.more_selected = None;
                    let form = ui::ManagementForm {
                        identity: "logs.filters".into(),
                        title: self.language.render_text(&title),
                        fields: fields
                            .into_iter()
                            .map(|field| ui::ManagementFormField {
                                id: field.id.into(),
                                label: self.language.render_text(&field.label),
                                value: field.value,
                                choices: field
                                    .choices
                                    .iter()
                                    .map(|choice| choice.to_string())
                                    .collect(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    };
                    self.pages.logs.logs_state.filter_form = Some(form);
                }
            }
        }
    }

    pub(in crate::session) fn update_log_records(&mut self, added: usize) {
        let records = self
            .pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .iter()
            .map(|event| Record {
                id: event.event_id.clone(),
                level: match event.level {
                    LogLevel::Trace => Level::Trace,
                    LogLevel::Debug => Level::Debug,
                    LogLevel::Info => Level::Info,
                    LogLevel::Warning => Level::Warning,
                    LogLevel::Error => Level::Error,
                    LogLevel::Critical => Level::Critical,
                },
                timestamp_usec: event.timestamp.timestamp_micros(),
                module: event.context.module.clone(),
                operation: event.context.operation.clone(),
                summary: event.message.clone(),
                incident: event.incident_id.clone(),
            })
            .collect();
        self.logs_event(Event::Records { records, added });
    }

    pub(in crate::session) fn open_logs(&mut self) {
        if self
            .app
            .auth_session()
            .is_none_or(|session| session.role == UserRole::Guest)
        {
            return;
        }
        if self.route_window_launch(WindowLaunch::Logs) {
            return;
        }
        self.enter_new_page(ShellScreen::Logs);
        self.notify_status(i18n::msg!("app-logs-name"));
        let effects = self.pages.logs.app_mut().start(Launch::default());
        self.apply_log_effects(effects);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn open_service_logs(&mut self, unit: &str, scope: &str) {
        self.open_related_logs(unit, scope, None, None, None);
    }

    pub(in crate::session) fn open_related_logs(
        &mut self,
        unit: &str,
        scope: &str,
        boot_id: Option<&str>,
        invocation_id: Option<&str>,
        since_usec: Option<u64>,
    ) {
        if self
            .app
            .auth_session()
            .is_none_or(|session| session.role == UserRole::Guest)
        {
            return;
        }
        let mut app = crate::process_host::registry::logs();
        app.start(Launch::default());
        let effects = app.update(Event::Apply(Filters {
            source: Source::Linux,
            unit: Some(unit.to_owned()),
            scope: Some(scope.to_owned()),
            boot: Some(boot_id.unwrap_or("0").into()),
            invocation: invocation_id.map(String::from),
            since_usec,
            ..Default::default()
        }));
        if !matches!(effects.as_slice(), [Effect::Query { .. }]) {
            return;
        }
        if self.route_window_launch(WindowLaunch::ServiceLogs {
            unit: unit.to_owned(),
            scope: scope.to_owned(),
            boot_id: boot_id.map(String::from),
            invocation_id: invocation_id.map(String::from),
            since_usec,
        }) {
            return;
        }
        self.enter_new_page(ShellScreen::Logs);
        self.pages.logs.logs_app = app.into();
        self.notify_status(i18n::msg!("app-logs-name"));
        self.apply_log_effects(effects);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn logs_filter_incidents(&mut self, incidents: bool) {
        self.logs_event(Event::Incidents(incidents));
    }

    fn logs_access(&self) -> Option<LogAccess> {
        let session = self.app.auth_session()?;
        if session.source == identity::IdentitySource::LinuxCurrentProcess {
            return Some(LogAccess::OsUser);
        }
        match session.role {
            UserRole::Guest => None,
            UserRole::Admin => Some(LogAccess::Admin),
            _ => Some(LogAccess::User(session.user_id.clone())),
        }
    }

    fn request_logs_job(&mut self, document: Option<LogDocumentSelection>) {
        let Some(access) = self.logs_access() else {
            return;
        };
        let Some(storage) = self.storage_manager.clone() else {
            self.notify_page_error(i18n::msg!("shell-log-storage-unavailable"));
            return;
        };
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            self.notify_page_error(i18n::msg!("shell-logs-worker-unavailable"));
            return;
        };
        if let Some(previous) = self.pages.logs.logs_state.job.take() {
            previous.0.cancelled.store(true, AtomicOrdering::Relaxed);
            self.tasks.cancel(TaskDomain::Logs, previous.0.id);
            self.tasks.complete(TaskDomain::Logs, previous.0.id);
        }
        let source = self.logs_document_source();
        let mut query = source.query;
        query.since = match source.time_filter {
            1 => Some(Utc::now() - chrono::Duration::hours(1)),
            2 => Some(Utc::now() - chrono::Duration::days(1)),
            3 => Some(Utc::now() - chrono::Duration::days(7)),
            _ => query.since,
        };
        let job_context = group.new_log_context(
            "ux.logs",
            "query",
            self.app.auth_session().map(|s| s.user_id.clone()),
        );
        let group = group.with_log_context(job_context.owner_id, job_context.operation_id);
        let root = storage.layout().logs_path.clone();
        let platform = self
            .settings_task_runtime
            .shared
            .platform
            .clone()
            .unwrap_or_else(|| Arc::from(platform::native_platform()));
        let shared = Arc::new(LogsJobShared {
            id: PageInstanceId::new().get(),
            cancelled: Arc::new(AtomicBool::new(false)),
            result: Mutex::new(None),
            worker: Mutex::new(None),
            background: self.pages.logs.logs_state.background_refresh,
        });
        self.pages.logs.logs_state.last_refresh = Some(Instant::now());
        let output = Arc::downgrade(&shared);
        let cancelled = shared.cancelled.clone();
        self.pages.logs.logs_state.revision = self.pages.logs.logs_state.revision.wrapping_add(1);
        let task = TaskId::new(format!("logs-query-{}", shared.id)).expect("unique logs task id");
        group.reap_finished();
        match group.spawn_thread(TaskSpec::one_shot(task), move || {
            let result = match &document {
                Some(selection) => {
                    LogsJobResult::Document(app::runtime_logs::prepare_log_document(
                        &root,
                        &query,
                        &access,
                        &selection,
                        platform.as_ref(),
                        &cancelled,
                    ))
                }
                None => LogsJobResult::Snapshot(app::runtime_logs::query_snapshot(
                    &root,
                    &query,
                    &access,
                    platform.as_ref(),
                    &cancelled,
                )),
            };
            if !cancelled.load(AtomicOrdering::Relaxed)
                && let Some(output) = output.upgrade()
                && let Ok(mut slot) = output.result.lock()
            {
                *slot = Some(result);
                drop(slot);
                platform::task_events::notify();
            }
        }) {
            Ok(worker) => {
                *shared.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
                let job = LogsJob(shared);
                self.register_logs_job(&job);
                self.pages.logs.logs_state.job = Some(job);
            }
            Err(error) => self.notify_page_error(i18n::msg!(
                "shell-cannot-start-logs-query-error",
                error = error.to_string()
            )),
        }
    }

    pub(in crate::session) fn logs_poll_timeout(
        &self,
        now: Instant,
        maximum: Duration,
    ) -> Duration {
        if self.active_screen() == ShellScreen::Logs
            && self.pages.logs.logs_state.job.is_none()
            && let Some(last) = self.pages.logs.logs_state.last_refresh
        {
            return maximum.min((last + Duration::from_secs(1)).saturating_duration_since(now));
        }
        maximum
    }

    pub(in crate::session) fn poll_logs_tasks(&mut self) -> bool {
        let mut changed = false;
        for id in self.pages.logs.ids() {
            changed |= self
                .with_page_context(id, |session| session.poll_logs_page())
                .unwrap_or(false);
        }
        changed
    }

    pub(in crate::session) fn drain_logs_for_shutdown(&mut self) {
        for id in self.pages.logs.ids() {
            if let Some(page) = self.pages.logs.get(id)
                && let Some(job) = &page.logs_state.job
            {
                job.0
                    .result
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .take();
            }
        }
    }

    fn register_logs_job(&mut self, job: &LogsJob) {
        let cancel = job.clone();
        let finished = job.clone();
        self.register_page_task(
            TaskDomain::Logs,
            job.0.id,
            TaskClass::Query,
            TaskControl::new(
                move || cancel.0.cancelled.store(true, AtomicOrdering::Relaxed),
                move || finished.finished(),
            ),
        );
    }

    fn poll_logs_page(&mut self) -> bool {
        let visible = self.pages.logs.selected_id() == Some(self.active_page_id());
        if visible && let Some(path) = self.pages.logs.logs_state.pending_document.take() {
            self.show_logs_document(path);
            return true;
        }
        if self.pages.logs.logs_state.job.as_ref().is_some_and(|job| {
            self.tasks.owner(TaskDomain::Logs, job.0.id)
                != self.pages.logs.selected_id().map(TaskOwner::Page)
        }) {
            self.pages.logs.logs_state.job = None;
            return true;
        }
        let stopped = self.pages.logs.logs_state.job.as_ref().is_some_and(|job| {
            job.0.worker.lock().ok().is_some_and(|worker| {
                worker
                    .as_ref()
                    .is_some_and(ManagedThreadHandle::is_finished)
            })
        });
        let result = self
            .pages
            .logs
            .logs_state
            .job
            .as_ref()
            .and_then(|job| job.0.result.lock().ok()?.take());
        let Some(result) = result else {
            if stopped {
                if let Some(job) = self.pages.logs.logs_state.job.take() {
                    self.tasks.complete(TaskDomain::Logs, job.0.id);
                }
                self.notify_page_error(i18n::msg!(
                    "shell-logs-worker-stopped-before-completing-the-request"
                ));
            }
            return self.poll_live_logs() || stopped;
        };
        let background = self
            .pages
            .logs
            .logs_state
            .job
            .as_ref()
            .is_some_and(|job| job.0.background);
        if let Some(job) = self.pages.logs.logs_state.job.take() {
            self.tasks.complete(TaskDomain::Logs, job.0.id);
        }
        match result {
            LogsJobResult::Snapshot(mut snapshot) => {
                let selected_id = self.logs_id_at(self.pages.logs.logs_state.selected);
                let top_id = self.logs_id_at(self.pages.logs.logs_state.scroll);
                let added = if background {
                    let old_status = self
                        .pages
                        .logs
                        .logs_state
                        .snapshot
                        .result
                        .file_status
                        .as_ref();
                    let current_status = snapshot.result.file_status.as_ref();
                    if old_status.zip(current_status).is_some_and(|(old, new)| {
                        old.identity != new.identity || old.length > new.length
                    }) {
                        snapshot
                            .result
                            .notices
                            .push(i18n::tr!("ui-logs-file-replaced"));
                        self.pages.logs.logs_state.snapshot.result.events.clear();
                    }
                    merge_live_events(&mut snapshot, &self.pages.logs.logs_state.snapshot)
                } else {
                    0
                };
                self.pages.logs.logs_state.snapshot = snapshot;
                self.update_log_records(added);
                self.apply_logs_sort();
                if background && self.pages.logs.model().following {
                    self.pages.logs.logs_state.selected = 0;
                    self.pages.logs.logs_state.scroll = 0;
                    self.pages.logs.logs_state.explicit_scroll = false;
                } else {
                    if let Some(index) = selected_id.and_then(|id| {
                        (0..self.logs_count())
                            .find(|index| self.logs_id_at(*index).as_ref() == Some(&id))
                    }) {
                        self.pages.logs.logs_state.selected = index;
                    }
                    if background
                        && let Some(index) = top_id.and_then(|id| {
                            (0..self.logs_count())
                                .find(|index| self.logs_id_at(*index).as_ref() == Some(&id))
                        })
                    {
                        self.pages.logs.logs_state.scroll = index;
                    }
                }
                self.pages.logs.logs_state.selected = self
                    .pages
                    .logs
                    .logs_state
                    .selected
                    .min(self.logs_count().saturating_sub(1));
                let result = &self.pages.logs.logs_state.snapshot.result;
                let mut feedback = Vec::new();
                if result.state != runtime_log::LogSourceState::Ready {
                    feedback.push(log_state_label(result.state));
                }
                if !result.notices.is_empty() {
                    feedback.push(
                        result
                            .notices
                            .iter()
                            .map(|notice| log_notice_label(notice))
                            .collect::<Vec<_>>()
                            .join("; "),
                    );
                }
                let mut notice = feedback.join(" — ");
                if let Some(health) =
                    ProcessWatchdog::global().map(|process| process.runtime_log_health())
                    && (health.dropped_events > 0 || health.write_failures > 0)
                {
                    notice = i18n::tr!(
                        "shell-arg1-writer-arg2-dropped-arg3-failuresarg4",
                        arg1 = notice,
                        arg2 = health.dropped_events,
                        arg3 = health.write_failures,
                        arg4 = health
                            .last_error
                            .map(|error| format!(" ({error})"))
                            .unwrap_or_default()
                    );
                }
                let failed = matches!(
                    result.state,
                    LogSourceState::PermissionDenied
                        | LogSourceState::Unavailable
                        | LogSourceState::Unsupported
                );
                let previous = &mut self.pages.logs.logs_state.last_notice;
                let notice = (!notice.is_empty()).then_some(notice);
                if !background || *previous != notice {
                    *previous = notice.clone();
                    match notice {
                        Some(message) if failed => self.notify_page_error(message),
                        Some(message) => self.notify_status(message),
                        None => self.notify_status(i18n::msg!("app-logs-name")),
                    }
                }
            }
            LogsJobResult::Document(Ok(path)) => {
                if visible {
                    self.show_logs_document(path);
                } else {
                    self.pages.logs.logs_state.pending_document = Some(path);
                }
            }
            LogsJobResult::Document(Err(error)) => {
                self.pages.logs.logs_state.refreshing_editor = false;
                if visible && self.active_screen() == ShellScreen::Editor {
                    self.report_editor_error(error);
                } else {
                    self.notify_page_error(error);
                }
            }
        }
        true
    }

    fn show_logs_document(&mut self, path: PathBuf) {
        if self.active_screen() == ShellScreen::Logs {
            let source = self.logs_document_source();
            if self.route_window_launch(WindowLaunch::EditorReport {
                path: path.as_os_str().to_owned(),
                log: true,
                source: Some(source.clone()),
            }) {
                return;
            }
            match self.open_diagnostics_editor(EditorReloadPolicy::Log { path: path.clone() }) {
                Ok(()) => self.set_logs_editor_snapshot(path, source),
                Err(error) => self.notify_page_error(error),
            }
        } else if self.active_screen() == ShellScreen::Editor
            && self.pages.logs.logs_state.refreshing_editor
        {
            if let Some(session) = self.pages.editor.editor_read_session.as_mut() {
                session.reload = EditorReloadPolicy::Log { path: path.clone() };
            }
            self.pages.logs.logs_state.editor_snapshot = Some(path);
            self.pages.logs.logs_state.refreshing_editor = false;
            self.reload_log_editor_file();
        }
    }

    pub(in crate::session) fn set_logs_editor_snapshot(
        &mut self,
        path: PathBuf,
        source: LogsDocumentSource,
    ) {
        self.pages.logs.logs_state = LogsUiState {
            last_document: source.selection.clone(),
            editor_source: Some(source),
            editor_snapshot: Some(path),
            ..LogsUiState::default()
        };
    }

    fn logs_id_at(&self, index: usize) -> Option<String> {
        self.pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .get(index)
            .map(|event| event.event_id.clone())
    }
    fn logs_count(&self) -> usize {
        self.pages.logs.logs_state.snapshot.result.events.len()
    }
    pub(super) fn logs_main_area(&self) -> Option<Rect> {
        match self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1)) {
            ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => Some(main),
        }
    }
    fn logs_move(&mut self, delta: isize) {
        self.pause_log_following();
        self.pages.logs.logs_state.selected = self
            .pages
            .logs
            .logs_state
            .selected
            .saturating_add_signed(delta)
            .min(self.logs_count().saturating_sub(1));
        self.pages.logs.logs_state.explicit_scroll = false;
    }
    fn logs_open_selected(&mut self) {
        self.logs_event(Event::OpenEvents);
    }
    fn logs_open_folder(&mut self) {
        let platform = self
            .settings_task_runtime
            .shared
            .platform
            .clone()
            .unwrap_or_else(|| Arc::from(platform::native_platform()));
        self.open_diagnostics_logs_in_explorer(platform.as_ref());
    }
    pub(in crate::session) fn refresh_logs_editor_snapshot(&mut self) -> bool {
        let matches = self
            .pages
            .editor
            .editor_read_session
            .as_ref()
            .is_some_and(|session| {
                self.pages.logs.logs_state.editor_snapshot.as_deref() == Some(session.reload.path())
            });
        if !matches {
            return false;
        }
        let Some(selection) = self.pages.logs.logs_state.last_document.clone() else {
            return false;
        };
        if self.pages.logs.logs_state.job.is_none() {
            self.pages.logs.logs_state.refreshing_editor = true;
            self.request_logs_job(Some(selection));
            self.notify_status(i18n::msg!("shell-refreshing-log-query"));
        }
        true
    }
    fn logs_set_category(&mut self, category: ui::LogsCategory) {
        self.logs_event(Event::Source(match category {
            ui::LogsCategory::Linux => Source::Linux,
            ui::LogsCategory::Ux => Source::Ux,
        }));
    }
    fn activate_logs_control(&mut self, target: ui::LogsHitTarget) {
        match target {
            ui::LogsHitTarget::Category(category) => {
                self.pages.logs.logs_state.detail_scroll = 0;
                self.logs_set_category(category);
            }
            ui::LogsHitTarget::Refresh => self.logs_event(Event::Refresh),
            ui::LogsHitTarget::Open => self.logs_open_selected(),
            ui::LogsHitTarget::OpenFolder => self.logs_open_folder(),
            ui::LogsHitTarget::FilterLevel => self.logs_event(Event::NextLevel),
            ui::LogsHitTarget::FilterModule => self.logs_event(Event::NextModule),
            ui::LogsHitTarget::FilterTime => self.logs_event(Event::NextTime),
            ui::LogsHitTarget::Follow => self.logs_follow_control(),
            ui::LogsHitTarget::Expert => {
                self.pages.logs.logs_state.expert_open = !self.pages.logs.logs_state.expert_open;
                self.pages.logs.logs_state.expert_focus = None;
            }
            ui::LogsHitTarget::More => {
                self.cancel_logs_pointer_gesture();
                self.pages.logs.logs_state.more_selected = Some(0);
            }
            ui::LogsHitTarget::CloseMore => self.pages.logs.logs_state.more_selected = None,
            ui::LogsHitTarget::Filters => self.logs_open_filter_form(),
            ui::LogsHitTarget::FormApply => self.logs_apply_filter_form(),
            ui::LogsHitTarget::FormCancel => self.pages.logs.logs_state.filter_form = None,
            ui::LogsHitTarget::FormField(index) => {
                if let Some(form) = self.pages.logs.logs_state.filter_form.as_mut() {
                    form.selected = index;
                    form.activate_field(index);
                }
            }
            ui::LogsHitTarget::ClearFilters => self.logs_event(Event::Clear),
            ui::LogsHitTarget::RelatedIncident | ui::LogsHitTarget::RelatedEvents => {
                if let Some(id) = self.logs_id_at(self.pages.logs.logs_state.selected) {
                    self.logs_event(if target == ui::LogsHitTarget::RelatedIncident {
                        Event::OpenIncident(id)
                    } else {
                        Event::Related(id)
                    });
                }
            }
            _ => {}
        }
    }

    fn poll_live_logs(&mut self) -> bool {
        if self.active_screen() == ShellScreen::Logs
            && self.pages.logs.selected_id() == Some(self.active_page_id())
            && self.pages.logs.logs_state.job.is_none()
            && self
                .pages
                .logs
                .logs_state
                .last_refresh
                .is_some_and(|time| time.elapsed() >= Duration::from_secs(1))
        {
            self.pages.logs.logs_state.background_refresh = true;
            self.request_logs_job(None);
            self.pages.logs.logs_state.background_refresh = false;
            return true;
        }
        false
    }
    fn logs_restore_event_order(&mut self) {
        let sort_key = self.logs_sort_key();
        self.pages.common.table_sorts.remove(&sort_key);
        self.pages
            .logs
            .logs_state
            .snapshot
            .result
            .events
            .sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        self.update_log_records(0);
    }
    fn logs_follow_control(&mut self) {
        self.logs_event(Event::Follow(!self.pages.logs.model().following));
    }

    fn logs_open_filter_form(&mut self) {
        self.logs_event(Event::EditFilters);
    }

    fn logs_apply_filter_form(&mut self) {
        let Some(form) = self.pages.logs.logs_state.filter_form.as_ref() else {
            return;
        };
        let value = |id: &str| {
            form.fields
                .iter()
                .find(|field| field.id == id)
                .map(|field| field.value.trim())
                .filter(|text| !text.is_empty())
                .map(String::from)
        };
        let filters = Filters {
            source: Source::Linux,
            unit: value("unit"),
            scope: Some(value("scope").unwrap_or_default()),
            boot: value("boot"),
            invocation: value("invocation"),
            file: value("file").map(PathBuf::from),
            ..Default::default()
        };
        self.logs_event(Event::Apply(filters));
    }

    fn logs_handle_filter_key(&mut self, key: &KeyInput) {
        self.handle_logs_form_input(InputEvent::Key(key.clone()));
    }

    pub(in crate::session) fn handle_logs_form_input(&mut self, event: InputEvent) {
        let main = self.touch_main();
        let Some(form) = self.pages.logs.logs_state.filter_form.as_mut() else {
            return;
        };
        let event = form.handle_event(event, main);
        self.logs_filter_event(event);
    }

    fn logs_filter_event(&mut self, event: ui::components::FormEvent) {
        match event {
            ui::components::FormEvent::Action(ui::components::FormAction::Submit) => {
                self.logs_apply_filter_form()
            }
            ui::components::FormEvent::Action(ui::components::FormAction::Cancel) => {
                self.pages.logs.logs_state.filter_form = None
            }
            _ => {}
        }
    }

    pub(in crate::session) fn logs_local_back(
        &self,
        escape: &KeyInput,
    ) -> Option<(workspace_protocol::BackAction, (RoutedTarget, ShellCommand))> {
        let state = &self.pages.logs.logs_state;
        (state.expert_open && state.expert_focus.is_some()).then(|| {
            (
                workspace_protocol::BackAction::Cancel,
                (
                    RoutedTarget::Component(ShellComponent::Logs),
                    ShellCommand::LogsKey(escape.clone()),
                ),
            )
        })
    }

    pub(in crate::session) fn handle_logs_key(&mut self, key: &KeyInput) {
        if !key.phase.is_press_like() {
            return;
        }
        if self.pages.logs.logs_state.filter_form.is_some() {
            self.logs_handle_filter_key(key);
            return;
        }
        use crate::process_host::registry::Entry;
        use tundra_sdk::help::Key;
        let shortcut = match key.key {
            InputKey::Enter => Some(Key::Enter),
            InputKey::F(n) => Some(Key::function(n)),
            InputKey::Left => Some(Key::Left),
            InputKey::Right => Some(Key::Right),
            _ => key.shortcut(),
        };
        let action = shortcut.and_then(|k| Entry::Logs.command(k));
        if let Some(selected) = self.pages.logs.logs_state.more_selected {
            if key.has_non_shift_modifier() {
                return;
            }
            let controls = ui::logs_more_controls();
            match key.key {
                _ if (key.key == InputKey::Escape || action == Some("more"))
                    && key.phase == InputPhase::Press =>
                {
                    self.pages.logs.logs_state.more_selected = None
                }
                InputKey::Up | InputKey::BackTab => self.logs_move_more_selection(-1, true),
                InputKey::Down | InputKey::Tab => self.logs_move_more_selection(1, true),
                InputKey::Home => {
                    self.pages.logs.logs_state.more_selected =
                        Some(controls.len().saturating_sub(1));
                    self.logs_move_more_selection(1, true);
                }
                InputKey::End => {
                    self.pages.logs.logs_state.more_selected = Some(0);
                    self.logs_move_more_selection(-1, true);
                }
                InputKey::Enter | InputKey::Space | InputKey::Char(' ')
                    if key.phase == InputPhase::Press =>
                {
                    if let Some((target, _)) = controls.get(selected)
                        && ui::logs_control_enabled(&self.to_logs_view_model(), *target)
                    {
                        let target = *target;
                        self.pages.logs.logs_state.more_selected = None;
                        self.activate_logs_control(target);
                    }
                }
                _ => {}
            }
            return;
        }
        if !key.has_non_shift_modifier() && self.pages.logs.logs_state.expert_open {
            let controls = ui::logs_expert_controls();
            let focus = self.pages.logs.logs_state.expert_focus;
            if matches!(key.key, InputKey::Tab | InputKey::BackTab) {
                let reverse = key.key == InputKey::BackTab || key.modifiers.shift;
                self.pages.logs.logs_state.expert_focus = match focus {
                    None => Some(if reverse { controls.len() - 1 } else { 0 }),
                    Some(0) if reverse => None,
                    Some(index) if !reverse && index + 1 == controls.len() => None,
                    Some(index) => Some(if reverse { index - 1 } else { index + 1 }),
                };
                return;
            }
            if let Some(index) = focus {
                match key.key {
                    InputKey::Left | InputKey::Up => {
                        self.pages.logs.logs_state.expert_focus = Some(index.saturating_sub(1));
                        return;
                    }
                    InputKey::Right | InputKey::Down => {
                        self.pages.logs.logs_state.expert_focus =
                            Some((index + 1).min(controls.len() - 1));
                        return;
                    }
                    InputKey::Escape => {
                        self.pages.logs.logs_state.expert_focus = None;
                        return;
                    }
                    InputKey::Enter | InputKey::Space | InputKey::Char(' ') => {
                        let target = controls[index].0;
                        if key.phase == InputPhase::Press
                            && ui::logs_control_enabled(&self.to_logs_view_model(), target)
                        {
                            self.activate_logs_control(target);
                        }
                        return;
                    }
                    _ => {}
                }
            }
        }
        let detail_navigation = (key.modifiers.shift || key.modifiers.is_control())
            && !key.modifiers.alt
            && !key.modifiers.super_key
            && !key.modifiers.hyper
            && !key.modifiers.meta
            && matches!(key.key, InputKey::PageUp | InputKey::PageDown);
        if key.has_non_shift_modifier() && !detail_navigation {
            return;
        }
        let control = match action {
            Some("open") => Some(ui::LogsHitTarget::Open),
            Some("refresh") => Some(ui::LogsHitTarget::Refresh),
            Some("level") => Some(ui::LogsHitTarget::FilterLevel),
            Some("module") => Some(ui::LogsHitTarget::FilterModule),
            Some("time") => Some(ui::LogsHitTarget::FilterTime),
            Some("clear") => Some(ui::LogsHitTarget::ClearFilters),
            Some("follow") => Some(ui::LogsHitTarget::Follow),
            Some("expert") => Some(ui::LogsHitTarget::Expert),
            Some("more") => Some(ui::LogsHitTarget::More),
            Some("filter") => Some(ui::LogsHitTarget::Filters),
            Some("folder") => Some(ui::LogsHitTarget::OpenFolder),
            Some("incident") => Some(ui::LogsHitTarget::RelatedIncident),
            Some("events") => Some(ui::LogsHitTarget::RelatedEvents),
            _ => None,
        };
        if let Some(control) = control {
            if key.phase == InputPhase::Press
                && ui::logs_control_enabled(&self.to_logs_display_model(), control)
            {
                self.activate_logs_control(control);
            }
            return;
        }
        if key.phase != InputPhase::Press && key.key == InputKey::Escape {
            return;
        }
        if key.key == InputKey::Escape {
            self.cancel_logs_pointer_gesture();
        }
        if detail_navigation {
            self.pages.logs.logs_state.detail_scroll = self
                .pages
                .logs
                .logs_state
                .detail_scroll
                .saturating_add_signed(if key.key == InputKey::PageUp { -5 } else { 5 });
            return;
        }
        if matches!(
            key.key,
            InputKey::Up
                | InputKey::Down
                | InputKey::PageUp
                | InputKey::PageDown
                | InputKey::Home
                | InputKey::End
        ) {
            self.pages.logs.logs_state.detail_scroll = 0;
        }
        match key.key {
            InputKey::Escape => {
                self.pages.logs.logs_state.job = None;
                self.pages.logs.logs_state.scrollbar_grab = None;
                self.return_from_screen(ShellScreen::Logs);
            }
            _ if action == Some("source") => {
                self.logs_set_category(if self.logs_category() == ui::LogsCategory::Ux {
                    ui::LogsCategory::Linux
                } else {
                    ui::LogsCategory::Ux
                })
            }
            InputKey::Up => self.logs_move(-1),
            InputKey::Down => self.logs_move(1),
            InputKey::PageUp => self.logs_move(-10),
            InputKey::PageDown => self.logs_move(10),
            InputKey::Home => self.logs_event(Event::Follow(true)),
            InputKey::End => {
                self.pages.logs.logs_state.selected = self.logs_count().saturating_sub(1);
                self.pages.logs.logs_state.explicit_scroll = false;
                self.pause_log_following();
            }
            _ => {}
        }
    }
    pub(in crate::session) fn to_logs_view_model(&self) -> ui::LogsViewModel {
        self.logs_view_model(true)
    }

    pub(in crate::session) fn to_logs_display_model(&self) -> ui::LogsViewModel {
        self.logs_view_model(false)
    }

    fn logs_view_model(&self, all_details: bool) -> ui::LogsViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let timezone = self
            .app
            .snapshot()
            .clock_timezone_id
            .and_then(|timezone| timezone.parse::<chrono_tz::Tz>().ok());
        let state = &self.pages.logs.logs_state;
        let page = self.pages.logs.model();
        let system = matches!(
            self.logs_access(),
            Some(LogAccess::Admin | LogAccess::OsUser)
        );
        let diagnostics = ui::DiagnosticsViewModel {
            list_window_start: state.scroll,
            list_window_is_explicit: state.explicit_scroll,
            can_view_details: self.logs_access().is_some(),
            scanning: state.job.is_some(),
            ..Default::default()
        };
        ui::LogsViewModel {
            show_title: self.window_owner != WindowOwner::App(WindowApplication::Logs),
            category: self.logs_category(),
            sort: self
                .pages
                .common
                .table_sorts
                .get(&self.logs_sort_key())
                .copied(),
            diagnostics,
            events: page
                .records
                .iter()
                .zip(&state.snapshot.result.events)
                .enumerate()
                .map(|(index, (record, event))| {
                    let include_detail = all_details || index == state.selected;
                    ui::LogsEventViewModel {
                        id: record.id.clone(),
                        timestamp: if include_detail {
                            event.timestamp.to_rfc3339()
                        } else {
                            String::new()
                        },
                        time_label: timezone
                            .map(|timezone| {
                                event
                                    .timestamp
                                    .with_timezone(&timezone)
                                    .format("%H:%M:%S")
                                    .to_string()
                            })
                            .unwrap_or_else(|| {
                                event
                                    .timestamp
                                    .with_timezone(&chrono::Local)
                                    .format("%H:%M:%S")
                                    .to_string()
                            }),
                        level: log_level_label(event.level),
                        status: match record.level {
                            Level::Critical | Level::Error => ui::DiagnosticsStatus::Fail,
                            Level::Warning => ui::DiagnosticsStatus::Warning,
                            _ => ui::DiagnosticsStatus::Pass,
                        },
                        module: record.module.clone(),
                        operation: record.operation.clone(),
                        summary: record.summary.clone(),
                        detail: if include_detail {
                            serde_event_detail(event)
                        } else {
                            String::new()
                        },
                        incident_id: record.incident.clone(),
                    }
                })
                .collect(),
            selected_event: state.selected,
            scroll_offset: state.scroll,
            detail_scroll: state.detail_scroll,
            linux_available: cfg!(target_os = "linux"),
            can_view_system: system,
            loading: state.job.as_ref().is_some_and(|job| !job.0.background),
            following: page.following,
            new_events: page.unread,
            expert_open: state.expert_open,
            expert_focus: state.expert_focus,
            more_selected: state.more_selected,
            filter_form: state.filter_form.clone(),
            selected_file: page.filters.file.is_some(),
            level_filter: self.language.render_text(&page.level_filter),
            filter_summary: self.language.render_text(&page.summary),
        }
    }
}

fn log_level_label(level: LogLevel) -> String {
    i18n::tr!(match level {
        LogLevel::Trace => "ui-logs-level-trace",
        LogLevel::Debug => "ui-logs-level-debug",
        LogLevel::Info => "ui-logs-level-info",
        LogLevel::Warning => "ui-logs-level-warning",
        LogLevel::Error => "ui-logs-level-error",
        LogLevel::Critical => "ui-logs-level-critical",
    })
}

fn log_state_label(state: runtime_log::LogSourceState) -> String {
    i18n::tr!(match state {
        runtime_log::LogSourceState::Ready => "ui-logs-state-ready",
        runtime_log::LogSourceState::Partial => "ui-logs-state-partial",
        runtime_log::LogSourceState::PermissionDenied => "ui-logs-state-permission",
        runtime_log::LogSourceState::Unavailable => "ui-logs-state-unavailable",
        runtime_log::LogSourceState::Unsupported => "ui-logs-state-unsupported",
        runtime_log::LogSourceState::Cancelled => "ui-logs-state-cancelled",
    })
}
fn log_notice_label(notice: &str) -> String {
    let key = match notice {
        "The log file is missing. Check the path or wait for rotation to finish." => {
            "ui-logs-file-missing"
        }
        "Log access denied. Check the file permissions." => "ui-logs-file-denied",
        "The log file could not be read. Check the file and refresh." => "ui-logs-file-unreadable",
        "Showing a bounded tail of the file. Earlier records remain in the log file." => {
            "ui-logs-file-tail"
        }
        "The log file was replaced. Refresh to read the new file." => "ui-logs-file-replaced",
        "Raw file records have no parsed event time or level. Clear event filters to inspect the file." => {
            "ui-logs-file-unparsed"
        }
        "Permission denied reading the system journal" => "ui-logs-journal-denied",
        _ => return notice.to_string(),
    };
    i18n::tr!(key)
}

fn merge_live_events(new: &mut LogsSnapshot, old: &LogsSnapshot) -> usize {
    use std::collections::HashSet;
    const BUFFER: usize = 1000;
    let existing: HashSet<_> = old
        .result
        .events
        .iter()
        .map(|event| event.event_id.as_str())
        .collect();
    let added = new
        .result
        .events
        .iter()
        .filter(|event| !existing.contains(event.event_id.as_str()))
        .count();
    let mut seen: HashSet<_> = new
        .result
        .events
        .iter()
        .map(|event| event.event_id.clone())
        .collect();
    let offsets: HashSet<_> = new
        .result
        .events
        .iter()
        .filter(|event| event.event_id.starts_with("file:"))
        .filter_map(|event| {
            event
                .event_id
                .rsplit_once(':')
                .map(|(offset, _)| offset.to_string())
        })
        .collect();
    for event in &old.result.events {
        if event.event_id.starts_with("file:")
            && event
                .event_id
                .rsplit_once(':')
                .is_some_and(|(offset, _)| offsets.contains(offset))
        {
            continue;
        }
        if seen.insert(event.event_id.clone()) {
            new.result.events.push(event.clone());
        }
    }
    new.result
        .events
        .sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    if new.result.events.len() > BUFFER {
        new.result.events.truncate(BUFFER);
        new.result.truncated = true;
        new.result.notices.push(i18n::tr!("ui-logs-buffer-limited"));
    }
    added
}

fn serde_event_detail(event: &runtime_log::RuntimeLogEvent) -> String {
    format!(
        "Run: {}\n{}\nTask: {}\nPhase: {:?}\nCode: {} / OS {:?}\nReason chain: {}\nSource: {}\nTarget: {}\nCount: {} / retries {}{}",
        event.context.run_id.as_deref().unwrap_or("—"),
        i18n::tr!(
            "ui-logs-operation-id",
            id = event.context.operation_id.as_deref().unwrap_or("—")
        ),
        event.context.task_id.as_deref().unwrap_or("—"),
        event.phase,
        event.error_code.as_deref().unwrap_or("—"),
        event.os_error_code,
        event.error_chain.join(" → "),
        event
            .source_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        event
            .target_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        event.repeat_count,
        event.retry_count,
        event
            .timestamp_note
            .as_ref()
            .map(|note| format!("\nTime note: {note}"))
            .unwrap_or_default()
    )
}

impl ShellSession {
    pub(in crate::session) fn operation_log_context(
        &self,
        module: &str,
        operation: &str,
    ) -> runtime_log::LogContext {
        let mut context = ProcessWatchdog::global()
            .map(|process| process.log_context(module, operation))
            .unwrap_or_default();
        context.operation_id = ProcessWatchdog::global().map(|p| p.new_log_operation_id());
        context.app = "shell".into();
        context.module = module.into();
        context.operation = operation.into();
        context.owner_id = self
            .app
            .auth_session()
            .map(|session| session.user_id.clone());
        context
    }
    pub(in crate::session) fn save_settings_config_logged(
        &self,
        storage: &StorageManager,
        config: &storage::StorageConfig,
    ) -> Result<(), storage::StorageError> {
        let started = runtime_log::RuntimeLogEvent::new(
            self.operation_log_context("ux.settings", "save_configuration"),
            runtime_log::LogLevel::Info,
            runtime_log::LogPhase::Started,
            "Saving configuration",
        );
        let context = started.context.clone();
        record_shell_runtime_event(started);
        let result = storage.save_config(config);
        let mut event = runtime_log::RuntimeLogEvent::new(
            context,
            if result.is_ok() {
                runtime_log::LogLevel::Info
            } else {
                runtime_log::LogLevel::Error
            },
            if result.is_ok() {
                runtime_log::LogPhase::Succeeded
            } else {
                runtime_log::LogPhase::Failed
            },
            "Configuration save result",
        );
        if let Err(error) = &result {
            event.error_code = Some("UX_CONFIG_SAVE_FAILED".into());
            watchdog::capture_error(&mut event, error);
        }
        record_shell_runtime_event(event);
        result
    }
}

pub(in crate::session) fn record_shell_runtime_event(event: runtime_log::RuntimeLogEvent) {
    if let Some(process) = ProcessWatchdog::global() {
        if let Ok(app) = process.register_app(shell_watchdog_descriptor()) {
            app.record_log(event);
        } else {
            process.record_log(event);
        }
    } else {
        runtime_log::record(event);
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/logs/tests.rs"]
mod tests;

mod touch;
