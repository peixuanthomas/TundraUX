#![doc = include_str!("README.md")]

mod debugger;
mod help;
mod launch;
pub use help::help;

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("locales/en-US/script-editor.ftl"),
    chinese: include_str!("locales/zh-CN/script-editor.ftl"),
};

use tundra_sdk::document::{DocumentTemplate, Effect, Event, Labels, Page, Request, Session};
use tundra_sdk::{App, Close, Instance, Launch};

const EXTENSION: &str = "sh";

const LABELS: Labels = Labels {
    search: tundra_sdk::document::search::Labels {
        match_case: "app-script-editor-search-case_sensitive",
        whole_word: "app-script-editor-search-whole_word",
        regex: "app-script-editor-search-regex",
    },
    unsaved: "app-script-editor-unsaved",
    confirm_close: "app-script-editor-confirm-close",
    close_cancelled: "app-script-editor-close-cancelled",
    open_cancelled: "app-script-editor-open-cancelled",
    read_only: "app-script-editor-read-only",
    newer_edits: "app-script-editor-newer-edits",
    select_text: "app-script-editor-select-text",
    rich_only: "app-script-editor-rich-only",
    link_inserted: "app-script-editor-link-inserted",
    image_inserted: "app-script-editor-image-inserted",
    image_alt: "app-script-editor-image-alt",
    source_only: "app-script-editor-source-only",
    save_first: "app-script-editor-save-first",
    busy: "app-script-editor-busy",
};

pub fn create() -> Instance<DocumentTemplate> {
    Instance::new(ScriptEditor::default())
}

use tundra_sdk::document::{
    Content, Run, ScriptEvent as Input, ScriptTools,
    script::{
        ScriptAction as Action, ScriptEventKind, ScriptLocation, ScriptState,
        ScriptStatus as Status,
    },
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ScriptEditor {
    session: Session,
    state: ScriptState,
    pending: Option<Run>,
}

impl App<DocumentTemplate> for ScriptEditor {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        *self = Self::default();
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "script-editor",
            session: &self.session,
            labels: &LABELS,
            script_sources: tundra_sdk::document::script::ScriptSources::Any,
            script: Some(ScriptTools {
                state: &self.state,
                actions: self.actions(),
                saved_ready: self.session.document.has_path && !self.session.document.dirty,
                initial_text: "#!/usr/bin/env bash\n",
                initial_language: "Shell",
                extension: EXTENSION,
                pending: self.pending,
            }),
        }
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Script(input) => self.debug(input),
            Event::Request(Request::Save {
                path: None,
                display_name,
                ..
            }) if !self.session.document.save_blocked && !self.session.document.saving => {
                let name = std::path::Path::new(&display_name).with_extension(EXTENSION);
                vec![Effect::PickSaveLocation(
                    name.to_string_lossy().into_owned(),
                )]
            }
            Event::Loaded(content @ (Content::Pdf | Content::Video)) => {
                self.session.content = content;
                vec![Effect::UsePreview]
            }
            Event::Replaced(generation) => {
                self.pending = None;
                let session_id = self.state.session_id.wrapping_add(1).max(1);
                self.state = ScriptState {
                    session_id,
                    settings: std::mem::take(&mut self.state.settings),
                    ..Default::default()
                };
                self.session.update(Event::Replaced(generation), &LABELS)
            }
            _ => self.session.update(event, &LABELS),
        }
    }

    fn request_close(&mut self) -> Close {
        self.session.request_close()
    }
}

impl ScriptEditor {
    fn actions(&self) -> tundra_sdk::document::script::ScriptActions {
        use tundra_sdk::document::script::{ScriptActions, ScriptGroup};
        let state = &self.state;
        let primary: &'static [Action] = match state.status {
            Status::Idle | Status::Finished | Status::Failed => {
                &[Action::Run, Action::Debug, Action::Settings]
            }
            Status::Paused => &[
                Action::Continue,
                Action::Next,
                Action::Step,
                Action::Finish,
                Action::Stop,
            ],
            _ => &[Action::Stop],
        };
        ScriptActions {
            primary: ScriptGroup {
                actions: primary,
                enabled: state.status != Status::Stopping,
            },
            variables: ScriptGroup {
                actions: &[Action::InspectVariable],
                enabled: !state.variables.is_empty(),
            },
            breakpoints: ScriptGroup {
                actions: &[
                    Action::LocateBreakpoint,
                    Action::ToggleBreakpoint,
                    Action::DeleteBreakpoint,
                ],
                enabled: !state.breakpoints.is_empty(),
            },
            expression: ScriptGroup {
                actions: &[Action::Examine, Action::Evaluate],
                enabled: state.status == Status::Paused,
            },
        }
    }

    fn debug(&mut self, input: Input) -> Vec<Effect> {
        let actions = self.actions();
        let state = &mut self.state;
        match input {
            Input::Run { debug } if !state.status.is_active() => {
                self.begin(debug);
                self.pending = Some(Run {
                    debug,
                    save_requested: false,
                });
            }
            Input::Unsaved { active } => {
                let Some(run) = self.pending.as_mut() else {
                    return Vec::new();
                };
                if !run.save_requested {
                    run.save_requested = true;
                    state.status = Status::Saving;
                    return vec![Effect::Save];
                }
                if active {
                    self.pending = None;
                    state.status = Status::Idle;
                    return vec![Effect::CancelRun];
                }
            }
            Input::Ready {
                path,
                header,
                interpreter,
                arguments,
                changed,
            } => {
                let Some(run) = self.pending.take() else {
                    return Vec::new();
                };
                let effect =
                    self.prepare_launch(path, header, interpreter, arguments, changed, run.debug);
                if let Effect::Error(error) = &effect {
                    self.state.status = Status::Failed;
                    self.state.error = Some(error.clone());
                } else {
                    self.state.status = Status::Starting;
                }
                return vec![effect];
            }
            Input::Configure(fields) if !state.status.is_active() => self.configure(fields),
            Input::Terminated { session_id }
                if session_id == state.session_id && state.status != Status::Failed =>
            {
                self.pending = None;
                state.status = Status::Finished;
            }
            Input::Failure(error) => {
                self.pending = None;
                state.status = Status::Failed;
                state.error = Some(error);
            }
            Input::SourceError(error) => state.error = Some(error),
            Input::Action {
                action,
                index,
                expression,
            } if actions.allows(action, &expression) => {
                match action {
                    Action::Continue
                    | Action::Next
                    | Action::Step
                    | Action::Finish
                    | Action::Examine
                    | Action::Evaluate => {
                        state.status = Status::Running;
                    }
                    Action::Settings => return vec![self.settings_form()],
                    Action::Stop => {
                        self.pending = None;
                        state.status = Status::Stopping;
                    }
                    Action::ToggleBreakpoint
                    | Action::DeleteBreakpoint
                    | Action::LocateBreakpoint => {
                        let Some(bp) = state.breakpoints.get_mut(index) else {
                            return Vec::new();
                        };
                        match action {
                            Action::ToggleBreakpoint => bp.enabled = !bp.enabled,
                            Action::DeleteBreakpoint => {
                                state.breakpoints.remove(index);
                            }
                            _ => {
                                return vec![Effect::Locate(ScriptLocation {
                                    path: bp.path.clone(),
                                    line: bp.line,
                                })];
                            }
                        }
                        return self.sync_breakpoints();
                    }
                    _ => {}
                }
                return vec![Effect::Execute(action)];
            }
            Input::ToggleLine(location) => {
                self.toggle_breakpoint(&location.path, location.line);
                return self.sync_breakpoints();
            }
            Input::Remap { path, changes } => self.remap_breakpoints(&path, &changes),
            Input::Move { from, to } => {
                for bp in &mut state.breakpoints {
                    if bp.path == from {
                        bp.path = to.clone();
                        bp.verified = false;
                    }
                }
            }
            Input::Breakpoints {
                session_id,
                stop_id,
                values,
            } if session_id == state.session_id
                && stop_id == state.stop_id
                && state.status == Status::Paused =>
            {
                state.breakpoints = values
            }
            Input::Result(event)
                if event.session_id == state.session_id && event.stop_id >= state.stop_id =>
            {
                if matches!(event.kind, ScriptEventKind::Expression(_))
                    && state.stop_id == event.stop_id
                    && state.status == Status::Running
                {
                    state.status = Status::Paused;
                }
                let navigate = match &event.kind {
                    ScriptEventKind::Stopped(location)
                        if state.stop_id != event.stop_id
                            || state.location.as_ref() != Some(location) =>
                    {
                        Some(location.clone())
                    }
                    _ => None,
                };
                let failed = matches!(&event.kind, ScriptEventKind::Failed(_));
                if self.apply(event) {
                    if let Some(location) = navigate {
                        return vec![Effect::Locate(location)];
                    }
                    if failed && let Some(error) = &self.state.error {
                        return vec![Effect::Error(error.clone())];
                    }
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn sync_breakpoints(&self) -> Vec<Effect> {
        if self.state.debugging && self.state.status.is_active() {
            vec![Effect::UpdateBreakpoints]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
