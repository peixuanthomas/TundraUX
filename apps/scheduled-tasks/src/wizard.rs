use tundra_sdk::management::{Control, Field, Values, Wizard, WizardEvent};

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

fn weekdays(text: &str, cron: bool) -> Option<[bool; 7]> {
    let names = if cron {
        ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]
    } else {
        ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
    };
    let day = |text: &str| {
        if cron && let Ok(number) = text.parse::<usize>() {
            return (number <= 7).then_some(number);
        }
        names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(text))
    };
    let mut selected = [false; 7];
    for part in text.split(',') {
        let (first, last) = part
            .split_once(if cron { "-" } else { ".." })
            .unwrap_or((part, part));
        let (first, last) = (day(first)?, day(last)?);
        if first > last {
            return None;
        }
        for index in first..=last {
            // The editor starts on Monday. Cron numbers Sunday as both 0 and 7.
            selected[if cron { (index + 6) % 7 } else { index }] = true;
        }
    }
    Some(selected)
}

fn date_parts(text: &str) -> Option<(u16, u8, u8)> {
    let (year, rest) = text.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if year.len() > 4 || month.len() > 2 || day.len() > 2 {
        return None;
    }
    let year = year.parse::<u16>().ok()?;
    let month = month.parse::<u8>().ok()?;
    let day = day.parse::<u8>().ok()?;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    (1..=last).contains(&day).then_some((year, month, day))
}

fn seed_existing_schedule(values: &mut Values, cron: bool) {
    let original = values.get("schedule").map_or("", String::as_str);
    let expression = match (cron, original) {
        (true, "@daily" | "@midnight") => "0 0 * * *",
        (true, "@weekly") => "0 0 * * 0",
        (false, "daily") => "*-*-* 00:00:00",
        (false, "weekly") => "Mon *-*-* 00:00:00",
        _ => original,
    };
    let words = expression.split_whitespace().collect::<Vec<_>>();
    let (hour, minute, days, date) = if cron {
        let [minute, hour, "*", "*", days] = words.as_slice() else {
            return;
        };
        let (Ok(hour), Ok(minute)) = (hour.parse::<u8>(), minute.parse::<u8>()) else {
            return;
        };
        let days = if *days == "*" {
            None
        } else {
            let Some(days) = weekdays(days, true) else {
                return;
            };
            Some(days)
        };
        (hour, minute, days, None)
    } else {
        let Some((time, rule)) = words.split_last() else {
            return;
        };
        let mut time = time.split(':');
        let number = |value: &str| value.parse::<u8>().ok().filter(|_| value.len() <= 2);
        let (Some(hour), Some(minute)) =
            (time.next().and_then(number), time.next().and_then(number))
        else {
            return;
        };
        if time
            .next()
            .is_some_and(|seconds| number(seconds) != Some(0))
            || time.next().is_some()
        {
            return;
        }
        let (days, date) = match rule {
            [] | ["*-*-*"] => (None, None),
            [date] if date.starts_with(|character: char| character.is_ascii_digit()) => {
                let Some(date) = date_parts(date) else {
                    return;
                };
                (None, Some(date))
            }
            [days] | [days, "*-*-*"] => {
                let Some(days) = weekdays(days, false) else {
                    return;
                };
                (Some(days), None)
            }
            _ => return,
        };
        (hour, minute, days, date)
    };
    if hour >= 24 || minute >= 60 {
        return;
    }
    values.insert("hour".into(), format!("{hour:02}"));
    values.insert("minute".into(), format!("{minute:02}"));
    if let Some((year, month, day)) = date {
        values.insert("schedule_kind".into(), "once".into());
        values.insert("year".into(), year.to_string());
        values.insert("month".into(), format!("{month:02}"));
        values.insert("day".into(), format!("{day:02}"));
    } else if let Some(days) = days {
        values.insert("schedule_kind".into(), "weekly".into());
        for (index, checked) in days.into_iter().enumerate() {
            values.insert(format!("day_{index}"), checked.to_string());
        }
    } else {
        values.insert("schedule_kind".into(), "daily".into());
    }
}

pub fn update(current: &mut Option<Wizard>, event: WizardEvent) {
    match event {
        WizardEvent::Begin {
            action,
            native,
            mut values,
            choices,
            today,
        } => {
            let edit = action == "edit_task";
            if edit {
                if let Some((source, row)) = native {
                    values.insert("__source".into(), source);
                    values
                        .entry("name".into())
                        .or_insert_with(|| row.cells.first().cloned().unwrap_or_default());
                    values
                        .entry("user".into())
                        .or_insert_with(|| row.cells.get(2).cloned().unwrap_or_default());
                    if let Some(zone) = row
                        .details
                        .iter()
                        .flat_map(|(_, value)| value.lines())
                        .find_map(|line| line.strip_prefix("CRON_TZ="))
                    {
                        values.insert("cron_tz".into(), zone.into());
                    }
                }
                let cron = matches!(
                    values.get("__source").map(String::as_str),
                    Some("cron" | "crontab" | "cron-file")
                );
                if let Some(source) = values.get_mut("__source") {
                    *source = if cron { "cron" } else { "native-timer" }.into();
                    values
                        .entry("working_directory".into())
                        .or_insert_with(|| "/".into());
                }
                if !values.contains_key("schedule_kind") {
                    seed_existing_schedule(&mut values, cron);
                }
            }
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
                working: "app-scheduled-tasks-schedule-working",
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
                control: Control::File {
                    directory: "working_directory",
                    invalid: "app-scheduled-tasks-schedule-invalid-file-choice",
                    unrepresentable: "app-scheduled-tasks-schedule-unrepresentable-name",
                },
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
