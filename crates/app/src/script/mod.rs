//! Build a launch request for the host from a script and its settings.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use i18n::{LocalizedText, msg};

pub use tundra_sdk::document::script::*;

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

pub fn is_shell_script(path: Option<&Path>, source: &str) -> bool {
    path.and_then(Path::extension)
        .is_some_and(|suffix| matches!(suffix.to_str(), Some("sh" | "bash" | "zsh" | "ksh")))
        || source.lines().next().is_some_and(|line| {
            interpreter_words(line).is_some_and(|words| {
                words.first().is_some_and(|word| {
                    Path::new(word).file_name().is_some_and(|name| {
                        ["sh", "bash", "dash", "ash", "zsh", "ksh", "fish"]
                            .iter()
                            .any(|shell| name == *shell)
                    })
                })
            })
        })
}

fn interpreter_words(line: &str) -> Option<Vec<String>> {
    let body = line.strip_prefix("#!")?.trim();
    let mut words = shell_words::split(body).ok()?;
    if Path::new(words.first()?).file_name()? == "env" {
        words.remove(0);
        if words.first().is_some_and(|word| word == "-S") {
            words.remove(0);
        }
        if words.first()?.starts_with('-') || words.first()?.contains('=') {
            return None;
        }
    }
    (!words.is_empty()).then_some(words)
}

pub fn build_launch_spec(
    path: &Path,
    source: &str,
    settings: &ScriptSettings,
) -> Result<ScriptLaunchSpec, LocalizedText> {
    let mut interpreter = if settings.interpreter.trim().is_empty() {
        if source.starts_with("#!") {
            interpreter_words(source.lines().next().unwrap_or_default())
                .ok_or_else(|| LocalizedText::from(msg!("script-invalid-interpreter")))?
        } else {
            vec![if path.extension().is_some_and(|suffix| suffix == "bash") {
                "bash".to_owned()
            } else {
                "/bin/sh".to_owned()
            }]
        }
    } else {
        shell_words::split(&settings.interpreter)
            .ok()
            .filter(|words| !words.is_empty())
            .ok_or_else(|| LocalizedText::from(msg!("script-invalid-interpreter")))?
    };
    let program = PathBuf::from(interpreter.remove(0));
    let args = shell_words::split(&settings.arguments)
        .map_err(|_| LocalizedText::from(msg!("script-invalid-arguments")))?;
    let cwd = if settings.cwd.trim().is_empty() {
        path.parent().unwrap_or(Path::new("/")).to_owned()
    } else {
        PathBuf::from(&settings.cwd)
    };
    if !cwd.is_absolute() {
        return Err(msg!("script-cwd-not-absolute").into());
    }
    Ok(ScriptLaunchSpec {
        path: path.to_owned(),
        interpreter: program,
        interpreter_args: interpreter.into_iter().map(OsString::from).collect(),
        args: args.into_iter().map(OsString::from).collect(),
        cwd,
    })
}
