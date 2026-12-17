use super::*;
use std::path::Path;

use tundra_sdk::management::{Control, Wizard, WizardEvent};

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/management/scheduled.rs"]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScheduledWizard {
    page: Wizard,
    action: ManagementAction,
    row: Option<ManagementRow>,
    ready: bool,
    preview_id: Option<u64>,
    preview_values: Option<BTreeMap<String, String>>,
    preview_after: Option<Instant>,
    preview_message: String,
}

impl ScheduledWizard {
    pub(super) fn submit_label(&self) -> String {
        if self.submit_disabled() {
            i18n::tr!("app-scheduled-tasks-schedule-working")
        } else {
            i18n::tr!(self.page.submit)
        }
    }

    pub(super) fn submit_disabled(&self) -> bool {
        self.page.review && !self.ready
    }

    pub(super) fn back_label(&self) -> Option<String> {
        self.page.back.map(|key| i18n::tr!(key))
    }

    fn collect(&mut self, fields: Vec<ManagementField>) {
        for field in fields {
            if field.choices.is_empty() || field.choices.contains(&field.value) {
                self.page.values.insert(field.id, field.value);
            }
        }
    }
}

impl ShellSession {
    pub(super) fn begin_scheduled_wizard(
        &mut self,
        action: ManagementAction,
        row: Option<ManagementRow>,
    ) {
        let native_edit = action.id == "edit_task" && action.values.is_empty();
        let mut values = action.values.clone();
        if !values.contains_key("service_choices") {
            if let Some(choices) = self
                .pages
                .management
                .management_state
                .snapshot
                .actions
                .iter()
                .find(|action| action.id == "create_task")
                .and_then(|action| action.values.get("service_choices"))
            {
                values.insert("service_choices".into(), choices.clone());
            }
        }
        for field in &action.fields {
            values
                .entry(field.id.clone())
                .or_insert_with(|| field.value.clone());
        }
        if native_edit && let Some(row) = &row {
            values.insert(
                "__source".into(),
                row.identity.get("source").cloned().unwrap_or_default(),
            );
            values
                .entry("name".into())
                .or_insert_with(|| row.cells.first().cloned().unwrap_or_default());
            values
                .entry("user".into())
                .or_insert_with(|| row.cells.get(2).cloned().unwrap_or_default());
            if let Some(zone) = row
                .detail
                .iter()
                .flat_map(|(_, value)| value.lines())
                .find_map(|line| line.strip_prefix("CRON_TZ="))
            {
                values.insert("cron_tz".into(), zone.into());
            }
        }
        let mut choices = BTreeMap::new();
        if let Some(services) = values
            .get("service_choices")
            .and_then(|text| serde_json::from_str::<Vec<String>>(text).ok())
        {
            choices.insert("service_unit".into(), services);
        }
        if let Some(users) = self
            .pages
            .management
            .management_state
            .snapshot
            .actions
            .iter()
            .find(|action| action.id == "create_task")
            .and_then(|action| action.fields.iter().find(|field| field.id == "user"))
        {
            choices.insert("user".into(), users.choices.clone());
        }
        let date = chrono::Local::now();
        let today = ["%Y", "%m", "%d"].map(|format| date.format(format).to_string());
        let Some(page) = self.wizard_page(WizardEvent::Begin {
            action: action.id.clone(),
            values,
            choices,
            today,
        }) else {
            return;
        };
        let wizard = ScheduledWizard {
            page,
            action,
            row,
            ready: false,
            preview_id: None,
            preview_values: None,
            preview_after: None,
            preview_message: String::new(),
        };
        self.show_scheduled_step(wizard, String::new());
    }

    fn wizard_page(&mut self, event: WizardEvent) -> Option<Wizard> {
        let app = &mut self.pages.management.management_state.application;
        app.update(AppEvent::Wizard(event));
        app.page().step.cloned()
    }

    fn show_scheduled_step(&mut self, wizard: ScheduledWizard, mut message: String) {
        let mut fields = Vec::new();
        for item in &wizard.page.fields {
            let mut field = ManagementField {
                id: item.id.clone(),
                label: i18n::tr!(item.label),
                required: item.required,
                value: item.value.clone(),
                choices: item.choices.clone(),
                control: match item.control {
                    Control::File | Control::Choice => FieldControl::SearchableChoice,
                    Control::Text => FieldControl::Text,
                    Control::Check => FieldControl::Checkbox,
                },
                ..Default::default()
            };
            if item.control == Control::File {
                let mut path = PathBuf::from(wizard.page.get("script_path"));
                if !path.is_dir() {
                    path = PathBuf::from(wizard.page.get("working_directory"));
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
                            message =
                                i18n::tr!("app-scheduled-tasks-schedule-unrepresentable-name");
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
            && let Some(key) = wizard.page.help
        {
            message = i18n::tr!(key);
        }
        self.reset_management_form_view();
        self.pages.management.management_state.form = Some(ManagementEditor {
            instance: next_management_form_instance(),
            input_states: Default::default(),
            title: i18n::tr!(wizard.page.title),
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
        if wizard.page.review {
            if !wizard.ready || wizard.preview_values.as_ref() != Some(&wizard.page.values) {
                return;
            }
            let mut action = wizard.action;
            action.values = wizard.page.values;
            action.fields.clear();
            self.perform_management_action(action, wizard.row);
            return;
        }
        if let Some(file) = wizard
            .page
            .fields
            .iter()
            .find(|field| field.control == Control::File)
        {
            let path = PathBuf::from(wizard.page.get(&file.id));
            if path.is_dir() {
                self.show_scheduled_step(wizard, String::new());
                return;
            }
            if !path.is_file() {
                self.show_scheduled_step(
                    wizard,
                    i18n::tr!("app-scheduled-tasks-schedule-invalid-file-choice"),
                );
                return;
            }
            wizard.page.values.insert(
                "working_directory".into(),
                path.parent()
                    .unwrap_or(Path::new("/"))
                    .display()
                    .to_string(),
            );
        }
        let Some(page) = self.wizard_page(WizardEvent::Next(wizard.page.values)) else {
            return;
        };
        wizard.page = page;
        if wizard.page.review {
            if wizard.ready && wizard.preview_values.as_ref() == Some(&wizard.page.values) {
                let message = wizard.preview_message.clone();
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
        if wizard.page.back.is_none() {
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
        let Some(page) = self.wizard_page(WizardEvent::Back(wizard.page.values)) else {
            return false;
        };
        wizard.page = page;
        self.show_scheduled_step(wizard, String::new());
        true
    }

    fn begin_scheduled_preview(&mut self, mut wizard: ScheduledWizard, in_place: bool) {
        let Some(group) = self.settings_task_runtime.shared.task_group.clone() else {
            if wizard.page.review
                && let Some(page) = self.wizard_page(WizardEvent::Back(wizard.page.values.clone()))
            {
                wizard.page = page;
            }
            wizard.preview_after = None;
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
        let values = wizard.page.values.clone();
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
                wizard.preview_id = Some(job.0.id);
                wizard.preview_after = None;
                wizard.preview_values = Some(wizard.page.values.clone());
                wizard.ready = false;
                self.pages.management.management_state.scheduled_preview = Some(job);
                if in_place {
                    if let Some(form) = self.pages.management.management_state.form.as_mut() {
                        form.purpose = FormPurpose::Scheduled(wizard);
                        form.message = i18n::tr!("app-scheduled-tasks-schedule-working");
                    }
                } else {
                    self.show_scheduled_step(
                        wizard,
                        i18n::tr!("app-scheduled-tasks-schedule-working"),
                    );
                }
            }
            Err(error) => {
                if wizard.page.review
                    && let Some(page) =
                        self.wizard_page(WizardEvent::Back(wizard.page.values.clone()))
                {
                    wizard.page = page;
                }
                wizard.preview_after = None;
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
                if !wizard.page.preview || wizard.preview_id.is_some() {
                    return None;
                }
                wizard.preview_after
            })
            .map(|at| at.saturating_duration_since(now))
            .min()
            .unwrap_or(maximum)
            .min(maximum)
    }

    pub(super) fn poll_scheduled_preview(&mut self) -> bool {
        if let Some(form) = self.pages.management.management_state.form.as_ref()
            && let FormPurpose::Scheduled(mut wizard) = form.purpose.clone()
            && wizard.page.preview
        {
            wizard.collect(form.fields.clone());
            if wizard.preview_values.as_ref() != Some(&wizard.page.values) {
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
                wizard.preview_values = Some(wizard.page.values.clone());
                wizard.preview_after = Some(Instant::now() + Duration::from_millis(250));
                wizard.preview_id = None;
                wizard.ready = false;
                if let Some(form) = self.pages.management.management_state.form.as_mut() {
                    form.purpose = FormPurpose::Scheduled(wizard);
                    form.message = i18n::tr!("app-scheduled-tasks-schedule-working");
                }
                return true;
            }
            if wizard.preview_id.is_none()
                && wizard.preview_after.is_some_and(|at| Instant::now() >= at)
            {
                self.begin_scheduled_preview(wizard, true);
                return true;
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
        if wizard.preview_id != Some(job.0.id) {
            return true;
        }
        match result {
            Ok(snapshot) => {
                form.message = snapshot
                    .details
                    .into_iter()
                    .map(|(_, message)| message)
                    .collect::<Vec<_>>()
                    .join("\n");
                wizard.preview_message = form.message.clone();
                wizard.ready = true;
            }
            Err(error) => {
                form.message = error.to_string();
                wizard.ready = false;
            }
        }
        self.cancel_management_pointer_gesture();
        self.interaction.button_capture = None;
        true
    }
}
