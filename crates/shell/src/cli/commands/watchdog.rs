use std::io::Write;
use std::time::Duration;

use i18n::LocalizedMessage;
use platform::shell_control::{watchdog_directory, watchdog_exchange, watchdog_sessions};
use serde_json::{Value, json};
use shell_control::SessionInfo as Guardian;
use workspace_protocol::{
    ProcessState, RunId, SessionId, SessionInfo, WATCHDOG_PROTOCOL_VERSION as PROTOCOL_VERSION,
    WatchdogAction, WatchdogError, WatchdogReply, WatchdogRequest, WatchdogResponse, WorkerRole,
};

use crate::cli::CliError;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogCommand {
    Help,
    List,
    Kill {
        run: RunId,
        session: Option<SessionId>,
    },
}

pub(crate) fn parse_watchdog(args: &[String]) -> Result<WatchdogCommand, CliError> {
    let mut options = match args {
        [] => return Ok(WatchdogCommand::Help),
        [verb] if verb == "list" => return Ok(WatchdogCommand::List),
        [verb, _, ..] if verb == "list" => return Err(CliError::UnexpectedArgument(2)),
        [verb, options @ ..] if verb == "kill" => options.iter().enumerate(),
        _ => return Err(CliError::UnknownSubcommand(args[0].clone())),
    };
    let mut run = None;
    let mut target = None;
    while let Some((offset, option)) = options.next() {
        let index = offset + 2;
        let mut value = || {
            options
                .next()
                .map(|(_, value)| value)
                .filter(|value| !value.starts_with("--") && !value.is_empty())
                .ok_or(CliError::MissingValue(index))
        };
        match option.as_str() {
            "--run" if run.is_none() => {
                let value = value()?;
                run = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|_| value.len() == 32)
                        .ok_or(CliError::InvalidValue(index + 1))?,
                );
            }
            "--session" if target.is_none() => {
                let value = value()?;
                target = Some(Some(
                    value
                        .parse()
                        .ok()
                        .filter(|_| value.bytes().all(|b| b.is_ascii_digit()))
                        .ok_or(CliError::InvalidValue(index + 1))?,
                ));
            }
            "--shell" if target.is_none() => target = Some(None),
            "--session" if target == Some(None) => {
                return Err(CliError::Conflict(index, "cli-watchdog-target"));
            }
            "--shell" if target != Some(None) => {
                return Err(CliError::Conflict(index, "cli-watchdog-target"));
            }
            "--run" | "--session" | "--shell" => return Err(CliError::DuplicateOption(index)),
            _ => return Err(CliError::UnknownOption(index)),
        }
    }
    Ok(WatchdogCommand::Kill {
        run: run.ok_or(CliError::MissingArgument("--run RUN_ID"))?,
        session: target.ok_or(CliError::MissingArgument("--session NUMBER | --shell"))?,
    })
}

pub(crate) fn run_watchdog(
    platform: &dyn platform::Platform,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
    command: WatchdogCommand,
) -> i32 {
    if command == WatchdogCommand::Help {
        return i32::from(crate::cli::help_text::write_topic_help(stdout, "watchdog").is_err());
    }
    let result = platform
        .app_paths()
        .map_err(|error| unavailable(error.to_string()))
        .and_then(|paths| {
            watchdog_sessions(&watchdog_directory(&paths))
                .map_err(|error| unavailable(error.to_string()))
        })
        .and_then(|guardians| match command {
            WatchdogCommand::List => list(&guardians),
            WatchdogCommand::Kill { run, session } => kill(&guardians, run, session),
            WatchdogCommand::Help => unreachable!(),
        });
    let result = match result {
        Ok(value) => serde_json::to_writer(&mut *stdout, &value)
            .and_then(|_| writeln!(stdout).map_err(serde_json::Error::io))
            .map_err(|error| i18n::msg!("watchdog-cli-output-error", reason = error.to_string())),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(stderr, "{}", i18n::render_current(&error));
            1
        }
    }
}

fn list(guardians: &[Guardian]) -> Result<Value, LocalizedMessage> {
    let mut runs = Vec::new();
    for guardian in guardians {
        let run = guardian
            .session
            .parse()
            .map_err(|_| i18n::msg!("watchdog-cli-protocol"))?;
        let workers = list_workers(guardian, run)?;
        runs.push(json!({ "run": run, "workers": workers }));
    }
    Ok(json!({ "protocol": PROTOCOL_VERSION, "runs": runs }))
}

fn kill(
    guardians: &[Guardian],
    run: RunId,
    session: Option<SessionId>,
) -> Result<Value, LocalizedMessage> {
    let run_key = run.to_string();
    let guardian = guardians
        .iter()
        .find(|guardian| guardian.session == run_key)
        .ok_or_else(|| i18n::msg!("watchdog-cli-run-missing", run = run_key))?;
    let role = session.map_or(WorkerRole::Shell, WorkerRole::App);
    let worker = list_workers(guardian, run)?
        .into_iter()
        .find(|entry| {
            entry.worker.role == role && !matches!(entry.state, ProcessState::Exited { .. })
        })
        .map(|entry| entry.worker)
        .ok_or_else(|| i18n::msg!("watchdog-cli-target-missing"))?;
    match request(guardian, run, WatchdogAction::Kill { worker })? {
        WatchdogReply::Killed {
            worker: reply,
            code,
        } if reply == worker => Ok(
            json!({ "protocol": PROTOCOL_VERSION, "status": "killed", "worker": worker, "code": code }),
        ),
        WatchdogReply::KillRequested { worker: reply } if reply == worker => Ok(
            json!({ "protocol": PROTOCOL_VERSION, "status": "kill_requested", "worker": worker }),
        ),
        _ => Err(i18n::msg!("watchdog-cli-protocol")),
    }
}

fn list_workers(guardian: &Guardian, run: RunId) -> Result<Vec<SessionInfo>, LocalizedMessage> {
    match request(guardian, run, WatchdogAction::List)? {
        WatchdogReply::List(workers) if workers.iter().all(|entry| entry.worker.run == run) => {
            Ok(workers)
        }
        _ => Err(i18n::msg!("watchdog-cli-protocol")),
    }
}

fn request(
    guardian: &Guardian,
    run: RunId,
    action: WatchdogAction,
) -> Result<WatchdogReply, LocalizedMessage> {
    let request = WatchdogRequest {
        run,
        pid: guardian.pid,
        protocol: PROTOCOL_VERSION,
        action,
    };
    let response: WatchdogResponse = watchdog_exchange(guardian, &request, REQUEST_TIMEOUT)
        .map_err(|error| match action {
            WatchdogAction::List => unavailable(error.to_string()),
            WatchdogAction::Kill { .. } => {
                i18n::msg!("watchdog-cli-kill-unconfirmed", reason = error.to_string())
            }
        })?;
    response.map_err(|error| match error {
        WatchdogError::WrongRun => i18n::msg!("watchdog-cli-run-missing", run = run.to_string()),
        WatchdogError::Version => i18n::msg!("watchdog-cli-protocol"),
        WatchdogError::NotFound => i18n::msg!("watchdog-cli-target-missing"),
        WatchdogError::Unavailable => i18n::msg!("watchdog-cli-request-refused"),
    })
}

fn unavailable(reason: String) -> LocalizedMessage {
    i18n::msg!("watchdog-cli-unavailable", reason = reason)
}
