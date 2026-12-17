#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::management::{
    Action, Application, DetailsMode, Effect, Event, FilterForm, FilterInput, ManagementTemplate,
    Page, QueryChange, State,
};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(Backups::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Backups {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("preview_restore", "app-backups-action-preview-restore"),
    Action::new("restore", "app-backups-action-restore"),
    Action::new("retain_backup", "app-backups-action-retain-backup"),
    Action::new("release_backup", "app-backups-action-release-backup"),
    Action::new("inspect_backups", "app-backups-action-inspect-backups"),
    Action::new("filter_backups", "app-backups-action-filter-backups")
        .view()
        .local(),
    Action::new("backups_next_page", "app-backups-action-backups-next-page").view(),
    Action::new(
        "backups_first_page",
        "app-backups-action-backups-first-page",
    )
    .view(),
    Action::new("preview_cleanup", "app-backups-action-preview-cleanup").view(),
    Action::new(
        "cancel_cleanup_preview",
        "app-backups-action-cancel-cleanup-preview",
    )
    .view(),
    Action::new("cleanup_backups", "app-backups-action-cleanup-backups"),
];

impl App<ManagementTemplate> for Backups {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        if let Event::ApplyFilter {
            mut values,
            invalid_date,
            ..
        } = event
        {
            let timestamp = |id: &str| values.get(id).and_then(|value| value.parse::<i64>().ok());
            if invalid_date
                || timestamp("from_timestamp")
                    .zip(timestamp("to_timestamp"))
                    .is_some_and(|(from, to)| from > to)
            {
                return vec![Effect::InvalidFilter(
                    msg!("app-backups-invalid-date").into(),
                )];
            }
            let mut change = QueryChange {
                scope: Some(""),
                remove: &[
                    "cursor",
                    "anchor",
                    "from_timestamp",
                    "to_timestamp",
                    "source",
                ],
                ..Default::default()
            };
            for key in ["from_timestamp", "to_timestamp"] {
                if let Some(value) = values.remove(key) {
                    change.set.insert(key.into(), value);
                }
            }
            if let Some(source) = values.remove("source")
                && !source.is_empty()
                && self
                    .page()
                    .option("filter_backups", "source", &source)
                    .is_some()
            {
                change.set.insert("source".into(), source);
            }
            return vec![Effect::UpdateQuery(change)];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "backups_next_page" | "backups_first_page" => return vec![Effect::ResumeQuery],
                "preview_cleanup" | "cancel_cleanup_preview" => {
                    return vec![Effect::UpdateQuery(QueryChange {
                        scope: Some(if id == "preview_cleanup" {
                            "cleanup-preview"
                        } else {
                            ""
                        }),
                        remove: &["cursor", "anchor"],
                        ..Default::default()
                    })];
                }
                "filter_backups" => return vec![Effect::Unavailable],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            query_defaults: &[("page_size", "50")],
            details_mode: DetailsMode::MergeRow,
            filter_form: Some(FilterForm {
                action: "filter_backups",
                fields: &[
                    ("from_date", "from_timestamp", FilterInput::StartOfDay),
                    ("to_date", "to_timestamp", FilterInput::EndOfDay),
                    ("source", "source", FilterInput::Choice("")),
                ],
            }),
            options: &[
                ("filter_backups", "source", "", "app-backups-source-all"),
                (
                    "filter_backups",
                    "source",
                    "system-config",
                    "app-backups-source-system-config",
                ),
                (
                    "filter_backups",
                    "source",
                    "system-settings",
                    "app-backups-source-system-settings",
                ),
                (
                    "filter_backups",
                    "source",
                    "users",
                    "app-backups-source-users",
                ),
                (
                    "filter_backups",
                    "source",
                    "network",
                    "app-backups-source-network",
                ),
                (
                    "filter_backups",
                    "source",
                    "firewall",
                    "app-backups-source-firewall",
                ),
                ("filter_backups", "source", "ssh", "app-backups-source-ssh"),
                (
                    "filter_backups",
                    "source",
                    "scheduled-tasks",
                    "app-backups-source-scheduled-tasks",
                ),
                (
                    "filter_backups",
                    "source",
                    "restore",
                    "app-backups-source-restore",
                ),
            ],
            fields: &[
                ("from_date", "app-backups-field-from-date"),
                ("to_date", "app-backups-field-to-date"),
                ("source", "app-backups-field-source"),
            ],
            columns: &[
                ("Time", "app-backups-column-time"),
                ("Recovery", "app-backups-column-recovery"),
            ],
            primary: if self.state.scope == "cleanup-preview" {
                &[
                    "cleanup_backups",
                    "cancel_cleanup_preview",
                    "backups_next_page",
                    "filter_backups",
                ]
            } else {
                &[
                    "preview_restore",
                    "restore",
                    "inspect_backups",
                    "filter_backups",
                    "backups_next_page",
                    "backups_first_page",
                ]
            },
            paged_sort: true,
            empty: Some(msg!("app-backups-empty").into()),
            ..Page::new("backups", msg!("app-backups-title"), &self.state)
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
                    assert_eq!(page.id, "backups");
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
    fn cleanup_replaces_restore_commands_and_keeps_filtering_available() {
        let mut app = create();
        assert!(app.page().primary.contains(&"restore"));
        assert!(
            app.page()
                .option("filter_backups", "source", "ssh")
                .is_some()
        );
        assert!(
            app.page()
                .option("filter_backups", "source", "missing")
                .is_none()
        );
        assert_eq!(
            app.update(Event::Submit("preview_cleanup".into())),
            [Effect::UpdateQuery(QueryChange {
                scope: Some("cleanup-preview"),
                remove: &["cursor", "anchor"],
                ..Default::default()
            })]
        );
        app.update(Event::Scope("cleanup-preview".into()));
        assert!(!app.page().primary.contains(&"restore"));
        assert!(app.page().primary.contains(&"cleanup_backups"));
        assert_eq!(app.page().filter_form.unwrap().action, "filter_backups");
        assert_eq!(
            app.update(Event::Submit("cancel_cleanup_preview".into())),
            [Effect::UpdateQuery(QueryChange {
                scope: Some(""),
                remove: &["cursor", "anchor"],
                ..Default::default()
            })]
        );
        app.update(Event::Scope(String::new()));
        assert!(app.page().primary.contains(&"preview_restore"));
    }

    #[test]
    fn filters_reject_invalid_or_reversed_dates_and_restart_at_the_latest_record() {
        let mut app = create();
        assert_eq!(app.page().query_defaults, &[("page_size", "50")]);
        let filter = |from: &str, to: &str, invalid_date| Event::ApplyFilter {
            action: "filter_backups".into(),
            invalid_date,
            values: [
                ("from_timestamp".into(), from.into()),
                ("to_timestamp".into(), to.into()),
                ("source".into(), "ssh".into()),
            ]
            .into(),
        };
        for invalid in [filter("10", "9", false), filter("1", "2", true)] {
            assert!(matches!(
                app.update(invalid).as_slice(),
                [Effect::InvalidFilter(_)]
            ));
        }
        let effects = app.update(filter("1", "2", false));
        let [Effect::UpdateQuery(change)] = effects.as_slice() else {
            panic!("missing filter")
        };
        assert_eq!(change.scope, Some(""));
        assert!(change.remove.contains(&"cursor"));
        assert_eq!(change.set["source"], "ssh");
        assert_eq!(change.set["from_timestamp"], "1");
    }
}
