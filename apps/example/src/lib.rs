#![doc = include_str!("../README.md")]

mod samples;

use samples::{DEMOS, Demo};
use std::collections::BTreeMap;
use tundra_sdk::{
    App, Choice, Close, Command, Instance, Launch, ListDetail, Notification, Record, RequestId,
    Role, Selection, Shortcut, Text, list, msg,
};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/example.ftl"),
    chinese: include_str!("../locales/zh-CN/example.ftl"),
};

type Template = list::Template<Run, Report>;
type Event = list::Event<Report>;
type Effect = list::Effect<Run>;
type Outcome = Result<Text, Text>;
type Results = BTreeMap<&'static str, (bool, Outcome)>;

pub fn create() -> Instance<Template> {
    Instance::new(Example::default())
}

pub struct Run {
    samples: Vec<&'static Demo>,
    alternate: bool,
}

pub struct Report(Results);

impl Run {
    pub fn delay(&self) -> std::time::Duration {
        // Leave time to exercise cancellation on the simulated installation.
        if self.samples.iter().any(|demo| demo.id == "system") {
            std::time::Duration::from_secs(3)
        } else {
            std::time::Duration::ZERO
        }
    }

    pub fn finish(self) -> Report {
        Report(
            self.samples
                .into_iter()
                .map(|demo| (demo.id, (self.alternate, (demo.run)(self.alternate))))
                .collect(),
        )
    }
}

const GROUPS: &[&str] = &["all", "interface", "documents", "services", "playback"];

#[derive(Clone, Default, PartialEq, Eq)]
struct Example {
    group: usize,
    filter: String,
    revision: u64,
    columns: Vec<String>,
    rows: Vec<Record>,
    selection: Selection,
    choice: Option<Choice>,
    next: RequestId,
    pending: Option<RequestId>,
    results: Results,
}

impl Example {
    fn rebuild(&mut self) {
        self.revision += 1;
        self.columns = vec![
            msg!("app-example-demo").render_current(),
            msg!("app-example-result").render_current(),
            msg!("app-example-input").render_current(),
        ];
        let search = self.filter.trim().to_lowercase();
        self.rows = DEMOS
            .iter()
            .filter(|demo| self.group == 0 || demo.group == GROUPS[self.group])
            .filter_map(|demo| {
                let name = demo.name();
                let description = demo.description();
                if ![&name, &description, demo.api, demo.id]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&search))
                {
                    return None;
                }
                let mut details = vec![(
                    msg!("app-example-api").render_current(),
                    demo.api.to_owned(),
                )];
                let result = self.results.get(demo.id);
                let input = demo.input(result.is_some_and(|(alternate, _)| *alternate));
                let (cell, summary) = match result {
                    Some((_, result)) => {
                        details.push((msg!("app-example-demo").render_current(), description));
                        let (label, value) = match result {
                            Ok(value) => ("app-example-done", value),
                            Err(reason) => ("app-example-blocked", reason),
                        };
                        (msg!(label).render_current(), value.render_current())
                    }
                    None => (msg!("app-example-ready").render_current(), description),
                };
                details.push((msg!("app-example-input").render_current(), input.clone()));
                Some(Record {
                    id: demo.id.into(),
                    cells: vec![name, cell, input],
                    summary,
                    details,
                })
            })
            .collect();
        let visible = |id: &String| self.rows.iter().any(|r| r.id == *id);
        if !self.selection.current.as_ref().is_some_and(visible) {
            self.selection.current = self.rows.first().map(|r| r.id.clone());
        }
        if let Some(batch) = &mut self.selection.batch {
            batch.retain(visible);
        }
    }

    fn targets(&self) -> Vec<&'static Demo> {
        DEMOS
            .iter()
            .filter(|demo| {
                self.selection.contains(demo.id) && self.rows.iter().any(|row| row.id == demo.id)
            })
            .collect()
    }

    fn run(&mut self, samples: Vec<&'static Demo>, alternate: bool) -> Vec<Effect> {
        if samples.is_empty() || self.pending.is_some() {
            return vec![];
        }
        self.next += 1;
        self.pending = Some(self.next);
        vec![Effect::Request(self.next, Run { samples, alternate })]
    }

    fn command(&mut self, id: &str) -> Vec<Effect> {
        if let Some(group) = GROUPS.iter().position(|&key| key == id) {
            self.group = group;
            self.filter.clear();
            self.selection = Selection::default();
            self.rebuild();
        } else if id == "cancel" {
            if let Some(request) = self.pending.take() {
                return vec![
                    Effect::Cancel(request),
                    Effect::Notify(Notification::Status(
                        msg!("app-example-cancelled", id = request).into(),
                    )),
                ];
            }
        } else if self.pending.is_none() {
            let targets = self.targets();
            match id {
                "run" => return self.run(targets, false),
                "try" if targets.len() == 1 => self.choice = Some(targets[0].choice()),
                "clear" => {
                    for demo in targets {
                        self.results.remove(demo.id);
                    }
                    self.rebuild();
                }
                _ => {}
            }
        }
        vec![]
    }
}

impl App<Template> for Example {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        self.rebuild();
        vec![Effect::Notify(Notification::Status(
            msg!("app-example-welcome").into(),
        ))]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::LanguageChanged => {
                let choosing = self
                    .choice
                    .take()
                    .and_then(|_| self.targets().first().copied());
                self.rebuild();
                if let Some(demo) = choosing
                    && self.selection.contains(demo.id)
                {
                    self.choice = Some(demo.choice());
                }
            }
            Event::Result(id, Report(results)) if self.pending == Some(id) => {
                self.pending = None;
                let count = results.len();
                let rejected = results
                    .values()
                    .filter(|(_, result)| result.is_err())
                    .count();
                self.results.extend(results);
                self.rebuild();
                let message = if rejected == 0 {
                    Notification::Success(msg!("app-example-finished", count = count).into())
                } else {
                    Notification::Error(msg!("app-example-rejected", count = rejected).into())
                };
                return vec![Effect::Notify(message)];
            }
            Event::Result(..) => {}
            Event::Choice(value) => {
                if let Some(choice) = self.choice.take()
                    && let Some(value) = value
                    && choice.items.iter().any(|(id, _)| id == &value)
                {
                    return self.run(self.targets(), value == "alternate");
                }
            }
            _ if self.choice.is_some() => {}
            Event::Command(id) => return self.command(&id),
            Event::Filter(query) => {
                self.filter = query;
                self.selection = Selection::default();
                self.rebuild();
            }
            Event::Selection(selection) => self.selection = selection,
            Event::Details(_) => {}
        }
        vec![]
    }

    fn page(&self) -> ListDetail<'_> {
        let targets = self.targets();
        let mut run = Command::new("run", msg!("app-example-run"));
        run.shortcut = Some(Shortcut::Function(5));
        let mut choose = Command::new("try", msg!("app-example-try"));
        choose.shortcut = Some(Shortcut::Function(2));
        choose.role = Role::Primary;
        let mut clear = Command::new("clear", msg!("app-example-clear"));
        clear.role = Role::Danger;
        if targets.is_empty() {
            run.disabled = Some(msg!("app-example-select").into());
        }
        if targets.len() != 1 {
            choose.disabled = Some(msg!("app-example-single").into());
        }
        if !targets
            .iter()
            .any(|demo| self.results.contains_key(demo.id))
        {
            clear.disabled = Some(msg!("app-example-no-result").into());
        }
        let (actions, status) = if let Some(id) = self.pending {
            let mut cancel = Command::new("cancel", msg!("app-example-cancel"));
            cancel.shortcut = Some(Shortcut::Function(10));
            cancel.role = Role::Primary;
            run.disabled = Some(msg!("app-example-busy", id = id).into());
            (vec![cancel], msg!("app-example-busy", id = id))
        } else {
            (vec![clear, choose], msg!("app-example-sandbox"))
        };
        ListDetail {
            id: "example",
            revision: self.revision,
            categories: GROUPS
                .iter()
                .map(|&id| Command::new(id, msg!(format!("app-example-group-{id}"))))
                .collect(),
            active: GROUPS[self.group],
            columns: &self.columns,
            rows: &self.rows,
            selection: self.selection.clone(),
            multi: true,
            filter: &self.filter,
            refresh: Some(run),
            actions,
            choice: self.choice.as_ref(),
            loading: self.pending.is_some(),
            status: Some(status.into()),
            empty: Some(msg!("app-example-empty").into()),
            ..Default::default()
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}
