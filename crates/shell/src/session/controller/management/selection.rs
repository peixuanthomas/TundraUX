use super::*;

pub(super) fn row_id(key: RecordKey, row: &ManagementRow) -> String {
    let mut fingerprint = std::hash::DefaultHasher::new();
    match key {
        RecordKey::Id => return row.id.clone(),
        RecordKey::Identity => row.identity.hash(&mut fingerprint),
        RecordKey::Field(field) => match row.identity.get(field) {
            Some(value) => value.hash(&mut fingerprint),
            None => return row.id.clone(),
        },
    }
    format!("{}:{:x}", row.id, fingerprint.finish())
}

impl ShellSession {
    pub(super) fn management_target_label(
        &self,
        id: &str,
        identity: &BTreeMap<String, String>,
    ) -> String {
        let state = &self.pages.management.management_state;
        if state.application.page().record_key == RecordKey::Identity
            && let Some(name) = state
                .snapshot
                .rows
                .iter()
                .find(|row| row.id == id && &row.identity == identity)
                .and_then(|row| row.cells.first())
        {
            return i18n::tr!("app-processes-target", name = name.trim(), pid = id);
        }
        id.to_owned()
    }

    pub(in crate::session) fn management_keyboard_target(&self) -> String {
        self.pages
            .management
            .management_state
            .form
            .as_ref()
            .map(|form| format!("{}:{}", form.instance, form.selected))
            .unwrap_or_default()
    }

    pub(super) fn toggle_management_selection_mode(&mut self) {
        let state = &mut self.pages.management.management_state;
        state.application.update(AppEvent::ToggleSelection);
        state.actions_focused = false;
        state.revision = state.revision.wrapping_add(1);
    }

    pub(super) fn management_multiselect_available(&self) -> bool {
        let state = &self.pages.management.management_state;
        state.application.page().multi()
    }

    pub(super) fn select_management_row(&mut self, index: usize, toggle: bool) {
        let state = &mut self.pages.management.management_state;
        let Some(row) = state.snapshot.rows.get(index) else {
            return;
        };
        let key = state.application.page().record_key;
        state.application.update(AppEvent::Select {
            id: row_id(key, row),
            previous: state
                .snapshot
                .rows
                .get(state.selected)
                .map(|row| row_id(key, row)),
            toggle,
        });
        state.selected = index;
        state.revision = state.revision.wrapping_add(1);
    }

    pub(super) fn select_management_range(&mut self, index: usize, additive: bool) {
        let state = &mut self.pages.management.management_state;
        if index >= state.snapshot.rows.len() {
            return;
        }
        let page = state.application.page();
        let key = page.record_key;
        let rows = &state.snapshot.rows;
        let anchor = page
            .state
            .anchor
            .as_ref()
            .and_then(|id| rows.iter().position(|row| row_id(key, row) == *id))
            .unwrap_or(state.selected.min(rows.len() - 1));
        state.application.update(AppEvent::Range {
            id: row_id(key, &rows[index]),
            anchor: row_id(key, &rows[anchor]),
            records: rows[anchor.min(index)..=anchor.max(index)]
                .iter()
                .map(|row| row_id(key, row))
                .collect(),
            additive,
        });
        state.selected = index;
        state.revision = state.revision.wrapping_add(1);
    }

    pub(super) fn selected_management_rows(&self) -> Vec<&ManagementRow> {
        let state = &self.pages.management.management_state;
        let page = state.application.page();
        state
            .snapshot
            .rows
            .iter()
            .enumerate()
            .filter(|(index, row)| {
                page.state
                    .selection
                    .batch
                    .as_ref()
                    .map_or(*index == state.selected, |selection| {
                        selection.contains(&row_id(page.record_key, row))
                    })
            })
            .map(|(_, row)| row)
            .collect()
    }

    pub(super) fn selected_management_actions(
        &self,
    ) -> Vec<(ManagementAction, Option<ManagementRow>)> {
        let state = &self.pages.management.management_state;
        let rows = self.selected_management_rows();
        if rows.len() <= 1 {
            return rows
                .first()
                .map(|row| {
                    row.actions
                        .iter()
                        .map(|action| (action.clone(), Some((*row).clone())))
                        .collect()
                })
                .unwrap_or_default();
        }
        let targets = rows
            .iter()
            .map(|row| platform::management::selection::Target {
                id: row.id.clone(),
                identity: row.identity.clone(),
            })
            .collect::<Vec<_>>();
        let selection = serde_json::to_string(&targets).expect("targets serialize");
        let mut actions = Vec::new();
        let page = state.application.page();
        for row in &rows {
            for action in &row.actions {
                if !page.action(&action.id).is_some_and(|action| action.batch)
                    || !state.kind.is_some_and(|kind| {
                        platform::management::selection::supports(kind, &action.id)
                    })
                    || actions.iter().any(
                        |(existing, _): &(ManagementAction, Option<ManagementRow>)| {
                            existing.id == action.id
                        },
                    )
                {
                    continue;
                }
                let mut action = action.clone();
                for candidate in rows
                    .iter()
                    .flat_map(|row| &row.actions)
                    .filter(|candidate| candidate.id == action.id)
                {
                    action.privileged |= candidate.privileged;
                    action.requires_approval |= candidate.requires_approval;
                    action.confirm |= candidate.confirm;
                    action.dangerous |= candidate.dangerous;
                }
                if !rows.iter().all(|row| {
                    row.actions.iter().any(|candidate| {
                        candidate.id == action.id
                            && candidate.disabled_reason.is_none()
                            && candidate.values == action.values
                    })
                }) {
                    action.disabled_reason = Some(i18n::tr!("management-selection-unavailable"));
                }
                action.values.insert(
                    platform::management::selection::KEY.into(),
                    selection.clone(),
                );
                actions.push((action, None));
            }
        }
        actions
    }

    pub(super) fn handle_management_selection_key(&mut self, key: &KeyInput) -> bool {
        let state = &self.pages.management.management_state;
        let direct = state.selection().mode
            && state.workspace_focus == ui::components::WorkspaceFocus::List
            && !state.actions_focused
            && !key.modifiers.shift
            && !key.has_non_shift_modifier()
            && matches!(
                key.key,
                InputKey::Enter | InputKey::Space | InputKey::Char(' ')
            );
        let shortcut =
            key.key == InputKey::Enter && key.modifiers.shift && !key.has_non_shift_modifier();
        if (!direct && !shortcut)
            || state.filtering
            || state.details_only
            || state.terminal_mode
            || !self.management_multiselect_available()
        {
            return false;
        }
        if key.phase == InputPhase::Press {
            let index = state.selected;
            self.select_management_row(index, true);
            self.pages.management.management_state.actions_focused = false;
            if self
                .management_workspace_model(&self.management_actions())
                .is_some()
            {
                self.focus_management_workspace(ui::components::WorkspaceFocus::List);
            }
            self.clamp_management_scroll();
        }
        true
    }
}
