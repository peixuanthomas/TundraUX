use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Ui(crate::cli::UiCommand),
    Watchdog(crate::cli::WatchdogCommand),
    ClearLogs(crate::cli::ClearLogsAction),
    Logs(crate::cli::logs_command::LogsAction),
    Asset(AssetAction),
    Cls,
    Config(ConfigAction),
    Launcher(crate::cli::launcher_command::LauncherAction),
    TopicHelp(String),
    Doctor,
    Reset,
    Paths,
    /// Starts the interactive command line. `embedded` is reserved for the
    /// Launcher-hosted terminal and is intentionally not advertised in help.
    Repl {
        embedded: bool,
    },
    TestFrost,
    ScreenKeyboard,
    UiTest,
    DebugText(TextEffect, String),
    DebugHelp,
    TestWatchdogError,
    TestWatchdogCritical,
    TestWatchdogPanic,
    Help,
    Version,
    #[doc(hidden)]
    UpdateProbe,
    #[doc(hidden)]
    ApplyUpdate {
        manifest: std::path::PathBuf,
        parent_pid: u32,
        recover_only: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEffect {
    Roll(Option<storage::AccentColor>),
    Rainbow,
}

impl CliCommand {
    /// These commands only print built-in text and need no startup runtime.
    pub fn is_help_or_version(&self) -> bool {
        self.help_topic().is_some() || matches!(self, Self::Version)
    }

    pub(super) fn help_topic(&self) -> Option<&str> {
        Some(match self {
            Self::Help => "",
            Self::TopicHelp(topic) => topic,
            Self::DebugHelp => "debug",
            Self::Asset(AssetAction::Help) => "debug asset",
            Self::ClearLogs(crate::cli::ClearLogsAction::Help) => "debug clear-logs",
            Self::Logs(crate::cli::LogsAction::Help) => "logs",
            Self::Ui(crate::cli::UiCommand::Help) => "ui",
            Self::Watchdog(crate::cli::WatchdogCommand::Help) => "watchdog",
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetAction {
    Help,
    Show { name: String, output: AssetOutput },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetOutput {
    RenderAll,
    Source,
    Item(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigAction {
    FieldGet(String),
    FieldSet(String, String),
    FieldReset(String),
    FieldOptions(String),
    Get(Option<ConfigField>),
    Set(ConfigUpdate),
    Reset(ConfigField),
    Options(Option<ConfigField>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigField {
    AutomationEnabled,
    Theme,
    BorderShape,
    BorderColor,
    AccentColor,
    Language,
    Timezone,
    Address,
    IconMode,
    Motion,
    AnimationSpeed,
    WeatherLocation,
    UpdateMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigUpdate {
    AutomationEnabled(String),
    BorderShape(String),
    Language(String),
    Timezone(String),
    Address(String),
    IconMode(String),
    Motion(String),
    AnimationSpeed(String),
    WeatherLocation(String),
    UpdateMode(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    InvalidUiArgument(crate::cli::UiArgumentError),
    UnknownSubcommand(String),
    UnknownOption(usize),
    DuplicateOption(usize),
    MissingValue(usize),
    InvalidValue(usize),
    Conflict(usize, &'static str),
    MissingArgument(&'static str),
    ReadOnlyConfigField(String),
    UnknownCommand(String),
    UnknownDebugCommand(String),
    UnknownConfigCommand(String),
    UnsupportedConfigField(String),
    UnexpectedArgument(usize),
    InvalidReplArgument(String),
    InvalidProcessId(String),
    InvalidSyntax,
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidUiArgument(error) => return write!(formatter, "{error}"),
            Self::UnknownOption(_) => i18n::tr!("cli-unknown-option"),
            Self::DuplicateOption(_) => i18n::tr!("cli-duplicate-option"),
            Self::MissingValue(_) => i18n::tr!("cli-missing-value"),
            Self::InvalidValue(_) => i18n::tr!("cli-invalid-value"),
            Self::Conflict(_, reason) => i18n::tr!("cli-conflict", reason = i18n::tr!(*reason)),
            Self::MissingArgument(argument) => {
                i18n::tr!("cli-missing-argument", argument = *argument)
            }
            Self::ReadOnlyConfigField(_) => i18n::tr!("cli-value-read-only"),
            Self::UnknownCommand(command) => i18n::tr!("cli-unknown-command", name = command),
            Self::UnknownDebugCommand(command) => i18n::tr!("cli-unknown-debug", name = command),
            Self::UnknownConfigCommand(command) => i18n::tr!("cli-unknown-config", name = command),
            Self::UnknownSubcommand(command) => i18n::tr!("cli-unknown-subcommand", name = command),
            Self::UnsupportedConfigField(field) => i18n::tr!("cli-unknown-field", name = field),
            Self::UnexpectedArgument(_) => i18n::tr!("cli-extra-argument"),
            Self::InvalidReplArgument(_) => i18n::tr!("cli-unknown-option"),
            Self::InvalidProcessId(_) => i18n::tr!("cli-invalid-value"),
            Self::InvalidSyntax => i18n::tr!("cli-invalid-syntax"),
        };
        formatter.write_str(&message)
    }
}

impl std::error::Error for CliError {}

pub fn parse_args<I, S>(args: I) -> Result<CliCommand, CliError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    use super::help_text::parse_help_topic;
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_owned())
        .collect::<Vec<_>>();
    let Some((command, rest)) = args.split_first() else {
        return Ok(CliCommand::Help);
    };
    if command == "help" {
        return parse_help_topic(rest);
    }
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    // Keep positional text and arguments after -- literal.
    let help = match words.as_slice() {
        ["debug", "rolltext", "--color", "-h" | "--help"]
        | ["debug", "rolltext", "--color", _, "-h" | "--help"] => true,
        ["debug", "rolltext" | "rainbowtext", text @ ..] => matches!(text, ["-h" | "--help"]),
        [.., "-h" | "--help"] => !words.contains(&"--"),
        ["ui", "key" | "run" | "text", "help"] => false,
        [_, "help"] | [_, _, "help"] | ["debug", "asset", _, "help"] => true,
        _ => false,
    };
    if help && args.len() > 1 {
        let path = &args[..args.len() - 1];
        if matches!(words.as_slice(), ["config", "set", _, _, ..]) {
            return parse_help_topic(&path[..3]);
        }
        if let Ok(command) = parse_help_topic(&path[..path.len().min(2)]) {
            return Ok(command);
        }
    }

    match words.as_slice() {
        ["config" | "launcher"]
        | ["config", "set" | "reset"]
        | ["config", "set", _]
        | ["launcher", "pin" | "unpin"]
        | ["logs", "export"]
        | ["watchdog", "kill"]
        | [
            "ui",
            "click" | "move" | "drag" | "scroll" | "key" | "text" | "wait" | "run",
        ] => {
            return parse_help_topic(&args);
        }
        _ => {}
    }
    let args = rest;
    match command.as_str() {
        "ui" => super::ui_command::parse_ui(args)
            .map(CliCommand::Ui)
            .map_err(CliError::InvalidUiArgument),
        "launcher" => crate::cli::launcher_command::parse_launcher(args).map(CliCommand::Launcher),
        "logs" => crate::cli::logs_command::parse_logs(args).map(CliCommand::Logs),
        "watchdog" => crate::cli::watchdog_command::parse_watchdog(args).map(CliCommand::Watchdog),
        "debug" => parse_debug_args(args),
        "doctor" => parse_no_extra_args(args, CliCommand::Doctor),
        "cls" => parse_no_extra_args(args, CliCommand::Cls),
        "config" => parse_config_args(args).map(CliCommand::Config),
        "reset" => parse_no_extra_args(args, CliCommand::Reset),
        "repl" => parse_repl_args(args),
        "__update-probe" => parse_no_extra_args(args, CliCommand::UpdateProbe),
        "__apply-update" => parse_internal_update_args(args, false),
        "__recover-update" => parse_internal_update_args(args, true),
        "-h" | "--help" | "help" => parse_no_extra_args(args, CliCommand::Help),
        "-V" | "--version" => parse_no_extra_args(args, CliCommand::Version),
        flag if flag.starts_with('-') => Err(CliError::UnknownOption(0)),
        other => Err(CliError::UnknownCommand(other.to_string())),
    }
}

fn parse_debug_args(args: &[String]) -> Result<CliCommand, CliError> {
    let Some((command, rest)) = args.split_first() else {
        return Ok(CliCommand::DebugHelp);
    };
    let command = match command.as_str() {
        "help" | "-h" | "--help" => CliCommand::DebugHelp,
        "asset" => return parse_asset_args(rest).map(CliCommand::Asset),
        "clear-logs" => {
            return crate::cli::clear_logs_command::parse_clear_logs(rest)
                .map(CliCommand::ClearLogs);
        }
        "paths" => CliCommand::Paths,
        "test-frost" => CliCommand::TestFrost,
        "screen-keyboard" => CliCommand::ScreenKeyboard,
        "ui-test" => CliCommand::UiTest,
        "rolltext" | "rainbowtext" => {
            if let Some(index) = rest
                .iter()
                .position(|word| word.chars().any(char::is_control))
            {
                return Err(CliError::InvalidValue(2 + index));
            }
            let (effect, rest) = match command.as_str() {
                "rainbowtext" => (TextEffect::Rainbow, rest),
                _ if rest.first().is_some_and(|word| word == "--color") => {
                    let value = rest.get(1).ok_or(CliError::MissingValue(2))?;
                    let color = value.parse().map_err(|_| CliError::InvalidValue(3))?;
                    if rest.get(2).is_some_and(|word| word == "--color") {
                        return Err(CliError::DuplicateOption(4));
                    }
                    (TextEffect::Roll(Some(color)), &rest[2..])
                }
                _ => (TextEffect::Roll(None), rest),
            };
            let skip = usize::from(rest.first().is_some_and(|word| word == "--"));
            let text = rest[skip..].join(" ");
            if text.is_empty() {
                return super::help_text::parse_help_topic(&["debug".into(), command.clone()]);
            }
            return Ok(CliCommand::DebugText(effect, text));
        }
        "test-watchdog-error" => CliCommand::TestWatchdogError,
        "test-watchdog-critical" => CliCommand::TestWatchdogCritical,
        "test-watchdog-panic" => CliCommand::TestWatchdogPanic,
        other => return Err(CliError::UnknownDebugCommand(other.to_string())),
    };
    if !rest.is_empty() {
        return Err(CliError::UnexpectedArgument(2));
    }
    Ok(command)
}

fn parse_internal_update_args(args: &[String], recover_only: bool) -> Result<CliCommand, CliError> {
    let [manifest, parent_pid] = args else {
        return Err(CliError::MissingArgument(
            "update manifest and parent process id",
        ));
    };
    let parent_pid = parent_pid
        .parse::<u32>()
        .map_err(|_| CliError::InvalidProcessId(parent_pid.clone()))?;
    Ok(CliCommand::ApplyUpdate {
        manifest: std::path::PathBuf::from(manifest),
        parent_pid,
        recover_only,
    })
}

fn parse_asset_args(args: &[String]) -> Result<AssetAction, CliError> {
    match args {
        [] => Ok(AssetAction::Help),
        [help] if matches!(help.as_str(), "-h" | "--help" | "help") => Ok(AssetAction::Help),
        [option, ..] if option.starts_with('-') => Err(CliError::MissingArgument("asset name")),
        [name] => Ok(AssetAction::Show {
            name: name.clone(),
            output: AssetOutput::RenderAll,
        }),
        [name, option] if option == "-a" => Ok(AssetAction::Show {
            name: name.clone(),
            output: AssetOutput::Source,
        }),
        [name, option] if option.starts_with("--") && option.len() > 2 => Ok(AssetAction::Show {
            name: name.clone(),
            output: AssetOutput::Item(option[2..].to_string()),
        }),
        [_, option, _, ..] if option == "-a" || (option.starts_with("--") && option.len() > 2) => {
            Err(CliError::UnexpectedArgument(4))
        }
        [_, _, ..] => Err(CliError::UnexpectedArgument(3)),
    }
}

fn parse_repl_args(args: &[String]) -> Result<CliCommand, CliError> {
    match args {
        [] => Ok(CliCommand::Repl { embedded: false }),
        [flag] if flag == "--embedded" => Ok(CliCommand::Repl { embedded: true }),
        [flag, _, ..] if flag == "--embedded" => Err(CliError::UnexpectedArgument(2)),
        [argument, ..] => Err(CliError::InvalidReplArgument(argument.clone())),
    }
}

fn parse_no_extra_args(args: &[String], command: CliCommand) -> Result<CliCommand, CliError> {
    if !args.is_empty() {
        return Err(CliError::UnexpectedArgument(1));
    }

    Ok(command)
}

fn parse_config_args(args: &[String]) -> Result<ConfigAction, CliError> {
    let command = args[0].as_str();
    if !matches!(command, "get" | "set" | "reset" | "options") {
        return Err(CliError::UnknownConfigCommand(command.to_owned()));
    }

    if let Some(key) = args.get(1)
        && (parse_config_field(key).is_err()
            || (key == "theme" && matches!(command, "set" | "reset")))
        && storage::fields::supported(key)
    {
        return match (command, &args[2..]) {
            ("get", []) => Ok(ConfigAction::FieldGet(key.clone())),
            ("options", []) => Ok(ConfigAction::FieldOptions(key.clone())),
            ("reset", []) => Ok(ConfigAction::FieldReset(key.clone())),
            ("set", values) => joined_config_value(values)
                .map(|v| ConfigAction::FieldSet(key.clone(), v))
                .ok_or(CliError::MissingArgument("VALUE")),
            (_, [_, ..]) => Err(CliError::UnexpectedArgument(3)),
            _ => Err(CliError::UnknownConfigCommand(command.to_owned())),
        };
    }
    match command {
        "get" => parse_config_get(&args[1..]),
        "set" => parse_config_set(&args[1..]),
        "reset" => match &args[1..] {
            [field] => {
                let parsed = parse_config_field(field)?;
                if matches!(
                    parsed,
                    ConfigField::Theme | ConfigField::BorderColor | ConfigField::AccentColor
                ) {
                    return Err(CliError::ReadOnlyConfigField(field.clone()));
                }
                Ok(ConfigAction::Reset(parsed))
            }
            [] => Err(CliError::MissingArgument("FIELD")),
            [_, _, ..] => Err(CliError::UnexpectedArgument(3)),
        },
        "options" => match &args[1..] {
            [] => Ok(ConfigAction::Options(None)),
            [field] => parse_config_field(field).map(|field| ConfigAction::Options(Some(field))),
            [_, _, ..] => Err(CliError::UnexpectedArgument(3)),
        },
        other => Err(CliError::UnknownConfigCommand(other.to_string())),
    }
}

fn parse_config_get(args: &[String]) -> Result<ConfigAction, CliError> {
    match args {
        [] => Ok(ConfigAction::Get(None)),
        [field] => parse_config_field(field).map(|field| ConfigAction::Get(Some(field))),
        [_, _, ..] => Err(CliError::UnexpectedArgument(3)),
    }
}

fn parse_config_set(args: &[String]) -> Result<ConfigAction, CliError> {
    let field = args.first().ok_or(CliError::MissingArgument("FIELD"))?;
    let value = joined_config_value(&args[1..]).ok_or(CliError::MissingArgument("VALUE"))?;

    match parse_config_field(field)? {
        ConfigField::AutomationEnabled => {
            Ok(ConfigAction::Set(ConfigUpdate::AutomationEnabled(value)))
        }
        ConfigField::Theme | ConfigField::BorderColor | ConfigField::AccentColor => {
            Err(CliError::ReadOnlyConfigField(field.clone()))
        }
        ConfigField::BorderShape => Ok(ConfigAction::Set(ConfigUpdate::BorderShape(value))),
        ConfigField::Language => Ok(ConfigAction::Set(ConfigUpdate::Language(value))),
        ConfigField::Timezone => Ok(ConfigAction::Set(ConfigUpdate::Timezone(value))),
        ConfigField::Address => Ok(ConfigAction::Set(ConfigUpdate::Address(value))),
        ConfigField::IconMode => Ok(ConfigAction::Set(ConfigUpdate::IconMode(value))),
        ConfigField::Motion => Ok(ConfigAction::Set(ConfigUpdate::Motion(value))),
        ConfigField::AnimationSpeed => Ok(ConfigAction::Set(ConfigUpdate::AnimationSpeed(value))),
        ConfigField::WeatherLocation => Ok(ConfigAction::Set(ConfigUpdate::WeatherLocation(value))),
        ConfigField::UpdateMode => Ok(ConfigAction::Set(ConfigUpdate::UpdateMode(value))),
    }
}

fn joined_config_value(args: &[String]) -> Option<String> {
    if args.is_empty() {
        return None;
    }

    let value = args.join(" ");
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

pub(super) fn check_set_field(field: &str) -> Result<(), CliError> {
    match parse_config_field(field) {
        Ok(ConfigField::BorderColor | ConfigField::AccentColor) => {
            Err(CliError::ReadOnlyConfigField(field.into()))
        }
        Ok(_) => Ok(()),
        Err(_) if storage::fields::supported(field) => Ok(()),
        Err(error) => Err(error),
    }
}

fn parse_config_field(field: &str) -> Result<ConfigField, CliError> {
    match field {
        "automation.enabled" => Ok(ConfigField::AutomationEnabled),
        "theme" => Ok(ConfigField::Theme),
        "border-shape" | "border_shape" => Ok(ConfigField::BorderShape),
        "border-color" | "border_color" => Ok(ConfigField::BorderColor),
        "accent-color" | "accent_color" => Ok(ConfigField::AccentColor),
        "language" | "locale" => Ok(ConfigField::Language),
        "timezone" | "time-zone" | "tz" => Ok(ConfigField::Timezone),
        "address" | "location" => Ok(ConfigField::Address),
        "icon-mode" | "icon_mode" => Ok(ConfigField::IconMode),
        "motion" => Ok(ConfigField::Motion),
        "animation-speed" | "animation_speed" => Ok(ConfigField::AnimationSpeed),
        "weather-location" | "weather_location" => Ok(ConfigField::WeatherLocation),
        "update-mode" | "update_mode" => Ok(ConfigField::UpdateMode),
        other => Err(CliError::UnsupportedConfigField(other.to_string())),
    }
}
