use crate::cli::CliError;
use runtime_log::{LogClearAction, LogClearTarget, LogFileType};
use std::{io::Write, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClearLogsAction {
    Help,
    Run {
        target: LogClearTarget,
        confirmed: bool,
    },
}

pub(crate) fn parse_clear_logs(args: &[String]) -> Result<ClearLogsAction, CliError> {
    if args.is_empty()
        || matches!(args, [help] if matches!(help.as_str(), "help" | "--help" | "-h"))
    {
        return Ok(ClearLogsAction::Help);
    }
    let mut target = None;
    let mut confirmed = false;
    let mut args = args.iter().enumerate();
    while let Some((offset, arg)) = args.next() {
        let index = offset + 2;
        if arg == "--yes" {
            if confirmed {
                return Err(CliError::DuplicateOption(index));
            }
            confirmed = true;
            continue;
        }
        if target.is_some() {
            return Err(CliError::Conflict(index, "cli-log-target"));
        }
        target = Some(match arg.as_str() {
            "--file" | "--type" => {
                let (_, value) = args
                    .next()
                    .filter(|(_, value)| !value.is_empty() && !value.starts_with("--"))
                    .ok_or(CliError::MissingValue(index))?;
                if arg == "--file" {
                    LogClearTarget::File(PathBuf::from(value))
                } else {
                    parse_type(value, index + 1)?
                }
            }
            "all" | "--all" => LogClearTarget::All,
            value if value.starts_with('-') => return Err(CliError::UnknownOption(index)),
            value => parse_type(value, index)?,
        });
    }
    Ok(ClearLogsAction::Run {
        target: target.ok_or(CliError::MissingArgument("TARGET"))?,
        confirmed,
    })
}

fn parse_type(value: &str, index: usize) -> Result<LogClearTarget, CliError> {
    Ok(LogClearTarget::Type(match value {
        "runtime" => LogFileType::Runtime,
        "incidents" => LogFileType::Incidents,
        "snapshots" => LogFileType::Snapshots,
        "legacy" => LogFileType::Legacy,
        _ => return Err(CliError::InvalidValue(index)),
    }))
}

pub(crate) fn run_clear_logs(
    platform: &dyn platform::Platform,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
    action: ClearLogsAction,
) -> i32 {
    let ClearLogsAction::Run { target, confirmed } = action else {
        return if crate::cli::help_text::write_topic_help(stdout, "debug clear-logs").is_ok() {
            0
        } else {
            1
        };
    };
    let root = match platform.app_paths() {
        Ok(paths) => paths.logs_path().to_path_buf(),
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: {error}");
            return 1;
        }
    };
    let label = match &target {
        LogClearTarget::All => "all".to_string(),
        LogClearTarget::File(path) => format!("file {}", path.display()),
        LogClearTarget::Type(kind) => match kind {
            LogFileType::Runtime => "runtime",
            LogFileType::Incidents => "incidents",
            LogFileType::Snapshots => "snapshots",
            LogFileType::Legacy => "legacy",
        }
        .to_string(),
    };
    if writeln!(
        stdout,
        "{} Tundra logs: {}\nTarget: {label}",
        if confirmed { "Clearing" } else { "Previewing" },
        root.display()
    )
    .and_then(|_| stdout.flush())
    .is_err()
    {
        return 1;
    }
    let report = match runtime_log::clear_logs(&root, &target, confirmed) {
        Ok(report) => report,
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: {error}");
            return 1;
        }
    };
    let print = (|| -> std::io::Result<()> {
        for entry in &report.files {
            let action = match entry.action {
                LogClearAction::Preview => "Would clear",
                LogClearAction::Removed => "Removed",
                LogClearAction::Truncated => "Cleared active log",
            };
            writeln!(
                stdout,
                "{action}: {} ({} bytes)",
                entry.path.display(),
                entry.bytes
            )?;
        }
        writeln!(
            stdout,
            "{} file(s), {} bytes; {} failure(s).",
            report.files.len(),
            report.files.iter().map(|f| f.bytes).sum::<u64>(),
            report.failures.len()
        )?;
        if !confirmed {
            writeln!(
                stdout,
                "Preview only. Add --yes to permanently clear these logs."
            )?;
        } else {
            writeln!(
                stdout,
                "New events may create logs again; configuration and watchdog state are preserved."
            )?;
        }
        Ok(())
    })();
    for (path, error) in &report.failures {
        let _ = writeln!(stderr, "ERROR: {}: {error}", path.display());
    }
    if print.is_err() {
        1
    } else if report.failures.is_empty() {
        0
    } else if report.files.is_empty() {
        1
    } else {
        3
    }
}
