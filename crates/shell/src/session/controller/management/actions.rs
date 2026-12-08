use super::*;
use crate::session::*;

impl ShellSession {
    pub(super) fn management_action_enabled(&self, action: &ManagementAction) -> bool {
        action.disabled_reason.is_none()
            && (self
                .pages
                .management
                .management_state
                .operation_job
                .is_none()
                || management_view_action(action)
                || matches!(
                    action.id.as_str(),
                    "cancel_operation"
                        | "more_actions"
                        | "current_task"
                        | "package_advanced"
                        | "expert_mode"
                        | "query_details"
                        | "selection_mode"
                ))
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
        if self.pages.management.management_state.selection_mode {
            for (action, _) in &mut actions {
                if matches!(action.id.as_str(), "upgrade_all" | "pacman_upgrade_all") {
                    action.disabled_reason = Some(i18n::tr!("selection-all-action"));
                }
            }
        }
        if self.pages.management.management_state.kind == Some(ManagementKind::Backups) {
            actions.push((self.backup_filter_action(), None));
        }
        if self.management_multiselect_available() {
            actions.push((
                ManagementAction {
                    id: "selection_mode".into(),
                    label: i18n::tr!(if self.pages.management.management_state.selection_mode {
                        "selection-finish"
                    } else {
                        "selection-start"
                    }),
                    ..Default::default()
                },
                None,
            ));
        }
        if self.pages.management.management_state.kind == Some(ManagementKind::Packages) {
            // Navigation must also remain available after a failed query or
            // when a subview has no rows.
            let backend = &self.pages.management.management_state.snapshot.backend;
            let homebrew = backend == "brew" || (cfg!(target_os = "macos") && backend.is_empty());
            for scope in [
                "search",
                "installed",
                "updates",
                "sources",
                "conflicts",
                "status",
            ] {
                if (homebrew || cfg!(windows))
                    && matches!(scope, "sources" | "conflicts" | "status")
                {
                    continue;
                }
                let id = format!("scope_{scope}");
                if !actions.iter().any(|(action, _)| {
                    action.id == id
                        || (action.id == "set_view"
                            && action
                                .values
                                .get("scope")
                                .is_some_and(|value| value == scope))
                }) {
                    actions.push((
                        ManagementAction {
                            id,
                            label: management_label(&format!("scope-{scope}"), scope),
                            group: "view".into(),
                            ..Default::default()
                        },
                        None,
                    ));
                }
            }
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
                    label: "Request cancellation".into(),
                    confirm: true,
                    dangerous: true,
                    ..Default::default()
                },
                None,
            ));
        }
        actions
    }

    pub(in crate::session) fn management_actions(
        &self,
    ) -> Vec<(ManagementAction, Option<ManagementRow>)> {
        if self.pages.management.management_state.kind == Some(ManagementKind::Tasks) {
            return self.task_center_actions();
        }
        if self.pages.management.management_state.kind == Some(ManagementKind::Packages) {
            return self.package_actions();
        }
        let all = self.all_management_actions();
        let kind = self.pages.management.management_state.kind;
        let preferred: &[&str] = match kind {
            Some(ManagementKind::Users) => &["user_create", "group_create", "set_view"],
            Some(ManagementKind::Services) => &["start", "stop", "restart", "view_logs"],
            Some(ManagementKind::Processes) => &["term", "cont"],
            Some(ManagementKind::Network) => &[
                "wifi-connect",
                "configure",
                "check",
                "wifi-scan",
                "check-again",
                "network-list",
            ],
            Some(ManagementKind::Disks) => {
                &["open_path", "open_directory", "mount", "unmount", "scan"]
            }
            Some(ManagementKind::Firewall) => &[
                "show_listening_ports",
                "show_firewall_rules",
                "add_rule",
                "remove_rule",
                "inspect_firewall",
            ],
            Some(ManagementKind::Ssh) => &[
                "inspect_ssh",
                "set_view",
                "ssh_configure",
                "user_ssh_add",
                "user_ssh_remove",
            ],
            Some(ManagementKind::Backups)
                if self
                    .pages
                    .management
                    .management_state
                    .query
                    .as_ref()
                    .is_some_and(|query| query.scope == "cleanup-preview") =>
            {
                &[
                    "cleanup_backups",
                    "cancel_cleanup_preview",
                    "backups_next_page",
                    "filter_backups",
                ]
            }
            Some(ManagementKind::Backups) => &[
                "preview_restore",
                "restore",
                "inspect_backups",
                "filter_backups",
                "backups_next_page",
                "backups_first_page",
            ],
            Some(ManagementKind::ScheduledTasks) => {
                &["create_task", "preview_task", "pause", "resume", "run_now"]
            }
            _ => &[],
        };
        let mut primary = preferred
            .iter()
            .filter_map(|id| all.iter().find(|(action, _)| action.id == *id).cloned())
            .collect::<Vec<_>>();
        if primary.is_empty()
            && !matches!(kind, Some(ManagementKind::Packages | ManagementKind::Users))
        {
            primary = all
                .iter()
                .filter(|(a, _)| a.primary)
                .cloned()
                .collect::<Vec<_>>();
        }
        if primary.is_empty()
            && !matches!(kind, Some(ManagementKind::Packages | ManagementKind::Users))
        {
            primary.extend(
                all.iter()
                    .filter(|(a, _)| {
                        a.disabled_reason.is_none()
                            && matches!(
                                a.id.as_str(),
                                "start"
                                    | "stop"
                                    | "view_logs"
                                    | "terminate"
                                    | "install"
                                    | "upgrade"
                                    | "wifi-connect"
                                    | "mount"
                                    | "open_path"
                                    | "open_directory"
                            )
                    })
                    .cloned(),
            );
        }
        if kind == Some(ManagementKind::Services)
            && self
                .pages
                .management
                .management_state
                .selection
                .as_ref()
                .is_none_or(|selection| selection.len() <= 1)
            && primary
                .iter()
                .any(|(action, _)| matches!(action.id.as_str(), "start" | "stop") && action.primary)
        {
            primary.retain(|(action, _)| {
                !matches!(action.id.as_str(), "start" | "stop") || action.primary
            });
        }
        if kind == Some(ManagementKind::ScheduledTasks) {
            let available_toggle = primary
                .iter()
                .find(|(action, _)| {
                    matches!(action.id.as_str(), "pause" | "resume")
                        && action.disabled_reason.is_none()
                })
                .map(|(action, _)| action.id.clone());
            if let Some(toggle) = available_toggle {
                primary.retain(|(action, _)| {
                    !matches!(action.id.as_str(), "pause" | "resume") || action.id == toggle
                });
            }
        }
        let state = &self.pages.management.management_state;
        if state.can_show_details() && (state.snapshot.rows.is_empty() || state.problem.is_some()) {
            primary.push((
                ManagementAction {
                    id: "query_details".into(),
                    ..Default::default()
                },
                None,
            ));
        }
        if all.iter().any(|(action, _)| action.id != "selection_mode") {
            primary.push((
                ManagementAction {
                    id: "more_actions".into(),
                    label: i18n::tr!("management-more-actions"),
                    ..Default::default()
                },
                None,
            ));
        }
        if self
            .pages
            .management
            .management_state
            .auto_admin_job
            .is_some()
        {
            primary.push((
                ManagementAction {
                    id: "current_task".into(),
                    label: i18n::tr!("management-current-task"),
                    ..Default::default()
                },
                None,
            ));
        }
        let detail_actions: &[&[&str]] = match kind {
            Some(ManagementKind::Users)
                if self
                    .pages
                    .management
                    .management_state
                    .query
                    .as_ref()
                    .is_some_and(|query| query.scope == "groups") =>
            {
                &[&["group_members"], &["group_rename"]]
            }
            Some(ManagementKind::Users) => &[&["user_info"], &["user_password"], &["user_groups"]],
            _ => &[],
        };
        for ids in detail_actions {
            primary.push(
                all.iter()
                    .find(|(action, _)| ids.contains(&action.id.as_str()))
                    .cloned()
                    .unwrap_or_else(|| {
                        (
                            ManagementAction {
                                id: ids[0].into(),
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
                if kind == Some(ManagementKind::ScheduledTasks) && action.id == "edit_task" {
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
        if state.kind == Some(ManagementKind::Packages) {
            return Some(self.package_workspace_model(actions));
        }
        if state.kind == Some(ManagementKind::Tasks) {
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
            advanced_open: state.expert_open,
            focus: state.workspace_focus,
            ..Default::default()
        })
    }

    pub(in crate::session) fn activate_management_action(&mut self, index: usize) {
        self.reset_management_form_view();
        let Some((action, row)) = self.management_actions().get(index).cloned() else {
            return;
        };
        let actions = self.management_actions();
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
                let label = action_label(a);
                let group = if a.group.is_empty() {
                    String::new()
                } else {
                    format!("{} · ", management_text("group", &a.group, &a.group))
                };
                let shortcut =
                    management_action_shortcut(self.pages.management.management_state.kind, &a.id)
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
        if self.pages.management.management_state.kind == Some(ManagementKind::ScheduledTasks)
            && matches!(
                action.id.as_str(),
                "create_task" | "preview_task" | "edit_task"
            )
            && action.values.get("__advanced").map(String::as_str) != Some("true")
            && self.management_action_enabled(&action)
        {
            self.begin_scheduled_wizard(action, row);
            return;
        }
        if action.id == "expert_mode" {
            self.pages.management.management_state.expert_open =
                !self.pages.management.management_state.expert_open;
            return;
        }
        if matches!(
            action.id.as_str(),
            "package_launcher" | "installed_result_launcher"
        ) {
            if self.management_action_enabled(&action) {
                self.add_package_to_launcher(action.id == "installed_result_launcher");
            }
            return;
        }
        if action.id == "package_advanced" {
            self.pages.management.management_state.package_advanced_open =
                !self.pages.management.management_state.package_advanced_open;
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
            self.pages.management.management_state.status =
                i18n::tr!("management-problem-unavailable");
            self.pages.management.management_state.output = reason.clone();
            return;
        }
        if (self
            .pages
            .management
            .management_state
            .operation_job
            .is_some()
            || self.pages.management.management_state.draft_job.is_some())
            && action.id != "cancel_operation"
            && !management_view_action(&action)
        {
            self.pages.management.management_state.status =
                i18n::tr!("management-operation-running");
            return;
        }
        let mut message = row
            .as_ref()
            .map(|r| r.cells.join(" · "))
            .unwrap_or_default();
        if let Some(selection) = action.values.get(platform::management::selection::KEY) {
            let targets: Vec<platform::management::selection::Target> =
                serde_json::from_str(selection).expect("selected package targets");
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
        if action.id == "task_cancel" {
            message = format!("{}\n{message}", i18n::tr!("task-cancel-description"));
        }
        if (action.confirm && (!action.privileged || action.id == "task_cancel"))
            || !action.fields.is_empty()
        {
            self.reset_management_form_view();
            self.pages.management.management_state.form = Some(ManagementEditor {
                instance: next_management_form_instance(),
                input_states: Default::default(),
                message_scroll: 0,
                title: management_label(&action.id, &action.label),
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
        if self.perform_task_center_action(&action, row.as_ref()) {
            return;
        }
        if self.handle_backup_view_action(&action) {
            return;
        }
        let mut values = action.values.clone();
        values.extend(
            action
                .fields
                .iter()
                .map(|f| (f.id.clone(), f.value.clone())),
        );
        if action.id == "open_path" {
            if let Some(path) = values
                .get("path")
                .or_else(|| row.as_ref().and_then(|r| r.identity.get("path")))
            {
                let path = PathBuf::from(path);
                if !path.exists() {
                    self.pages.management.management_state.status =
                        i18n::tr!("management-path-missing");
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
                            self.pages.management.management_state.status =
                                i18n::tr!("management-path-missing");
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
        if action.id == "open_service" {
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
        if action.id == "show_dependencies" {
            if let Some(query) = &mut self.pages.management.management_state.query {
                query.target = row.as_ref().map(|r| r.id.clone());
            }
            self.refresh_management();
            return;
        }
        #[cfg(target_os = "linux")]
        if action.id == "sort_scan" {
            if let Some(sort) = values.get("sort") {
                if let Err(error) = platform::management::disks::sort_scan_results(
                    &mut self.pages.management.management_state.snapshot,
                    sort,
                ) {
                    self.pages.management.management_state.status =
                        i18n::tr!(problem::OperationProblem::from_error(&error).summary_key);
                    self.pages.management.management_state.output = error.to_string();
                }
            }
            return;
        }
        if matches!(
            action.id.as_str(),
            "edit_system_config" | "edit_package_source" | "compare_package_config"
        ) {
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
        if matches!(
            action.id.as_str(),
            "create_service"
                | "create_instance"
                | "source_add"
                | "source_enable"
                | "source_disable"
                | "source_remove"
                | "auto_mount"
        ) {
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
        if action.id == "open_directory" {
            self.pages.management.management_state.pending_directory =
                values.get("directory").map(PathBuf::from).or_else(|| {
                    row.as_ref()
                        .and_then(|r| r.identity.get("directory").map(PathBuf::from))
                });
            return;
        }
        if management_view_action(&action) {
            self.pages.management.management_state.selection_mode = false;
            self.pages.management.management_state.selection = None;
            self.pages.management.management_state.selection_anchor = None;
            let package_view =
                self.pages.management.management_state.kind == Some(ManagementKind::Packages);
            let previous_scope = self
                .pages
                .management
                .management_state
                .query
                .as_ref()
                .map(|query| query.scope.clone());
            let mut keep_package_filter = false;
            if let Some(query) = &mut self.pages.management.management_state.query {
                if action.id == "show_listening_ports" {
                    query.scope = "listeners".into();
                }
                if action.id == "show_firewall_rules" {
                    query.scope.clear();
                }
                let old_package_list = matches!(
                    query.scope.as_str(),
                    "" | "search" | "installed" | "updates"
                );
                if let Some(scope) = action.id.strip_prefix("scope_") {
                    query.scope = scope.into();
                }
                for (key, value) in values {
                    if key == "scope" {
                        query.scope = value;
                    } else {
                        query.options.insert(key, value);
                    }
                }
                if package_view {
                    keep_package_filter = old_package_list
                        && matches!(
                            query.scope.as_str(),
                            "" | "search" | "installed" | "updates"
                        );
                    query.target = None;
                    if !keep_package_filter {
                        query.filter.clear();
                    }
                    query.options.clear();
                }
            }
            if package_view {
                if previous_scope.as_deref()
                    != self
                        .pages
                        .management
                        .management_state
                        .query
                        .as_ref()
                        .map(|query| query.scope.as_str())
                {
                    let backend = std::mem::take(
                        &mut self.pages.management.management_state.snapshot.backend,
                    );
                    self.pages.management.management_state.snapshot = ManagementSnapshot {
                        backend,
                        ..Default::default()
                    };
                    self.pages.management.management_state.problem = None;
                }
                if !keep_package_filter {
                    self.pages.management.management_state.filter_input.clear();
                }
                self.pages.management.management_state.filtering = self
                    .pages
                    .management
                    .management_state
                    .query
                    .as_ref()
                    .is_some_and(|query| query.scope == "search");
                self.pages.management.management_state.details_only = false;
                self.pages.management.management_state.terminal_mode = false;
                self.pages.management.management_state.details_scroll = 0;
                self.pages
                    .management
                    .management_state
                    .details_horizontal_scroll = 0;
                self.pages.management.management_state.selected = 0;
                self.pages.management.management_state.scroll = 0;
                self.pages.management.management_state.table_scroll = 0;
                self.pages.management.management_state.action_scroll = None;
                self.pages.management.management_state.selected_action = 0;
                self.pages.management.management_state.actions_focused = false;
                self.pages.management.management_state.list_scroll_explicit = false;
                self.pages.management.management_state.outcome = None;
                if matches!(
                    self.pages
                        .management
                        .management_state
                        .query
                        .as_ref()
                        .map(|query| query.scope.as_str()),
                    Some("search" | "updates" | "installed")
                ) {
                    self.pages.management.management_state.package_advanced_open = false;
                }
                let focus = if self
                    .pages
                    .management
                    .management_state
                    .query
                    .as_ref()
                    .is_some_and(|query| query.scope == "search")
                {
                    ui::components::WorkspaceFocus::Search
                } else {
                    ui::components::WorkspaceFocus::List
                };
                self.focus_management_workspace(focus);
            }
            self.refresh_management();
            return;
        }
        if action.id == "view_logs" {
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
        if action.id == "inspect_firewall" {
            if let Some(query) = &self.pages.management.management_state.query {
                values.insert("scope".into(), query.scope.clone());
            }
        }
        let mut description = std::iter::once(management_title(kind))
            .chain(std::iter::once(management_label(&action.id, &action.label)))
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
                        .expect("selected package targets")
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
        if action.id == "task_cancel" {
            description = format!("{}\n{description}", i18n::tr!("task-cancel-description"));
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
            self.pages.management.management_state.status =
                i18n::tr!("management-worker-unavailable");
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
                self.pages.management.management_state.status =
                    i18n::tr!("management-worker-unavailable");
                self.pages.management.management_state.output = e.to_string();
            }
        }
    }

    pub(in crate::session) fn start_management_operation(
        &mut self,
        mut command: Option<ManagementCommand>,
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
        let installing = self.package_install_targets(command.as_ref());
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
        ) else {
            return;
        };
        let state = &mut self.pages.management.management_state;
        state.installing.clear();
        state.just_installed.clear();
        state.auto_admin_job = Some(aa.clone());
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
                self.pages.management.management_state.installing = installing;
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
                self.pages.management.management_state.status =
                    i18n::tr!("management-worker-unavailable");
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
            .is_some_and(|form| {
                matches!(&form.purpose, FormPurpose::Configuration(action) if action == "check")
                    && self.config_save_disabled(&form.fields)
                    || matches!(&form.purpose,FormPurpose::Scheduled(wizard) if wizard.submit_disabled())
            })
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
            self.pages.management.management_state.status = i18n::tr!("management-required");
            self.pages.management.management_state.form = Some(form);
            return;
        }
        match form.purpose {
            FormPurpose::PackageLookup(_) => {
                self.pages.management.management_state.form = Some(form)
            }
            FormPurpose::PackageChoice(choice) => {
                let value = &form.fields[0].value;
                self.reset_management_form_view();
                self.submit_package_choice(choice, value);
            }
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
        if self.pages.management.management_state.form.as_ref().is_some_and(|form|matches!(&form.purpose,FormPurpose::Answer(id) if id.starts_with("package-config-"))){self.pages.management.management_state.status=i18n::tr!("management-config-needs-answer");return;}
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
            if matches!(form.purpose, FormPurpose::PackageLookup(_)) {
                self.pages
                    .management
                    .management_state
                    .package_lookup
                    .cancel();
            }
            for field in &mut form.fields {
                if field.secret {
                    field.value.zeroize();
                }
            }
        }
        self.reset_management_form_view();
    }

    pub(in crate::session) fn confirm_management_discard(&mut self, close: bool) -> bool {
        let state = &self.pages.management.management_state;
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
