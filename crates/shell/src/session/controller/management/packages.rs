use super::*;

impl ShellSession {
    pub(in crate::session) fn open_package_configuration(
        &mut self,
        request: window_launch::PackageConfiguration,
    ) {
        let Some(scope) = request.scope() else {
            return;
        };
        if self.platform_kind != PlatformKind::Linux
            || self.is_strict_guest()
            || self.auth_session().is_none()
        {
            return;
        }
        let mut query = ManagementQuery::new(ManagementKind::Packages);
        query.scope = scope.to_owned();
        self.open_management_query(query);
        let state = &mut self.pages.management.management_state;
        state.pending_package_configuration = Some(request);
    }

    pub(super) fn open_pending_package_configuration(&mut self) {
        let state = &mut self.pages.management.management_state;
        let Some(request) = state.pending_package_configuration.take() else {
            return;
        };
        // Only the new process's fresh action can supply file paths, form defaults and privileges.
        let Some((action, index)) = configuration_action(&state.snapshot, &request) else {
            self.notify_page_error(i18n::msg!("sdk-operation-stale-list"));
            return;
        };
        let row = index.map(|index| {
            state.selected = index;
            state.sync_selection();
            state.snapshot.rows[index].clone()
        });
        self.activate_management_item(action, row);
    }
}

fn configuration_action(
    snapshot: &ManagementSnapshot,
    request: &window_launch::PackageConfiguration,
) -> Option<(ManagementAction, Option<usize>)> {
    request.scope()?;
    let row = if let Some(target) = &request.target {
        let mut rows = snapshot
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| &row.id == target);
        let (index, row) = rows.next()?;
        if rows.next().is_some() || row.identity != request.identity {
            return None;
        }
        Some(index)
    } else {
        None
    };
    let actions = row.map_or(&snapshot.actions, |index| &snapshot.rows[index].actions);
    let mut candidates = actions.iter().filter(|action| action.id == request.action);
    let action = candidates.next()?;
    if candidates.next().is_some()
        || action.values != request.values
        || action.disabled_reason.is_some()
    {
        return None;
    }
    Some((action.clone(), row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_the_second_source_selects_and_confirms_only_that_row() {
        let mut shell = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (108, 20),
            ShellHomeMode::User,
        );
        let state = &mut shell.pages.management.management_state;
        state.bind(ManagementKind::Packages);
        state.replace_snapshot(ManagementSnapshot {
            rows: ["first", "second"]
                .map(|id| ManagementRow {
                    id: id.into(),
                    actions: vec![ManagementAction {
                        id: "source_disable".into(),
                        confirm: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        });
        state.pending_package_configuration = Some(window_launch::PackageConfiguration {
            action: "source_disable".into(),
            target: Some("second".into()),
            identity: BTreeMap::new(),
            values: BTreeMap::new(),
        });
        shell.open_pending_package_configuration();
        let state = &shell.pages.management.management_state;
        assert_eq!(state.selected, 1);
        assert!(matches!(&state.form.as_ref().unwrap().purpose,
            FormPurpose::Action(action, Some(row))
            if action.id == "source_disable" && row.id == "second"));
        assert!(state.pending_package_configuration.is_none());
        assert!(state.operation_job.is_none());
    }

    #[test]
    fn only_the_same_enabled_configuration_target_can_reopen_in_a_new_process() {
        let action = ManagementAction {
            id: "source_disable".into(),
            values: BTreeMap::from([("path".into(), "/etc/list".into())]),
            ..Default::default()
        };
        let row = ManagementRow {
            id: "source".into(),
            actions: vec![action.clone()],
            identity: BTreeMap::from([("source_digest".into(), "unchanged".into())]),
            ..Default::default()
        };
        let mut snapshot = ManagementSnapshot {
            rows: vec![row.clone()],
            ..Default::default()
        };
        let mut request = window_launch::PackageConfiguration {
            action: action.id,
            target: Some(row.id.clone()),
            identity: row.identity.clone(),
            values: action.values,
        };
        assert!(configuration_action(&snapshot, &request).is_some());
        request.action = "remove".into();
        assert!(configuration_action(&snapshot, &request).is_none());
        request.action = "source_disable".into();
        request.values.clear();
        assert!(configuration_action(&snapshot, &request).is_none());
        request.values = row.actions[0].values.clone();
        snapshot.rows[0].identity.clear();
        assert!(configuration_action(&snapshot, &request).is_none());
        snapshot.rows[0] = row.clone();
        snapshot.rows[0].actions[0].disabled_reason = Some("unavailable".into());
        assert!(configuration_action(&snapshot, &request).is_none());
        snapshot.rows = vec![row.clone(), row];
        assert!(configuration_action(&snapshot, &request).is_none());
    }
}
