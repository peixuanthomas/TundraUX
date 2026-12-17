use tundra_sdk::management::{Control, Field, Wizard, WizardEvent};

fn text(id: &str, label: &'static str, value: String, required: bool) -> Field {
    Field {
        id: id.into(),
        label,
        value,
        required,
        ..Default::default()
    }
}

fn choice(id: &str, label: &'static str, value: String, choices: Vec<String>) -> Field {
    Field {
        choices,
        control: Control::Choice,
        ..text(id, label, value, true)
    }
}

fn boolean(id: &str, label: &'static str, value: String) -> Field {
    Field {
        control: Control::Check,
        ..text(id, label, value, false)
    }
}

fn operation_labels() -> Vec<String> {
    ["script", "service_restart", "packages_update", "command"]
        .map(str::to_owned)
        .to_vec()
}
fn kind_labels() -> Vec<String> {
    ["daily", "weekly", "once", "advanced"]
        .map(str::to_owned)
        .to_vec()
}

fn first_step(wizard: &Wizard) -> &'static str {
    if wizard.get("__source").is_empty() {
        "operation"
    } else {
        "kind"
    }
}

pub fn update(current: &mut Option<Wizard>, event: WizardEvent) {
    match event {
        WizardEvent::Begin {
            action,
            mut values,
            choices,
            today,
        } => {
            let edit = action == "edit_task";
            for (key, default) in [
                ("task_type", if edit { "command" } else { "script" }),
                ("schedule_kind", if edit { "advanced" } else { "daily" }),
                ("hour", "09"),
                ("minute", "00"),
                ("persistent", "false"),
            ] {
                values.entry(key.into()).or_insert_with(|| default.into());
            }
            let mut wizard = Wizard {
                action,
                values,
                choices,
                today,
                ..Default::default()
            };
            wizard.stage = first_step(&wizard);
            *current = Some(wizard);
        }
        WizardEvent::Next(values) => {
            let Some(wizard) = current.as_mut() else {
                return;
            };
            wizard.values.extend(values);
            wizard.stage = match wizard.stage {
                "operation" => match wizard.get("task_type").as_str() {
                    "script" => "file",
                    "service_restart" | "packages_update" => {
                        wizard.values.insert("user".into(), "root".into());
                        wizard.values.insert("working_directory".into(), "/".into());
                        "details"
                    }
                    _ => "details",
                },
                "file" => "details",
                "details" => "kind",
                "kind" => "time",
                "time" => "review",
                _ => return,
            };
        }
        WizardEvent::Back(values) => {
            let Some(wizard) = current.as_mut() else {
                return;
            };
            wizard.values.extend(values);
            if wizard.stage == first_step(wizard) {
                return;
            }
            wizard.stage = match wizard.stage {
                "file" | "details" => "operation",
                "kind" => "details",
                "time" => "kind",
                "review" => "time",
                _ => return,
            };
        }
    }
    if let Some(wizard) = current {
        describe(wizard);
    }
}

fn describe(wizard: &mut Wizard) {
    wizard.help = None;
    wizard.back =
        (wizard.stage != first_step(wizard)).then_some("app-scheduled-tasks-schedule-back");
    wizard.preview = wizard.stage == "time";
    wizard.review = wizard.stage == "review";
    wizard.submit = if wizard.review {
        match wizard.action.as_str() {
            "edit_task" => "app-scheduled-tasks-schedule-save",
            "preview_task" => "app-scheduled-tasks-scheduled-task-preview",
            _ => "app-scheduled-tasks-schedule-create",
        }
    } else {
        "app-scheduled-tasks-schedule-next"
    };
    let mut fields = Vec::new();
    wizard.title = match wizard.stage {
        "operation" => {
            let index = ["script", "service_restart", "packages_update", "command"]
                .iter()
                .position(|value| *value == wizard.get("task_type"))
                .unwrap_or(0);
            fields.push(text(
                "name",
                "app-scheduled-tasks-scheduled-task-field-name",
                wizard.get("name"),
                true,
            ));
            fields.push(choice(
                "task_type",
                "app-scheduled-tasks-schedule-operation",
                operation_labels()[index].clone(),
                operation_labels(),
            ));
            "app-scheduled-tasks-schedule-step-operation"
        }
        "file" => {
            fields.push(Field {
                control: Control::File,
                ..text(
                    "script_path",
                    "app-scheduled-tasks-schedule-script",
                    wizard.get("script_path"),
                    true,
                )
            });
            wizard.help = Some("app-scheduled-tasks-schedule-file-help");
            "app-scheduled-tasks-schedule-step-file"
        }
        "details" => {
            match wizard.get("task_type").as_str() {
                "script" => fields.push(text(
                    "arguments",
                    "app-scheduled-tasks-schedule-arguments",
                    wizard.get("arguments"),
                    false,
                )),
                "service_restart" => {
                    let choices = wizard
                        .choices
                        .get("service_unit")
                        .cloned()
                        .unwrap_or_default();
                    fields.push(choice(
                        "service_unit",
                        "app-scheduled-tasks-schedule-service",
                        wizard.get("service_unit"),
                        choices,
                    ));
                }
                "packages_update" => {
                    wizard.help = Some("app-scheduled-tasks-schedule-packages-help");
                }
                _ => fields.push(text(
                    "command",
                    "app-scheduled-tasks-scheduled-task-field-command",
                    wizard.get("command"),
                    true,
                )),
            }
            if !matches!(
                wizard.get("task_type").as_str(),
                "service_restart" | "packages_update"
            ) {
                fields.push(text(
                    "working_directory",
                    "app-scheduled-tasks-scheduled-task-field-directory",
                    wizard.get("working_directory"),
                    true,
                ));
            }
            let users = wizard
                .choices
                .get("user")
                .cloned()
                .unwrap_or_else(|| vec![wizard.get("user")]);
            fields.push(choice(
                "user",
                "app-scheduled-tasks-scheduled-task-field-user",
                wizard.get("user"),
                users,
            ));
            "app-scheduled-tasks-schedule-step-details"
        }
        "kind" => {
            let index = ["daily", "weekly", "once", "advanced"]
                .iter()
                .position(|value| *value == wizard.get("schedule_kind"))
                .unwrap_or(0);
            let mut choices = kind_labels();
            if wizard.get("__source") == "cron" {
                choices.remove(2);
            }
            fields.push(choice(
                "schedule_kind",
                "app-scheduled-tasks-schedule-kind",
                kind_labels()[index].clone(),
                choices,
            ));
            wizard.help = Some("app-scheduled-tasks-schedule-time-help");
            "app-scheduled-tasks-schedule-step-time"
        }
        "time" => {
            match wizard.get("schedule_kind").as_str() {
                "advanced" => fields.push(text(
                    "schedule",
                    "app-scheduled-tasks-scheduled-task-field-schedule",
                    wizard.get("schedule"),
                    true,
                )),
                kind => {
                    if kind == "weekly" {
                        for (index, label) in [
                            "app-scheduled-tasks-schedule-mon",
                            "app-scheduled-tasks-schedule-tue",
                            "app-scheduled-tasks-schedule-wed",
                            "app-scheduled-tasks-schedule-thu",
                            "app-scheduled-tasks-schedule-fri",
                            "app-scheduled-tasks-schedule-sat",
                            "app-scheduled-tasks-schedule-sun",
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let key = format!("day_{index}");
                            fields.push(boolean(
                                &key,
                                label,
                                wizard.values.get(&key).cloned().unwrap_or("false".into()),
                            ));
                        }
                    } else if kind == "once" {
                        let default_date = (
                            wizard.today[0].clone(),
                            wizard.today[1].clone(),
                            wizard.today[2].clone(),
                        );
                        fields.push(text(
                            "year",
                            "app-scheduled-tasks-schedule-year",
                            wizard.values.get("year").cloned().unwrap_or(default_date.0),
                            true,
                        ));
                        fields.push(choice(
                            "month",
                            "app-scheduled-tasks-schedule-month",
                            wizard
                                .values
                                .get("month")
                                .cloned()
                                .unwrap_or(default_date.1),
                            (1..=12).map(|n| format!("{n:02}")).collect(),
                        ));
                        fields.push(choice(
                            "day",
                            "app-scheduled-tasks-schedule-day",
                            wizard.values.get("day").cloned().unwrap_or(default_date.2),
                            (1..=31).map(|n| format!("{n:02}")).collect(),
                        ));
                    }
                    fields.push(choice(
                        "hour",
                        "app-scheduled-tasks-schedule-hour",
                        wizard.get("hour"),
                        (0..24).map(|n| format!("{n:02}")).collect(),
                    ));
                    fields.push(choice(
                        "minute",
                        "app-scheduled-tasks-schedule-minute",
                        wizard.get("minute"),
                        (0..60).map(|n| format!("{n:02}")).collect(),
                    ));
                }
            }
            if wizard.get("__source") != "cron" {
                fields.push(boolean(
                    "persistent",
                    "app-scheduled-tasks-schedule-catch-up",
                    wizard.get("persistent"),
                ));
            }
            "app-scheduled-tasks-schedule-step-time"
        }
        "review" => {
            if wizard.action == "edit_task" {
                "app-scheduled-tasks-schedule-step-review-edit"
            } else if wizard.action == "preview_task" {
                "app-scheduled-tasks-schedule-step-preview"
            } else {
                "app-scheduled-tasks-schedule-step-review"
            }
        }
        _ => unreachable!("only the app can select a stage"),
    };

    wizard.fields = fields;
}
