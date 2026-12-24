//! Commands available only in the embedded prompt.
use std::path::Path;
use std::time::Duration;
use tundra_sdk::msg;
use tundra_sdk::terminal::{
    LifecycleCommand as Command, LifecycleParseError as ParseError, LifecycleRules,
    SessionLifecycle,
};

pub const COMMANDS: &[&str] = &["shutdown", "reboot"];

pub const LIFECYCLE: LifecycleRules = LifecycleRules {
    commands: COMMANDS,
    completions,
    overview,
    delayed,
    parse: |args, directory, prepare| parse(args, directory, prepare),
};

pub fn completions(group: &str, words: &[&str]) -> Vec<String> {
    if matches!(
        words.last(),
        Some(&("--delay" | "--user" | "--config" | "--set"))
    ) {
        return Vec::new();
    }
    let mut flags = vec!["--delay", "--help"];
    if group == "reboot" {
        flags.extend(["--user", "--config", "--set"]);
    }
    if words.contains(&"--") {
        flags.retain(|flag| !matches!(*flag, "--delay" | "--help"));
    }
    flags
        .into_iter()
        .filter(|flag| *flag == "--set" || !words.contains(flag))
        .map(str::to_owned)
        .collect()
}

pub fn overview() -> String {
    msg!("app-command-line-lifecycle-help").render_current()
}

fn help(verb: &str) -> String {
    match verb {
        "shutdown" => msg!("app-command-line-shutdown-help"),
        _ => msg!("app-command-line-reboot-help"),
    }
    .render_current()
}

pub fn delayed(request: &SessionLifecycle, delay: Duration) -> String {
    let seconds = delay.as_secs().to_string();
    match request {
        SessionLifecycle::Shutdown => msg!("app-command-line-shutdown-delayed", seconds = seconds),
        SessionLifecycle::Reboot(_) => msg!("app-command-line-reboot-delayed", seconds = seconds),
    }
    .render_current()
}

/// The host validates launch options and returns errors indexed within the launch arguments.
pub fn parse(
    args: &[String],
    directory: Option<&Path>,
    prepare: impl FnOnce(&[String]) -> Result<Vec<String>, (usize, String)>,
) -> Option<Result<Command, ParseError>> {
    let (verb, rest) = args.split_first()?;
    if verb == "help"
        && let [topic] = rest
        && COMMANDS.contains(&topic.as_str())
    {
        return Some(Ok(Command::Help(help(topic))));
    }
    if !COMMANDS.contains(&verb.as_str()) {
        return None;
    }
    if matches!(rest, [flag] if matches!(flag.as_str(), "help" | "--help" | "-h")) {
        return Some(Ok(Command::Help(help(verb))));
    }
    Some(
        parse_request(verb, rest, directory, prepare).map_err(|(index, reason)| ParseError {
            index: index + 1,
            reason,
            help: help(verb),
        }),
    )
}

fn parse_request(
    verb: &str,
    args: &[String],
    directory: Option<&Path>,
    prepare: impl FnOnce(&[String]) -> Result<Vec<String>, (usize, String)>,
) -> Result<Command, (usize, String)> {
    let reboot = verb == "reboot";
    let mut delay = None;
    let mut launch = Vec::new();
    let mut launch_only = false;
    let mut launch_indices = Vec::new();
    let mut args = args.iter().enumerate();
    while let Some((index, arg)) = args.next() {
        match arg.as_str() {
            "--delay" if !launch_only => {
                if delay.is_some() {
                    return Err((
                        index,
                        msg!("app-command-line-duplicate-delay").render_current(),
                    ));
                }
                let (_, value) = args.next().ok_or_else(|| {
                    (
                        index,
                        msg!("app-command-line-missing-value", flag = arg).render_current(),
                    )
                })?;
                delay = Some(
                    value
                        .parse::<u32>()
                        .ok()
                        .filter(|_| value.bytes().all(|b| b.is_ascii_digit()))
                        .ok_or_else(|| {
                            (
                                index + 1,
                                msg!("app-command-line-invalid-delay").render_current(),
                            )
                        })?,
                );
            }
            "--" if reboot && !launch_only => launch_only = true,
            "--user" | "--config" | "--set" if reboot => {
                let (_, value) = args
                    .next()
                    .filter(|(_, value)| !value.trim().is_empty() && !value.starts_with("--"))
                    .ok_or_else(|| {
                        (
                            index,
                            msg!("app-command-line-missing-value", flag = arg).render_current(),
                        )
                    })?;
                launch_indices.extend([index, index + 1]);
                launch.push(arg.clone());
                if arg == "--config"
                    && let Some(directory) = directory
                {
                    launch.push(directory.join(value).to_string_lossy().into_owned());
                } else {
                    launch.push(value.clone());
                }
            }
            _ => {
                return Err((
                    index,
                    msg!("app-command-line-unexpected-argument", command = verb).render_current(),
                ));
            }
        }
    }
    let request = if !reboot {
        SessionLifecycle::Shutdown
    } else if launch.is_empty() && !launch_only {
        SessionLifecycle::Reboot(None)
    } else {
        let args = prepare(&launch).map_err(|(index, reason)| (launch_indices[index], reason))?;
        SessionLifecycle::Reboot(Some(args))
    };
    Ok(Command::Request(
        request,
        Duration::from_secs(u64::from(delay.unwrap_or(0))),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn delay_and_restart_defaults_are_distinct() {
        assert_eq!(
            parse(&args(&["reboot", "--delay", "3"]), None, |_| unreachable!())
                .unwrap()
                .unwrap(),
            Command::Request(SessionLifecycle::Reboot(None), Duration::from_secs(3))
        );
        assert_eq!(
            parse(&args(&["reboot", "--"]), None, |args| Ok(args.to_vec()))
                .unwrap()
                .unwrap(),
            Command::Request(SessionLifecycle::Reboot(Some(Vec::new())), Duration::ZERO)
        );
        assert!(parse(&args(&["help", "config"]), None, |_| unreachable!()).is_none());
    }

    #[test]
    fn restart_errors_point_at_the_original_argument() {
        let directory = Path::new("work");
        let command = args(&[
            "reboot",
            "--config",
            "local.toml",
            "--delay",
            "10",
            "--set",
            "invalid",
        ]);
        let error = parse(&command, Some(directory), |launch| {
            assert_eq!(launch[1], directory.join("local.toml").to_string_lossy());
            assert_eq!(launch[3], "invalid");
            Err((3, "invalid".into()))
        })
        .unwrap()
        .unwrap_err();
        assert_eq!(error.index, 6);
    }

    #[test]
    fn command_line_supplies_its_own_help_and_validation_messages() {
        for (code, usage, seconds) in [("en-US", "Usage", "seconds"), ("zh-CN", "用法", "秒")] {
            crate::RESOURCES
                .with_language(code, || {
                    assert!(overview().contains("/shutdown"));
                    assert!(help("reboot").contains(usage));
                    assert!(
                        delayed(&SessionLifecycle::Shutdown, Duration::from_secs(2))
                            .contains(seconds)
                    );
                    let error = parse(
                        &args(&["shutdown", "--delay", "-1"]),
                        None,
                        |_| unreachable!(),
                    )
                    .unwrap()
                    .unwrap_err();
                    assert_eq!(error.index, 2);
                    assert!(error.reason.contains(seconds));
                    assert!(error.help.contains(usage));
                })
                .unwrap();
        }
    }

    #[test]
    fn completion_respects_launch_only_and_repeatable_arguments() {
        assert!(completions("shutdown", &["--delay"]).is_empty());
        assert_eq!(
            completions("reboot", &["--user", "alice", "--", "--set", "k=v"]),
            ["--config", "--set"]
        );
    }
}
