//! System requests and task delivery owned by one SDK window.
use crate::process_host::registry::{Application, HostService};
use crate::session_services::SessionServicesClient;
use identity::{AuthSession, UserRole};
use platform::{
    management::{self, ManagementError, ManagementSnapshot},
    task_history::HistoryStore,
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use storage::{AutoAdminPolicy, StorageConfig, StorageManager};
use tundra_sdk::{
    Event, PackageList, PackageOperation, PackageScope, RequestId, ServiceResult, SystemRequest,
    Text,
};
use watchdog::{AppWatchdog, ManagedTaskGroup, TaskId};
use workspace_protocol::ServiceSessionSnapshot;

use super::packages;
use crate::session::window_launch::PackageConfiguration;

mod dialog;
mod operation;
use dialog::Dialog;
use operation::Operation;

const RECHECK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone)]
struct Authority {
    session: Arc<SessionServicesClient>,
    auth: Option<AuthSession>,
}

impl Authority {
    fn snapshot(&self) -> Result<(u64, Arc<ServiceSessionSnapshot>), Text> {
        let (revision, failed, snapshot) = self.cached_session()?;
        if failed {
            return Err(i18n::msg!("workspace-services-unavailable").into());
        }
        Ok((revision, snapshot))
    }

    fn cached_session(&self) -> Result<(u64, bool, Arc<ServiceSessionSnapshot>), Text> {
        let denied = || Text::from(i18n::msg!("sdk-operation-session-denied"));
        let (_, failed, snapshot) = self.session.snapshot().map_err(|_| denied())?;
        let (revision, auth): (_, Option<AuthSession>) =
            SessionServicesClient::decode(&snapshot.authorization).map_err(|_| denied())?;
        if auth != self.auth || auth.is_none_or(|auth| auth.role == UserRole::Guest) {
            return Err(denied());
        }
        Ok((revision, failed, snapshot))
    }

    fn policy(snapshot: &ServiceSessionSnapshot) -> AutoAdminPolicy {
        SessionServicesClient::decode::<StorageConfig>(&snapshot.config)
            .map_or(AutoAdminPolicy::Deny, |(_, config)| config.auto_admin)
    }
}

struct TrustedList {
    id: RequestId,
    authorization: u64,
    scope: PackageScope,
    unfiltered: bool,
    installed: Vec<String>,
    snapshot: ManagementSnapshot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadKind {
    List,
    Details,
    Launcher,
}

enum ReadReply {
    List(TrustedList, PackageList),
    Result(ServiceResult),
}

struct Read {
    kind: ReadKind,
    authorization: u64,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<ReadReply>,
}

pub(super) struct Services {
    group: ManagedTaskGroup,
    authority: Authority,
    history: HistoryStore,
    language: Arc<i18n::LanguageSnapshot>,
    origin: &'static str,
    services: &'static [HostService],
    last_request: Option<RequestId>,
    reads: BTreeMap<RequestId, Read>,
    ready: Vec<Event>,
    list: Option<TrustedList>,
    pub(super) configuration: Option<PackageConfiguration>,
    recent_install: Option<(u64, Vec<String>)>,
    operation: Option<Operation>,
    task_ids: Vec<String>,
    dialog: Dialog,
    launcher_available: bool,
    launcher_requested: bool,
    stopping: bool,
    redraw: bool,
    recheck_at: Option<Instant>,
    #[cfg(target_os = "linux")]
    privilege: management::authorization::PrivilegeSession,
}

impl Services {
    pub(super) fn new(
        watchdog: &AppWatchdog,
        session: Arc<SessionServicesClient>,
        auth: Option<AuthSession>,
        storage: &StorageManager,
        language: Arc<i18n::LanguageSnapshot>,
        registration: &Application,
    ) -> Self {
        Self {
            group: watchdog.task_group("sdk-system"),
            authority: Authority { session, auth },
            history: HistoryStore::new(storage.layout().data_path.join("task-history")),
            language,
            origin: registration.metadata.key(),
            services: registration.metadata.services,
            last_request: None,
            reads: BTreeMap::new(),
            ready: Vec::new(),
            list: None,
            configuration: None,
            recent_install: None,
            operation: None,
            task_ids: Vec::new(),
            dialog: Dialog::default(),
            launcher_available: false,
            launcher_requested: false,
            stopping: false,
            redraw: false,
            recheck_at: None,
            #[cfg(target_os = "linux")]
            privilege: management::authorization::PrivilegeSession::default(),
        }
    }

    pub(super) fn set_language(&mut self, language: Arc<i18n::LanguageSnapshot>) {
        self.language = language;
        self.dialog.invalidate_terminal_area();
        self.redraw |= self.visible();
    }

    pub(super) fn submit(&mut self, id: RequestId, request: SystemRequest) {
        if self.stopping || self.last_request.is_some_and(|latest| latest >= id) {
            return;
        }
        self.last_request = Some(id);
        if !self.services.contains(&HostService::Packages)
            || (matches!(request, SystemRequest::LauncherCommands { .. })
                && !self.services.contains(&HostService::LauncherCommands))
        {
            self.reply(
                id,
                ServiceResult::Denied(i18n::msg!("sdk-operation-session-denied").into()),
            );
            return;
        }
        let (authorization, snapshot) = match self.authority.snapshot() {
            Ok(authorized) => authorized,
            Err(error) => {
                self.reply(id, ServiceResult::Denied(error));
                return;
            }
        };
        match request {
            SystemRequest::List { scope, filter } => {
                self.list = None;
                self.cancel_read_kind(ReadKind::Details);
                let unfiltered = filter.trim().is_empty();
                let query = packages::query(scope, filter, None);
                self.start_read(id, ReadKind::List, authorization, move |cancelled| {
                    match management::query(&query, cancelled) {
                        Ok(snapshot) => {
                            let list = packages::sdk_list(scope, &snapshot);
                            ReadReply::List(
                                TrustedList {
                                    id,
                                    authorization,
                                    scope,
                                    unfiltered,
                                    installed: list.installed.clone(),
                                    snapshot,
                                },
                                list,
                            )
                        }
                        Err(error) => ReadReply::Result(read_failure(error)),
                    }
                });
            }
            SystemRequest::Details { scope, target } => {
                if !self.trusted_list(authorization).is_some_and(|list| {
                    list.scope == scope && list.snapshot.rows.iter().any(|row| row.id == target)
                }) {
                    self.stale(id);
                    return;
                }
                let query = packages::query(scope, String::new(), Some(target.clone()));
                self.start_read(id, ReadKind::Details, authorization, move |cancelled| {
                    let result = match management::query(&query, cancelled) {
                        Ok(snapshot) => match packages::sdk_detail(&snapshot, &target) {
                            Ok(record) => ServiceResult::Details(record),
                            Err(error) => ServiceResult::Failed(error),
                        },
                        Err(error) => read_failure(error),
                    };
                    ReadReply::Result(result)
                });
            }
            SystemRequest::LauncherCommands { target } => {
                if !self
                    .recent_install
                    .as_ref()
                    .is_some_and(|(revision, recently_installed)| {
                        *revision == authorization && recently_installed.contains(&target)
                    })
                    && !self.trusted_list(authorization).is_some_and(|list| {
                        list.scope == PackageScope::Installed && list.installed.contains(&target)
                    })
                {
                    self.stale(id);
                    return;
                }
                self.start_read(id, ReadKind::Launcher, authorization, move |cancelled| {
                    ReadReply::Result(
                        match management::package_launch::commands(&target, cancelled) {
                            Ok(commands) => ServiceResult::LauncherCommands(commands),
                            Err(error) => read_failure(error),
                        },
                    )
                });
            }
            SystemRequest::Execute {
                list,
                operation,
                targets,
            } => {
                if self.running() {
                    self.reply(id, ServiceResult::Failed(i18n::msg!("aa-busy").into()));
                    return;
                }
                let Some(trusted) = self.trusted_list(authorization).filter(|current| {
                    current.id == list
                        && (operation != PackageOperation::UpgradeAll || current.unfiltered)
                }) else {
                    self.stale(id);
                    return;
                };
                match packages::prepare(&trusted.snapshot, trusted.scope, operation, &targets) {
                    Ok(prepared) if operation.configuration() => {
                        let command = prepared.command;
                        self.configuration = Some(PackageConfiguration {
                            action: command.action,
                            target: command.target,
                            identity: command.identity,
                            values: command.values,
                        });
                        self.reply(id, ServiceResult::ConfigurationOpened);
                    }
                    Ok(prepared) => {
                        self.start_operation(
                            id,
                            authorization,
                            Authority::policy(&snapshot),
                            prepared,
                        );
                    }
                    Err(error) => self.reply(id, ServiceResult::Failed(error)),
                }
            }
        }
    }

    fn trusted_list(&self, authorization: u64) -> Option<&TrustedList> {
        self.list
            .as_ref()
            .filter(|list| list.authorization == authorization)
    }

    fn start_read(
        &mut self,
        id: RequestId,
        kind: ReadKind,
        authorization: u64,
        read: impl FnOnce(&AtomicBool) -> ReadReply + Send + 'static,
    ) {
        self.cancel_read_kind(kind);
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let (sender, receiver) = platform::task_events::channel();
        let task = TaskId::new(format!("query-{id}")).expect("bounded request ID");
        let authority = self.authority.clone();
        if auto_admin::spawn_task(&self.group, task, self.language.clone(), None, move || {
            if worker_cancelled.load(Ordering::Acquire) {
                return;
            }
            let reply = match authority.snapshot() {
                Ok((revision, _)) if revision == authorization => read(&worker_cancelled),
                Ok(_) => ReadReply::Result(ServiceResult::Denied(
                    i18n::msg!("sdk-operation-session-denied").into(),
                )),
                Err(error) => ReadReply::Result(ServiceResult::Denied(error)),
            };
            if !worker_cancelled.load(Ordering::Acquire) {
                let _ = sender.send(reply);
            }
        })
        .is_err()
        {
            self.reply(
                id,
                ServiceResult::Failed(i18n::msg!("management-worker-unavailable").into()),
            );
            return;
        }
        self.reads.insert(
            id,
            Read {
                kind,
                authorization,
                cancelled,
                result: receiver,
            },
        );
    }

    fn cancel_read_kind(&mut self, kind: ReadKind) {
        if let Some((&id, _)) = self.reads.iter().find(|(_, read)| read.kind == kind) {
            self.cancel(id);
        }
    }

    fn stale(&mut self, id: RequestId) {
        self.reply(
            id,
            ServiceResult::Failed(i18n::msg!("sdk-operation-stale-list").into()),
        );
    }

    fn reply(&mut self, id: RequestId, result: ServiceResult) {
        self.ready.push(Event::Result(id, result));
    }

    pub(super) fn cancel(&mut self, id: RequestId) {
        if let Some(read) = self.reads.remove(&id) {
            read.cancelled.store(true, Ordering::Release);
            self.reply(id, ServiceResult::Cancelled);
        } else if let Some(operation) = self
            .operation
            .as_ref()
            .filter(|operation| operation.id == id && operation.pending())
        {
            operation.cancel();
            self.redraw = true;
        }
    }

    pub(super) fn poll(&mut self, now: Instant) -> Vec<Event> {
        let (authorization, defer_results) = if self.busy()
            && let Ok((revision, failed, _)) = self.authority.cached_session()
        {
            (Some(revision), failed && !self.stopping)
        } else {
            (None, false)
        };
        self.poll_operation(now, authorization, defer_results);
        let mut replies = Vec::new();
        self.reads.retain(|&id, read| {
            let result = if authorization != Some(read.authorization) {
                read.cancelled.store(true, Ordering::Release);
                ReadReply::Result(ServiceResult::Denied(
                    i18n::msg!("sdk-operation-session-denied").into(),
                ))
            } else if defer_results {
                return true;
            } else {
                match read.result.try_recv() {
                    Ok(result) => result,
                    Err(mpsc::TryRecvError::Empty) => return true,
                    Err(mpsc::TryRecvError::Disconnected) => ReadReply::Result(
                        ServiceResult::Failed(i18n::msg!("management-worker-unavailable").into()),
                    ),
                }
            };
            replies.push((id, result));
            false
        });
        for (id, reply) in replies {
            match reply {
                ReadReply::List(snapshot, list) => {
                    self.list = Some(snapshot);
                    self.reply(id, ServiceResult::List(list));
                }
                ReadReply::Result(result) => self.reply(id, result),
            }
        }
        self.recheck_at = self.busy().then_some(now + RECHECK_INTERVAL);
        if self.stopping {
            self.ready.clear();
        }
        std::mem::take(&mut self.ready)
    }

    pub(super) fn busy(&self) -> bool {
        self.running() || !self.reads.is_empty()
    }

    pub(super) fn running(&self) -> bool {
        self.operation.as_ref().is_some_and(Operation::pending)
    }

    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.recheck_at.or_else(|| self.busy().then(Instant::now))
    }

    pub(super) fn task_ids(&self) -> Vec<String> {
        self.task_ids.clone()
    }

    pub(super) fn task_action(&mut self, id: &str, cancel: bool) -> bool {
        if let Some(operation) = &self.operation
            && operation.job.history_id().as_deref() == Some(id)
        {
            if cancel && operation.pending() {
                self.cancel(operation.id);
            } else if !cancel {
                self.show_dialog();
            }
        }
        self.task_ids.iter().any(|task| task == id)
    }

    pub(super) fn set_launcher_available(&mut self, available: bool) {
        if self.launcher_available != available {
            self.launcher_available = available;
            self.cancel_pointer();
            self.redraw |= self.visible();
        }
    }

    pub(super) fn take_launcher_request(&mut self) -> bool {
        std::mem::take(&mut self.launcher_requested)
    }

    pub(super) fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.redraw)
    }

    pub(super) fn stop(&mut self) {
        self.stopping = true;
        self.hide_dialog();
        for read in std::mem::take(&mut self.reads).into_values() {
            read.cancelled.store(true, Ordering::Release);
        }
        if let Some(operation) = self
            .operation
            .as_ref()
            .filter(|operation| operation.pending())
        {
            operation.cancel();
        }
        #[cfg(target_os = "linux")]
        self.privilege.revoke();
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_failure(error: ManagementError) -> ServiceResult {
    match error {
        ManagementError::Cancelled => ServiceResult::Cancelled,
        ManagementError::PermissionDenied(message) => ServiceResult::Denied(message.into()),
        other => ServiceResult::Failed(other.to_string().into()),
    }
}

#[cfg(test)]
mod tests;
