use super::{CliError, help_text, repl::visible_command};
use ratatui::text::Span;

pub(super) fn describe(args: &[String], error: &CliError, prefix: &str) -> String {
    let offset = usize::from(args.first().is_some_and(|arg| arg == "help"));
    let index = match error {
        CliError::UnknownCommand(_) => offset,
        CliError::UnknownConfigCommand(_)
        | CliError::UnknownDebugCommand(_)
        | CliError::UnknownSubcommand(_) => offset + 1,
        CliError::UnsupportedConfigField(_) | CliError::ReadOnlyConfigField(_) => offset + 2,
        CliError::InvalidUiStyle(_) | CliError::InvalidProcessId(_) => 2,
        CliError::InvalidReplArgument(_) => 1,
        CliError::InvalidUiArgument(error) => error.index(args),
        CliError::UnknownOption(index)
        | CliError::DuplicateOption(index)
        | CliError::MissingValue(index)
        | CliError::InvalidValue(index)
        | CliError::Conflict(index, _) => *index,
        CliError::MissingArgument("asset name") => 2,
        CliError::MissingArgument(_) | CliError::InvalidSyntax => args.len(),
        CliError::UnexpectedArgument(index) => offset + index,
    };
    Input { args, prefix }.error(index, &error.to_string())
}

#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
    pub args: &'a [String],
    pub prefix: &'a str,
}

impl Input<'_> {
    pub fn error(self, index: usize, reason: &str) -> String {
        let Self { args, prefix } = self;
        let topic = help_text::context(args);
        let message = marked(args, index, prefix, reason);
        if topic.is_empty() {
            let hint = if prefix == "/" {
                i18n::tr!("cli-interactive-usage")
            } else {
                i18n::tr!("cli-root-usage")
            };
            format!("{message}\n{hint}")
        } else {
            format!("{message}\n{}", help_text::render(&topic, prefix))
        }
    }
}

// Startup loads the actual user config. Only recheck explicit options when that fails.
pub fn launch_failure(args: &[String], reason: &str) -> String {
    if let Ok((mut options, _)) = platform::LaunchOptions::parse_prefix(args)
        && let Err((index, message)) =
            crate::launch_args::prepare_restart_options(&mut options, args)
    {
        return launch_error(args, index, &message);
    }
    i18n::tr!("shell-entry-failed", error = reason)
}

pub fn launch_error(args: &[String], index: usize, reason: &str) -> String {
    let message = marked(&args[..=index], index, help_text::PROGRAM, reason);
    format!("{message}\n{}", i18n::tr!("launch-shell-help"))
}

pub(super) fn marked(args: &[String], index: usize, prefix: &str, reason: &str) -> String {
    let mut line = prefix.to_owned();
    let mut column = 0;
    let mut width = 1;
    let mut ui_data = false;
    let offset = usize::from(args.first().is_some_and(|arg| arg == "help"));
    let command = &args[offset..];
    let ui = command.first().is_some_and(|arg| arg == "ui");
    let config_set = matches!(command, [group, verb, ..] if group == "config" && verb == "set");
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            line.push(' ');
        }
        // Keep pasted text, script arguments and setting values out of diagnostics.
        let text = if (ui && i >= offset + 2 && (ui_data || !arg.starts_with("--")))
            || (config_set && i >= offset + 3)
            || (i > 0 && args[i - 1] == "--set")
        {
            "***".to_owned()
        } else if arg.is_empty() || arg.contains(char::is_whitespace) {
            format!("{arg:?}")
        } else {
            visible_command(arg)
        };
        if i == index {
            column = Span::raw(&line).width();
            width = Span::raw(&text).width().max(1);
        }
        line.push_str(&text);
        ui_data |= arg == "--";
    }
    if index >= args.len() {
        column = Span::raw(&line).width() + usize::from(!args.is_empty());
    }
    let label = i18n::tr!("cli-error", reason = visible_command(reason));
    format!(
        "{label}\n{line}\n{}{}",
        " ".repeat(column),
        "^".repeat(width)
    )
}
