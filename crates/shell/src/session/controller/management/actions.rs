use super::*;
use crate::session::*;

impl ShellSession {
    pub(super) fn management_action_enabled(&self, action: &ManagementAction) -> bool {
        let state = &self.pages.management.management_state;
        action.disabled_reason.is_none()
            && ((state.operation_job.is_none() && state.draft_job.is_none())
                || state.application.page().view_action(&action.id)
                || matches!(
                    action.id.as_str(),
                    "cancel_operation"
                        | "more_actions"
                        | "current_task"
                        | "expert_mode"
                        | "query_refresh"
                        | "query_details"
                        | "selection_mode"
                ))
    }

    pub(super) fn management_form_submit_disabled(&self, form: &ManagementEditor) -> bool {
        match &form.purpose {
            FormPurpose::Configuration(action) if action == "check" => {
                self.config_save_disabled(&form.fields)
            }
            FormPurpose::Scheduled(wizard) => wizard.submit_disabled(),
            FormPurpose::Action(action, row) => {
                let state = &self.pages.management.management_state;
                !self.management_action_enabled(action)
                    || state.target_changed(row.as_ref())
                    || state
                        .application
                        .page()
                        .unavailable(&AppEvent::Submit(action.id.clone()))
            }
            _ => false,
        }
    }

    pub(in crate::session) fn all_management_actions(
        &self,
    ) -> Vec<(ManagementAction, Option<ManagementRow>)> {
        let mut actions = Vec::new();
        if self.management_multiselect_available() {
            actions.extend(self.selected_management_actions());
        } else if let Some(row) = self
            .pages
            .management
            .management_state
            .snapshot
            .rows
            .get(self.pages.management.management_state.selected)
        {
            for action in &row.actions {
                actions.push((action.clone(), Some(row.clone())));
            }
        }
        actions.extend(
            self.pages
                .management
                .management_state
                .snapshot
                .actions
                .iter()
                .cloned()
                .map(|a| (a, None)),
        );
        let page = self.pages.management.management_state.application.page();
        if let Some(filter) = self.backup_filter_action() {
            actions.push((filter, None));
        }
        if self.management_multiselect_available() {
            actions.push((
                ManagementAction {
                    id: "selection_mode".into(),
                    label: i18n::tr!(if self.pages.management.management_state.selection().mode {
                        "selection-finish"
                    } else {
                        "selection-start"
                    }),
                    ..Default::default()
                },
                None,
            ));
        }
        if self
            .pages
            .management
            .management_state
            .operation_job
            .is_some()
        {
            actions.push((
                ManagementAction {
                    id: "cancel_operation".into(),
                    label: i18n::tr!("management-action-cancel-operation"),
                    confirm: true,
                    dangerous: true,
                    ..Default::default()
                },
                None,
            ));
        }
        for (id, reason) in page.disabled {
            for (action, _) in &mut actions {
                if action.id == id {
                    action.disabled_reason = Some(reason.render_current());
                }
            }
        }
        actions
    }

    pub(in crate::session) fn management_actions(
        &self,
    ) -> Vec<(ManagementAction, Option<ManagementRow>)> {
        let state = &self.pages.management.management_state;
        let all = self.all_management_actions();
        let page = state.application.page();
        let available = all
            .iter()
            .map(|(action, _)| tundra_sdk::management::Available {
                id: &action.id,
                enabled: action.disabled_reason.is_none(),
                primary: action.primary,
            })
            .collect::<Vec<_>>();
        let mut primary = page
            .primary_indices(&available)
            .into_iter()
            .map(|index| all[index].clone())
            .collect::<Vec<_>>();
        if !page.menu_only
            && state.can_show_details()
            && (state.snapshot.rows.is_empty() || state.problem.is_some())
        {
            primary.push((
                ManagementAction {
                    id: "query_details".into(),
                    ..Default::default()
                },
                None,
            ));
        }
        if page.menu_only || all.iter().any(|(action, _)| action.id != "selection_mode") {
            primary.push((
                ManagementAction {
                    id: "more_actions".into(),
                    label: i18n::tr!("management-more-actions"),
                    ..Default::default()
                },
                None,
            ));
        }
        if page.menu_only {
            return primary;
        }
        if state.auto_admin_job.is_some() {
            primary.push((
                ManagementAction {
                    id: "current_task".into(),
                    label: i18n::tr!("management-current-task"),
                    ..Default::default()
                },
                None,
            ));
        }
        for &id in page.details {
            primary.push(
                all.iter()
                    .find(|(action, _)| action.id == id)
                    .cloned()
                    .unwrap_or_else(|| {
                        (
                            ManagementAction {
                                id: id.into(),
                                disabled_reason: Some(i18n::tr!("management-action-not-available")),
                                ..Default::default()
                            },
                            None,
                        )
                    }),
            );
        }
        if let Some(selection) = all.iter().find(|(action, _)| action.id == "selection_mode") {
            primary.push(selection.clone());
        }
        let advanced = all
            .into_iter()
            .filter(|(action, _)| {
                !primary
                    .iter()
                    .any(|(shown, _)| shown.id == action.id && shown.values == action.values)
            })
            .map(|(mut action, row)| {
                if page.advanced_form == Some(action.id.as_str()) {
                    action.values.insert("__advanced".into(), "true".into());
                }
                (action, row)
            })
            .collect::<Vec<_>>();
        if !advanced.is_empty() {
            primary.push((
                ManagementAction {
                    id: "expert_mode".into(),
                    label: i18n::tr!("management-expert-mode"),
                    ..Default::default()
                },
                None,
            ));
            primary.extend(advanced);
        }
        primary
    }

    pub(super) fn management_workspace_model(
        &self,
        actions: &[(ManagementAction, Option<ManagementRow>)],
    ) -> Option<ui::ManagementWorkspace> {
        let state = &self.pages.management.management_state;
        if state.application.page().menu_only {
            return None;
        }
        let toggle = actions
            .iter()
            .position(|(action, _)| action.id == "expert_mode");
        let primary_end = toggle.unwrap_or(actions.len());
        Some(ui::ManagementWorkspace {
            primary_actions: (0..primary_end).collect(),
            advanced_toggle: toggle,
            advanced_actions: toggle
                .map(|index| (index + 1..actions.len()).collect())
                .unwrap_or_default(),
            advanced_open: state.application.page().state.expert_open,
            focus: state.workspace_focus,
            ..Default::default()
        })
    }

    pub(in crate::session) fn activate_management_action(&mut self, index: usize) {
        self.reset_management_form_view();
        let actions = self.management_actions();
        let Some((action, row)) = actions.get(index).cloned() else {
            return;
        };
        if let Some(workspace) = self.management_workspace_model(&actions) {
            self.pages.management.management_state.workspace_focus =
                if workspace.navigation_actions.contains(&index) {
                    ui::components::WorkspaceFocus::Navigation
                } else if Some(index) == workspace.advanced_toggle
                    || workspace.advanced_actions.contains(&index)
                {
                    ui::components::WorkspaceFocus::Advanced
                } else {
                    ui::components::WorkspaceFocus::Actions
                };
            self.pages.management.management_state.actions_focused = true;
            self.pages.management.management_state.selected_action = index;
            self.pages.management.management_state.filtering = false;
        }
        self.activate_management_item(action, row);
    }

    pub(super) fn open_management_action_menu(
        &mut self,
        mut items: Vec<(ManagementAction, Option<ManagementRow>)>,
    ) {
        items.sort_by(|(a, _), (b, _)| a.group.cmp(&b.group));
        let choices = items
            .iter()
            .map(|(a, _)| {
                let label = self.pages.management.management_state.action_label(a);
                let group = if a.group.is_empty() {
                    String::new()
                } else {
                    format!("{} · ", management_text("group", &a.group, &a.group))
                };
                let shortcut =
                    management_action_shortcut(&self.pages.management.management_state, &a.id)
                        .map(|(key, _)| format!("    {key}"))
                        .unwrap_or_default();
                format!("{group}{label}{shortcut}")
            })
            .collect::<Vec<_>>();
        self.pages.management.management_state.form = Some(ManagementEditor {
            instance: next_management_form_instance(),
            input_states: Default::default(),
            title: i18n::tr!("management-more-actions"),
            message: String::new(),
            message_scroll: 0,
            fields: vec![ManagementField {
                id: "action".into(),
                choices,
                ..Default::default()
            }],
            selected: 0,
            purpose: FormPurpose::Menu(items),
        });
        self.open_management_choice_field(0);
    }

    pub(in crate::session) fn activate_management_item(
        &mut self,
        action: ManagementAction,
        row: Option<ManagementRow>,
    ) {
        if action.id == "selection_mode" {
            self.toggle_management_selection_mode();
            return;
        }
        if self
            .pages
            .management
            .management_state
            .application
            .page()
            .wizard
            .contains(&action.id.as_str())
            && action.values.get("__advanced").map(String::as_str) != Some("true")
            && self.management_action_enabled(&action)
        {
            self.begin_scheduled_wizard(action, row);
            return;
        }
        if action.id == "expert_mode" {
            self.pages
                .management
                .management_state
                .application
                .update(AppEvent::ToggleExpert);
            return;
        }
        if action.id == "query_refresh" {
            self.management_touch_control(ui::ManagementControl::Refresh);
            return;
        }
        if action.id == "query_details" {
            self.toggle_management_details();
            return;
        }
        if action.id == "current_task" {
            self.management_touch_control(ui::ManagementControl::Terminal);
            return;
        }
        if action.id == "more_actions" {
            let mut items = self.all_management_actions();
            items.retain(|(action, _)| action.id != "selection_mode");
            self.open_management_action_menu(items);
            return;
        }
        if let Some(reason) = &action.disabled_reason {
            self.notify_status(i18n::msg!("management-problem-unavailable"));
            self.pages.management.management_state.output = reason.clone();
            return;
        }
        if !self.management_action_enabled(&action) {
            self.notify_status(i18n::msg!("management-operation-running"));
            return;
        }
        let mut message = row
            .as_ref()
            .map(|r| r.cells.join(" · "))
            .unwrap_or_default();
        if let Some(selection) = action.values.get(platform::management::selection::KEY) {
            let targets: Vec<platform::management::selection::Target> =
                serde_json::from_str(selection).expect("selected targets");
            message = targets
                .into_iter()
                .map(|target| self.management_target_label(&target.id, &target.identity))
                .collect::<Vec<_>>()
                .join("\n");
        }
        if action
            .fields
            .iter()
            .any(|field| field.control == FieldControl::Permissions)
        {
            message = format!(
                "{}\n{}",
                i18n::tr!("permissions-help"),
                i18n::tr!("permissions-search-help")
            );
        }
        if self.pages.management.management_state.kind == Some(ManagementKind::SystemSettings) {
            message = format!(
                "{}\n{}",
                i18n::tr!("system-settings-help"),
                if action.id == "set_system_ntp_servers" {
                    i18n::tr!("system-settings-servers-help")
                } else {
                    String::new()
                }
            );
        }
        let confirmation = self
            .pages
            .management
            .management_state
            .action_confirmation(&action.id);
        if let Some(text) = &confirmation {
            message = format!("{text}\n{message}");
        }
        if confirmation.is_some()
            || (action.confirm && !action.privileged)
            || !action.fields.is_empty()
        {
            self.reset_management_form_view();
            self.pages.management.management_state.form = Some(ManagementEditor {
                instance: next_management_form_instance(),
                input_states: Default::default(),
                message_scroll: 0,
                title: self.pages.management.management_state.action_label(&action),
                message,
                fields: action.fields.clone(),
                selected: usize::from(action.fields.is_empty()),
                purpose: FormPurpose::Action(action, row),
            });
        } else {
            self.perform_management_action(action, row);
        }
    }

    pub(in crate::session) fn perform_management_action(
        &mut self,
        action: ManagementAction,
        row: Option<ManagementRow>,
    ) {
        let state = &mut self.pages.management.management_state;
        if state.target_changed(row.as_ref()) {
            self.notify_status(i18n::msg!("management-problem-unavailable"));
            return;
        }
        let Some(effect) = state
            .application
            .update(AppEvent::Submit(action.id.clone()))
            .into_iter()
            .next()
        else {
            return;
        };
        if effect == AppEffect::Unavailable {
            self.notify_status(i18n::msg!("management-problem-unavailable"));
            return;
        }
        if self.perform_task_center_action(&effect, &action, row.as_ref()) {
            return;
        }
        if self.handle_backup_view_action(&effect, &action) {
            return;
        }
        let mut values = action.values.clone();
        values.extend(
            action
                .fields
                .iter()
                .map(|f| (f.id.clone(), f.value.clone())),
        );
        if effect == AppEffect::LocateFile {
            if let Some(path) = values
                .get("path")
                .or_else(|| row.as_ref().and_then(|r| r.identity.get("path")))
            {
                let path = PathBuf::from(path);
                if !path.exists() {
                    self.notify_page_error(i18n::msg!("management-path-missing"));
                    return;
                }
                #[cfg(target_os = "linux")]
                if let Some(identity) = row.as_ref().map(|r| &r.identity) {
                    use std::os::unix::fs::MetadataExt;
                    if let (Some(device), Some(inode)) =
                        (identity.get("device"), identity.get("inode"))
                    {
                        let valid = std::fs::symlink_metadata(&path).is_ok_and(|m| {
                            !m.file_type().is_symlink()
                                && device.parse::<u64>().ok() == Some(m.dev())
                                && inode.parse::<u64>().ok() == Some(m.ino())
                        });
                        if !valid {
                            self.notify_page_error(i18n::msg!("management-path-missing"));
                            return;
                        }
                    }
                }
                if path.is_dir() {
                    self.pages.management.management_state.pending_directory = Some(path);
                } else {
                    self.pages.management.management_state.pending_directory =
                        path.parent().map(PathBuf::from);
                    self.pages.management.management_state.pending_select = Some(path);
                }
            }
            return;
        }
        if effect == AppEffect::OpenService {
            if let Some(unit) = values.get("unit").cloned() {
                let mut query = ManagementQuery::new(ManagementKind::Services);
                query.target = Some(unit);
                query.scope = values
                    .get("scope")
                    .cloned()
                    .unwrap_or_else(|| "system".into());
                self.open_management_query(query);
            }
            return;
        }
        if effect == AppEffect::Dependencies {
            if let Some(query) = &mut self.pages.management.management_state.query {
                query.target = row.as_ref().map(|r| r.id.clone());
            }
            self.refresh_management();
            return;
        }
        #[cfg(target_os = "linux")]
        if effect == AppEffect::SortScan {
            if let Some(sort) = values.get("sort") {
                if let Err(error) = platform::management::disks::sort_scan_results(
                    &mut self.pages.management.management_state.snapshot,
                    sort,
                ) {
                    self.notify_page_error(i18n::msg!(
                        problem::OperationProblem::from_error(&error).summary_key
                    ));
                    self.pages.management.management_state.output = error.to_string();
                } else {
                    self.pages.management.management_state.publish_records();
                }
            }
            return;
        }
        if effect == AppEffect::EditConfiguration {
            if let Some(path) = values.get("path") {
                let path = PathBuf::from(path);
                let draft = values.get("content").map(|content| ConfigDraft {
                    path: path.clone(),
                    content: content.clone(),
                    validator: values
                        .get("validator")
                        .cloned()
                        .unwrap_or_else(|| "auto".into()),
                    service: values.get("service").cloned(),
                    scope: values
                        .get("scope")
                        .cloned()
                        .unwrap_or_else(|| "system".into()),
                    expected_content: values.get("expected_content").cloned(),
                });
                self.begin_config_editor(
                    path,
                    draft,
                    values.get("validator").cloned(),
                    values.get("service").cloned(),
                    values
                        .get("scope")
                        .cloned()
                        .unwrap_or_else(|| "system".into()),
                );
                self.pages.editor.editor_config.compare_path = values.get("compare_path").cloned();
            }
            return;
        }
        #[cfg(target_os = "linux")]
        if effect == AppEffect::PrepareDraft {
            let command = ManagementCommand {
                kind: self
                    .pages
                    .management
                    .management_state
                    .kind
                    .unwrap_or(ManagementKind::SystemConfig),
                action: action.id.clone(),
                target: row.as_ref().map(|r| r.id.clone()),
                values,
                identity: row.as_ref().map(|r| r.identity.clone()).unwrap_or_default(),
            };
            self.prepare_management_draft(command);
            return;
        }
        if effect == AppEffect::OpenDirectory {
            self.pages.management.management_state.pending_directory =
                values.get("directory").map(PathBuf::from).or_else(|| {
                    row.as_ref()
                        .and_then(|r| r.identity.get("directory").map(PathBuf::from))
                });
            return;
        }
        if let AppEffect::ChangeView(scope) = &effect {
            if let Some(query) = &mut self.pages.management.management_state.query {
                if let Some(scope) = scope {
                    query.scope = scope.clone();
                }
                for (key, value) in values {
                    if key == "scope" {
                        query.scope = value;
                    } else {
                        query.options.insert(key, value);
                    }
                }
            }
            let state = &mut self.pages.management.management_state;
            let scope = state
                .query
                .as_ref()
                .map(|q| q.scope.clone())
                .unwrap_or_default();
            state.application.update(AppEvent::Scope(scope));
            self.refresh_management();
            return;
        }
        if effect == AppEffect::OpenLogs {
            if let Some(row) = row {
                let unit = values.get("unit").unwrap_or(&row.id);
                let scope = values
                    .get("scope")
                    .or(row.identity.get("scope"))
                    .map(String::as_str)
                    .unwrap_or("system");
                self.open_related_logs(
                    unit,
                    scope,
                    values.get("boot_id").map(String::as_str),
                    values.get("invocation_id").map(String::as_str),
                    values.get("since_usec").and_then(|s| s.parse().ok()),
                );
            }
            return;
        }
        if action.id == "cancel_operation" {
            self.management_send(OperationInput::Cancel);
            return;
        }
        if action.id == "recover" {
            if let Some(socket) = values.get("socket") {
                self.start_management_operation(
                    None,
                    false,
                    false,
                    Some(PathBuf::from(socket)),
                    None,
                );
            }
            return;
        }
        let Some(kind) = self.pages.management.management_state.kind else {
            return;
        };
        if let AppEffect::InspectScope(scope) = effect {
            values.insert("scope".into(), scope);
        }
        let mut description = std::iter::once(management_title(kind))
            .chain(std::iter::once(
                self.pages.management.management_state.action_label(&action),
            ))
            .chain(row.as_ref().map(|r| {
                if kind == ManagementKind::Tasks {
                    r.cells.first().cloned().unwrap_or_else(|| r.id.clone())
                } else {
                    self.management_target_label(&r.id, &r.identity)
                }
            }))
            .chain(
                action
                    .values
                    .get(platform::management::selection::KEY)
                    .into_iter()
                    .flat_map(|selection| {
                        serde_json::from_str::<Vec<platform::management::selection::Target>>(
                            selection,
                        )
                        .expect("selected targets")
                        .into_iter()
                        .map(|target| self.management_target_label(&target.id, &target.identity))
                    }),
            )
            .chain(
                action
                    .fields
                    .iter()
                    .filter(|field| !field.secret)
                    .map(|field| format!("{}: {}", field.label, field.value)),
            )
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(text) = self
            .pages
            .management
            .management_state
            .action_confirmation(&action.id)
        {
            description = format!("{text}\n{description}");
        }
        let command = ManagementCommand {
            kind,
            action: action.id,
            target: row.as_ref().map(|r| r.id.clone()),
            identity: row.as_ref().map(|r| r.identity.clone()).unwrap_or_default(),
            values,
        };
        if kind == ManagementKind::SystemSettings
            && let Some(unit) = command.values.get("unit")
            && let Some(query) = &mut self.pages.management.management_state.query
        {
            query.options.insert("provider".into(), unit.clone());
        }
        self.start_management_operation(
            Some(command),
            action.privileged,
            action.requires_approval,
            None,
            Some(description),
        );
    }

    pub(in crate::session) fn management_send(&self, input: OperationInput) {
        if let Some(job) = &self.pages.management.management_state.operation_job {
            let _ = job.0.responses.send(input);
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::session) fn prepare_management_draft(&mut self, command: ManagementCommand) {
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            self.notify_page_error(i18n::msg!("management-worker-unavailable"));
            return;
        };
        let (job, _) = self.management_job();
        let output = Arc::downgrade(&job.0);
        let cancelled = job.0.cancelled.clone();
        self.pages.management.management_state.revision = self
            .pages
            .management
            .management_state
            .revision
            .wrapping_add(1);
        let id =
            TaskId::new(format!("management-draft-{}", job.0.id)).expect("bounded draft task name");
        group.reap_finished();
        match group.spawn_thread(TaskSpec::one_shot(id), move || {
            let result = match command.kind {
                ManagementKind::Services => {
                    platform::management::services::prepare_config_draft(&command, &cancelled)
                }
                ManagementKind::Packages => {
                    platform::management::packages::prepare_config_draft(&command, &cancelled)
                }
                ManagementKind::Disks => {
                    platform::management::disks::automatic_mount_draft(&command, &cancelled)
                }
                _ => Err(ManagementError::InvalidInput(
                    "No configuration draft for this application".into(),
                )),
            };
            if let Some(output) = output.upgrade() {
                *output.draft.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                platform::task_events::notify();
            }
        }) {
            Ok(worker) => {
                *job.0.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
                self.register_management_job(&job, TaskDomain::ManagementDraft, TaskClass::Query);
                self.pages.management.management_state.draft_job = Some(job);
                self.pages.management.management_state.status = i18n::tr!("management-working");
            }
            Err(e) => {
                self.notify_page_error(i18n::msg!("management-worker-unavailable"));
                self.pages.management.management_state.output = e.to_string();
            }
        }
    }

    pub(in crate::session) fn start_management_operation(
        &mut self,
        command: Option<ManagementCommand>,
        privileged: bool,
        requires_approval: bool,
        socket: Option<PathBuf>,
        description: Option<String>,
    ) {
        let refreshing_authorized = command.as_ref().is_some_and(|command| {
            self.pages
                .management
                .management_state
                .snapshot
                .refresh_action
                .as_ref()
                .is_some_and(|action| action.id == command.action)
        });
        let configuration_operation = command
            .as_ref()
            .is_some_and(|c| c.kind == ManagementKind::SystemConfig);
        let task_class = if command.as_ref().is_some_and(|command| {
            (command.kind == ManagementKind::Tasks && command.action == "task_output")
                || command.action.starts_with("inspect_")
                || command.action.starts_with("preview_")
                || (command.kind == ManagementKind::SystemConfig
                    && matches!(
                        command.action.as_str(),
                        "read" | "rebase" | "compare" | "check" | "history"
                    ))
        }) {
            TaskClass::Query
        } else {
            TaskClass::Operation
        };
        #[cfg(target_os = "linux")]
        let privileged = privileged
            || socket
                .as_ref()
                .is_some_and(|path| platform::management::helper::requires_authorized_attach(path));
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            return;
        };
        let (job, rx) = self.management_job();
        let description = description.unwrap_or_else(|| i18n::tr!("aa-reconnect"));
        let requires_approval = privileged
            || requires_approval
            || command
                .as_ref()
                .is_some_and(|c| c.kind == ManagementKind::SystemConfig && c.action == "reload");
        let Some(aa) = self.begin_auto_admin_with_class(
            description,
            requires_approval,
            job.0.responses.clone(),
            task_class,
            command
                .as_ref()
                .map_or("management", |command| command.kind.id()),
        ) else {
            return;
        };
        let state = &mut self.pages.management.management_state;
        state.auto_admin_job = Some(aa.clone());
        #[cfg(target_os = "linux")]
        let mut command = command;
        #[cfg(target_os = "linux")]
        if let Some(command) = &mut command {
            if let Some(id) = aa.history_id() {
                command.values.insert("__tundra_history_id".into(), id);
                command
                    .values
                    .insert("__tundra_history_name".into(), aa.history_name());
            }
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        aa.enable_helper_control();
        let worker_aa = aa.clone();
        #[cfg(target_os = "linux")]
        let authority = self.privilege_session.clone();
        let output = Arc::downgrade(&job.0);
        let cancelled = job.0.cancelled.clone();
        let task = TaskId::new(format!(
            "management-operation-{}-{}",
            self.pages
                .management
                .management_state
                .kind
                .map(ManagementKind::id)
                .unwrap_or("unknown"),
            job.0.id
        ))
        .expect("fixed management task name");
        match crate::session::controller::auto_admin::spawn_task(
            &group,
            task,
            self.language.clone(),
            Some(&aa),
            move || {
                let emit = |event| {
                    worker_aa.emit(&event);
                    let mut event = Some(event);
                    while !cancelled.load(Ordering::Relaxed) {
                        let Some(shared) = output.upgrade() else {
                            return;
                        };
                        if shared.discard_output.load(Ordering::Relaxed) {
                            return;
                        }
                        let mut events = shared.events.lock().unwrap_or_else(|e| e.into_inner());
                        if events.len() < 512 {
                            events.push_back(event.take().expect("event queued once"));
                            drop(events);
                            platform::task_events::notify();
                            return;
                        }
                        drop(events);
                        drop(shared);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                };
                let result = worker_aa.run_approved(std::convert::identity, || {
                    platform::management::client::run(
                        #[cfg(target_os = "linux")]
                        &authority,
                        command,
                        privileged,
                        socket,
                        rx,
                        &cancelled,
                        &emit,
                    )
                });
                if let Err(error) = result {
                    if matches!(
                        &error,
                        ManagementError::Cancelled
                            | ManagementError::PermissionDenied(_)
                            | ManagementError::InvalidInput(_)
                            | ManagementError::Unavailable(_)
                            | ManagementError::MissingDependency(_)
                            | ManagementError::UnsupportedEnvironment(_)
                    ) {
                        emit(OperationEvent::Problem {
                            problem: problem::OperationProblem::from_error(&error),
                        });
                        emit(OperationEvent::Failed {
                            message: error.to_string(),
                        });
                    } else {
                        emit(OperationEvent::Disconnected {
                            message: error.to_string(),
                        });
                    }
                }
            },
        ) {
            Ok(worker) => {
                self.pages.management.management_state.refreshing_authorized =
                    refreshing_authorized;
                if refreshing_authorized {
                    self.pages.management.management_state.last_language_attempt =
                        Some(job.0.language.clone());
                }
                self.pages
                    .management
                    .management_state
                    .configuration_operation = configuration_operation;
                self.pages.management.management_state.problem = None;
                *job.0.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
                self.register_management_job(&job, TaskDomain::ManagementOperation, task_class);
                self.pages.management.management_state.operation_job = Some(job);
                self.pages.management.management_state.outcome = None;
                if !configuration_operation {
                    self.pages.management.management_state.received_snapshot = false;
                }
                self.pages.management.management_state.output.clear();
                self.pages.management.management_state.parser = None;
                self.pages.management.management_state.status = i18n::tr!("management-working");
                self.resize_management_terminal();
            }
            Err(error) => {
                self.pages.management.management_state.refreshing_authorized = false;
                self.pages.management.management_state.refresh_requested = false;
                self.notify_page_error(i18n::msg!("management-worker-unavailable"));
                self.pages.management.management_state.output = error.to_string();
            }
        }
    }

    pub(in crate::session) fn submit_management_form(&mut self) {
        if self
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .is_some_and(|form| self.management_form_submit_disabled(form))
        {
            return;
        }
        let Some(mut form) = self.pages.management.management_state.form.take() else {
            return;
        };
        if form
            .fields
            .iter()
            .any(|f| f.required && f.value.trim().is_empty())
        {
            form.message = i18n::tr!("management-required");
            form.message_scroll = 0;
            self.pages.management.management_state.form = Some(form);
            return;
        }
        match form.purpose {
            FormPurpose::Scheduled(wizard) => self.submit_scheduled_step(wizard, form.fields),
            FormPurpose::Configuration(action) => self.submit_config_form(&action, form.fields),
            FormPurpose::Menu(items) => {
                let selected = self.pages.management.management_state.choice_selected;
                self.reset_management_form_view();
                if let Some((action, row)) = items.get(selected).cloned() {
                    self.activate_management_item(action, row);
                }
            }
            FormPurpose::Action(mut action, row) => {
                action.fields = form.fields;
                self.perform_management_action(action, row);
            }
            FormPurpose::Answer(id) => {
                let value = form
                    .fields
                    .first_mut()
                    .map(|f| std::mem::take(&mut f.value))
                    .unwrap_or_default();
                self.management_send(OperationInput::Answer { id, value });
            }
        }
    }

    pub(in crate::session) fn cancel_management_form(&mut self) {
        if self.cancel_scheduled_step() {
            return;
        }
        if self.confirm_management_discard(false) {
            return;
        }
        if self
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .is_some_and(ManagementEditor::requires_answer)
        {
            self.notify_status(i18n::msg!("management-config-needs-answer"));
            return;
        }
        if self
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .is_some_and(|form| matches!(form.purpose, FormPurpose::Answer(_)))
        {
            self.management_send(OperationInput::Cancel);
        }
        if let Some(mut form) = self.pages.management.management_state.form.take() {
            use zeroize::Zeroize;
            for field in &mut form.fields {
                if field.secret {
                    field.value.zeroize();
                }
            }
        }
        self.reset_management_form_view();
    }

    pub(in crate::session) fn confirm_management_discard(&mut self, close: bool) -> bool {
        let state = &mut self.pages.management.management_state;
        if close && state.application.request_close() != tundra_sdk::Close::Allow {
            return true;
        }
        if !matches!(
            state.kind,
            Some(ManagementKind::FilePermissions | ManagementKind::SystemSettings)
        ) {
            return false;
        }
        let dirty = state.form.as_ref().is_some_and(|form| {
            matches!(&form.purpose, FormPurpose::Action(action, _) if action.fields != form.fields
                || action.fields.iter().any(|field| field.control == FieldControl::Permissions
                    && action.values.get(&format!("{}_initial", field.id)).is_some_and(|initial| initial != &field.value)))
        });
        if !dirty {
            return false;
        }
        let id = self.active_page_id();
        self.notify_modal_with_options(ShellNotification::modal(
            i18n::msg!("permissions-discard-title"),
            i18n::msg!("permissions-discard-message"),
            ui::NotificationTone::Warning,
            vec![
                ShellNotificationAction::new("discard", i18n::msg!("permissions-discard"))
                    .with_follow_up(ShellCommand::ManagementDiscardForm(id, close)),
                ShellNotificationAction::new("stay", i18n::msg!("page-close-stay"))
                    .cancel()
                    .with_shortcut(InputKey::Escape),
            ],
        ));
        true
    }
    pub(in crate::session) fn discard_management_form(&mut self) {
        self.pages.management.management_state.form = None;
        self.reset_management_form_view();
    }
}
