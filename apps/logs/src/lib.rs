#![doc = include_str!("../README.md")]

mod live;
mod query;
pub use live::merge_live_events;
mod feedback;
mod help;
pub use help::help;

use tundra_sdk::logs::{
    Effect, Event, Field, Filters, Level, LevelPresentation, LogRules, LogTemplate, Page, Record,
    Source,
};
use tundra_sdk::{App, Close, Instance, Launch, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/logs.ftl"),
    chinese: include_str!("../locales/zh-CN/logs.ftl"),
};

pub const LOG_RULES: LogRules = LogRules {
    link: |draft| {
        query::related_service(draft.row, draft.scope, |key| {
            draft.attributes.get(key).map(String::as_str)
        })
    },
    refresh_interval: live::REFRESH_INTERVAL,
    newest_order: |timestamps| {
        let mut order = (0..timestamps.len()).collect::<Vec<_>>();
        live::newest_first(&mut order, |&index| timestamps[index]);
        order
    },
    merge: live::merge_live_events,
    level: |level| LevelPresentation {
        label: live::level_label(level),
        rank: live::level_order(level),
        severity: live::severity(level),
    },
    phase: live::phase_label,
};

pub fn create() -> Instance<LogTemplate> {
    Instance::new(Logs::default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Logs {
    filters: Filters,
    modules: Vec<String>,
    records: Vec<Record>,
    paused: bool,
    unread: usize,
    last_notice: Option<String>,
}

fn validate(filters: &Filters) -> Result<(), Text> {
    if let Some(path) = &filters.file {
        return if path.is_absolute() {
            Ok(())
        } else {
            Err(msg!("app-logs-file-absolute").into())
        };
    }
    if !matches!(filters.scope.as_deref(), None | Some("system" | "user"))
        || filters.unit.as_ref().is_some_and(|unit| {
            !unit.ends_with(".service")
                || unit.len() <= ".service".len()
                || unit.len() > 255
                || unit.starts_with('-')
                || !unit.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric()
                        || matches!(byte, b':' | b'_' | b'.' | b'@' | b'-' | b'\\')
                })
        })
    {
        return Err(msg!("app-logs-invalid-service").into());
    }
    let valid_id = |id: &str| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    if let Some(boot) = &filters.boot
        && !valid_id(boot)
        && !boot
            .parse::<i32>()
            .is_ok_and(|number| (-10_000..=0).contains(&number) && number.to_string() == *boot)
    {
        return Err(msg!("app-logs-invalid-boot").into());
    }
    if filters.invocation.as_ref().is_some_and(|id| !valid_id(id)) {
        return Err(msg!("app-logs-invalid-invocation").into());
    }
    Ok(())
}

impl Logs {
    fn filter_form(&self) -> Effect {
        let query = &self.filters;
        Effect::EditFilters {
            title: msg!("app-logs-source-filters").into(),
            fields: vec![
                Field {
                    id: "unit",
                    label: msg!("app-logs-unit").into(),
                    value: query.unit.clone().unwrap_or_default(),
                    choices: &[],
                },
                Field {
                    id: "scope",
                    label: msg!("app-logs-scope").into(),
                    value: query.scope.clone().unwrap_or_else(|| "system".into()),
                    choices: &["system", "user"],
                },
                Field {
                    id: "boot",
                    label: msg!("app-logs-boot").into(),
                    value: query.boot.clone().unwrap_or_else(|| "0".into()),
                    choices: &[],
                },
                Field {
                    id: "invocation",
                    label: msg!("app-logs-invocation").into(),
                    value: query.invocation.clone().unwrap_or_default(),
                    choices: &[],
                },
                Field {
                    id: "file",
                    label: msg!("app-logs-file").into(),
                    value: query
                        .file
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_default(),
                    choices: &[],
                },
            ],
        }
    }

    fn level_filter(&self) -> Text {
        match self.filters.minimum {
            None => msg!("app-logs-all").into(),
            Some(Level::Critical) => live::level_label(Level::Critical),
            Some(level) => {
                msg!("app-logs-level-or-higher", level = live::level_label(level)).into()
            }
        }
    }

    fn summary(&self) -> Text {
        let filters = &self.filters;
        let all = || Text::from(msg!("app-logs-all"));
        let module = filters.module.clone().map(Text::from).unwrap_or_else(all);
        let time = match filters.hours {
            Some(1) => msg!("app-logs-1-hour"),
            Some(24) => msg!("app-logs-24-hours"),
            Some(168) => msg!("app-logs-7-days"),
            _ => msg!("app-logs-all"),
        };
        let context: Text = if let Some(file) = &filters.file {
            file.display().to_string().into()
        } else if let Some(unit) = &filters.unit {
            let run = filters
                .invocation
                .as_deref()
                .map(|id| Text::from(msg!("app-logs-run", id = &id[..8])))
                .unwrap_or_else(|| Text::from(""));
            let boot = filters.boot.clone().map(Text::from).unwrap_or_else(all);
            msg!(
                "app-logs-service",
                scope = filters.scope.as_deref().unwrap_or("system"),
                unit = unit,
                boot = boot,
                run = run
            )
            .into()
        } else if let Some(boot) = &filters.boot {
            msg!("app-logs-boot-id", id = boot).into()
        } else if let Some(id) = &filters.incident {
            msg!("app-logs-incident-id", id = id).into()
        } else {
            msg!("app-logs-clear-filters").into()
        };
        msg!(
            "app-logs-filter-summary",
            module = module,
            time = time,
            context = context
        )
        .into()
    }

    fn incident(&self, record: &str) -> Option<String> {
        self.records
            .iter()
            .find(|entry| entry.id == record)?
            .incident
            .clone()
    }

    fn reset(&mut self, filters: Filters) -> Vec<Effect> {
        *self = Self {
            filters,
            ..Default::default()
        };
        vec![Effect::Query { reset: true }]
    }

    fn apply(&mut self, mut filters: Filters) -> Vec<Effect> {
        if let Err(error) = validate(&filters) {
            return vec![Effect::Invalid(error)];
        }
        if let Some(path) = filters.file {
            filters = Filters {
                source: Source::Linux,
                file: Some(path),
                ..Default::default()
            };
        }
        self.reset(filters)
    }
}

impl App<LogTemplate> for Logs {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Query { reset: true }]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::EditFilters => return vec![self.filter_form()],
            Event::Refresh => return vec![Effect::Query { reset: false }],
            Event::Source(source) => {
                return self.reset(Filters {
                    source,
                    ..Default::default()
                });
            }
            Event::Apply(filters) => return self.apply(filters),
            Event::ApplyForm(fields) => {
                return self.apply(query::form(|id| fields.get(id).map(String::as_str)));
            }
            Event::ApplyService(link) => return self.apply(query::service(&link)),
            Event::Incidents(only) => self.filters.minimum = only.then_some(Level::Critical),
            Event::NextLevel => {
                self.filters.minimum = match self.filters.minimum {
                    None => Some(Level::Trace),
                    Some(Level::Trace) => Some(Level::Debug),
                    Some(Level::Debug) => Some(Level::Info),
                    Some(Level::Info) => Some(Level::Warning),
                    Some(Level::Warning) => Some(Level::Error),
                    Some(Level::Error) => Some(Level::Critical),
                    Some(Level::Critical) => None,
                }
            }
            Event::NextTime => {
                self.filters.hours = match self.filters.hours {
                    None => Some(1),
                    Some(1) => Some(24),
                    Some(24) => Some(168),
                    _ => None,
                };
            }
            Event::NextModule => {
                self.filters.module = match &self.filters.module {
                    None => self.modules.first(),
                    Some(current) => self
                        .modules
                        .iter()
                        .position(|item| item == current)
                        .and_then(|index| self.modules.get(index + 1)),
                }
                .cloned();
            }
            Event::Clear => {
                self.filters = Filters {
                    source: self.filters.source,
                    ..Default::default()
                }
            }
            Event::Related(id) => {
                let Some(incident) = self.incident(&id) else {
                    return Vec::new();
                };
                self.filters = Filters {
                    source: self.filters.source,
                    incident: Some(incident),
                    ..Default::default()
                };
            }
            Event::Completed {
                state,
                notices,
                writer,
                background,
            } => {
                return self.feedback(state, &notices, writer, background);
            }
            Event::Records { records, added } => {
                self.records = records;
                for record in &self.records {
                    let module = &record.module;
                    if self.modules.len() == 128 {
                        break;
                    }
                    if let Err(index) = self.modules.binary_search(module) {
                        self.modules.insert(index, module.clone());
                    }
                }
                if self.paused {
                    self.unread = self.unread.saturating_add(added);
                }
                return Vec::new();
            }
            Event::Follow(following) => {
                self.paused = !following;
                if following {
                    self.unread = 0;
                    return vec![Effect::FollowLatest];
                }
                return Vec::new();
            }
            Event::OpenEvents if !self.records.is_empty() => {
                return vec![Effect::OpenDocument { incident: None }];
            }
            Event::OpenEvents => return Vec::new(),
            Event::OpenIncident(id) => {
                let Some(incident) = self.incident(&id) else {
                    return Vec::new();
                };
                return vec![Effect::OpenDocument {
                    incident: Some(incident),
                }];
            }
        }
        vec![Effect::Query { reset: false }]
    }

    fn page(&self) -> Page<'_> {
        Page {
            level_filter: self.level_filter(),
            summary: self.summary(),
            records: &self.records,
            filters: &self.filters,
            modules: &self.modules,
            following: !self.paused,
            unread: self.unread,
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}
