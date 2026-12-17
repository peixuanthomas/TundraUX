use super::*;
use chrono::{Days, Local, NaiveDate, TimeZone};

fn date_option(query: Option<&ManagementQuery>, key: &str) -> String {
    query
        .and_then(|query| query.options.get(key))
        .and_then(|value| value.parse().ok())
        .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
        .map(|time| time.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

impl ShellSession {
    pub(super) fn merge_backup_details(
        &self,
        snapshot: &mut ManagementSnapshot,
        query: Option<&ManagementQuery>,
    ) {
        if self.pages.management.management_state.kind != Some(ManagementKind::Backups) {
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

    pub(super) fn backup_filter_action(&self) -> Option<ManagementAction> {
        let state = &self.pages.management.management_state;
        let page = state.application.page();
        let filter = page.action("filter_backups")?;
        let query = state.query.as_ref();
        Some(ManagementAction {
            id: filter.id.into(),
            label: i18n::tr!(filter.label),
            fields: page
                .fields
                .iter()
                .map(|&(id, label)| ManagementField {
                    id: id.into(),
                    label: i18n::tr!(label),
                    value: match id {
                        "from_date" => date_option(query, "from_timestamp"),
                        "to_date" => date_option(query, "to_timestamp"),
                        _ => query
                            .and_then(|query| query.options.get(id))
                            .cloned()
                            .unwrap_or_default(),
                    },
                    choices: page
                        .options
                        .iter()
                        .filter(|&&(action, field, _, _)| action == filter.id && field == id)
                        .map(|&(_, _, value, _)| value.to_owned())
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    }

    pub(super) fn handle_backup_view_action(
        &mut self,
        effect: &AppEffect,
        action: &ManagementAction,
    ) -> bool {
        if self.pages.management.management_state.kind != Some(ManagementKind::Backups) {
            return false;
        }
        let state = &mut self.pages.management.management_state;
        match effect {
            AppEffect::BackupPage => {
                state.query = Some(ManagementQuery::from_inspection(&ManagementCommand {
                    kind: ManagementKind::Backups,
                    action: action.id.clone(),
                    target: None,
                    values: action.values.clone(),
                    identity: Default::default(),
                }));
            }
            AppEffect::PreviewCleanup(preview) => {
                if let Some(query) = &mut state.query {
                    query.scope = if *preview {
                        "cleanup-preview".into()
                    } else {
                        String::new()
                    };
                    query.target = None;
                    query.options.remove("cursor");
                    query.options.remove("anchor");
                }
            }
            AppEffect::FilterBackups => {
                let value = |id: &str| {
                    action
                        .fields
                        .iter()
                        .find(|field| field.id == id)
                        .map_or("", |field| field.value.trim())
                };
                let parse = |text: &str, end: bool| -> Result<Option<i64>, ()> {
                    if text.is_empty() {
                        return Ok(None);
                    }
                    let mut date = NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| ())?;
                    if end {
                        date = date.checked_add_days(Days::new(1)).ok_or(())?;
                    }
                    let timestamp = Local
                        .from_local_datetime(&date.and_time(chrono::NaiveTime::MIN))
                        .earliest()
                        .ok_or(())?
                        .timestamp();
                    Ok(Some(timestamp - i64::from(end)))
                };
                let range = parse(value("from_date"), false)
                    .and_then(|from| parse(value("to_date"), true).map(|to| (from, to)))
                    .and_then(|(from, to)| {
                        if from.zip(to).is_some_and(|(from, to)| from > to) {
                            Err(())
                        } else {
                            Ok((from, to))
                        }
                    });
                let Ok((from, to)) = range else {
                    state.form = Some(ManagementEditor {
                        instance: next_management_form_instance(),
                        input_states: Default::default(),
                        title: action.label.clone(),
                        message: i18n::tr!("app-backups-invalid-date"),
                        message_scroll: 0,
                        fields: action.fields.clone(),
                        selected: 0,
                        purpose: FormPurpose::Action(action.clone(), None),
                    });
                    return true;
                };
                if let Some(query) = &mut state.query {
                    for (key, value) in [("from_timestamp", from), ("to_timestamp", to)] {
                        if let Some(value) = value {
                            query.options.insert(key.into(), value.to_string());
                        } else {
                            query.options.remove(key);
                        }
                    }
                    let source = value("source");
                    if source.is_empty() {
                        query.options.remove("source");
                    } else if state
                        .application
                        .page()
                        .option(&action.id, "source", source)
                        .is_some()
                    {
                        query.options.insert("source".into(), source.into());
                    }
                    query.options.remove("cursor");
                    query.options.remove("anchor");
                    query.scope.clear();
                    query.target = None;
                }
            }
            _ => return false,
        }
        state.details_only = false;
        self.refresh_management();
        true
    }
}
