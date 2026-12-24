#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

mod draft;
mod wizard;
use tundra_sdk::management::{
    Action, Application, Effect, Event, ManagementTemplate, Page, State, Wizard, WizardDefaults,
};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(ScheduledTasks::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ScheduledTasks {
    state: State,
    step: Option<Wizard>,
}

const ACTIONS: &[Action] = &[
    Action::new("create_task", "app-scheduled-tasks-action-create-task"),
    Action::new("preview_task", "app-scheduled-tasks-action-preview-task"),
    Action::new("pause", "app-scheduled-tasks-action-pause").batch(),
    Action::new("resume", "app-scheduled-tasks-action-resume").batch(),
    Action::new("run_now", "app-scheduled-tasks-action-run-now").batch(),
    Action::new("edit_task", "app-scheduled-tasks-action-edit-task"),
    Action::new(
        "inspect_scheduled_tasks",
        "app-scheduled-tasks-action-inspect",
    ),
    Action::new(
        "edit_system_config",
        "app-scheduled-tasks-action-edit-system-config",
    )
    .service_label(),
    Action::new("delete_task", "app-scheduled-tasks-action-delete-task"),
];

impl App<ManagementTemplate> for ScheduledTasks {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        if matches!(&event, Event::Submit(id) if id == "edit_system_config") {
            return vec![Effect::EditConfiguration];
        }
        if let Event::Wizard(action) = event {
            wizard::update(&mut self.step, action);
            return Vec::new();
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("name", "app-scheduled-tasks-field-name"),
                ("command", "app-scheduled-tasks-field-command"),
                (
                    "working_directory",
                    "app-scheduled-tasks-field-working-directory",
                ),
                ("schedule", "app-scheduled-tasks-field-schedule"),
                ("user", "app-scheduled-tasks-field-user"),
            ],
            columns: &[
                ("Task", "app-scheduled-tasks-column-task"),
                ("Run as", "app-scheduled-tasks-column-run-as"),
                ("Schedule", "app-scheduled-tasks-column-schedule"),
                ("Last result", "app-scheduled-tasks-column-last-result"),
                ("Next run", "app-scheduled-tasks-column-next-run"),
            ],
            options: &[
                (
                    "",
                    "task_type",
                    "script",
                    "app-scheduled-tasks-schedule-action-script",
                ),
                (
                    "",
                    "task_type",
                    "service_restart",
                    "app-scheduled-tasks-schedule-action-service",
                ),
                (
                    "",
                    "task_type",
                    "packages_update",
                    "app-scheduled-tasks-schedule-action-packages",
                ),
                (
                    "",
                    "task_type",
                    "command",
                    "app-scheduled-tasks-schedule-action-command",
                ),
                (
                    "",
                    "schedule_kind",
                    "daily",
                    "app-scheduled-tasks-schedule-daily",
                ),
                (
                    "",
                    "schedule_kind",
                    "weekly",
                    "app-scheduled-tasks-schedule-weekly",
                ),
                (
                    "",
                    "schedule_kind",
                    "once",
                    "app-scheduled-tasks-schedule-once",
                ),
                (
                    "",
                    "schedule_kind",
                    "advanced",
                    "app-scheduled-tasks-schedule-advanced",
                ),
            ],
            step: self.step.as_ref(),
            primary: &["create_task", "preview_task", "pause", "resume", "run_now"],
            record_key: tundra_sdk::management::RecordKey::Field("result_key"),
            enabled_pair: Some(("pause", "resume")),
            wizard: &["create_task", "preview_task", "edit_task"],
            wizard_defaults: Some(WizardDefaults {
                action: "create_task",
                lists: &[("service_choices", "service_unit")],
            }),
            wizard_draft: Some(draft::create),
            advanced_form: Some("edit_task"),
            ..Page::new(
                "scheduled-tasks",
                msg!("app-scheduled-tasks-title"),
                &self.state,
            )
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_actions_and_selection_are_local_to_the_instance() {
        RESOURCES.validate().unwrap();
        let mut app = create();
        assert_eq!(app.start(Launch::default()), [Effect::Refresh]);
        for code in ["en-US", "zh-CN"] {
            RESOURCES
                .with_language(code, || {
                    let page = app.page();
                    assert_eq!(page.id, "scheduled-tasks");
                    assert!(!page.title.unwrap().render_current().starts_with('['));
                    for &(_, key) in page.fields.iter().chain(page.columns) {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for &(_, _, _, key) in page.options {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for action in page.actions {
                        assert!(!msg!(action.label).render_current().starts_with('['));
                    }
                })
                .unwrap();
        }
        app.update(Event::Focus(Some("first".into())));
        assert_eq!(app.page().state.selection.current.as_deref(), Some("first"));
        assert_eq!(create().page().state.selection.current, None);
        assert_eq!(app.request_close(), Close::Allow);
    }

    #[test]
    fn timer_and_command_edits_preserve_the_two_distinct_service_labels() {
        use tundra_sdk::management::Records;
        use tundra_sdk::{Command, Record};

        let mut app = create();
        app.update(Event::Loaded {
            records: Records {
                rows: vec![Record {
                    id: "job".into(),
                    ..Default::default()
                }],
                actions: [(
                    "job".into(),
                    vec![
                        Command::new("edit_system_config", "timer"),
                        Command::new("edit_system_config", "command"),
                    ],
                )]
                .into(),
                ..Default::default()
            }
            .into(),
            fallback: 0,
        });
        let page = app.page();
        let actions = page.list().actions;
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].label.render_current(), "timer");
        assert_eq!(actions[1].label.render_current(), "command");
        assert_eq!(
            app.update(Event::Submit("edit_system_config".into())),
            [Effect::EditConfiguration]
        );
    }

    fn begin_edit(source: &str, schedule: &str) -> Wizard {
        use tundra_sdk::management::WizardEvent;
        let mut app = create();
        app.update(Event::Wizard(WizardEvent::Begin {
            action: "edit_task".into(),
            native: None,
            values: [
                ("__source".into(), source.into()),
                ("schedule".into(), schedule.into()),
            ]
            .into(),
            choices: Default::default(),
            today: ["2026".into(), "12".into(), "17".into()],
        }));
        app.page().step.unwrap().clone()
    }

    #[test]
    fn native_weekdays_and_aliases_select_the_same_fields_as_manually_entered_times() {
        for (source, schedule, normalized) in [
            ("crontab", "30 9 * * 1-5,7", "cron"),
            ("cron-file", "30 9 * * MON-FRI,0", "cron"),
            ("systemd", "Mon..Fri,Sun *-*-* 09:30:00", "native-timer"),
        ] {
            let step = begin_edit(source, schedule);
            assert_eq!(step.stage, "kind");
            assert_eq!(step.get("__source"), normalized);
            assert_eq!(step.get("schedule_kind"), "weekly");
            assert_eq!(step.get("hour"), "09");
            assert_eq!(step.get("minute"), "30");
            for index in 0..7 {
                assert_eq!(step.get(&format!("day_{index}")), (index != 5).to_string());
            }
        }
        assert_eq!(begin_edit("cron", "@weekly").get("day_6"), "true");
        assert_eq!(begin_edit("systemd", "weekly").get("day_0"), "true");
        for (source, schedule) in [
            ("cron", "@daily"),
            ("cron", "@midnight"),
            ("systemd", "daily"),
        ] {
            let step = begin_edit(source, schedule);
            assert_eq!(step.get("schedule_kind"), "daily");
            assert_eq!(step.get("hour"), "00");
            assert_eq!(step.get("minute"), "00");
        }
    }

    #[test]
    fn only_representable_schedules_are_converted_and_other_expressions_remain_intact() {
        let step = begin_edit("systemd", "2028-02-29 21:35");
        assert_eq!(step.get("schedule_kind"), "once");
        assert_eq!(step.get("year"), "2028");
        assert_eq!(step.get("month"), "02");
        assert_eq!(step.get("day"), "29");
        assert_eq!(step.get("hour"), "21");
        assert_eq!(step.get("minute"), "35");
        for (source, expression) in [
            ("systemd", "2027-02-29 21:35"),
            ("systemd", "Mon..Fri 12:00:05"),
            ("systemd", "*-01,04,07,10-01 03:15:27"),
            ("systemd", "Fri..Mon 12:00"),
            ("cron", "0 24 * * 1"),
            ("cron", "0 9 1 * *"),
            ("cron", "*/15 * * * *"),
        ] {
            let step = begin_edit(source, expression);
            assert_eq!(step.get("schedule_kind"), "advanced", "{expression}");
            assert_eq!(step.get("schedule"), expression);
        }
    }

    #[test]
    fn schedule_steps_independently_prepare_weekdays_preview_and_save() {
        use tundra_sdk::management::WizardEvent;
        let mut app = create();
        app.update(Event::Wizard(WizardEvent::Begin {
            action: "edit_task".into(),
            native: None,
            values: [
                ("__source".into(), "cron".into()),
                ("schedule_kind".into(), "weekly".into()),
            ]
            .into(),
            choices: Default::default(),
            today: ["2026".into(), "12".into(), "17".into()],
        }));
        let step = app.page().step.unwrap();
        assert_eq!(step.stage, "kind");
        assert!(!step.fields[0].choices.iter().any(|item| item == "once"));
        app.update(Event::Wizard(WizardEvent::Next(Default::default())));
        let step = app.page().step.unwrap();
        assert!(step.preview);
        assert_eq!(
            step.fields
                .iter()
                .filter(|field| field.id.starts_with("day_"))
                .count(),
            7
        );
        assert!(!step.fields.iter().any(|field| field.id == "persistent"));
        app.update(Event::Wizard(WizardEvent::Next(
            [("hour".into(), "15".into())].into(),
        )));
        assert!(app.page().step.unwrap().review);
        assert_eq!(
            app.page().step.unwrap().submit,
            "app-scheduled-tasks-schedule-save"
        );
        app.update(Event::Wizard(WizardEvent::Back(Default::default())));
        assert_eq!(app.page().step.unwrap().get("hour"), "15");
        assert_eq!(
            app.update(Event::Submit("run_now".into())),
            [Effect::Execute]
        );
    }

    #[test]
    fn native_edit_reads_the_owner_and_cron_zone_but_keeps_explicit_fields() {
        use tundra_sdk::{Record, management::WizardEvent};
        let mut app = create();
        app.update(Event::Wizard(WizardEvent::Begin {
            action: "edit_task".into(),
            native: Some((
                "crontab".into(),
                Record {
                    cells: vec!["nightly".into(), String::new(), "alice".into()],
                    details: vec![("env".into(), "A=1\nCRON_TZ=Asia/Shanghai".into())],
                    ..Default::default()
                },
            )),
            values: [
                ("name".into(), "custom".into()),
                ("schedule".into(), "@daily".into()),
            ]
            .into(),
            choices: Default::default(),
            today: ["2026".into(), "12".into(), "17".into()],
        }));
        let step = app.page().step.unwrap();
        assert_eq!(step.stage, "kind");
        assert_eq!(step.get("name"), "custom");
        assert_eq!(step.get("user"), "alice");
        assert_eq!(step.get("cron_tz"), "Asia/Shanghai");
        assert_eq!(step.get("schedule_kind"), "daily");
    }
}
