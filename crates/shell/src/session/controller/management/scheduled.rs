use super::*;
use tundra_sdk::management::{
    Control, DraftEffect, DraftEvent, DraftPathKind, Wizard, WizardDraft, WizardEvent,
};

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/management/scheduled.rs"]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScheduledWizard {
    draft: WizardDraft,
    action: ManagementAction,
    row: Option<ManagementRow>,
}

impl ScheduledWizard {
    pub(super) fn submit_label(&self) -> String {
        let page = self.draft.page();
        if page.submit_disabled {
            i18n::tr!(page.step.working)
        } else {
            i18n::tr!(page.step.submit)
        }
    }

    pub(super) fn submit_disabled(&self) -> bool {
        self.draft.page().submit_disabled
    }

    pub(super) fn back_label(&self) -> Option<String> {
        self.draft.page().step.back.map(|key| i18n::tr!(key))
    }

    fn collect(&mut self, fields: Vec<ManagementField>) {
        for field in fields {
            self.draft.update(DraftEvent::Field {
                id: field.id,
                value: field.value,
                choices: field.choices,
            });
        }
    }
}

impl ShellSession {
    pub(super) fn begin_scheduled_wizard(
        &mut self,
        action: ManagementAction,
        row: Option<ManagementRow>,
    ) {
        let state = &self.pages.management.management_state;
        let Some(create_draft) = state.application.page().wizard_draft else {
            return;
        };
        let native = row
            .as_ref()
            .filter(|_| action.values.is_empty())
            .map(|row| {
                (
                    row.identity.get("source").cloned().unwrap_or_default(),
                    tundra_sdk::Record {
                        id: row.id.clone(),
                        cells: row.cells.clone(),
                        details: row.detail.clone(),
                        ..Default::default()
                    },
                )
            });
        let mut values = action.values.clone();
        let mut choices = BTreeMap::new();
        if let Some(binding) = state.application.page().wizard_defaults {
            let defaults = state
                .snapshot
                .actions
                .iter()
                .find(|item| item.id == binding.action);
            for &(attribute, field) in binding.lists {
                if let Some(raw) = action
                    .values
                    .get(attribute)
                    .or_else(|| defaults.and_then(|item| item.values.get(attribute)))
                {
                    values.insert(attribute.into(), raw.clone());
                    if let Ok(items) = serde_json::from_str::<Vec<String>>(raw) {
                        choices.insert(field.into(), items);
                    }
                }
            }
            for field in defaults.into_iter().flat_map(|item| &item.fields) {
                if !field.secret && !field.choices.is_empty() {
                    choices.insert(field.id.clone(), field.choices.clone());
                }
            }
        }
        for field in action.fields.iter().filter(|field| !field.secret) {
            values
                .entry(field.id.clone())
                .or_insert_with(|| field.value.clone());
        }
        let date = chrono::Local::now();
        let today = ["%Y", "%m", "%d"].map(|format| date.format(format).to_string());
        let Some(page) = self.wizard_page(WizardEvent::Begin {
            action: action.id.clone(),
            native,
            values,
            choices,
            today,
        }) else {
            return;
        };
        let wizard = ScheduledWizard {
            draft: create_draft(page),
            action,
            row,
        };
        self.show_scheduled_step(wizard, String::new());
    }

    fn wizard_page(&mut self, event: WizardEvent) -> Option<Wizard> {
        let app = &mut self.pages.management.management_state.application;
        app.update(AppEvent::Wizard(event));
        app.page().step.cloned()
    }

    fn show_scheduled_step(&mut self, wizard: ScheduledWizard, mut message: String) {
        let page = wizard.draft.page().step;
        let mut fields = Vec::new();
        for item in &page.fields {
            let mut field = ManagementField {
                id: item.id.clone(),
                label: i18n::tr!(item.label),
                required: item.required,
                value: item.value.clone(),
                choices: item.choices.clone(),
                control: match item.control {
                    Control::File { .. } | Control::Choice => FieldControl::SearchableChoice,
                    Control::Text => FieldControl::Text,
                    Control::Check => FieldControl::Checkbox,
                },
                ..Default::default()
            };
            if let Control::File {
                directory,
                unrepresentable,
                ..
            } = item.control
            {
                let mut path = PathBuf::from(page.get(&item.id));
                if !path.is_dir() {
                    path = PathBuf::from(page.get(directory));
                }
                let mut choices = path
                    .parent()
                    .map(|parent| parent.display().to_string())
                    .into_iter()
                    .collect::<Vec<_>>();
                match std::fs::read_dir(&path) {
                    Ok(entries) => {
                        let mut unknown_name = false;
                        let mut entries = entries
                            .filter_map(Result::ok)
                            .filter(|entry| {
                                entry
                                    .file_type()
                                    .is_ok_and(|kind| kind.is_dir() || kind.is_file())
                            })
                            .filter_map(|entry| match entry.path().into_os_string().into_string() {
                                Ok(path) if !path.chars().any(char::is_control) => Some(path),
                                Ok(_) | Err(_) => {
                                    unknown_name = true;
                                    None
                                }
                            })
                            .collect::<Vec<_>>();
                        entries.sort();
                        choices.extend(entries);
                        if unknown_name {
                            message = i18n::tr!(unrepresentable);
                        }
                    }
                    Err(error) => message = error.to_string(),
                }
                field.value = path.display().to_string();
                field.choices = choices;
            }
            fields.push(field);
        }
        if message.is_empty()
            && let Some(key) = page.help
        {
            message = i18n::tr!(key);
        }
        self.reset_management_form_view();
        self.pages.management.management_state.form = Some(ManagementEditor {
            instance: next_management_form_instance(),
            input_states: Default::default(),
            title: i18n::tr!(page.title),
            message,
            message_scroll: 0,
            fields,
            selected: 0,
            purpose: FormPurpose::Scheduled(wizard),
        });
    }

    pub(super) fn submit_scheduled_step(
        &mut self,
        mut wizard: ScheduledWizard,
        fields: Vec<ManagementField>,
    ) {
        wizard.collect(fields);
        let page = wizard.draft.page().step;
        let paths = page
            .fields
            .iter()
            .filter(|field| !page.review && matches!(field.control, Control::File { .. }))
            .filter_map(|field| {
                let path = PathBuf::from(page.get(&field.id));
                let kind = if path.is_dir() {
                    DraftPathKind::Directory
                } else if path.is_file() {
                    DraftPathKind::File
                } else {
                    return None;
                };
                Some((path, kind))
            })
            .collect();
        match wizard
            .draft
            .update(DraftEvent::Submit(paths))
            .into_iter()
            .next()
        {
            Some(DraftEffect::Apply) => {
                let mut action = wizard.action;
                action.values = wizard.draft.page().step.values.clone();
                action.fields.clear();
                self.perform_management_action(action, wizard.row);
                return;
            }
            Some(DraftEffect::Redisplay(invalid)) => {
                let message = invalid.map(|key| i18n::tr!(key)).unwrap_or_default();
                self.show_scheduled_step(wizard, message);
                return;
            }
            Some(DraftEffect::Next) => {}
            _ => return,
        }
        let Some(page) =
            self.wizard_page(WizardEvent::Next(wizard.draft.page().step.values.clone()))
        else {
            return;
        };
        wizard.draft.update(DraftEvent::Step(page));
        let page = wizard.draft.page();
        if page.step.review {
            if let Some(message) = page.reviewed {
                let message = message.to_owned();
                self.show_scheduled_step(wizard, message);
            } else {
                self.begin_scheduled_preview(wizard, false);
            }
            return;
        }
        self.show_scheduled_step(wizard, String::new());
    }

    pub(super) fn cancel_scheduled_step(&mut self) -> bool {
        let Some(form) = self.pages.management.management_state.form.as_ref() else {
            return false;
        };
        let FormPurpose::Scheduled(mut wizard) = form.purpose.clone() else {
            return false;
        };
        if wizard.draft.page().step.back.is_none() {
            return false;
        }
        wizard.collect(form.fields.clone());
        if let Some(job) = self
            .pages
            .management
            .management_state
            .scheduled_preview
            .take()
        {
            job.cancel();
            self.tasks.complete(TaskDomain::ManagementDraft, job.0.id);
        }
        wizard.draft.update(DraftEvent::PreviewInterrupted);
        let Some(page) =
            self.wizard_page(WizardEvent::Back(wizard.draft.page().step.values.clone()))
        else {
            return false;
        };
        wizard.draft.update(DraftEvent::Step(page));
        self.show_scheduled_step(wizard, String::new());
        true
    }

    fn begin_scheduled_preview(&mut self, mut wizard: ScheduledWizard, in_place: bool) {
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            if wizard.draft.page().step.review
                && let Some(page) =
                    self.wizard_page(WizardEvent::Back(wizard.draft.page().step.values.clone()))
            {
                wizard.draft.update(DraftEvent::Step(page));
            }
            wizard.draft.update(DraftEvent::PreviewUnavailable);
            if in_place {
                if let Some(form) = self.pages.management.management_state.form.as_mut() {
                    form.purpose = FormPurpose::Scheduled(wizard);
                    form.message = i18n::tr!("management-worker-unavailable");
                }
            } else {
                self.show_scheduled_step(wizard, i18n::tr!("management-worker-unavailable"));
            }
            return;
        };
        let (job, _) = self.management_job();
        let output = Arc::downgrade(&job.0);
        let cancelled = job.0.cancelled.clone();
        let values = wizard.draft.page().step.values.clone();
        let language = self.language.clone();
        #[cfg(target_os = "linux")]
        let uid = unsafe { libc::getuid() };
        let task = TaskId::new(format!("schedule-preview-{}", job.0.id)).expect("bounded task id");
        group.reap_finished();
        match group.spawn_thread(TaskSpec::one_shot(task), move || {
            let _language = i18n::enter_snapshot(language.clone());
            #[cfg(target_os = "linux")]
            let result =
                platform::management::scheduled_tasks::preview_plan(&values, uid, &cancelled);
            #[cfg(not(target_os = "linux"))]
            let result: Result<String, ManagementError> = {
                let _ = (&values, &cancelled);
                Err(ManagementError::Unavailable(i18n::tr!(
                    "management-action-not-available"
                )))
            };
            if let Some(output) = output.upgrade() {
                *output.snapshot.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(result.map(|message| ManagementSnapshot {
                        details: vec![(String::new(), message)],
                        ..Default::default()
                    }));
                platform::task_events::notify();
            }
        }) {
            Ok(worker) => {
                *job.0.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
                self.register_management_job(&job, TaskDomain::ManagementDraft, TaskClass::Query);
                wizard.draft.update(DraftEvent::PreviewStarted(job.0.id));
                self.pages.management.management_state.scheduled_preview = Some(job);
                let message = i18n::tr!(wizard.draft.page().step.working);
                if in_place {
                    if let Some(form) = self.pages.management.management_state.form.as_mut() {
                        form.purpose = FormPurpose::Scheduled(wizard);
                        form.message = message;
                    }
                } else {
                    self.show_scheduled_step(wizard, message);
                }
            }
            Err(error) => {
                if wizard.draft.page().step.review
                    && let Some(page) =
                        self.wizard_page(WizardEvent::Back(wizard.draft.page().step.values.clone()))
                {
                    wizard.draft.update(DraftEvent::Step(page));
                }
                wizard.draft.update(DraftEvent::PreviewUnavailable);
                self.show_scheduled_step(wizard, error.to_string());
            }
        }
    }

    pub(in crate::session) fn scheduled_preview_poll_timeout(
        &self,
        now: Instant,
        maximum: Duration,
    ) -> Duration {
        self.pages
            .management
            .iter()
            .filter_map(|(_, page)| {
                let form = page.management_state.form.as_ref()?;
                let FormPurpose::Scheduled(wizard) = &form.purpose else {
                    return None;
                };
                wizard.draft.page().deadline
            })
            .map(|at| at.saturating_duration_since(now))
            .min()
            .unwrap_or(maximum)
            .min(maximum)
    }

    pub(super) fn poll_scheduled_preview(&mut self) -> bool {
        if let Some(form) = self.pages.management.management_state.form.as_ref()
            && let FormPurpose::Scheduled(mut wizard) = form.purpose.clone()
            && wizard.draft.page().step.preview
        {
            wizard.collect(form.fields.clone());
            match wizard
                .draft
                .update(DraftEvent::Tick(Instant::now()))
                .as_slice()
            {
                [DraftEffect::PreviewChanged] => {
                    if let Some(job) = self
                        .pages
                        .management
                        .management_state
                        .scheduled_preview
                        .take()
                    {
                        job.cancel();
                        self.tasks.complete(TaskDomain::ManagementDraft, job.0.id);
                    }
                    if let Some(form) = self.pages.management.management_state.form.as_mut() {
                        form.message = i18n::tr!(wizard.draft.page().step.working);
                        form.purpose = FormPurpose::Scheduled(wizard);
                    }
                    return true;
                }
                [DraftEffect::StartPreview] => {
                    self.begin_scheduled_preview(wizard, true);
                    return true;
                }
                _ => {}
            }
        }
        let state = &mut self.pages.management.management_state;
        let Some(job) = state.scheduled_preview.clone() else {
            return false;
        };
        let result = job
            .0
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some(result) = result else {
            return false;
        };
        self.tasks.complete(TaskDomain::ManagementDraft, job.0.id);
        let state = &mut self.pages.management.management_state;
        state.scheduled_preview = None;
        let Some(form) = state.form.as_mut() else {
            return true;
        };
        let FormPurpose::Scheduled(wizard) = &mut form.purpose else {
            return true;
        };
        let result = result
            .map(|snapshot| {
                snapshot
                    .details
                    .into_iter()
                    .map(|(_, message)| message)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .map_err(|error| error.to_string());
        let Some(DraftEffect::PreviewMessage(message)) = wizard
            .draft
            .update(DraftEvent::PreviewResult(job.0.id, result))
            .into_iter()
            .next()
        else {
            return true;
        };
        form.message = message;
        self.cancel_management_pointer_gesture();
        self.interaction.button_capture = None;
        true
    }
}
