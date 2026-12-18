use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use workspace_protocol::SessionLifecycle;

pub(crate) const REQUEST_ENV: &str = "TUNDRA_COMMAND_LINE_LIFECYCLE_REQUEST";
pub(crate) const EXIT_CODE: u32 = 77;
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

pub(crate) enum Command {
    Help(&'static str),
    Request(SessionLifecycle, Duration),
}

pub(crate) fn parse(args: &[String], directory: Option<&Path>) -> Option<Result<Command, String>> {
    let (verb, rest) = args.split_first()?;
    let verb = match verb.as_str() {
        "shutdown" => "shutdown",
        "reboot" => "reboot",
        "help" => match rest {
            [verb] if verb == "shutdown" => return Some(Ok(Command::Help("shutdown"))),
            [verb] if verb == "reboot" => return Some(Ok(Command::Help("reboot"))),
            _ => return None,
        },
        _ => return None,
    };
    if matches!(rest, [help] if matches!(help.as_str(), "help" | "--help" | "-h")) {
        return Some(Ok(Command::Help(verb)));
    }
    Some(
        parse_request(verb, rest, directory).map_err(|(index, reason)| {
            let message = super::diagnostic::marked(args, index + 1, "/", &reason);
            format!("{message}\n{}", help(verb))
        }),
    )
}

fn parse_request(
    verb: &str,
    args: &[String],
    directory: Option<&Path>,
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
                    return Err((index, i18n::tr!("shell-lifecycle-duplicate-delay")));
                }
                let (_, value) = args
                    .next()
                    .ok_or_else(|| (index, i18n::tr!("launch-missing-value", flag = arg)))?;
                delay = Some(
                    value
                        .parse::<u32>()
                        .ok()
                        .filter(|_| value.bytes().all(|b| b.is_ascii_digit()))
                        .ok_or_else(|| (index + 1, i18n::tr!("shell-lifecycle-invalid-delay")))?,
                );
            }
            "--" if reboot && !launch_only => launch_only = true,
            "--user" | "--config" | "--set" if reboot => {
                let (_, value) = args
                    .next()
                    .filter(|(_, value)| !value.trim().is_empty() && !value.starts_with("--"))
                    .ok_or_else(|| (index, i18n::tr!("launch-missing-value", flag = arg)))?;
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
                    i18n::tr!("shell-lifecycle-unexpected-argument", command = verb),
                ));
            }
        }
    }
    let request = if !reboot {
        SessionLifecycle::Shutdown
    } else if launch.is_empty() && !launch_only {
        SessionLifecycle::Reboot(None)
    } else {
        let (mut options, _) = platform::LaunchOptions::parse_prefix_indexed(&launch)
            .map_err(|(index, reason)| (launch_indices[index], reason))?;
        crate::launch_args::prepare_restart_options(&mut options, &launch)
            .map_err(|(index, reason)| (launch_indices[index], reason))?;
        SessionLifecycle::Reboot(Some(options.arguments()))
    };
    Ok(Command::Request(
        request,
        Duration::from_secs(u64::from(delay.unwrap_or(0))),
    ))
}

pub(crate) fn help(verb: &str) -> String {
    if verb == "shutdown" {
        i18n::tr!("shell-lifecycle-shutdown-help")
    } else {
        i18n::tr!("shell-lifecycle-reboot-help")
    }
}

pub(crate) fn request_path() -> Option<PathBuf> {
    std::env::var_os(REQUEST_ENV).map(PathBuf::from)
}

pub(crate) fn send(path: &Path, request: &SessionLifecycle, delay: Duration) -> io::Result<()> {
    let bytes = serde_json::to_vec(request)?;
    if bytes.len() as u64 > MAX_REQUEST_BYTES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !delay.is_zero() {
        let message = match request {
            SessionLifecycle::Shutdown => i18n::tr!(
                "shell-lifecycle-shutdown-delayed",
                seconds = delay.as_secs().to_string()
            ),
            SessionLifecycle::Reboot(_) => i18n::tr!(
                "shell-lifecycle-reboot-delayed",
                seconds = delay.as_secs().to_string()
            ),
        };
        println!("{message}");
        io::stdout().flush()?;
        std::thread::sleep(delay);
    }
    std::fs::write(path, bytes)
}

pub(crate) fn read(path: &Path) -> io::Result<SessionLifecycle> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_REQUEST_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_REQUEST_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let request = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if let SessionLifecycle::Reboot(Some(args)) = &request {
        let (mut options, rest) =
            platform::LaunchOptions::parse_prefix(args).map_err(io::Error::other)?;
        if !rest.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        crate::launch_args::prepare_restart_options(&mut options, args)
            .map_err(|(_, reason)| io::Error::other(reason))?;
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_command(args: &[&str], directory: Option<&Path>) -> Result<Command, String> {
        parse(
            &args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
            directory,
        )
        .unwrap()
    }

    #[test]
    fn lifecycle_parses_delay_and_explicit_restart_options() {
        assert!(
            matches!(parse_command(&["shutdown"], None).unwrap(), Command::Request(SessionLifecycle::Shutdown, delay) if delay.is_zero())
        );
        assert!(
            matches!(parse_command(&["reboot", "--delay", "3"], None).unwrap(), Command::Request(SessionLifecycle::Reboot(None), delay) if delay == Duration::from_secs(3))
        );
        assert!(
            matches!(parse_command(&["reboot", "--"], None).unwrap(), Command::Request(SessionLifecycle::Reboot(Some(args)), delay) if args.is_empty() && delay.is_zero())
        );
        let dir =
            tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        let config = dir.path().join("new config.toml");
        std::fs::write(&config, "schema_version = 3\n").unwrap();
        let Command::Request(SessionLifecycle::Reboot(Some(args)), delay) = parse_command(
            &[
                "reboot",
                "--user",
                "another user",
                "--delay",
                "2",
                "--config",
                "new config.toml",
                "--set",
                "top_bar.show_time=false",
            ],
            Some(dir.path()),
        )
        .unwrap() else {
            panic!("invalid reboot request")
        };
        assert_eq!(delay, Duration::from_secs(2));
        assert_eq!(
            args,
            [
                "--user",
                "another user",
                "--config",
                config.to_str().unwrap(),
                "--set",
                "top_bar.show_time=false"
            ]
        );
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "schema_version = 3\n"
        );
    }

    #[test]
    fn invalid_lifecycle_options_are_rejected_before_waiting() {
        let directory =
            tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        for args in [
            &["shutdown", "--delay"][..],
            &["shutdown", "--delay", "-1"],
            &["shutdown", "--delay", "1.5"],
            &["shutdown", "--delay", "1", "--delay", "2"],
            &["shutdown", "--user", "a"],
            &["reboot", "--user", "a", "--user", "b"],
            &["reboot", "--set", "top_bar.show_time=invalid"],
            &["reboot", "--set", "not-a-setting=true"],
            &["reboot", "--config", "missing-config-file.toml"],
            &["reboot", "--", "reset"],
        ] {
            assert!(
                parse_command(args, Some(directory.path())).is_err(),
                "{args:?}"
            );
        }
    }

    #[test]
    fn reboot_points_to_the_failed_override_even_before_other_flags() {
        let Err(message) = parse_command(
            &[
                "reboot",
                "--delay",
                "2",
                "--set",
                "motion=bad",
                "--user",
                "test",
                "--set",
                "language=en-US",
            ],
            None,
        ) else {
            panic!("invalid motion accepted")
        };
        assert!(
            message.contains(
                "/reboot --delay 2 --set *** --user test --set ***\n                        ^^^"
            ),
            "{message}"
        );
        assert!(!message.contains("motion=bad"));
    }

    #[test]
    fn only_a_valid_request_is_read_from_the_child_handoff() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let request = SessionLifecycle::Reboot(Some(vec!["--user".into(), "other".into()]));
        send(file.path(), &request, Duration::ZERO).unwrap();
        assert_eq!(read(file.path()).unwrap(), request);
        std::fs::write(
            file.path(),
            serde_json::to_vec(&SessionLifecycle::Reboot(Some(vec!["reset".into()]))).unwrap(),
        )
        .unwrap();
        assert!(read(file.path()).is_err());
    }
}
