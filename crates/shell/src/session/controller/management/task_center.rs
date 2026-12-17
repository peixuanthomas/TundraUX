use super::*;
use platform::task_history::HistoryStore;
use std::collections::BTreeSet;

impl ShellSession {
    pub(in crate::session) fn task_origin(&self, operation: &'static str) -> &'static str {
        match self.window_owner {
            WindowOwner::App(app) => app.id(),
            WindowOwner::Local | WindowOwner::Shell => operation,
        }
    }

    pub(in crate::session) fn toggle_tasks(&mut self) {
        if self.active_screen() == ShellScreen::Management
            && self.pages.management.management_state.kind == Some(ManagementKind::Tasks)
        {
            self.return_from_screen(ShellScreen::Management);
            return;
        }
        self.open_management_query(self.tasks_query());
    }

    pub(in crate::session) fn tasks_query(&self) -> ManagementQuery {
        let mut query = ManagementQuery::new(ManagementKind::Tasks);
        if let Some(storage) = &self.storage_manager {
            query.options.insert(
                "local_history_root".into(),
                storage
                    .layout()
                    .data_path
                    .join("task-history")
                    .display()
                    .to_string(),
            );
        }
        query
    }

    fn local_task_store(&self) -> Result<HistoryStore, ManagementError> {
        self.storage_manager
            .as_ref()
            .map(|storage| {
                Ok(HistoryStore::new(
                    storage.layout().data_path.join("task-history"),
                ))
            })
            .unwrap_or_else(platform::management::task_history::local_store)
    }

    pub(super) fn merge_task_history_snapshot(
        &mut self,
        snapshot: &mut ManagementSnapshot,
        query: Option<&ManagementQuery>,
    ) {
        if self.pages.management.management_state.kind != Some(ManagementKind::Tasks) {
            return;
        }
        let query = query
            .cloned()
            .or_else(|| self.pages.management.management_state.query.clone())
            .unwrap_or_else(|| ManagementQuery::new(ManagementKind::Tasks));
        if query
            .options
            .get("personal_refresh")
            .is_some_and(|value| value == "true")
            && !snapshot
                .task_history_usage
                .iter()
                .any(|usage| usage.source != "local")
        {
            let old = &self.pages.management.management_state.snapshot;
            snapshot.refresh_action = old.refresh_action.clone();
            snapshot.task_history_usage.extend(
                old.task_history_usage
                    .iter()
                    .filter(|usage| usage.source != "local")
                    .cloned(),
            );
            snapshot.rows.extend(
                old.rows
                    .iter()
                    .filter(|row| {
                        row.identity
                            .get("bucket")
                            .is_some_and(|bucket| bucket != "local")
                    })
                    .cloned()
                    .map(|mut row| {
                        row.identity.insert("cached_system".into(), "true".into());
                        row
                    }),
            );
            if snapshot
                .task_history_usage
                .iter()
                .any(|usage| usage.source != "local")
            {
                snapshot.notices.push(i18n::tr!("task-system-cached"));
            }
        }
        if !snapshot
            .task_history_usage
            .iter()
            .any(|usage| usage.source == "local")
        {
            if let Ok(store) = self.local_task_store() {
                if let Err(error) = platform::management::task_history::append_store(
                    snapshot, &query, &store, "local", false,
                ) {
                    snapshot.notices.push(error.to_string());
                }
            }
        }
        platform::management::task_history::finish_snapshot(snapshot);
        let mut active = snapshot
            .task_history_usage
            .iter()
            .flat_map(|usage| usage.active_ids.iter().cloned())
            .collect::<BTreeSet<_>>();
        if let Ok(store) = self.local_task_store() {
            active.retain(|id| {
                store.read(id).ok().is_none_or(|summary| {
                    summary.status.active() && platform::task_history::owner_running(&summary)
                })
            });
        }
        self.tasks.known_active_history(active);
    }

    pub(super) fn refresh_personal_task_history(&mut self) {
        let authorized = self
            .pages
            .management
            .management_state
            .snapshot
            .refresh_action
            .take();
        if let Some(query) = &mut self.pages.management.management_state.query {
            query
                .options
                .insert("personal_refresh".into(), "true".into());
        }
        self.refresh_management();
        self.pages
            .management
            .management_state
            .snapshot
            .refresh_action = authorized;
        if let Some(query) = &mut self.pages.management.management_state.query {
            query.options.remove("personal_refresh");
        }
    }

    pub(super) fn apply_task_output(&mut self, offset: u64, end: u64, total: u64, text: String) {
        let state = &mut self.pages.management.management_state;
        state.output = format!(
            "{}\n{text}",
            i18n::tr!(
                "app-tasks-output-range",
                start = offset,
                end = end,
                total = total
            )
        );
        state.output_scroll = 0;
        state.terminal_mode = true;
        state.parser = None;
        state
            .application
            .update(AppEvent::Output { offset, end, total });
    }

    pub(super) fn perform_task_center_action(
        &mut self,
        effect: &AppEffect,
        action: &ManagementAction,
        row: Option<&ManagementRow>,
    ) -> bool {
        if self.pages.management.management_state.kind != Some(ManagementKind::Tasks) {
            return false;
        }
        if !matches!(effect, AppEffect::ReadOutput(_)) {
            let state = &mut self.pages.management.management_state;
            state.terminal_mode = false;
            state.application.update(AppEvent::CloseOutput);
        }
        let mut values = action.values.clone();
        values.extend(
            action
                .fields
                .iter()
                .map(|field| (field.id.clone(), field.value.clone())),
        );
        match effect {
            AppEffect::FilterTasks | AppEffect::NextTasks | AppEffect::FirstTasks => {
                if let Some(query) = &mut self.pages.management.management_state.query {
                    query.options.remove("before");
                    if *effect == AppEffect::FilterTasks {
                        if let Some(status) = values.get("status") {
                            if let Some(id) = ["all", "active", "attention", "finished"]
                                .into_iter()
                                .find(|id| {
                                    *id == status
                                        || i18n::tr!(format!("task-state-{id}")) == *status
                                })
                            {
                                query.options.insert("status".into(), id.into());
                            }
                        }
                    }
                    if *effect == AppEffect::NextTasks {
                        if let Some(before) = values.get("before") {
                            query.options.insert("before".into(), before.clone());
                        }
                    }
                }
                self.refresh_management();
                true
            }
            AppEffect::ReturnToTask => {
                if let Some(row) = row {
                    let id = row
                        .identity
                        .get("history_id")
                        .map(String::as_str)
                        .unwrap_or("");
                    if let Some((_, _, Some(page))) = self.tasks.history_task(id) {
                        if self.activate_task_page(page) {
                            return true;
                        }
                    }
                    if self.window_task_ids.contains(id) {
                        self.window_task_action = Some((id.to_owned(), false));
                        return true;
                    }
                    self.notify_status(i18n::msg!("app-tasks-page-closed"));
                    match row.identity.get("origin").map(String::as_str).unwrap_or("") {
                        "launcher" => self.open_launcher(platform::native_platform().as_ref()),
                        "tasks" => {}
                        origin => {
                            let key = match origin {
                                "update" => "settings",
                                "script" => "script-editor",
                                _ => origin,
                            };
                            if let Some(launch) = WindowLaunch::for_builtin(key) {
                                launch.activate(self, platform::native_platform().as_ref());
                            }
                        }
                    }
                }
                true
            }
            AppEffect::CancelTask => {
                if let Some(row) = row {
                    if let Some(id) = row.identity.get("history_id")
                        && self.window_task_ids.contains(id)
                    {
                        self.window_task_action = Some((id.clone(), true));
                        return true;
                    }
                    if let Some((domain, request, _)) = row
                        .identity
                        .get("history_id")
                        .and_then(|id| self.tasks.history_task(id))
                    {
                        self.tasks.cancel(domain, request);
                        self.refresh_management();
                        return true;
                    }
                }
                false
            }
            AppEffect::ReadOutput(offset) => {
                let Some(row) = row else {
                    return true;
                };
                let offset = *offset;
                if row
                    .identity
                    .get("bucket")
                    .is_some_and(|bucket| bucket != "local")
                {
                    let mut action = action.clone();
                    action.id = "task_output".into();
                    action.values.insert("offset".into(), offset.to_string());
                    let command = ManagementCommand {
                        kind: ManagementKind::Tasks,
                        action: action.id,
                        target: Some(row.id.clone()),
                        identity: row.identity.clone(),
                        values: action.values,
                    };
                    self.start_management_operation(
                        Some(command),
                        action.privileged,
                        false,
                        None,
                        Some(i18n::tr!("app-tasks-action-task-output")),
                    );
                    return true;
                }
                let result = self.local_task_store().and_then(|store| {
                    store.output_text(
                        row.identity
                            .get("history_id")
                            .map(String::as_str)
                            .unwrap_or(""),
                        offset,
                        64 * 1024,
                    )
                });
                match result {
                    Ok(window) => {
                        self.apply_task_output(
                            window.offset,
                            window.end,
                            window.total,
                            window.text,
                        );
                    }
                    Err(error) => self.notify_page_error(error.to_string()),
                }
                true
            }
            AppEffect::PreviewTaskCleanup
                if row.is_some_and(|row| {
                    row.identity
                        .get("bucket")
                        .is_some_and(|bucket| bucket == "local")
                }) =>
            {
                let Some(row) = row else {
                    return true;
                };
                let id = row.identity.get("history_id").cloned().unwrap_or_default();
                match self
                    .local_task_store()
                    .and_then(|store| store.preview_cleanup(&[id]).map(|preview| (store, preview)))
                {
                    Ok((store, preview)) => {
                        let text = platform::management::task_history::cleanup_message(&preview);
                        let mut action = action.clone();
                        action.id = "task_cleanup_confirm".into();
                        action.values.insert(
                            "preview".into(),
                            serde_json::to_string(&preview).expect("task preview serializes"),
                        );
                        action.confirm = true;
                        action.dangerous = true;
                        self.pages.management.management_state.form = Some(ManagementEditor {
                            title: i18n::tr!("app-tasks-action-task-cleanup"),
                            message: text,
                            message_scroll: 0,
                            instance: PageInstanceId::new().get(),
                            input_states: Default::default(),
                            fields: vec![],
                            selected: 1,
                            purpose: FormPurpose::Action(action, Some(row.clone())),
                        });
                        let _ = store;
                    }
                    Err(error) => self.notify_page_error(error.to_string()),
                }
                true
            }
            AppEffect::CleanTask => {
                let result = values
                    .get("preview")
                    .ok_or_else(|| {
                        ManagementError::InvalidInput(i18n::tr!("task-history-invalid-id"))
                    })
                    .and_then(|text| {
                        serde_json::from_str(text)
                            .map_err(|error| ManagementError::InvalidInput(error.to_string()))
                    })
                    .and_then(|preview| self.local_task_store()?.cleanup(&preview));
                match result {
                    Ok(()) => self.refresh_management(),
                    Err(error) => self.notify_page_error(error.to_string()),
                };
                true
            }
            _ => false,
        }
    }
}
