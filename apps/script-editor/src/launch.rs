//! Interpret the saved document and run settings before asking for a process.
use super::ScriptEditor;
use std::path::{Path, PathBuf};
use tundra_sdk::{
    document::{
        Effect,
        script::{ScriptField, ScriptHeader, ScriptLaunchSpec},
    },
    msg,
};

pub fn runnable_path(path: Option<&Path>, dirty: bool) -> Option<&Path> {
    path.filter(|_| !dirty)
}

impl ScriptEditor {
    pub(super) fn settings_form(&self) -> Effect {
        let settings = &self.state.settings;
        Effect::ScriptSettings(vec![
            ScriptField {
                id: "interpreter",
                label: msg!("app-script-editor-interpreter").into(),
                value: settings.interpreter.clone(),
            },
            ScriptField {
                id: "arguments",
                label: msg!("app-script-editor-arguments").into(),
                value: settings.arguments.clone(),
            },
            ScriptField {
                id: "cwd",
                label: msg!("app-script-editor-working-directory").into(),
                value: settings.cwd.clone(),
            },
        ])
    }

    pub(super) fn configure(&mut self, fields: Vec<(String, String)>) {
        for (id, value) in fields {
            let settings = &mut self.state.settings;
            match id.as_str() {
                "interpreter" => settings.interpreter = value,
                "arguments" => settings.arguments = value,
                "cwd" => settings.cwd = value,
                _ => {}
            }
        }
    }

    pub(super) fn prepare_launch(
        &self,
        path: PathBuf,
        header: ScriptHeader,
        interpreter: Option<Vec<String>>,
        arguments: Option<Vec<String>>,
        changed: bool,
        debug: bool,
    ) -> Effect {
        let settings = &self.state.settings;
        let program = if settings.interpreter.trim().is_empty() {
            match header {
                ScriptHeader::Missing => {
                    Some(vec![if path.extension().is_some_and(|ext| ext == "bash") {
                        "bash".into()
                    } else {
                        "/bin/sh".into()
                    }])
                }
                ScriptHeader::Program(words) => Some(words),
                ScriptHeader::Invalid => None,
            }
        } else {
            interpreter
        };
        let mut program = program.unwrap_or_default().into_iter();
        let Some(interpreter) = program.next().filter(|word| !word.is_empty()) else {
            return Effect::Error(msg!("app-script-editor-invalid-interpreter").into());
        };
        let Some(args) = arguments else {
            return Effect::Error(msg!("app-script-editor-invalid-arguments").into());
        };
        let cwd = if settings.cwd.trim().is_empty() {
            path.parent().unwrap_or(Path::new("/")).to_owned()
        } else {
            PathBuf::from(&settings.cwd)
        };
        if !cwd.is_absolute() {
            return Effect::Error(msg!("app-script-editor-cwd-not-absolute").into());
        }
        let spec = ScriptLaunchSpec {
            path,
            interpreter: interpreter.into(),
            interpreter_args: program.map(Into::into).collect(),
            args: args.into_iter().map(Into::into).collect(),
            cwd,
        };
        if debug && !spec.is_bash() {
            Effect::Error(msg!("app-script-editor-bash-required").into())
        } else if changed {
            Effect::Error(msg!("app-script-editor-external-change").into())
        } else {
            Effect::Launch {
                spec,
                debug,
                session_id: self.state.session_id,
            }
        }
    }
}
