//! Script debug data exchanged between a document application and its host.
use super::text::SourceLineChange;
use crate::{Text as LocalizedText, help::Key, msg};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptSettings {
    pub interpreter: String,
    pub arguments: String,
    pub cwd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLocation {
    pub path: PathBuf,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptBreakpoint {
    pub path: PathBuf,
    pub line: usize,
    pub enabled: bool,
    pub verified: bool,
    pub rejected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptVariable {
    pub name: String,
    pub value: String,
    pub children: Vec<ScriptVariable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptStackFrame {
    pub index: usize,
    pub name: String,
    pub path: PathBuf,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScriptStatus {
    #[default]
    Idle,
    Saving,
    Starting,
    Running,
    Paused,
    Stopping,
    Finished,
    Failed,
}

impl ScriptStatus {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Saving | Self::Starting | Self::Running | Self::Paused | Self::Stopping
        )
    }

    pub fn label(self) -> LocalizedText {
        match self {
            Self::Idle => msg!("script-status-idle"),
            Self::Saving => msg!("script-status-saving"),
            Self::Starting => msg!("script-status-starting"),
            Self::Running => msg!("script-status-running"),
            Self::Paused => msg!("script-status-paused"),
            Self::Stopping => msg!("script-status-stopping"),
            Self::Finished => msg!("script-status-finished"),
            Self::Failed => msg!("script-status-failed"),
        }
        .into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptCommand {
    Run,
    Debug,
    Continue,
    StepOver,
    StepInto,
    StepOut,
    Stop,
    Examine,
    Evaluate,
    Inspect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptEventKind {
    Started,
    Continued,
    Stopped(ScriptLocation),
    Inspected {
        variables: Vec<ScriptVariable>,
        stack: Vec<ScriptStackFrame>,
    },
    Expression(String),
    Finished(u32),
    Failed(LocalizedText),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptEvent {
    pub session_id: u64,
    pub stop_id: u64,
    pub kind: ScriptEventKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptState {
    pub settings: ScriptSettings,
    pub breakpoints: Vec<ScriptBreakpoint>,
    pub location: Option<ScriptLocation>,
    pub variables: Vec<ScriptVariable>,
    pub stack: Vec<ScriptStackFrame>,
    pub expression_log: Vec<String>,
    pub status: ScriptStatus,
    pub session_id: u64,
    pub stop_id: u64,
    pub exit_code: Option<u32>,
    pub error: Option<LocalizedText>,
    pub debugging: bool,
}

impl ScriptState {
    pub fn begin(&mut self, debugging: bool) {
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.stop_id = 0;
        self.debugging = debugging;
        self.status = ScriptStatus::Starting;
        self.location = None;
        self.variables.clear();
        self.stack.clear();
        self.expression_log.clear();
        self.exit_code = None;
        self.error = None;
        for breakpoint in &mut self.breakpoints {
            breakpoint.verified = false;
            breakpoint.rejected = false;
        }
    }

    pub fn toggle_breakpoint(&mut self, path: &Path, line: usize) {
        let line = line.max(1);
        if let Some(index) = self
            .breakpoints
            .iter()
            .position(|bp| bp.path == path && bp.line == line)
        {
            self.breakpoints.remove(index);
        } else {
            self.breakpoints.push(ScriptBreakpoint {
                path: path.to_owned(),
                line: line.max(1),
                enabled: true,
                verified: false,
                rejected: false,
            });
            self.breakpoints
                .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        }
    }

    pub fn apply(&mut self, event: ScriptEvent) -> bool {
        if event.session_id != self.session_id || event.stop_id < self.stop_id {
            return false;
        }
        match event.kind {
            ScriptEventKind::Started | ScriptEventKind::Continued => {
                self.status = ScriptStatus::Running;
                self.location = None;
            }
            ScriptEventKind::Stopped(location) => {
                self.status = ScriptStatus::Paused;
                self.stop_id = event.stop_id;
                self.location = Some(location);
            }
            ScriptEventKind::Inspected { variables, stack }
                if self.status == ScriptStatus::Paused && event.stop_id == self.stop_id =>
            {
                self.variables = variables;
                self.stack = stack;
            }
            ScriptEventKind::Expression(value)
                if self.status == ScriptStatus::Paused && event.stop_id == self.stop_id =>
            {
                self.expression_log.push(value)
            }
            ScriptEventKind::Finished(code) => {
                self.status = ScriptStatus::Finished;
                self.exit_code = Some(code);
                self.location = None;
            }
            ScriptEventKind::Failed(error) => {
                self.status = ScriptStatus::Failed;
                self.error = Some(error);
                self.location = None;
            }
            _ => return false,
        }
        true
    }

    pub fn remap_breakpoints(&mut self, path: &Path, changes: &[SourceLineChange]) {
        for change in changes {
            self.breakpoints.retain_mut(|bp| {
                if bp.path != path {
                    return true;
                }
                let Some(line) = change.remap_line(bp.line) else {
                    return false;
                };
                bp.line = line;
                bp.verified = false;
                bp.rejected = false;
                true
            });
        }
        self.breakpoints
            .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        self.breakpoints.dedup_by(|later, earlier| {
            if later.path != earlier.path || later.line != earlier.line {
                return false;
            }
            earlier.enabled |= later.enabled;
            true
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptAction {
    Run,
    Debug,
    Continue,
    Next,
    Step,
    Finish,
    Stop,
    Settings,
    Examine,
    Evaluate,
    ToggleBreakpoint,
    DeleteBreakpoint,
    LocateBreakpoint,
    InspectVariable,
}

pub const BREAKPOINT_KEY: Key = Key::function(9);

impl ScriptAction {
    pub const fn shortcut(self) -> Option<Key> {
        Some(match self {
            Self::Run => Key::CtrlFunction(5),
            Self::Debug | Self::Continue => Key::function(5),
            Self::Next => Key::function(7),
            Self::Step => Key::function(11),
            Self::Finish => Key::ShiftFunction(11),
            Self::Stop => Key::ShiftFunction(5),
            Self::Examine => Key::Enter,
            Self::Evaluate => Key::CtrlEnter,
            _ => return None,
        })
    }

    pub fn function_key(
        number: u8,
        control: bool,
        shift: bool,
        status: ScriptStatus,
    ) -> Option<Self> {
        let debug = if status == ScriptStatus::Paused {
            Self::Continue
        } else {
            Self::Debug
        };
        let actions = [
            Self::Stop,
            Self::Run,
            debug,
            Self::Next,
            Self::Step,
            Self::Finish,
        ];
        [
            shift.then_some(Key::ShiftFunction(number)),
            control.then_some(Key::CtrlFunction(number)),
            Some(Key::function(number)),
        ]
        .into_iter()
        .flatten()
        .find_map(|key| {
            actions
                .iter()
                .copied()
                .find(|action| action.shortcut() == Some(key))
        })
    }

    pub fn label(self, dirty: bool) -> String {
        let key = match self {
            Self::Run if dirty => "script-save-run",
            Self::Run => "script-run",
            Self::Debug if dirty => "script-save-debug",
            Self::Debug => "script-debug",
            Self::Continue => "script-continue",
            Self::Next => "script-next",
            Self::Step => "script-step",
            Self::Finish => "script-finish",
            Self::Stop => "script-stop",
            Self::Settings => "script-settings",
            Self::Examine => "script-examine",
            Self::Evaluate => "script-evaluate",
            Self::ToggleBreakpoint => "script-toggle-breakpoint",
            Self::DeleteBreakpoint => "script-delete-breakpoint",
            Self::LocateBreakpoint => "script-locate-breakpoint",
            Self::InspectVariable => "script-inspect-variable",
        };
        let label = i18n::tr!(key);
        match self.shortcut() {
            Some(key) => format!("{label} {}", key.label()),
            None => label,
        }
    }
}

impl ScriptState {
    pub fn action_enabled(&self, action: ScriptAction, expression: &str) -> bool {
        let active = self.status.is_active();
        let paused = self.status == ScriptStatus::Paused;
        match action {
            ScriptAction::Run | ScriptAction::Debug | ScriptAction::Settings => !active,
            ScriptAction::Continue
            | ScriptAction::Next
            | ScriptAction::Step
            | ScriptAction::Finish => paused,
            ScriptAction::Examine | ScriptAction::Evaluate => {
                paused && !expression.trim().is_empty()
            }
            ScriptAction::Stop => active && self.status != ScriptStatus::Stopping,
            ScriptAction::InspectVariable => !self.variables.is_empty(),
            ScriptAction::ToggleBreakpoint
            | ScriptAction::DeleteBreakpoint
            | ScriptAction::LocateBreakpoint => !self.breakpoints.is_empty(),
        }
    }
}
impl ScriptStatus {
    pub fn primary_actions(self) -> &'static [ScriptAction] {
        match self {
            ScriptStatus::Idle | ScriptStatus::Finished | ScriptStatus::Failed => &[
                ScriptAction::Run,
                ScriptAction::Debug,
                ScriptAction::Settings,
            ],
            ScriptStatus::Paused => &[
                ScriptAction::Continue,
                ScriptAction::Next,
                ScriptAction::Step,
                ScriptAction::Finish,
                ScriptAction::Stop,
            ],
            _ => &[ScriptAction::Stop],
        }
    }
}
