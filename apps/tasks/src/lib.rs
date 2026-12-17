#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::management::{Action, Application, Effect, Event, ManagementTemplate, Page, State};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(Tasks::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Tasks {
    state: State,
    output: Option<(u64, u64, u64)>,
}

const ACTIONS: &[Action] = &[
    Action::new("task_output", "app-tasks-action-task-output").view(),
    Action::new("task_return", "app-tasks-action-task-return").view(),
    Action::new("task_cancel", "app-tasks-action-task-cancel")
        .confirm("app-tasks-cancel-description"),
    Action::new("task_filter", "app-tasks-action-task-filter").view(),
    Action::new(
        "task_output_previous",
        "app-tasks-action-task-output-previous",
    )
    .view(),
    Action::new("task_output_next", "app-tasks-action-task-output-next").view(),
    Action::new("task_next_page", "app-tasks-action-task-next-page").view(),
    Action::new("task_first_page", "app-tasks-action-task-first-page").view(),
    Action::new("task_cleanup", "app-tasks-action-task-cleanup"),
    Action::new("inspect_tasks", "app-tasks-action-inspect-tasks"),
];

impl App<ManagementTemplate> for Tasks {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        match event {
            Event::Output { offset, end, total } => self.output = Some((offset, end, total)),
            Event::CloseOutput => self.output = None,
            _ => {}
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "task_return" => return vec![Effect::ReturnToTask],
                "task_cleanup" => return vec![Effect::PreviewTaskCleanup],
                "task_cleanup_confirm" => return vec![Effect::CleanTask],
                "task_cancel" => return vec![Effect::CancelTask],
                "task_filter" => return vec![Effect::FilterTasks],
                "task_next_page" => return vec![Effect::NextTasks],
                "task_first_page" => return vec![Effect::FirstTasks],
                "task_output" => return vec![Effect::ReadOutput(0)],
                "task_output_next" => {
                    return vec![Effect::ReadOutput(self.output.map_or(0, |(_, end, _)| end))];
                }
                "task_output_previous" => {
                    return vec![Effect::ReadOutput(
                        self.output
                            .map_or(0, |(offset, _, _)| offset.saturating_sub(64 * 1024)),
                    )];
                }
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        let mut disabled = Vec::new();
        if let Some((offset, end, total)) = self.output {
            if offset == 0 {
                disabled.push(("task_output_previous", msg!("app-tasks-unavailable").into()));
            }
            if end >= total {
                disabled.push(("task_output_next", msg!("app-tasks-unavailable").into()));
            }
        }
        Page {
            actions: ACTIONS,
            fields: &[("status", "app-tasks-field-status")],
            primary: if self.output.is_some() {
                &[
                    "task_output_previous",
                    "task_output_next",
                    "task_return",
                    "task_filter",
                ]
            } else {
                &["task_output", "task_return", "task_cancel", "task_filter"]
            },
            menu_only: true,
            output_visible: self.output.is_some(),
            refresh_interval: Some(std::time::Duration::from_secs(5)),
            empty: Some(msg!("app-tasks-empty").into()),
            disabled,
            ..Page::new("tasks", msg!("app-tasks-title"), &self.state)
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
                    assert_eq!(page.id, "tasks");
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
    fn cancellation_is_reviewed_and_output_paging_keeps_the_last_valid_window() {
        let mut app = create();
        assert!(
            app.page()
                .action("task_cancel")
                .unwrap()
                .confirmation
                .is_some()
        );
        assert_eq!(
            app.update(Event::Submit("task_cancel".into())),
            [Effect::CancelTask]
        );
        assert_eq!(
            app.update(Event::Submit("task_return".into())),
            [Effect::ReturnToTask]
        );
        app.update(Event::Output {
            offset: 0,
            end: 65536,
            total: 75536,
        });
        assert!(app.page().output_visible);
        assert_eq!(
            app.update(Event::Submit("task_output_previous".into())),
            [Effect::Unavailable]
        );
        assert_eq!(
            app.update(Event::Submit("task_output_next".into())),
            [Effect::ReadOutput(65536)]
        );
        app.update(Event::Output {
            offset: 65536,
            end: 75536,
            total: 75536,
        });
        assert_eq!(
            app.update(Event::Submit("task_output_next".into())),
            [Effect::Unavailable]
        );
        assert_eq!(
            app.update(Event::Submit("task_output_previous".into())),
            [Effect::ReadOutput(0)]
        );
        app.update(Event::CloseOutput);
        assert!(!app.page().output_visible);
        assert_eq!(app.page().primary[0], "task_output");
    }
}
