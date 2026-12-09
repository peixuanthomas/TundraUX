use std::io::Write;
use std::process::{Command, ExitStatus, Stdio};

use crate::cli::CliError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiScript {
    pub path: String,
    pub session: Option<String>,
    pub args: Vec<String>,
}

pub(super) fn parse(args: &[String]) -> Result<UiScript, CliError> {
    let mut args = args.iter();
    let mut path = None;
    let mut session = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => break,
            "--session" if session.is_none() => {
                session = Some(
                    args.next()
                        .filter(|value| !value.is_empty() && !value.starts_with("--"))
                        .ok_or(CliError::InvalidUiArgument)?
                        .clone(),
                );
            }
            _ if path.is_none() && !arg.is_empty() && !arg.starts_with('-') => {
                path = Some(arg.clone());
            }
            _ => return Err(CliError::InvalidUiArgument),
        }
    }
    Ok(UiScript {
        path: path.ok_or(CliError::InvalidUiArgument)?,
        session,
        args: args.cloned().collect(),
    })
}

pub(super) fn run(script: UiScript, stderr: &mut impl Write) -> i32 {
    let result = run_python(script);
    match result {
        Ok(Some(status)) => exit_code(status),
        Ok(None) => {
            let _ = writeln!(stderr, "{}", i18n::tr!("ui-control-python-missing"));
            1
        }
        Err(error) => {
            let _ = writeln!(
                stderr,
                "{}",
                i18n::tr!("ui-control-python-start-failed", reason = error.to_string())
            );
            1
        }
    }
}

fn run_python(script: UiScript) -> std::io::Result<Option<ExitStatus>> {
    #[cfg(windows)]
    let interpreters: &[(&str, &[&str])] = &[("py", &["-3"]), ("python3", &[]), ("python", &[])];
    #[cfg(not(windows))]
    let interpreters: &[(&str, &[&str])] = &[("python3", &[]), ("python", &[])];

    let executable = std::env::current_exe()?;
    for (program, options) in interpreters {
        let available = Command::new(program)
            .args(*options)
            .args(["-c", "import sys; sys.exit(sys.version_info < (3, 7))"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !available {
            continue;
        }

        return Command::new(program)
            .args(*options)
            .args(["-c", include_str!("script.py")])
            .arg(&executable)
            .arg(serde_json::to_string(
                &platform::LaunchOptions::current().arguments(),
            )?)
            .arg(script.session.as_deref().unwrap_or_default())
            .arg(
                serde_json::json!({
                    "protocol_error": i18n::tr!("ui-control-protocol"),
                    "unavailable": i18n::tr!("ui-control-script-unavailable"),
                    "invalid_arguments": i18n::tr!("ui-control-invalid-arguments"),
                    "no_session": i18n::tr!("ui-control-no-session"),
                })
                .to_string(),
            )
            .arg(&script.path)
            .args(&script.args)
            .status()
            .map(Some);
    }
    Ok(None)
}

fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(1)
}
