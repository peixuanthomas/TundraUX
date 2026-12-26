use super::{SessionProfile, client_jobs::ServiceJobs};
use crate::process_host::WorkerConnection;
use file_service::{
    ExplorerClipboard, ExplorerError, ExplorerSharedOperations, ExplorerSharedRequest,
    ExplorerSharedSnapshot,
};
use serde::{Serialize, de::DeserializeOwned};
use std::cell::RefCell;
use std::io;
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use workspace_protocol::{
    FileOperationStatus, ServiceDomain, ServiceError, ServiceOperation, ServiceSessionSnapshot,
    ServiceValue, SessionId, WorkerId, WorkerRole,
};

static CLIENT: OnceLock<Arc<SessionServicesClient>> = OnceLock::new();
thread_local! {
    static CURRENT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

struct Context {
    client: Arc<SessionServicesClient>,
    authorization: Option<u64>,
}

pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
pub(super) type Reply = Result<ServiceValue, ServiceError>;

#[derive(Clone, Copy)]
pub(super) enum RequestMode {
    Async,
    Blocking { deadline: Instant, refresh: bool },
    ReserveFiles,
    FinishFiles,
}

pub(super) struct Request {
    pub operation: ServiceOperation,
    pub completion: Completion,
}

pub(super) struct Completion {
    pub mode: RequestMode,
    reply: mpsc::SyncSender<Reply>,
    ready: Arc<AtomicBool>,
    // Keep the component's activity alive until its last queued operation has run.
    _component: Option<Arc<Component>>,
}

impl Completion {
    pub(super) fn refresh_snapshot(&self) -> bool {
        !matches!(self.mode, RequestMode::Blocking { refresh: false, .. })
    }

    pub(super) fn finish(self, result: Reply) {
        let _ = self.reply.send(result);
        if self.refresh_snapshot() {
            self.ready.store(true, Ordering::Release);
            crate::process_host::event_loop::wake();
        }
    }
}

pub(super) struct SnapshotState {
    pub snapshot: Arc<ServiceSessionSnapshot>,
    pub component_view: Option<Arc<ServiceSessionSnapshot>>,
    pub failed: bool,
}

#[derive(Default)]
pub(super) struct Shared {
    pub snapshot: Mutex<Option<SnapshotState>>,
    pub generation: AtomicU64,
    pub system_refresh: AtomicBool,
    pub released_components: Mutex<Vec<SessionId>>,
}

struct Component {
    id: SessionId,
    session_id: Option<String>,
    shared: Arc<Shared>,
}

impl Drop for Component {
    fn drop(&mut self) {
        self.shared
            .released_components
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(self.id);
    }
}

#[derive(Default)]
pub(crate) struct SyncState {
    pub auth: Option<(u64, Option<identity::AuthSession>)>,
    pub profile: Option<(u64, SessionProfile)>,
    pub system_revision: u64,
    pub files_revision: Option<(u64, u64)>,
    pub home_revision: Option<u64>,
    pub published_system_revision: Option<u64>,
    pub pending_system_revision: Option<u64>,
    pub system_active: bool,
    pub pending_authorization: bool,
    pub pending_profile: bool,
}

struct Connection {
    worker: WorkerId,
    commands: Mutex<tokio::sync::mpsc::Sender<Request>>,
    shared: Arc<Shared>,
    jobs: Option<ServiceJobs>,
    _rpc: Option<watchdog::OwnedTask<()>>,
}

#[derive(Default)]
struct FileCache {
    version: Option<(u64, u64)>,
    pending: Option<mpsc::Receiver<Reply>>,
    clipboard: Option<ExplorerClipboard>,
}

pub(crate) struct SessionServicesClient {
    connection: Arc<Connection>,
    component: Option<Arc<Component>>,
    observed: AtomicU64,
    ready: Arc<AtomicBool>,
    input_effect_submitted: AtomicU64,
    input_effect_completed: Mutex<InputEffectCompletions>,
    files: Mutex<FileCache>,
    pub sync: Mutex<SyncState>,
    pub(crate) completions: Mutex<Vec<crate::session::services_client::PendingWrite>>,
}

#[derive(Default)]
struct InputEffectCompletions {
    watermark: u64,
    pending: std::collections::BTreeSet<u64>,
}

impl std::fmt::Debug for SessionServicesClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionServicesClient")
            .field("worker", &self.connection.worker)
            .field(
                "component",
                &self.component.as_ref().map(|component| component.id),
            )
            .finish_non_exhaustive()
    }
}

impl SessionServicesClient {
    fn new(connection: Arc<Connection>, component: Option<Arc<Component>>) -> Arc<Self> {
        Arc::new(Self {
            connection,
            component,
            observed: AtomicU64::new(0),
            ready: Arc::new(AtomicBool::new(false)),
            input_effect_submitted: AtomicU64::new(0),
            input_effect_completed: Mutex::new(InputEffectCompletions::default()),
            files: Mutex::new(FileCache::default()),
            sync: Mutex::new(SyncState::default()),
            completions: Mutex::new(Vec::new()),
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(snapshot: ServiceSessionSnapshot) -> Arc<Self> {
        Self::for_test_with_replies(snapshot).0
    }

    #[cfg(test)]
    pub(crate) fn for_test_with_replies(
        snapshot: ServiceSessionSnapshot,
    ) -> (Arc<Self>, impl FnMut(Reply)) {
        let (client, mut requests) = Self::test_connection(snapshot, WorkerRole::App(SessionId(1)));
        (client, move |reply| {
            requests.try_recv().unwrap().completion.finish(reply)
        })
    }

    #[cfg(test)]
    fn test_connection(
        snapshot: ServiceSessionSnapshot,
        role: WorkerRole,
    ) -> (Arc<Self>, tokio::sync::mpsc::Receiver<Request>) {
        let (commands, receiver) = tokio::sync::mpsc::channel(64);
        let shared = Arc::new(Shared::default());
        super::client_worker::publish(&shared, snapshot);
        let connection = Arc::new(Connection {
            worker: WorkerId {
                run: workspace_protocol::RunId(1),
                role,
                generation: workspace_protocol::ProcessGeneration(1),
            },
            commands: Mutex::new(commands),
            jobs: None,
            _rpc: None,
            shared,
        });
        (Self::new(connection, None), receiver)
    }

    #[cfg(test)]
    pub(crate) fn refresh_for_test(&self, snapshot: Option<ServiceSessionSnapshot>) {
        match snapshot {
            Some(snapshot) => super::client_worker::publish(&self.connection.shared, snapshot),
            None => super::client_worker::failed(&self.connection.shared),
        }
    }

    pub(crate) fn connect(connection: &'static WorkerConnection) -> io::Result<Arc<Self>> {
        let (commands, receiver) = tokio::sync::mpsc::channel(64);
        let shared = Arc::new(Shared::default());
        let (ready, initial) = mpsc::sync_channel(1);
        let process = watchdog::ProcessWatchdog::current()
            .ok_or_else(|| io::Error::other("workspace services require a process watchdog"))?;
        let owner = process
            .register_app(watchdog::AppDescriptor::new(
                watchdog::AppId::from_static("session-services-client"),
                "Tundra shared service operations",
                env!("CARGO_PKG_VERSION"),
                watchdog::AppCriticality::Optional,
            ))
            .map_err(io::Error::other)?;
        let jobs = ServiceJobs::start(&owner)?;
        let rpc = watchdog::OwnedTask::spawn_on(
            crate::process_host::event_loop::runtime().handle(),
            super::client_worker::run(connection, receiver, shared.clone(), ready),
        );
        initial
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| service_error(ServiceError::Unavailable))??;
        let connection = Arc::new(Connection {
            worker: connection.worker(),
            commands: Mutex::new(commands),
            shared,
            jobs: Some(jobs),
            _rpc: Some(rpc),
        });
        Ok(Self::new(connection, None))
    }

    pub(crate) fn install(self: &Arc<Self>) {
        if let Ok(paths) = platform::native_platform().app_paths() {
            storage::install_session_config_store(
                storage::StorageLayout::from_app_paths(&paths).config_path,
                self.clone(),
            );
        }
        file_service::install_shared_explorer_operations(self.clone());
        let _ = CLIENT.set(self.clone());
    }

    pub(crate) fn current() -> Option<Arc<Self>> {
        CURRENT
            .with_borrow(|context| context.as_ref().map(|context| context.client.clone()))
            .or_else(|| CLIENT.get().cloned())
    }

    // Storage and file services keep the process-wide client installed at startup.
    fn scoped<T>(&self, work: impl FnOnce(&Self) -> T) -> T {
        if self.is_shell()
            && let Some(client) = Self::current()
        {
            work(&client)
        } else {
            work(self)
        }
    }

    pub(crate) fn with_current<T>(self: &Arc<Self>, work: impl FnOnce() -> T) -> T {
        self.with_context(None, work)
    }

    fn with_context<T>(
        self: &Arc<Self>,
        authorization: Option<u64>,
        work: impl FnOnce() -> T,
    ) -> T {
        struct Restore(Option<Context>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.set(self.0.take());
            }
        }

        let _restore = Restore(CURRENT.replace(Some(Context {
            client: self.clone(),
            authorization,
        })));
        work()
    }

    pub(crate) fn is_shell(&self) -> bool {
        self.connection.worker.role == WorkerRole::Shell && self.component.is_none()
    }

    pub(crate) fn for_component(self: &Arc<Self>, id: SessionId) -> io::Result<Arc<Self>> {
        if !self.is_shell() {
            return Err(service_error(ServiceError::Forbidden));
        }
        let (_, failed, snapshot) = self.snapshot()?;
        if failed {
            return Err(service_error(ServiceError::Unavailable));
        }
        let (_, auth) = Self::decode::<Option<identity::AuthSession>>(&snapshot.authorization)?;
        let component = Arc::new(Component {
            id,
            session_id: auth.map(|auth| auth.session_id),
            shared: self.connection.shared.clone(),
        });
        Ok(Self::new(self.connection.clone(), Some(component)))
    }

    pub(crate) fn snapshot(&self) -> io::Result<(u64, bool, Arc<ServiceSessionSnapshot>)> {
        self.snapshot_view(false)
    }

    pub(crate) fn snapshot_for_update(&self) -> io::Result<(bool, Arc<ServiceSessionSnapshot>)> {
        self.ready.store(false, Ordering::Release);
        let (generation, failed, snapshot) = self.snapshot_view(true)?;
        self.observed.store(generation, Ordering::Release);
        Ok((failed, snapshot))
    }

    fn snapshot_view(
        &self,
        for_update: bool,
    ) -> io::Result<(u64, bool, Arc<ServiceSessionSnapshot>)> {
        let shared = &self.connection.shared;
        let mut state = shared
            .snapshot
            .lock()
            .map_err(|_| service_error(ServiceError::Unavailable))?;
        let state = state
            .as_mut()
            .ok_or_else(|| service_error(ServiceError::Unavailable))?;
        let expected = CURRENT
            .with_borrow(|context| context.as_ref().and_then(|context| context.authorization));
        if let Some(expected) = expected
            && state
                .snapshot
                .authorization
                .as_ref()
                .map(|auth| auth.revision)
                != Ok(expected)
        {
            return Err(service_error(ServiceError::Forbidden));
        }
        let generation = shared.generation.load(Ordering::Acquire);
        let snapshot = if let Some(component) = &self.component {
            let (revision, auth) =
                Self::decode::<Option<identity::AuthSession>>(&state.snapshot.authorization)?;
            if auth.as_ref().map(|auth| &auth.session_id) != component.session_id.as_ref() {
                // An expired view must close normally, without seeing the next user's data.
                if for_update {
                    return Ok((
                        generation,
                        state.failed,
                        Arc::new(super::state::expired_session(revision)),
                    ));
                }
                return Err(service_error(ServiceError::Forbidden));
            }
            state.component_view.get_or_insert_with(|| {
                let mut view = state.snapshot.as_ref().clone();
                view.system_requests = Err(ServiceError::Forbidden);
                if auth.is_none_or(|auth| auth.role == identity::UserRole::Guest) {
                    view.profile = Err(ServiceError::Forbidden);
                    view.home = Err(ServiceError::Forbidden);
                    view.clock_profile = Err(ServiceError::Forbidden);
                    view.files = Err(ServiceError::Forbidden);
                    view.system = Err(ServiceError::Forbidden);
                }
                Arc::new(view)
            })
        } else {
            &state.snapshot
        };
        Ok((generation, state.failed, snapshot.clone()))
    }

    pub(crate) fn has_updates(&self) -> bool {
        self.ready.load(Ordering::Acquire)
            || self.connection.shared.generation.load(Ordering::Acquire)
                != self.observed.load(Ordering::Acquire)
    }

    pub(crate) fn has_pending_writes(&self) -> bool {
        self.completions.try_lock().map_or(true, |pending| {
            pending.iter().any(|pending| pending.is_write())
        })
    }

    pub(crate) fn input_effect_fence(&self) -> u64 {
        self.input_effect_submitted.load(Ordering::Acquire)
    }

    pub(crate) fn input_effect_fence_complete(&self, token: u64) -> bool {
        self.input_effect_completed
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .watermark
            >= token
    }

    pub(crate) fn submit_input_effect_token(&self) -> u64 {
        self.input_effect_submitted.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub(crate) fn complete_input_effect_token(&self, token: u64) {
        let mut completed = self
            .input_effect_completed
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if token <= completed.watermark {
            return;
        }
        completed.pending.insert(token);
        loop {
            let next = completed.watermark + 1;
            if !completed.pending.remove(&next) {
                break;
            }
            completed.watermark = next;
        }
    }

    #[cfg(test)]
    pub(crate) fn acknowledge_updates(&self) {
        self.snapshot_for_update().unwrap();
    }

    fn notify_completion(&self) {
        self.ready.store(true, Ordering::Release);
        crate::process_host::event_loop::wake();
    }

    pub(crate) fn take_system_refresh(&self) -> bool {
        self.is_shell()
            && self
                .connection
                .shared
                .system_refresh
                .swap(false, Ordering::AcqRel)
    }

    pub(crate) fn submit(&self, operation: ServiceOperation) -> io::Result<mpsc::Receiver<Reply>> {
        self.enqueue(operation, RequestMode::Async)
    }

    pub(crate) fn submit_file_activity(
        &self,
        request: &ExplorerSharedRequest,
        revision: u64,
    ) -> io::Result<mpsc::Receiver<Reply>> {
        let mode = match request {
            ExplorerSharedRequest::SetBusy(true) => RequestMode::ReserveFiles,
            ExplorerSharedRequest::SetBusy(false) | ExplorerSharedRequest::Batch(_) => {
                RequestMode::FinishFiles
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let operation = ServiceOperation::UpdateFileOperations {
            operation: Self::encode(request)?,
        };
        self.enqueue(Self::authorized(operation, revision), mode)
    }

    fn enqueue(
        &self,
        mut operation: ServiceOperation,
        mode: RequestMode,
    ) -> io::Result<mpsc::Receiver<Reply>> {
        if let Some(scope) = &self.component {
            let ServiceOperation::Authorized {
                authorization_revision,
                component,
                ..
            } = &mut operation
            else {
                return Err(service_error(ServiceError::Forbidden));
            };
            let (_, _, snapshot) = self.snapshot()?;
            if snapshot.authorization.as_ref().map(|auth| auth.revision)
                != Ok(*authorization_revision)
            {
                return Err(service_error(ServiceError::Forbidden));
            }
            *component = Some(scope.id);
        }
        // One file task can hold the worker's reservation. It always needs room to release it.
        let commands = self
            .connection
            .commands
            .lock()
            .map_err(|_| service_error(ServiceError::Unavailable))?;
        if !matches!(mode, RequestMode::FinishFiles) && commands.capacity() <= 1 {
            return Err(service_error(ServiceError::Unavailable));
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        commands
            .try_send(Request {
                operation,
                completion: Completion {
                    mode,
                    reply,
                    ready: self.ready.clone(),
                    _component: self.component.clone(),
                },
            })
            .map_err(|_| service_error(ServiceError::Unavailable))?;
        Ok(receiver)
    }

    pub(crate) fn submit_job(
        self: &Arc<Self>,
        revision: u64,
        job: Box<dyn FnOnce() + Send>,
    ) -> io::Result<()> {
        let client = Arc::downgrade(self);
        self.connection
            .jobs
            .as_ref()
            .ok_or_else(|| service_error(ServiceError::Unavailable))?
            .submit(Box::new(move || {
                if let Some(client) = client.upgrade() {
                    client.with_context(Some(revision), || {
                        if client.snapshot().is_ok() {
                            job();
                        }
                    });
                    client.notify_completion();
                }
            }))
    }

    pub(crate) fn authorized(
        operation: ServiceOperation,
        authorization_revision: u64,
    ) -> ServiceOperation {
        ServiceOperation::Authorized {
            authorization_revision,
            component: None,
            operation: Box::new(operation),
        }
    }

    /// Blocking adapter for storage and file-operation workers. UI writes use submit.
    pub(crate) fn request(&self, operation: ServiceOperation) -> io::Result<ServiceValue> {
        self.blocking_request(operation, true)
    }

    fn blocking_request(
        &self,
        operation: ServiceOperation,
        refresh: bool,
    ) -> io::Result<ServiceValue> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        self.enqueue(operation, RequestMode::Blocking { deadline, refresh })?
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| service_error(ServiceError::Unavailable))?
            .map_err(service_error)
    }

    pub(crate) fn request_text_clipboard(
        &self,
        operation: ServiceOperation,
        session: Option<&str>,
    ) -> io::Result<ServiceValue> {
        let (_, _, snapshot) = self.snapshot()?;
        let (revision, authorization): (_, Option<identity::AuthSession>) =
            Self::decode(&snapshot.authorization)?;
        if session != authorization.as_ref().map(|auth| auth.session_id.as_str()) {
            return Err(service_error(ServiceError::Forbidden));
        }
        self.blocking_request(Self::authorized(operation, revision), false)
    }

    pub(crate) fn decode<T: DeserializeOwned>(domain: &ServiceDomain) -> io::Result<(u64, T)> {
        let version = domain
            .as_ref()
            .map_err(|error| service_error(error.clone()))?;
        T::deserialize(&version.value)
            .map(|value| (version.revision, value))
            .map_err(io::Error::other)
    }

    pub(crate) fn read<T: DeserializeOwned>(
        &self,
        operation: ServiceOperation,
    ) -> io::Result<(u64, T)> {
        let (_, _, snapshot) = self.snapshot()?;
        let cached = match &operation {
            ServiceOperation::ReadAuthorization => Some(&snapshot.authorization),
            ServiceOperation::ReadConfig => Some(&snapshot.config),
            ServiceOperation::ReadProfile => Some(&snapshot.profile),
            ServiceOperation::ReadHome => Some(&snapshot.home),
            ServiceOperation::ReadClockProfile => Some(&snapshot.clock_profile),
            ServiceOperation::ReadClockTime => Some(&snapshot.clock_time),
            ServiceOperation::ReadFileStatus => Some(&snapshot.files),
            ServiceOperation::ReadSystemSnapshot => Some(&snapshot.system),
            _ => None,
        };
        if let Some(domain) = cached {
            return Self::decode(domain);
        }
        Self::decode_value(self.request(operation)?)
    }

    fn decode_value<T: DeserializeOwned>(value: ServiceValue) -> io::Result<(u64, T)> {
        match value {
            ServiceValue::Versioned { revision, value } => serde_json::from_value(value)
                .map(|value| (revision, value))
                .map_err(io::Error::other),
            ServiceValue::Empty => Err(io::Error::other("missing workspace service value")),
        }
    }

    fn file_status(
        snapshot: &ServiceSessionSnapshot,
    ) -> io::Result<((u64, u64), FileOperationStatus)> {
        let (revision, status): (_, FileOperationStatus) = Self::decode(&snapshot.files)?;
        let auth = snapshot
            .authorization
            .as_ref()
            .map_err(|error| service_error(error.clone()))?
            .revision;
        Ok(((auth, revision), status))
    }

    pub(crate) fn clipboard_available(&self, loaded: bool) -> bool {
        let Ok((_, false, snapshot)) = self.snapshot() else {
            return false;
        };
        Self::file_status(&snapshot).is_ok_and(|(version, status)| {
            status.has_clipboard
                && (loaded
                    || self.files.try_lock().is_ok_and(|cache| {
                        cache.pending.is_some() && cache.version == Some(version)
                    }))
        })
    }

    pub(crate) fn cache_clipboard_reply(
        &self,
        authorization: u64,
        reply: ServiceValue,
    ) -> io::Result<()> {
        let (revision, full): (_, ExplorerSharedSnapshot) = Self::decode_value(reply)?;
        let (_, _, snapshot) = self.snapshot()?;
        let (version, status) = Self::file_status(&snapshot)?;
        if version == (authorization, revision) && status.has_clipboard {
            *self
                .files
                .lock()
                .map_err(|_| service_error(ServiceError::Unavailable))? = FileCache {
                version: Some(version),
                pending: None,
                clipboard: full.clipboard,
            };
        }
        Ok(())
    }

    // Directory navigation also runs inside pickers. Only an active file manager
    // may request missing paths from the service.
    pub(crate) fn file_snapshot(
        &self,
        snapshot: &ServiceSessionSnapshot,
        load_paths: bool,
    ) -> io::Result<(ExplorerSharedSnapshot, bool)> {
        let (version, status) = Self::file_status(snapshot)?;
        let mut cache = self
            .files
            .lock()
            .map_err(|_| service_error(ServiceError::Unavailable))?;
        if cache.version != Some(version) {
            *cache = FileCache {
                version: Some(version),
                ..FileCache::default()
            };
        }
        let mut result = ExplorerSharedSnapshot {
            busy: status.busy,
            can_undo: status.can_undo,
            ..ExplorerSharedSnapshot::default()
        };
        if status.has_clipboard && cache.clipboard.is_none() {
            if !load_paths {
                return Ok((result, false));
            }
            let Some(receiver) = &cache.pending else {
                cache.pending = Some(self.submit(Self::authorized(
                    ServiceOperation::ReadFileOperations,
                    version.0,
                ))?);
                return Ok((result, false));
            };
            let reply = receiver.try_recv();
            if matches!(reply, Err(mpsc::TryRecvError::Empty)) {
                return Ok((result, false));
            }
            cache.pending = None;
            let value = reply
                .map_err(|_| service_error(ServiceError::Unavailable))?
                .map_err(service_error)?;
            let (actual, full): (_, ExplorerSharedSnapshot) = Self::decode_value(value)?;
            if actual != version.1 {
                return Ok((result, false));
            }
            cache.clipboard = full.clipboard;
        }
        result.clipboard = cache.clipboard.clone();
        Ok((result, true))
    }

    pub(crate) fn encode(value: &impl Serialize) -> io::Result<serde_json::Value> {
        serde_json::to_value(value).map_err(io::Error::other)
    }

    pub(crate) fn decode_config(
        snapshot: &ServiceSessionSnapshot,
    ) -> io::Result<(u64, storage::StorageConfig)> {
        let (revision, mut config): (_, storage::StorageConfig) = Self::decode(&snapshot.config)?;
        config.session_revision = Some(revision);
        config.session_authorization_revision = Some(
            snapshot
                .authorization
                .as_ref()
                .map_err(|error| service_error(error.clone()))?
                .revision,
        );
        Ok((revision, config))
    }

    pub(crate) fn read_config(&self) -> io::Result<(u64, storage::StorageConfig)> {
        let (_, _, snapshot) = self.snapshot()?;
        Self::decode_config(&snapshot)
    }

    pub(crate) fn request_system_status(
        &self,
        active: Option<bool>,
        refresh: bool,
    ) -> io::Result<()> {
        let (_, _, snapshot) = self.snapshot()?;
        let revision = snapshot
            .authorization
            .as_ref()
            .map_err(|error| service_error(error.clone()))?
            .revision;
        let receiver = self.submit(Self::authorized(
            ServiceOperation::RequestSystemStatus { active, refresh },
            revision,
        ))?;
        self.completions
            .lock()
            .map_err(|_| service_error(ServiceError::Unavailable))?
            .push(crate::session::services_client::PendingWrite::silent(
                receiver,
            ));
        Ok(())
    }
}

pub(crate) fn service_error(error: ServiceError) -> io::Error {
    let message = match error {
        ServiceError::Conflict => i18n::render_current(&i18n::msg!("workspace-services-conflict")),
        ServiceError::Forbidden => {
            i18n::render_current(&i18n::msg!("workspace-services-forbidden"))
        }
        ServiceError::OperationFailed { message } => serde_json::from_value(message)
            .map(|message| i18n::render_current(&message))
            .unwrap_or_else(|_| {
                i18n::render_current(&i18n::msg!("workspace-services-unavailable"))
            }),
        ServiceError::InvalidRequest | ServiceError::Unavailable => {
            i18n::render_current(&i18n::msg!("workspace-services-unavailable"))
        }
    };
    io::Error::other(message)
}

impl storage::SessionConfigStore for SessionServicesClient {
    fn load_config(&self) -> Result<storage::StorageConfig, storage::StorageError> {
        self.scoped(Self::read_config)
            .map(|(_, config)| config)
            .map_err(storage_error)
    }

    fn save_config(&self, config: &storage::StorageConfig) -> Result<(), storage::StorageError> {
        let save = || -> io::Result<()> {
            let revision = config
                .session_revision
                .ok_or_else(|| io::Error::other("configuration was not read"))?;
            let auth_revision = config
                .session_authorization_revision
                .ok_or_else(|| io::Error::other("authorization was not read"))?;
            self.scoped(|client| {
                client.request(Self::authorized(
                    ServiceOperation::WriteConfig {
                        revision,
                        config: Self::encode(config)?,
                    },
                    auth_revision,
                ))
            })?;
            Ok(())
        };
        save().map_err(storage_error)
    }
}

fn storage_error(error: io::Error) -> storage::StorageError {
    storage::StorageError::Platform {
        message: error.to_string(),
    }
}

impl ExplorerSharedOperations for SessionServicesClient {
    fn execute(
        &self,
        request: ExplorerSharedRequest,
    ) -> Result<ExplorerSharedSnapshot, ExplorerError> {
        self.scoped(|client| -> io::Result<ExplorerSharedSnapshot> {
            let (_, _, snapshot) = client.snapshot()?;
            if matches!(request, ExplorerSharedRequest::Snapshot) {
                return client
                    .file_snapshot(&snapshot, false)
                    .map(|(value, _)| value);
            }
            let revision = snapshot
                .authorization
                .as_ref()
                .map_err(|error| service_error(error.clone()))?
                .revision;
            if matches!(
                request,
                ExplorerSharedRequest::SetBusy(_) | ExplorerSharedRequest::Batch(_)
            ) {
                let value = client
                    .submit_file_activity(&request, revision)?
                    .recv()
                    .map_err(|_| service_error(ServiceError::Unavailable))?
                    .map_err(service_error)?;
                return Self::decode_value(value).map(|(_, value)| value);
            }
            let operation = Self::authorized(
                ServiceOperation::UpdateFileOperations {
                    operation: Self::encode(&request)?,
                },
                revision,
            );
            let value = if matches!(request, ExplorerSharedRequest::Undo)
                && matches!(client.connection.worker.role, WorkerRole::App(_))
                && CURRENT.with_borrow(|context| {
                    context.as_ref().is_some_and(|context| {
                        context.authorization == Some(revision)
                            && std::ptr::eq(context.client.as_ref(), client)
                    })
                }) {
                super::client_worker::request_undo(client.connection.worker, operation)?
            } else {
                client.request(operation)?
            };
            Self::decode_value(value).map(|(_, value)| value)
        })
        .map_err(|error| ExplorerError::InvalidOperation(error.to_string()))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/session_services_client.rs"]
mod tests;
