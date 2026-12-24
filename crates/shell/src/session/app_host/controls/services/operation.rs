use super::*;
use crate::process_host::registry::PACKAGE_RULES;
use auto_admin::{AutoAdminJob, JobPhase};
use platform::{
    management::{OperationEvent, OperationInput},
    task_history::{TaskRecorder, TaskSummary},
};
use std::{
    cell::{Cell, RefCell},
    sync::Mutex,
};
use tundra_sdk::PackageServiceMessage;
use watchdog::ManagedThreadHandle;

pub(super) struct Operation {
    pub(super) id: RequestId,
    pub(super) job: AutoAdminJob,
    pub(super) policy: AutoAdminPolicy,
    pub(super) succeeded: bool,
    label: Text,
    targets: Vec<String>,
    dangerous: bool,
    privileged: bool,
    authorization: u64,
    cancelled: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<Text>>>,
    result: Option<mpsc::Receiver<ServiceResult>>,
    worker: Option<ManagedThreadHandle<()>>,
    launch_targets: Vec<String>,
    revision: u64,
    revoked: bool,
}

impl Operation {
    pub(super) fn pending(&self) -> bool {
        self.result.is_some()
    }

    pub(super) fn can_launch(&self) -> bool {
        self.succeeded && !self.launch_targets.is_empty()
    }

    pub(super) fn cancel(&self) {
        if self.job.running() {
            self.cancelled.store(true, Ordering::Release);
            if self.job.phase() == JobPhase::Waiting {
                self.job.decide(false);
            } else {
                self.job.request_stop(false);
            }
        }
    }

    pub(super) fn description(&self) -> String {
        std::iter::once(self.label.render_current())
            .chain(self.targets.first().cloned())
            .chain(self.dangerous.then(|| {
                (PACKAGE_RULES.message)(PackageServiceMessage::DangerousOperation).render_current()
            }))
            .chain(
                self.privileged
                    .then(|| i18n::tr!("sdk-operation-operation-privileged")),
            )
            .chain(self.targets.iter().skip(1).cloned())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Services {
    pub(super) fn start_operation(
        &mut self,
        id: RequestId,
        authorization: u64,
        policy: AutoAdminPolicy,
        prepared: packages::Prepared,
    ) {
        let (inputs, receiver) = mpsc::channel();
        let job_policy = if policy == AutoAdminPolicy::Deny {
            AutoAdminPolicy::Deny
        } else {
            AutoAdminPolicy::Manual
        };
        let history_name = std::iter::once(prepared.label.render_current())
            .chain(prepared.targets.first().cloned())
            .collect::<Vec<_>>()
            .join("\n");
        let job = AutoAdminJob::new(history_name, job_policy, inputs);
        let mut summary =
            TaskSummary::new(job.history_name(), "auto-admin".into(), self.origin.into());
        summary.action = prepared.command.action.clone();
        if let Ok(history) = TaskRecorder::new(self.history.clone(), summary) {
            self.task_ids.push(history.id().to_owned());
            job.record_history(history, self.origin.into());
        }
        if policy == AutoAdminPolicy::Deny {
            self.reply(id, ServiceResult::Denied(i18n::msg!("aa-blocked").into()));
            return;
        }
        self.recent_install = None;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        job.enable_helper_control();

        #[allow(unused_mut)]
        let mut command = prepared.command;
        #[cfg(target_os = "linux")]
        if let Some(id) = job.history_id() {
            command.values.insert("__tundra_history_id".into(), id);
            command
                .values
                .insert("__tundra_history_name".into(), job.history_name());
            command
                .values
                .insert("__tundra_history_origin".into(), self.origin.into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let (sender, result) = platform::task_events::channel();
        let worker_context = Execution {
            job: job.clone(),
            authority: self.authority.clone(),
            authorization,
            policy,
            cancelled: cancelled.clone(),
            progress: progress.clone(),
            #[cfg(target_os = "linux")]
            privilege: self.privilege.clone(),
        };
        let privileged = prepared.privileged;
        let task = TaskId::new(format!("operation-{id}")).expect("bounded request ID");
        let worker = match auto_admin::spawn_task(
            &self.group,
            task,
            self.language.clone(),
            Some(&job),
            move || {
                let result = worker_context.run(command, privileged, receiver);
                let _ = sender.send(result);
            },
        ) {
            Ok(worker) => worker,
            Err(_) => {
                self.reply(
                    id,
                    ServiceResult::Failed(i18n::msg!("management-worker-unavailable").into()),
                );
                return;
            }
        };
        self.operation = Some(Operation {
            id,
            job,
            policy,
            succeeded: false,
            label: prepared.label,
            targets: prepared.targets,
            dangerous: prepared.dangerous,
            privileged,
            authorization,
            cancelled,
            progress,
            result: Some(result),
            worker: Some(worker),
            launch_targets: prepared.launch_targets,
            revision: 0,
            revoked: false,
        });
        self.dialog = Dialog::default();
        self.show_dialog();
    }

    pub(super) fn poll_operation(
        &mut self,
        now: Instant,
        authorization: Option<u64>,
        defer_results: bool,
    ) {
        let Some(operation) = &mut self.operation else {
            return;
        };
        let id = operation.id;
        if operation.pending()
            && !operation.revoked
            && authorization != Some(operation.authorization)
        {
            operation.cancel();
            operation.revoked = true;
            #[cfg(target_os = "linux")]
            std::mem::take(&mut self.privilege).revoke();
        }
        #[cfg(target_os = "linux")]
        operation.job.poll_terminal();
        if operation.job.poll_stop(now) && !self.stopping {
            self.dialog.show_stop_warning();
            self.redraw = true;
        }
        let revision = operation.job.revision();
        if operation.revision != revision {
            operation.revision = revision;
            self.redraw |= self.dialog.visible;
        }
        // Keep AA interactive, but wait for a fresh login check before delivering the
        // result and triggering the app's automatic package list refresh.
        if defer_results && !operation.revoked {
            return;
        }
        let progress = operation
            .progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some(receiver) = &operation.result else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(_)
                if operation
                    .worker
                    .as_ref()
                    .is_some_and(|worker| !worker.is_finished()) =>
            {
                None
            }
            Err(_) => {
                operation.job.emit(&OperationEvent::Disconnected {
                    message: i18n::tr!("sdk-operation-unknown"),
                });
                Some(unknown_result())
            }
        };
        if let Some(mut result) = result {
            operation.result = None;
            operation.worker = None;
            if operation.revoked {
                result = ServiceResult::Denied(i18n::msg!("sdk-operation-session-denied").into());
            }
            let invalidated = matches!(
                result,
                ServiceResult::Completed(_) | ServiceResult::Unknown(_)
            );
            operation.succeeded = matches!(result, ServiceResult::Completed(_));
            if operation.succeeded {
                self.recent_install =
                    Some((operation.authorization, operation.launch_targets.clone()));
            }
            self.dialog.reset_result_focus();
            if invalidated {
                self.list = None;
                self.cancel_read_kind(ReadKind::List);
                self.cancel_read_kind(ReadKind::Details);
            }
            self.redraw = true;
            self.reply(id, result);
        } else if let Some(progress) = progress.filter(|_| !operation.revoked) {
            self.reply(id, ServiceResult::Progress(progress));
        }
    }
}

struct Execution {
    job: AutoAdminJob,
    authority: Authority,
    authorization: u64,
    policy: AutoAdminPolicy,
    cancelled: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<Text>>>,
    #[cfg(target_os = "linux")]
    privilege: management::authorization::PrivilegeSession,
}

impl Execution {
    fn run(
        &self,
        command: management::ManagementCommand,
        privileged: bool,
        inputs: mpsc::Receiver<OperationInput>,
    ) -> ServiceResult {
        let result = if self.job.wait_for_approval().is_err() {
            if self.policy == AutoAdminPolicy::Automatic || self.cancelled.load(Ordering::Acquire) {
                ServiceResult::Cancelled
            } else {
                ServiceResult::Denied(i18n::msg!("aa-rejected").into())
            }
        } else {
            self.execute(command, privileged, inputs)
        };
        self.finish(&result);
        result
    }

    fn execute(
        &self,
        command: management::ManagementCommand,
        privileged: bool,
        inputs: mpsc::Receiver<OperationInput>,
    ) -> ServiceResult {
        let snapshot = match self.authority.snapshot() {
            Ok((revision, snapshot)) if revision == self.authorization => snapshot,
            Ok(_) => {
                return ServiceResult::Denied(i18n::msg!("sdk-operation-session-denied").into());
            }
            Err(error) => return ServiceResult::Denied(error),
        };
        let policy = Authority::policy(&snapshot);
        if policy != self.policy {
            return ServiceResult::Denied(
                i18n::msg!(if policy == AutoAdminPolicy::Deny {
                    "aa-blocked"
                } else {
                    "sdk-operation-policy-changed"
                })
                .into(),
            );
        }
        if self.cancelled.load(Ordering::Acquire) {
            return ServiceResult::Cancelled;
        }

        let outcome = RefCell::new(None);
        let problem = RefCell::new(None);
        let executing = Cell::new(false);
        let emit = |event| {
            match event {
                OperationEvent::Started { .. } => {
                    *self.progress.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(i18n::msg!("management-working").into());
                }
                OperationEvent::Connected { .. }
                | OperationEvent::TerminalOutput { .. }
                | OperationEvent::Output { .. } => {
                    executing.set(true);
                }
                OperationEvent::Progress {
                    ref message,
                    percent,
                } => {
                    executing.set(true);
                    let text = percent.map_or_else(
                        || Text::from(message.clone()),
                        |percent| {
                            i18n::msg!(
                                "sdk-operation-progress",
                                percent = percent,
                                message = message
                            )
                            .into()
                        },
                    );
                    *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
                }
                OperationEvent::Problem { problem: incoming } => {
                    *problem.borrow_mut() = Some(incoming);
                    return;
                }
                OperationEvent::Completed { message } => {
                    *outcome.borrow_mut() = Some(ServiceResult::Completed(message.into()));
                    return;
                }
                OperationEvent::Failed { message } => {
                    let problem = problem.borrow();
                    let code = problem.as_ref().map(|problem| problem.code.as_str());
                    *outcome.borrow_mut() = Some(match code {
                        Some("permission") => ServiceResult::Denied(message.into()),
                        _ if executing.get() && self.cancelled.load(Ordering::Acquire) => {
                            unknown_result()
                        }
                        Some("cancelled") => ServiceResult::Cancelled,
                        _ => ServiceResult::Failed(message.into()),
                    });
                    return;
                }
                OperationEvent::Disconnected { .. } => {
                    *outcome.borrow_mut() = Some(unknown_result());
                    return;
                }
                _ => {}
            }
            self.job.emit(&event);
        };
        // Detaching the Linux reader leaves its helper running. Explicit stops
        // go through AutoAdmin's input channel so we still receive the outcome.
        let result = management::client::run(
            #[cfg(target_os = "linux")]
            &self.privilege,
            Some(command),
            privileged,
            None,
            inputs,
            &AtomicBool::new(false),
            &emit,
        );
        outcome.into_inner().unwrap_or_else(|| match result {
            Err(ManagementError::Failed(_)) | Ok(()) => unknown_result(),
            Err(error) => read_failure(error),
        })
    }

    fn finish(&self, result: &ServiceResult) {
        let event = match result {
            ServiceResult::Completed(text) => OperationEvent::Completed {
                message: text.render_current(),
            },
            ServiceResult::Cancelled => OperationEvent::Failed {
                message: i18n::tr!("platform-management-cancelled"),
            },
            ServiceResult::Denied(text) | ServiceResult::Failed(text) => OperationEvent::Failed {
                message: text.render_current(),
            },
            ServiceResult::Unknown(text) => OperationEvent::Disconnected {
                message: text.render_current(),
            },
            _ => unreachable!("only final outcomes finish a package operation"),
        };
        self.job.emit(&event);
    }
}

fn unknown_result() -> ServiceResult {
    ServiceResult::Unknown(i18n::msg!("sdk-operation-unknown").into())
}
