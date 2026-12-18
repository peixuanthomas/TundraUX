use crate::cli::CliError;
use diagnostic_service::runtime_logs::{LogAccess, export_diagnostics, query_snapshot};
use runtime_log::{LogLevel, LogQuery, LogSource, LogSourceState};
use std::{io::Write, path::PathBuf, sync::atomic::AtomicBool};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogsVerb {
    Query,
    Follow,
    Incidents,
    Export,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogsFormat {
    Text,
    Jsonl,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogsAction {
    Help,
    Run {
        verb: LogsVerb,
        query: LogQuery,
        format: LogsFormat,
        output: Option<PathBuf>,
    },
}

pub(crate) const FILTERS: &[&str] = &[
    "--source",
    "--since",
    "--until",
    "--level",
    "--module",
    "--unit",
    "--scope",
    "--boot",
    "--invocation",
    "--file",
    "--run-id",
    "--operation-id",
    "--task-id",
    "--incident-id",
    "--limit",
    "--format",
];

pub(crate) fn parse_logs(args: &[String]) -> Result<LogsAction, CliError> {
    let Some((verb, args)) = args.split_first() else {
        return Ok(LogsAction::Help);
    };
    if matches!(verb.as_str(), "help" | "-h" | "--help") && args.is_empty() {
        return Ok(LogsAction::Help);
    }
    let verb = match verb.as_str() {
        "query" => LogsVerb::Query,
        "follow" => LogsVerb::Follow,
        "incidents" => LogsVerb::Incidents,
        "export" => LogsVerb::Export,
        _ => return Err(CliError::UnknownSubcommand(verb.clone())),
    };
    let mut query = LogQuery::default();
    let mut format = LogsFormat::Text;
    let mut output = None;
    let mut seen = std::collections::HashSet::new();
    let mut explicit_source = None;
    let mut options = args.iter().enumerate();
    while let Some((offset, flag)) = options.next() {
        let index = offset + 2;
        if !seen.insert(flag.as_str()) {
            return Err(CliError::DuplicateOption(index));
        }
        if flag == "--json" {
            format = LogsFormat::Jsonl;
            continue;
        }
        if matches!(flag.as_str(), "--yes" | "--non-interactive") {
            continue;
        }
        if !FILTERS.contains(&flag.as_str()) && !(flag == "--output" && verb == LogsVerb::Export) {
            return Err(CliError::UnknownOption(index));
        }
        let (_, value) = options
            .next()
            .filter(|(_, value)| !value.starts_with("--"))
            .ok_or(CliError::MissingValue(index))?;
        let bad = || CliError::InvalidValue(index + 1);
        let identifier = || {
            if value.is_empty() || value.len() > 2048 || value.chars().any(char::is_control) {
                Err(bad())
            } else {
                Ok(value.clone())
            }
        };
        match flag.as_str() {
            "--source" => {
                query.source = match value.as_str() {
                    "ux" => LogSource::Ux,
                    "linux" => LogSource::Linux,
                    _ => return Err(bad()),
                };
                explicit_source = Some(query.source);
            }
            "--since" => {
                query.since = Some(
                    chrono::DateTime::parse_from_rfc3339(value)
                        .map_err(|_| bad())?
                        .with_timezone(&chrono::Utc),
                )
            }
            "--until" => {
                query.until = Some(
                    chrono::DateTime::parse_from_rfc3339(value)
                        .map_err(|_| bad())?
                        .with_timezone(&chrono::Utc),
                )
            }
            "--level" => {
                query.min_level = Some(match value.as_str() {
                    "trace" => LogLevel::Trace,
                    "debug" => LogLevel::Debug,
                    "info" => LogLevel::Info,
                    "warning" => LogLevel::Warning,
                    "error" => LogLevel::Error,
                    "critical" => LogLevel::Critical,
                    _ => return Err(bad()),
                })
            }
            "--module" => query.module = Some(identifier()?),
            "--unit" => {
                let unit = identifier()?;
                if !unit.ends_with(".service")
                    || unit.starts_with('-')
                    || unit.bytes().any(|byte| {
                        !(byte.is_ascii_alphanumeric()
                            || matches!(byte, b':' | b'_' | b'.' | b'@' | b'-' | b'\\'))
                    })
                {
                    return Err(bad());
                }
                query.systemd_unit = Some(unit);
                query.source = LogSource::Linux;
            }
            "--scope" => {
                if !matches!(value.as_str(), "system" | "user") {
                    return Err(bad());
                }
                query.systemd_scope = Some(value.into());
                query.source = LogSource::Linux;
            }
            "--boot" => {
                if !(value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
                    && !value.parse::<i32>().is_ok_and(|number| {
                        (-10_000..=0).contains(&number) && number.to_string() == *value
                    })
                {
                    return Err(bad());
                }
                query.systemd_boot = Some(value.into());
                query.source = LogSource::Linux;
            }
            "--invocation" => {
                if value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err(bad());
                }
                query.systemd_invocation = Some(value.into());
                query.source = LogSource::Linux;
            }
            "--file" => {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err(bad());
                }
                query.file_path = Some(path);
            }
            "--run-id" => query.run_id = Some(identifier()?),
            "--operation-id" => query.operation_id = Some(identifier()?),
            "--task-id" => query.task_id = Some(identifier()?),
            "--incident-id" => query.incident_id = Some(identifier()?),
            "--limit" => {
                query.limit = value.parse().map_err(|_| bad())?;
                if !(1..=10_000).contains(&query.limit) {
                    return Err(bad());
                }
            }
            "--format" => {
                format = match value.as_str() {
                    "text" => LogsFormat::Text,
                    "jsonl" => LogsFormat::Jsonl,
                    _ => return Err(bad()),
                }
            }
            "--output" if !value.is_empty() => output = Some(PathBuf::from(value)),
            _ => return Err(bad()),
        }
    }
    let conflict = |flags: &[&str], reason| {
        let offset = args
            .iter()
            .rposition(|arg| flags.contains(&arg.as_str()))
            .unwrap();
        CliError::Conflict(offset + 2, reason)
    };
    if explicit_source == Some(LogSource::Ux)
        && (query.systemd_unit.is_some()
            || query.systemd_scope.is_some()
            || query.systemd_boot.is_some()
            || query.systemd_invocation.is_some())
    {
        return Err(conflict(
            &["--source", "--unit", "--scope", "--boot", "--invocation"],
            "cli-journal-source",
        ));
    }
    if query.file_path.is_some()
        && (query.systemd_unit.is_some()
            || query.systemd_boot.is_some()
            || query.systemd_scope.is_some()
            || query.systemd_invocation.is_some()
            || query.run_id.is_some()
            || query.operation_id.is_some()
            || query.task_id.is_some()
            || query.incident_id.is_some())
    {
        return Err(conflict(
            &[
                "--file",
                "--unit",
                "--scope",
                "--boot",
                "--invocation",
                "--run-id",
                "--operation-id",
                "--task-id",
                "--incident-id",
            ],
            "cli-file-filters",
        ));
    }
    if verb == LogsVerb::Incidents && query.source != LogSource::Ux {
        return Err(conflict(
            &["--source", "--unit", "--scope", "--boot", "--invocation"],
            "cli-incident-source",
        ));
    }
    if query
        .since
        .zip(query.until)
        .is_some_and(|(since, until)| since > until)
    {
        return Err(conflict(&["--since", "--until"], "cli-date-order"));
    }
    if verb == LogsVerb::Export && output.as_ref().is_none_or(|p| p.as_os_str().is_empty()) {
        return Err(CliError::MissingArgument("--output NEW_DIRECTORY"));
    }
    Ok(LogsAction::Run {
        verb,
        query,
        format,
        output,
    })
}
pub(crate) fn run_logs(
    platform: &dyn platform::Platform,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
    action: LogsAction,
) -> i32 {
    let LogsAction::Run {
        verb,
        query,
        format,
        output,
    } = action
    else {
        return if crate::cli::help_text::write_topic_help(stdout, "logs").is_ok() {
            0
        } else {
            1
        };
    };
    let root = match platform.app_paths() {
        Ok(paths) => paths.logs_path().to_path_buf(),
        Err(_) => {
            let _ = writeln!(stderr, "Logs directory is unavailable");
            return 1;
        }
    };
    let cancelled = AtomicBool::new(false);
    if verb == LogsVerb::Follow {
        return follow_logs(&root, &query, format, platform, stdout, stderr);
    }
    if verb == LogsVerb::Export {
        match export_diagnostics(
            &root,
            &query,
            &LogAccess::OsUser,
            platform,
            &cancelled,
            output.as_deref().expect("validated export directory"),
        ) {
            Ok(result) => {
                let _ = writeln!(
                    stdout,
                    "Diagnostic package created: {}",
                    output.as_ref().unwrap().display()
                );
                return report_status(&result, stderr);
            }
            Err(error) => {
                let _ = writeln!(
                    stderr,
                    "Diagnostic export failed: {}",
                    runtime_log::sanitize_text(&error)
                );
                return 1;
            }
        }
    }
    let snapshot = query_snapshot(&root, &query, &LogAccess::OsUser, platform, &cancelled);
    let write = (|| -> std::io::Result<()> {
        if verb == LogsVerb::Incidents {
            for report in snapshot.incidents {
                if format == LogsFormat::Jsonl {
                    serde_json::to_writer(&mut *stdout, &report)?;
                    writeln!(stdout)?
                } else {
                    writeln!(
                        stdout,
                        "{} {:?} {} {} {}",
                        report.occurred_at.to_rfc3339(),
                        report.severity,
                        report.incident_id,
                        report.boundary,
                        report.summary
                    )?
                }
            }
        } else {
            for event in &snapshot.result.events {
                if format == LogsFormat::Jsonl {
                    serde_json::to_writer(&mut *stdout, event)?;
                    writeln!(stdout)?
                } else {
                    writeln!(
                        stdout,
                        "{} {:?} {} {} run={} operation={} task={} code={} {}",
                        event.timestamp.to_rfc3339(),
                        event.level,
                        event.context.module,
                        event.context.operation,
                        event.context.run_id.as_deref().unwrap_or("-"),
                        event.context.operation_id.as_deref().unwrap_or("-"),
                        event.context.task_id.as_deref().unwrap_or("-"),
                        event.error_code.as_deref().unwrap_or("-"),
                        event.message
                    )?
                }
            }
        }
        Ok(())
    })();
    if write.is_err() {
        let _ = writeln!(stderr, "Could not write log query output");
        return 1;
    }
    report_status(&snapshot.result, stderr)
}

fn follow_logs(
    root: &std::path::Path,
    query: &LogQuery,
    format: LogsFormat,
    platform: &dyn platform::Platform,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let control = platform::TerminalControlHandler::install();
    let cancelled = control.shutdown_flag();
    let mut seen = std::collections::HashSet::new();
    let mut recent = std::collections::VecDeque::new();
    let mut last_status = None;
    let mut previous_file: Option<runtime_log::LogFileStatus> = None;
    let mut available = false;
    while !control.shutdown_requested() {
        let snapshot = query_snapshot(root, query, &LogAccess::OsUser, platform, &cancelled);
        if let Some(file) = &snapshot.result.file_status {
            if previous_file
                .as_ref()
                .is_some_and(|old| old.identity != file.identity || old.length > file.length)
            {
                let _ = writeln!(
                    stderr,
                    "The log file rotated or was truncated. Following the current file."
                );
                seen.clear();
                recent.clear();
            }
            previous_file = Some(file.clone());
        }
        let status = (
            snapshot.result.state,
            snapshot.result.notices.clone(),
            snapshot.result.truncated,
        );
        if last_status.as_ref() != Some(&status) {
            report_status(&snapshot.result, stderr);
            last_status = Some(status);
        }
        if matches!(
            snapshot.result.state,
            LogSourceState::Ready | LogSourceState::Partial
        ) {
            available = true;
        }
        if !available
            && !matches!(
                snapshot.result.state,
                LogSourceState::Ready | LogSourceState::Partial | LogSourceState::Cancelled
            )
        {
            return logs_exit_code(&snapshot.result);
        }
        for event in snapshot.result.events.iter().rev() {
            if !seen.insert(event.event_id.clone()) {
                continue;
            }
            recent.push_back(event.event_id.clone());
            if recent.len() > 20_000
                && let Some(old) = recent.pop_front()
            {
                seen.remove(&old);
            }
            let written = if format == LogsFormat::Jsonl {
                serde_json::to_writer(&mut *stdout, event)
                    .and_then(|_| writeln!(stdout).map_err(serde_json::Error::io))
                    .map_err(std::io::Error::other)
            } else {
                writeln!(
                    stdout,
                    "{} {:?} {} {}",
                    event.timestamp.to_rfc3339(),
                    event.level,
                    event.context.module,
                    event.message
                )
            };
            if let Err(error) = written {
                return if error.kind() == std::io::ErrorKind::BrokenPipe {
                    0
                } else {
                    1
                };
            }
        }
        if stdout.flush().is_err() {
            return 1;
        }
        for _ in 0..10 {
            if control.shutdown_requested() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    130
}
fn report_status(result: &runtime_log::LogQueryResult, stderr: &mut impl Write) -> i32 {
    for notice in &result.notices {
        let _ = writeln!(stderr, "{}", runtime_log::sanitize_text(notice));
    }
    if result.truncated {
        let _ = writeln!(
            stderr,
            "Log results are truncated; narrow the filters or increase --limit"
        );
    }
    if result.state != LogSourceState::Ready {
        let _ = writeln!(stderr, "Log source status: {:?}", result.state);
    }
    logs_exit_code(result)
}
fn logs_exit_code(result: &runtime_log::LogQueryResult) -> i32 {
    match result.state {
        LogSourceState::Cancelled => 130,
        LogSourceState::PermissionDenied => 3,
        LogSourceState::Unsupported => 4,
        LogSourceState::Partial | LogSourceState::Unavailable => 1,
        LogSourceState::Ready if result.truncated || result.damaged_records > 0 => 1,
        LogSourceState::Ready => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_follow_share_operation_exit_codes() {
        for (state, expected) in [
            (LogSourceState::Ready, 0),
            (LogSourceState::Partial, 1),
            (LogSourceState::Unavailable, 1),
            (LogSourceState::PermissionDenied, 3),
            (LogSourceState::Unsupported, 4),
            (LogSourceState::Cancelled, 130),
        ] {
            let result = runtime_log::LogQueryResult {
                state,
                ..Default::default()
            };
            assert_eq!(logs_exit_code(&result), expected);
            assert_eq!(report_status(&result, &mut Vec::new()), expected);
        }
        assert_eq!(
            logs_exit_code(&runtime_log::LogQueryResult {
                truncated: true,
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            logs_exit_code(&runtime_log::LogQueryResult {
                damaged_records: 1,
                ..Default::default()
            }),
            1
        );
    }
}
