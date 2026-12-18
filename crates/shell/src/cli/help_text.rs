use super::{
    AssetAction, ClearLogsAction, CliCommand, CliError, LogsAction, UiCommand, WatchdogCommand,
};
use std::io::Write;

pub(super) const PROGRAM: &str = "tundra-shell ";

fn topic_key(topic: &str) -> Option<&'static str> {
    Some(match topic {
        "config" => "startup-cli-config-help",
        "config get" => "cli-config-get",
        "config set" => "cli-config-set",
        "config reset" => "cli-config-reset",
        "config options" => "cli-config-options",
        "launcher" => "startup-cli-launcher-help",
        "launcher list" => "cli-launcher-list",
        "launcher pin" => "cli-launcher-pin",
        "launcher unpin" => "cli-launcher-unpin",
        "logs" => "cli-logs",
        "logs query" => "cli-logs-query",
        "logs incidents" => "cli-logs-incidents",
        "logs follow" => "cli-logs-follow",
        "logs export" => "cli-logs-export",
        "watchdog" => "watchdog-cli-help",
        "watchdog list" => "cli-watchdog-list",
        "watchdog kill" => "cli-watchdog-kill",
        "ui" => "ui-control-help",
        "ui sessions" => "cli-ui-sessions",
        "ui snapshot" => "cli-ui-snapshot",
        "ui wake" => "cli-ui-wake",
        "ui click" => "cli-ui-click",
        "ui move" => "cli-ui-move",
        "ui drag" => "cli-ui-drag",
        "ui scroll" => "cli-ui-scroll",
        "ui key" => "cli-ui-key",
        "ui text" => "cli-ui-text",
        "ui wait" => "cli-ui-wait",
        "ui run" => "cli-ui-run",
        "debug" => "startup-cli-debug-help",
        "debug asset" => "cli-asset",
        "debug clear-logs" => "cli-clear-logs",
        "debug view-ui-style" => "cli-ui-style",
        "debug test-rainbow-text" => "rainbow-text-help",
        "debug ui-test" => "ui-test-help",
        "debug screen-keyboard" => "startup-cli-screen-keyboard-help",
        "debug paths" => "cli-paths",
        "debug test-frost" | "debug test-matrix" => "cli-animation",
        "debug test-aa-style1" | "debug test-aa-style2" | "debug test-aa-style3" => "cli-aa-style",
        "debug test-watchdog-error" | "debug test-watchdog-critical" => "cli-watchdog-test",
        "debug test-watchdog-panic" => "cli-watchdog-panic",
        "doctor" => "startup-cli-doctor-help",
        "repl" => "startup-cli-repl-help",
        "cls" => "cli-cls",
        "reset" => "startup-brand-reset-help",
        "help" => "cli-help",
        _ => return None,
    })
}

pub(super) fn parse_help_topic(args: &[String]) -> Result<CliCommand, CliError> {
    let topic = args.join(" ");
    Ok(match topic.as_str() {
        "" => CliCommand::Help,
        "debug" => CliCommand::DebugHelp,
        "debug asset" => CliCommand::Asset(AssetAction::Help),
        "debug view-ui-style" => CliCommand::UiStyleHelp,
        "debug clear-logs" => CliCommand::ClearLogs(ClearLogsAction::Help),
        "logs" => CliCommand::Logs(LogsAction::Help),
        "ui" => CliCommand::Ui(UiCommand::Help),
        "watchdog" => CliCommand::Watchdog(WatchdogCommand::Help),
        _ if topic_key(&topic).is_some() => CliCommand::TopicHelp(topic),
        _ if matches!(args, [group, verb, _, ..] if group == "config" && verb == "set") => {
            super::arguments::check_set_field(&args[2])?;
            if args.len() > 3 {
                return Err(CliError::UnexpectedArgument(3));
            }
            CliCommand::TopicHelp(topic)
        }
        _ => {
            let group = &args[0];
            if args.len() == 1 || topic_key(group).is_none() {
                return Err(CliError::UnknownCommand(group.clone()));
            }
            if topic_key(&args[..2].join(" ")).is_some() {
                return Err(CliError::UnexpectedArgument(2));
            }
            return Err(match group.as_str() {
                "debug" => CliError::UnknownDebugCommand(args[1].clone()),
                "config" => CliError::UnknownConfigCommand(args[1].clone()),
                _ => CliError::UnknownSubcommand(args[1].clone()),
            });
        }
    })
}

pub(super) fn context(args: &[String]) -> String {
    let args = match args {
        [group, rest @ ..] if group == "help" => rest,
        _ => args,
    };
    if let [group, verb, field, ..] = args
        && group == "config"
        && verb == "set"
        && super::arguments::check_set_field(field).is_ok()
    {
        return args[..3].join(" ");
    }
    for len in (1..=args.len().min(2)).rev() {
        let topic = args[..len].join(" ");
        if topic_key(&topic).is_some() {
            return topic;
        }
    }
    String::new()
}

pub(super) fn render(topic: &str, prefix: &str) -> String {
    if topic.is_empty() {
        return if prefix == "/" {
            i18n::tr!("cli-interactive-help")
        } else {
            format!(
                "{}\n{}",
                i18n::tr!("launch-shell-help"),
                i18n::tr!("startup-cli-help")
            )
        };
    }
    let command = format!("{prefix}{}", super::repl::visible_command(topic));
    if let Some(field) = topic.strip_prefix("config set ") {
        return i18n::tr!(
            "cli-config-value",
            command = command,
            values = super::config_command::value_help(field, prefix)
        );
    }
    let key = topic_key(topic).expect("known help topic");
    let mut text = i18n::tr!(key, command = command, prefix = prefix);
    match topic {
        "debug view-ui-style" => {
            for style in crate::UiStyleVersion::ALL {
                text.push_str(&format!(
                    "\n  {}  {}  {}",
                    style.number(),
                    style.title(),
                    style.description()
                ));
            }
        }
        "debug asset" => {
            for asset in ascii_assets::required_assets() {
                text.push_str(&format!("\n  {}", asset.key));
            }
        }
        "logs query" | "logs follow" | "logs export" => {
            text.push('\n');
            text.push_str(&i18n::tr!("cli-log-filters"));
        }
        "ui sessions" | "ui run" => {}
        _ if topic.starts_with("ui ") => {
            text.push('\n');
            text.push_str(&i18n::tr!("cli-ui-common"));
        }
        _ => {}
    }
    text
}

pub(super) fn write_topic_help(output: &mut impl Write, topic: &str) -> std::io::Result<()> {
    writeln!(output, "{}", render(topic, PROGRAM))
}
