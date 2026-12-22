use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tundra_sdk::management::{Control, Values, Wizard};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub page: Wizard,
    values: Option<Values>,
    preview: Preview,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum Preview {
    #[default]
    Idle,
    Waiting(Instant),
    Running(u64),
    Ready(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tick {
    Unchanged,
    Changed,
    Start,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Submit {
    Wait,
    Apply,
    Redisplay(Option<&'static str>),
    Next,
}

impl Draft {
    pub fn new(page: Wizard) -> Self {
        Self {
            page,
            ..Default::default()
        }
    }

    pub fn set(&mut self, id: String, value: String, choices: &[String]) {
        if choices.is_empty() || choices.contains(&value) {
            self.page.values.insert(id, value);
        }
    }

    pub fn reviewed(&self) -> Option<&str> {
        if let Preview::Ready(message) = &self.preview
            && self.values.as_ref() == Some(&self.page.values)
        {
            return Some(message);
        }
        None
    }

    pub fn submit_disabled(&self) -> bool {
        self.page.review && self.reviewed().is_none()
    }

    pub fn submit(
        &mut self,
        directory_exists: impl Fn(&Path) -> bool,
        file_exists: impl Fn(&Path) -> bool,
    ) -> Submit {
        if self.page.review {
            return if self.submit_disabled() {
                Submit::Wait
            } else {
                Submit::Apply
            };
        }
        for field in &self.page.fields {
            let Control::File {
                directory, invalid, ..
            } = field.control
            else {
                continue;
            };
            let path = PathBuf::from(self.page.get(&field.id));
            if directory_exists(&path) {
                return Submit::Redisplay(None);
            }
            if !file_exists(&path) {
                return Submit::Redisplay(Some(invalid));
            }
            self.page.values.insert(
                directory.into(),
                path.parent()
                    .unwrap_or(Path::new("/"))
                    .display()
                    .to_string(),
            );
        }
        Submit::Next
    }

    pub fn deadline(&self) -> Option<Instant> {
        if self.page.preview
            && let Preview::Waiting(at) = self.preview
        {
            Some(at)
        } else {
            None
        }
    }

    pub fn tick(&mut self, now: Instant) -> Tick {
        if !self.page.preview {
            return Tick::Unchanged;
        }
        if self.values.as_ref() != Some(&self.page.values) {
            self.values = Some(self.page.values.clone());
            self.preview = Preview::Waiting(now + Duration::from_millis(250));
            Tick::Changed
        } else if self.deadline().is_some_and(|at| now >= at) {
            Tick::Start
        } else {
            Tick::Unchanged
        }
    }

    pub fn started(&mut self, id: u64) {
        self.values = Some(self.page.values.clone());
        self.preview = Preview::Running(id);
    }

    pub fn interrupted(&mut self) {
        if matches!(self.preview, Preview::Running(_) | Preview::Waiting(_)) {
            self.preview = Preview::Idle;
            self.values = None;
        }
    }

    pub fn unavailable(&mut self) {
        self.preview = Preview::Idle;
    }

    pub fn finish(&mut self, id: u64, result: Result<String, String>) -> Option<String> {
        if self.preview != Preview::Running(id) || self.values.as_ref() != Some(&self.page.values) {
            return None;
        }
        match result {
            Ok(message) => {
                self.preview = Preview::Ready(message.clone());
                Some(message)
            }
            Err(error) => {
                self.preview = Preview::Idle;
                Some(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tundra_sdk::management::Field;

    #[test]
    fn a_changed_schedule_invalidates_late_previews_and_restarts_the_delay() {
        let now = Instant::now();
        let mut draft = Draft::new(Wizard {
            preview: true,
            ..Default::default()
        });
        assert_eq!(draft.tick(now), Tick::Changed);
        let first = draft.deadline().unwrap();
        assert_eq!(first, now + Duration::from_millis(250));
        assert_eq!(
            draft.tick(first - Duration::from_millis(1)),
            Tick::Unchanged
        );
        assert_eq!(draft.tick(first), Tick::Start);
        draft.started(1);
        assert_eq!(draft.deadline(), None);
        draft.set("hour".into(), "10".into(), &[]);
        assert_eq!(draft.tick(first), Tick::Changed);
        assert!(draft.finish(1, Ok("obsolete".into())).is_none());
        let next = draft.deadline().unwrap();
        assert!(next > first);
        draft.page.preview = false;
        assert_eq!(draft.deadline(), None);
        draft.page.preview = true;
        draft.started(2);
        assert_eq!(
            draft.finish(2, Ok("valid".into())).as_deref(),
            Some("valid")
        );
        draft.page.preview = false;
        draft.page.review = true;
        assert_eq!(draft.reviewed(), Some("valid"));
        assert_eq!(draft.submit(|_| false, |_| false), Submit::Apply);
        draft.set("hour".into(), "11".into(), &[]);
        assert!(draft.submit_disabled());
        assert_eq!(draft.submit(|_| false, |_| false), Submit::Wait);
    }

    #[test]
    fn cancelled_or_failed_checks_cannot_approve_a_draft() {
        let mut draft = Draft::new(Wizard {
            preview: true,
            ..Default::default()
        });
        draft.started(7);
        draft.interrupted();
        assert!(draft.finish(7, Ok("late".into())).is_none());
        assert_eq!(draft.tick(Instant::now()), Tick::Changed);
        draft.started(8);
        assert_eq!(
            draft.finish(8, Err("invalid".into())).as_deref(),
            Some("invalid")
        );
        assert_eq!(draft.reviewed(), None);
        assert_eq!(draft.tick(Instant::now()), Tick::Unchanged);
    }

    #[test]
    fn file_steps_accept_only_listed_paths_and_remember_the_script_directory() {
        let mut draft = Draft::default();
        draft.page.fields.push(Field {
            id: "script_path".into(),
            control: Control::File {
                directory: "working_directory",
                invalid: "invalid",
                unrepresentable: "unknown",
            },
            ..Default::default()
        });
        let choices = ["scripts/run.sh".to_owned()];
        draft.set("script_path".into(), "unknown".into(), &choices);
        assert!(!draft.page.values.contains_key("script_path"));
        draft.set("script_path".into(), choices[0].clone(), &choices);
        assert_eq!(
            draft.submit(|_| true, |_| panic!()),
            Submit::Redisplay(None)
        );
        assert_eq!(
            draft.submit(|_| false, |_| false),
            Submit::Redisplay(Some("invalid"))
        );
        assert_eq!(draft.submit(|_| false, |_| true), Submit::Next);
        assert_eq!(draft.page.get("working_directory"), "scripts");
    }
}
