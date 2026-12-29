use super::{SessionProfile, SystemStatusRequests, clock::ServerClockState};
use file_service::{ExplorerError, ExplorerFileService, ExplorerSharedRequest, ExplorerUndoBatch};
use identity::{AuthSession, PermissionAction, PermissionService, UserRole};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use storage::{StorageConfig, StorageManager};
use workspace_protocol::{
    ServiceDomain, ServiceError, ServiceOperation, ServiceSessionSnapshot, ServiceValue,
    ServiceVersion, SessionId, WorkerId, WorkerRole,
};

type ActivityOwner = (WorkerId, Option<SessionId>);

pub(super) enum Prepared {
    Reply(ServiceValue),
    Undo(Undo),
}

pub(super) struct Undo {
    batch: ExplorerUndoBatch,
    revision: u64,
    actor: Option<AuthSession>,
    worker: WorkerId,
}

impl Undo {
    pub(super) fn run(
        self,
        state: &std::sync::Mutex<ServiceState>,
        platform: &dyn platform::Platform,
    ) -> Result<ServiceValue, ServiceError> {
        let current = |state: &ServiceState| {
            state.authorization.0 == self.revision && state.identities.contains_key(&self.worker)
        };
        let result = self.batch.run(self.actor.as_ref(), platform, || {
            state.lock().is_ok_and(|locked| current(&locked))
        });
        let mut state = state.lock().map_err(|_| ServiceError::Unavailable)?;
        state.files_revision += 1;
        if !current(&state) {
            return Err(ServiceError::Forbidden);
        }
        let undone = result.map_err(file_error)?;
        let mut snapshot = state.files.shared_snapshot();
        snapshot.undone = undone;
        value(state.files_revision, snapshot)
    }
}

fn file_error(error: ExplorerError) -> ServiceError {
    ServiceError::OperationFailed {
        message: serde_json::to_value(error.localized().message)
            .expect("localized error serializes"),
    }
}

pub(super) struct ServiceState {
    storage: StorageManager,
    config: (u64, StorageConfig),
    authorization: (u64, Option<AuthSession>),
    profile: (u64, SessionProfile),
    home: (u64, Option<workspace_protocol::HomePreferences>),
    clock: ServerClockState,
    system: (u64, Value),
    files: ExplorerFileService,
    files_revision: u64,
    text_clipboard: String,
    busy: HashSet<ActivityOwner>,
    system_active: HashSet<ActivityOwner>,
    system_refresh: bool,
    identities: HashMap<WorkerId, Option<String>>,
}

fn value(revision: u64, value: impl serde::Serialize) -> Result<ServiceValue, ServiceError> {
    serde_json::to_value(value)
        .map(|value| ServiceValue::Versioned { revision, value })
        .map_err(|_| ServiceError::InvalidRequest)
}

pub(super) fn expired_session(revision: u64) -> ServiceSessionSnapshot {
    let denied = Err(ServiceError::Forbidden);
    ServiceSessionSnapshot {
        authorization: Ok(ServiceVersion {
            revision,
            value: Value::Null,
        }),
        config: denied.clone(),
        profile: denied.clone(),
        home: denied.clone(),
        clock_profile: denied.clone(),
        clock_time: denied.clone(),
        files: denied.clone(),
        system: denied.clone(),
        system_requests: denied,
    }
}

impl ServiceState {
    pub(super) fn new(storage: StorageManager) -> Result<Self, storage::StorageError> {
        Ok(Self {
            config: (0, storage.load_config()?),
            storage,
            authorization: (0, None),
            profile: (0, SessionProfile::default()),
            home: (0, None),
            clock: ServerClockState::default(),
            system: (0, Value::Null),
            files: ExplorerFileService::default(),
            files_revision: 0,
            text_clipboard: String::new(),
            busy: HashSet::new(),
            system_active: HashSet::new(),
            system_refresh: false,
            identities: HashMap::new(),
        })
    }

    pub(super) fn unregister(&mut self, worker: WorkerId) {
        self.identities.remove(&worker);
        self.release_activity(|(owner, _)| *owner == worker);
    }

    fn release_activity(&mut self, release: impl Fn(&ActivityOwner) -> bool) {
        let busy = self.busy.len();
        self.busy.retain(|owner| !release(owner));
        if self.busy.len() != busy {
            self.files_revision += 1;
            let _ = self.files.set_operation_busy(!self.busy.is_empty());
        }
        self.system_active.retain(|owner| !release(owner));
    }

    pub(super) fn register(&mut self, worker: WorkerId) {
        self.identities.entry(worker).or_insert_with(|| {
            self.authorization
                .1
                .as_ref()
                .map(|session| session.session_id.clone())
        });
    }

    fn execute(
        &mut self,
        worker: WorkerId,
        operation: ServiceOperation,
        platform: &dyn platform::Platform,
    ) -> Result<ServiceValue, ServiceError> {
        match self.prepare(worker, operation, platform)? {
            Prepared::Reply(value) => Ok(value),
            Prepared::Undo(_) => Err(ServiceError::InvalidRequest),
        }
    }

    pub(super) fn prepare(
        &mut self,
        worker: WorkerId,
        operation: ServiceOperation,
        platform: &dyn platform::Platform,
    ) -> Result<Prepared, ServiceError> {
        let Some(registered_session) = self.identities.get(&worker) else {
            return Err(ServiceError::Forbidden);
        };
        let (component, operation) = match operation {
            ServiceOperation::Authorized {
                authorization_revision,
                component,
                operation,
            } => {
                if authorization_revision != self.authorization.0
                    || component.is_some() && worker.role != WorkerRole::Shell
                    || matches!(*operation, ServiceOperation::Authorized { .. })
                {
                    return Err(ServiceError::Forbidden);
                }
                (component, *operation)
            }
            operation => (None, operation),
        };
        let shell = worker.role == WorkerRole::Shell && component.is_none();
        let authorization = self.authorization.1.as_ref();
        let expired = worker.role != WorkerRole::Shell
            && registered_session.as_deref() != authorization.map(|auth| auth.session_id.as_str());
        if let ServiceOperation::ReadSessionSnapshot {
            released_components,
        } = operation
        {
            if component.is_some() || !shell && !released_components.is_empty() {
                return Err(ServiceError::Forbidden);
            }
            if expired {
                return value(self.authorization.0, expired_session(self.authorization.0))
                    .map(Prepared::Reply);
            }
            if !released_components.is_empty() {
                self.release_activity(|(owner, id)| {
                    *owner == worker && id.is_some_and(|id| released_components.contains(&id))
                });
            }
            let snapshot = ServiceSessionSnapshot {
                authorization: self.snapshot_domain(
                    worker,
                    ServiceOperation::ReadAuthorization,
                    platform,
                ),
                config: self.snapshot_domain(worker, ServiceOperation::ReadConfig, platform),
                profile: self.snapshot_domain(worker, ServiceOperation::ReadProfile, platform),
                home: self.snapshot_domain(worker, ServiceOperation::ReadHome, platform),
                clock_profile: self.snapshot_domain(
                    worker,
                    ServiceOperation::ReadClockProfile,
                    platform,
                ),
                clock_time: self.snapshot_domain(worker, ServiceOperation::ReadClockTime, platform),
                files: self.snapshot_domain(worker, ServiceOperation::ReadFileStatus, platform),
                system: self.snapshot_domain(
                    worker,
                    ServiceOperation::ReadSystemSnapshot,
                    platform,
                ),
                system_requests: self.snapshot_domain(
                    worker,
                    ServiceOperation::ReadSystemStatusRequests,
                    platform,
                ),
            };
            return value(self.authorization.0, snapshot).map(Prepared::Reply);
        }
        let owner = (worker, component);
        if !shell {
            if expired {
                return if matches!(operation, ServiceOperation::ReadAuthorization) {
                    value(self.authorization.0, Option::<AuthSession>::None).map(Prepared::Reply)
                } else {
                    Err(ServiceError::Forbidden)
                };
            }
            if authorization.is_none_or(|auth| auth.role == UserRole::Guest)
                && !matches!(
                    operation,
                    ServiceOperation::ReadAuthorization
                        | ServiceOperation::ReadConfig
                        | ServiceOperation::ReadClockTime
                        | ServiceOperation::ReadTextClipboard
                        | ServiceOperation::WriteTextClipboard { .. }
                )
            {
                return Err(ServiceError::Forbidden);
            }
        }
        if let ServiceOperation::UpdateFileOperations { operation } = operation {
            let request: ExplorerSharedRequest =
                serde_json::from_value(operation).map_err(|_| ServiceError::InvalidRequest)?;
            if !matches!(request, ExplorerSharedRequest::Snapshot)
                && !PermissionService::default()
                    .authorize(authorization, PermissionAction::ReadFile, None)
                    .allowed
            {
                return Err(ServiceError::Forbidden);
            }
            if matches!(request, ExplorerSharedRequest::Undo) {
                let batch = self.files.begin_undo().map_err(file_error)?;
                self.files_revision += 1;
                return Ok(Prepared::Undo(Undo {
                    batch,
                    revision: self.authorization.0,
                    actor: authorization.cloned(),
                    worker,
                }));
            }
            if let ExplorerSharedRequest::Batch(items) = &request
                && items.iter().any(|item| {
                    matches!(
                        item,
                        ExplorerSharedRequest::Undo | ExplorerSharedRequest::Batch(_)
                    )
                })
            {
                return Err(ServiceError::InvalidRequest);
            }
            if matches!(request, ExplorerSharedRequest::SetBusy(true)) && self.busy.contains(&owner)
            {
                return Err(ServiceError::Conflict);
            }
            if self.files.undo_in_progress()
                && !matches!(
                    request,
                    ExplorerSharedRequest::Snapshot | ExplorerSharedRequest::SetClipboard(_)
                )
            {
                return Err(ServiceError::Conflict);
            }
            let operation = self.prepare_file_operation(owner, request);
            let snapshot = self
                .files
                .apply_shared_request(operation, self.authorization.1.as_ref(), platform)
                .map_err(file_error)?;
            self.files_revision += 1;
            return value(self.files_revision, snapshot).map(Prepared::Reply);
        }
        self.apply(owner, operation).map(Prepared::Reply)
    }

    fn apply(
        &mut self,
        owner: ActivityOwner,
        operation: ServiceOperation,
    ) -> Result<ServiceValue, ServiceError> {
        let (worker, component) = owner;
        let shell = worker.role == WorkerRole::Shell && component.is_none();
        let authorization = self.authorization.1.as_ref();
        match operation {
            ServiceOperation::ReadSessionSnapshot { .. }
            | ServiceOperation::Authorized { .. }
            | ServiceOperation::UpdateFileOperations { .. } => {
                unreachable!()
            }
            ServiceOperation::ReadConfig => value(self.config.0, &self.config.1),
            ServiceOperation::WriteConfig { revision, config } => {
                if !shell
                    && !PermissionService::default()
                        .authorize(
                            self.authorization.1.as_ref(),
                            PermissionAction::ChangeSettings,
                            None,
                        )
                        .allowed
                {
                    return Err(ServiceError::Forbidden);
                }
                if revision != self.config.0 {
                    return Err(ServiceError::Conflict);
                }
                let mut config: StorageConfig =
                    serde_json::from_value(config).map_err(|_| ServiceError::InvalidRequest)?;
                config.normalize();
                let saved = self
                    .storage
                    .commit_session_config(&self.config.1, config)
                    .map_err(|_| ServiceError::Unavailable)?;
                self.config = (self.config.0 + 1, saved);
                value(self.config.0, &self.config.1)
            }
            ServiceOperation::WriteConfigDocument {
                revision,
                text,
                expected,
            } => {
                let permissions = PermissionService::default();
                if ![
                    PermissionAction::ChangeSettings,
                    PermissionAction::WriteFile,
                ]
                .into_iter()
                .all(|action| permissions.authorize(authorization, action, None).allowed)
                {
                    return Err(ServiceError::Forbidden);
                }
                if revision != self.config.0 {
                    return Err(ServiceError::Conflict);
                }
                let path = &self.storage.layout().config_path;
                let expected: platform::DocumentFingerprint =
                    serde_json::from_value(expected).map_err(|_| ServiceError::InvalidRequest)?;
                let config = storage::validate_config_edit(path, &text).map_err(|error| {
                    ServiceError::OperationFailed {
                        message: serde_json::to_value(i18n::msg!(
                            "settings-invalid-config-ignored",
                            reason = error.to_string()
                        ))
                        .expect("localized error serializes"),
                    }
                })?;
                let fingerprint = platform::atomic_write_document_if_unchanged(
                    path,
                    text.as_bytes(),
                    Some(expected),
                )
                .map_err(|error| match error {
                    platform::DocumentWriteError::ExternalModification { .. } => {
                        ServiceError::Conflict
                    }
                    _ => ServiceError::Unavailable,
                })?;
                self.config = (revision + 1, config);
                value(self.config.0, fingerprint)
            }
            ServiceOperation::ReadAuthorization => {
                value(self.authorization.0, &self.authorization.1)
            }
            ServiceOperation::WriteAuthorization { revision, policy } => {
                if !shell {
                    return Err(ServiceError::Forbidden);
                }
                if revision != self.authorization.0 {
                    return Err(ServiceError::Conflict);
                }
                let next: Option<AuthSession> =
                    serde_json::from_value(policy).map_err(|_| ServiceError::InvalidRequest)?;
                if next.as_ref().map(|s| &s.session_id) != authorization.map(|s| &s.session_id) {
                    self.files = ExplorerFileService::default();
                    self.files_revision += 1;
                    self.text_clipboard.clear();
                    self.busy.clear();
                    self.profile = (self.profile.0 + 1, SessionProfile::default());
                    self.home = (self.home.0 + 1, None);
                    self.system_active.clear();
                    self.system_refresh = false;
                }
                self.authorization = (self.authorization.0 + 1, next);
                value(self.authorization.0, &self.authorization.1)
            }
            ServiceOperation::ReadHome | ServiceOperation::WriteHome { .. } => {
                let actor = authorization
                    .filter(|a| a.role != UserRole::Guest)
                    .ok_or(ServiceError::Forbidden)?;
                if self.home.1.is_none() {
                    self.home.1 = Some(
                        super::home::read(&self.storage, &actor.user_id)
                            .map_err(|_| ServiceError::Unavailable)?,
                    );
                }
                let home = self.home.1.as_mut().unwrap();
                if let ServiceOperation::WriteHome { revision, update } = operation {
                    if revision != self.home.0 {
                        return Err(ServiceError::Conflict);
                    }
                    super::home::save(&self.storage, &actor.user_id, &update)
                        .map_err(|_| ServiceError::Unavailable)?;
                    match update {
                        workspace_protocol::HomeUpdate::Order(ids) => home.order = ids,
                        workspace_protocol::HomeUpdate::Shortcuts(ids) => {
                            home.shortcuts = Some(ids)
                        }
                    }
                    self.home.0 += 1;
                }
                value(self.home.0, home)
            }
            ServiceOperation::ReadProfile => value(self.profile.0, &self.profile.1),
            ServiceOperation::WriteProfile { revision, profile } => {
                let actor = authorization.ok_or(ServiceError::Forbidden)?;
                if revision != self.profile.0 {
                    return Err(ServiceError::Conflict);
                }
                let profile: SessionProfile =
                    serde_json::from_value(profile).map_err(|_| ServiceError::InvalidRequest)?;
                let profile = if shell
                    && self.profile.1 == SessionProfile::default()
                    && profile.appearance.is_some()
                    && profile.dashboard.is_some()
                {
                    // Shell has already loaded these preferences from disk.
                    profile
                } else {
                    if profile.appearance.is_some() == profile.dashboard.is_some() {
                        return Err(ServiceError::InvalidRequest);
                    }
                    let first_setup =
                        profile.appearance.is_some() && self.profile.1 == SessionProfile::default();
                    if first_setup
                        && self
                            .storage
                            .load_profile(&actor.username)
                            .map_err(|_| ServiceError::Unavailable)?
                            .is_some()
                    {
                        return Err(ServiceError::Conflict);
                    }
                    let saved = self
                        .storage
                        .update_profile(&actor.username, |saved| {
                            if let Some(appearance) = profile.appearance {
                                saved.appearance = appearance;
                            }
                            if first_setup {
                                saved.system_status_dashboard =
                                    storage::SystemStatusDashboardConfig::for_role(
                                        actor.role.as_str(),
                                    );
                            } else if let Some(dashboard) = profile.dashboard {
                                saved.system_status_dashboard = dashboard;
                            }
                        })
                        .map_err(|_| ServiceError::Unavailable)?;
                    SessionProfile {
                        appearance: Some(saved.appearance),
                        dashboard: Some(saved.system_status_dashboard),
                    }
                };
                if platform::LaunchOptions::current().config.is_some() {
                    let saved = self
                        .storage
                        .load_config()
                        .map_err(|_| ServiceError::Unavailable)?;
                    if saved != self.config.1 {
                        self.config = (self.config.0 + 1, saved);
                    }
                }
                self.profile = (self.profile.0 + 1, profile);
                value(self.profile.0, &self.profile.1)
            }
            operation @ (ServiceOperation::ReadClockProfile
            | ServiceOperation::WriteClockProfile { .. }
            | ServiceOperation::ReadClockTime
            | ServiceOperation::WriteClockTime { .. }) => {
                self.clock
                    .execute(operation, shell, authorization, &self.storage)
            }
            ServiceOperation::ReadFileStatus => {
                value(self.files_revision, self.files.shared_status())
            }
            ServiceOperation::ReadFileOperations => {
                value(self.files_revision, self.files.shared_snapshot())
            }
            ServiceOperation::ReadTextClipboard => value(0, &self.text_clipboard),
            ServiceOperation::WriteTextClipboard { text } => {
                self.text_clipboard = text;
                Ok(ServiceValue::Empty)
            }
            ServiceOperation::ReadSystemSnapshot => value(self.system.0, &self.system.1),
            ServiceOperation::WriteSystemSnapshot { snapshot } => {
                if !shell {
                    return Err(ServiceError::Forbidden);
                }
                self.system = (self.system.0 + 1, snapshot);
                Ok(ServiceValue::Empty)
            }
            ServiceOperation::RequestSystemStatus { active, refresh } => {
                if let Some(active) = active {
                    if active {
                        self.system_active.insert(owner);
                    } else {
                        self.system_active.remove(&owner);
                    }
                }
                self.system_refresh |= refresh;
                Ok(ServiceValue::Empty)
            }
            ServiceOperation::ReadSystemStatusRequests => {
                if !shell {
                    return Err(ServiceError::Forbidden);
                }
                let requests = SystemStatusRequests {
                    active: !self.system_active.is_empty(),
                    refresh: std::mem::take(&mut self.system_refresh),
                };
                value(0, requests)
            }
        }
    }

    fn snapshot_domain(
        &mut self,
        worker: WorkerId,
        operation: ServiceOperation,
        platform: &dyn platform::Platform,
    ) -> ServiceDomain {
        match self.execute(worker, operation, platform)? {
            ServiceValue::Versioned { revision, value } => Ok(ServiceVersion { revision, value }),
            ServiceValue::Empty => Err(ServiceError::InvalidRequest),
        }
    }

    fn prepare_file_operation(
        &mut self,
        owner: ActivityOwner,
        operation: ExplorerSharedRequest,
    ) -> ExplorerSharedRequest {
        match operation {
            ExplorerSharedRequest::SetBusy(busy) => {
                if busy {
                    self.busy.insert(owner);
                } else {
                    self.busy.remove(&owner);
                }
                ExplorerSharedRequest::SetBusy(!self.busy.is_empty())
            }
            ExplorerSharedRequest::Batch(requests) => ExplorerSharedRequest::Batch(
                requests
                    .into_iter()
                    .map(|request| self.prepare_file_operation(owner, request))
                    .collect(),
            ),
            operation => operation,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/session_services.rs"]
mod tests;
