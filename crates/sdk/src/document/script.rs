//! Script debug data exchanged between a document application and its host.
use crate::{Text as LocalizedText, help::Key, msg};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLaunchSpec {
    pub path: PathBuf,
    pub interpreter: PathBuf,
    pub interpreter_args: Vec<OsString>,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
}

impl ScriptLaunchSpec {
    pub fn is_bash(&self) -> bool {
        self.interpreter
            .file_name()
            .is_some_and(|name| name == "bash")
    }
}

/// A document's interpreter directive. The host splits quoted words, without
/// expanding variables or executing the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptHeader {
    Missing,
    Invalid,
    Program(Vec<String>),
}

impl ScriptHeader {
    pub fn parse(line: &str, split: impl FnOnce(&str) -> Option<Vec<String>>) -> Self {
        let Some(body) = line.strip_prefix("#!") else {
            return Self::Missing;
        };
        let Some(mut words) = split(body.trim()) else {
            return Self::Invalid;
        };
        if words.first().is_some_and(|word| {
            Path::new(word)
                .file_name()
                .is_some_and(|name| name == "env")
        }) {
            words.remove(0);
            if words.first().is_some_and(|word| word == "-S") {
                words.remove(0);
            }
            if words
                .first()
                .is_some_and(|word| word.starts_with('-') || word.contains('='))
            {
                return Self::Invalid;
            }
        }
        if words
            .first()
            .and_then(|word| Path::new(word).file_name())
            .is_some()
        {
            Self::Program(words)
        } else {
            Self::Invalid
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ScriptSources {
    Any,
    Matching {
        extensions: &'static [&'static str],
        interpreters: &'static [&'static str],
    },
}

impl ScriptSources {
    pub fn accepts(self, path: Option<&Path>, header: &ScriptHeader) -> bool {
        let Self::Matching {
            extensions,
            interpreters,
        } = self
        else {
            return true;
        };
        let extension = path.and_then(Path::extension).and_then(|ext| ext.to_str());
        if extension.is_some_and(|ext| extensions.contains(&ext)) {
            return true;
        }
        let ScriptHeader::Program(words) = header else {
            return false;
        };
        words
            .first()
            .and_then(|word| Path::new(word).file_name())
            .is_some_and(|name| interpreters.iter().any(|shell| name == *shell))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptField {
    pub id: &'static str,
    pub label: LocalizedText,
    pub value: String,
}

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
        primary: &[ScriptAction],
    ) -> Option<Self> {
        let debug = if primary.contains(&Self::Continue) {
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScriptGroup {
    pub actions: &'static [ScriptAction],
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScriptActions {
    pub primary: ScriptGroup,
    pub variables: ScriptGroup,
    pub breakpoints: ScriptGroup,
    pub expression: ScriptGroup,
}

impl ScriptActions {
    pub fn allows(self, action: ScriptAction, expression: &str) -> bool {
        [self.primary, self.variables, self.breakpoints]
            .iter()
            .any(|group| group.enabled && group.actions.contains(&action))
            || (self.expression.enabled
                && self.expression.actions.contains(&action)
                && !expression.trim().is_empty())
    }
}
