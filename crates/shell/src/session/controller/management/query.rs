use super::*;
use chrono::{Days, Local, NaiveDate, TimeZone};
use tundra_sdk::management::{DetailsMode, FilterInput, Values};

fn date_option(query: Option<&ManagementQuery>, key: &str) -> String {
    query
        .and_then(|query| query.options.get(key))
        .and_then(|value| value.parse().ok())
        .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
        .map(|time| time.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn local_day_boundary(text: &str, end: bool) -> Option<i64> {
    let mut date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    if end {
        date = date.checked_add_days(Days::new(1))?;
    }
    let midnight = Local
        .from_local_datetime(&date.and_time(chrono::NaiveTime::MIN))
        .earliest()?;
    Some(midnight.timestamp() - i64::from(end))
}

impl ShellSession {
    pub(super) fn merge_management_details(
        &self,
        snapshot: &mut ManagementSnapshot,
        query: Option<&ManagementQuery>,
    ) {
        if self
            .pages
            .management
            .management_state
            .application
            .page()
            .details_mode
            != DetailsMode::MergeRow
        {
            return;
        }
        let Some(id) = query.and_then(|query| query.target.as_deref()) else {
            return;
        };
        if snapshot.rows.len() != 1 || snapshot.rows[0].id != id {
            return;
        }
        let mut list = self.pages.management.management_state.snapshot.clone();
        let Some(row) = list.rows.iter_mut().find(|row| row.id == id) else {
            return;
        };
        *row = snapshot.rows.remove(0);
        list.details_complete = false;
        *snapshot = list;
    }

    pub(super) fn management_global_actions(
        &self,
    ) -> Vec<(ManagementAction, Option<ManagementRow>)> {
        let state = &self.pages.management.management_state;
        let mut actions = state
            .snapshot
            .actions
            .iter()
            .cloned()
            .map(|action| (action, None))
            .collect::<Vec<_>>();
        let page = state.application.page();
        let Some(form) = page.filter_form else {
            return actions;
        };
        let Some(filter) = page.action(form.action) else {
            return actions;
        };
        let query = state.query.as_ref();
        let action = if let Some(index) = actions
            .iter()
            .position(|(action, _)| action.id == filter.id)
        {
            &mut actions[index].0
        } else if filter.local {
            actions.push((
                ManagementAction {
                    id: filter.id.into(),
                    label: i18n::tr!(filter.label),
                    ..Default::default()
                },
                None,
            ));
            &mut actions.last_mut().unwrap().0
        } else {
            return actions;
        };
        action.fields = form
            .fields
            .iter()
            .map(|&(id, option, input)| ManagementField {
                id: id.into(),
                label: management_binding(page.fields, id).unwrap_or_else(|| id.into()),
                value: match input {
                    FilterInput::StartOfDay | FilterInput::EndOfDay => date_option(query, option),
                    FilterInput::Choice(default) => query
                        .and_then(|query| query.options.get(option))
                        .cloned()
                        .unwrap_or_else(|| default.into()),
                },
                choices: page
                    .options
                    .iter()
                    .filter(|&&(action, field, _, _)| action == filter.id && field == id)
                    .map(|&(_, _, value, _)| value.to_owned())
                    .collect(),
                ..Default::default()
            })
            .collect();
        actions
    }

    pub(super) fn management_submit_event(&self, action: &ManagementAction) -> AppEvent {
        let page = self.pages.management.management_state.application.page();
        let Some(form) = page.filter_form.filter(|form| form.action == action.id) else {
            return AppEvent::Submit(action.id.clone());
        };
        let mut values = Values::new();
        let mut invalid_date = false;
        for &(id, option, input) in form.fields {
            let Some(field) = action.fields.iter().find(|field| field.id == id) else {
                continue;
            };
            let value = field.value.trim();
            match input {
                FilterInput::Choice(_) => {
                    values.insert(option.into(), value.into());
                }
                FilterInput::StartOfDay | FilterInput::EndOfDay if !value.is_empty() => {
                    match local_day_boundary(value, input == FilterInput::EndOfDay) {
                        Some(timestamp) => {
                            values.insert(option.into(), timestamp.to_string());
                        }
                        None => invalid_date = true,
                    }
                }
                _ => {}
            }
        }
        AppEvent::ApplyFilter {
            action: action.id.clone(),
            values,
            invalid_date,
        }
    }

    pub(super) fn handle_management_query_action(
        &mut self,
        effect: &AppEffect,
        action: &ManagementAction,
    ) -> bool {
        let state = &mut self.pages.management.management_state;
        match effect {
            AppEffect::ResumeQuery => {
                let Some(kind) = state.kind else {
                    return false;
                };
                state.query = Some(ManagementQuery::from_inspection(&ManagementCommand {
                    kind,
                    action: action.id.clone(),
                    target: None,
                    values: action.values.clone(),
                    identity: Default::default(),
                }));
            }
            AppEffect::InvalidFilter(reason) => {
                state.form = Some(ManagementEditor {
                    instance: next_management_form_instance(),
                    input_states: Default::default(),
                    title: action.label.clone(),
                    message: reason.render_current(),
                    message_scroll: 0,
                    fields: action.fields.clone(),
                    selected: 0,
                    purpose: FormPurpose::Action(action.clone(), None),
                });
                return true;
            }
            AppEffect::UpdateQuery(change) => {
                if let Some(query) = &mut state.query {
                    if let Some(scope) = change.scope {
                        query.scope = scope.into();
                    }
                    for &key in change.remove {
                        query.options.remove(key);
                    }
                    query.options.extend(change.set.clone());
                    if let Some(key) = change.continuation
                        && let Some(value) = action.values.get(key)
                    {
                        query.options.insert(key.into(), value.clone());
                    }
                    query.target = None;
                }
            }
            _ => return false,
        }
        state.detail_pane = ui::components::DetailPane::Split;
        self.refresh_management();
        true
    }
}
