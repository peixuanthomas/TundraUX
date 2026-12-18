use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Ui(crate::cli::UiCommand),
    Watchdog(crate::cli::WatchdogCommand),
    Management(crate::cli::ManagementCli),
    ClearLogs(crate::cli::ClearLogsAction),
    Logs(crate::cli::logs_command::LogsAction),
    Asset(AssetAction),
    Cls,
    Config(ConfigAction),
    Launcher(crate::cli::launcher_command::LauncherAction),
    TopicHelp(String),
    Doctor,
    Explain,
    Reset,
    Paths,
    /// Starts the interactive command line. `embedded` is reserved for the
    /// Launcher-hosted terminal and is intentionally not advertised in help.
    Repl {
        embedded: bool,
    },
    TestFrost,
    TestAaStyle(crate::AutoAdminPreviewStyle),
    ScreenKeyboard,
    UiTest,
    TestRainbowText,
    TestMatrix,
    ViewUiStyle(crate::UiStyleVersion),
    UiStyleHelp,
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

impl CliCommand {
    /// These commands only print built-in text and need no startup runtime.
    pub fn is_help_or_version(&self) -> bool {
        matches!(
            self,
            Self::Help
                | Self::Version
                | Self::TopicHelp(_)
                | Self::DebugHelp
                | Self::UiStyleHelp
                | Self::Asset(AssetAction::Help)
                | Self::ClearLogs(crate::cli::ClearLogsAction::Help)
                | Self::Logs(crate::cli::LogsAction::Help)
                | Self::Management(crate::cli::ManagementCli::Help(_))
                | Self::Ui(crate::cli::UiCommand::Help)
                | Self::Watchdog(crate::cli::WatchdogCommand::Help)
        )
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
    InvalidWatchdogArgument,
    InvalidManagementArgument(String),
    InvalidLogsArgument(String),
    MissingArgument(&'static str),
    ReadOnlyConfigField(String),
    UnknownCommand(String),
    UnknownDebugCommand(String),
    UnknownConfigCommand(String),
    UnsupportedConfigField(String),
    UnexpectedArgument(String),
    InvalidReplArgument(String),
    InvalidProcessId(String),
    InvalidUiStyle(String),
    InvalidLauncherArgument(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUiArgument(error) => write!(formatter, "{error}"),
            Self::InvalidWatchdogArgument => {
                write!(formatter, "{}", i18n::tr!("watchdog-cli-invalid-arguments"))
            }
            Self::InvalidManagementArgument(message) => write!(formatter, "{message}"),
            Self::InvalidLauncherArgument(message) => {
                write!(formatter, "{message}; run launcher help")
            }
            Self::InvalidLogsArgument(message) => {
                write!(formatter, "invalid logs arguments: {message}")
            }
            Self::MissingArgument(argument) => write!(formatter, "missing argument: {argument}"),
            Self::ReadOnlyConfigField(field) => write!(
                formatter,
                "config field {field:?} is read-only. Choose a color scheme in Appearance settings"
            ),
            Self::UnknownCommand(command) => write!(formatter, "unknown command: {command}"),
            Self::UnknownDebugCommand(command) => write!(
                formatter,
                "unknown debug command: {command}; run debug help"
            ),
            Self::UnknownConfigCommand(command) => {
                write!(formatter, "unknown config command: {command}")
            }
            Self::UnsupportedConfigField(field) => {
                write!(formatter, "unsupported config field: {field}")
            }
            Self::UnexpectedArgument(argument) => {
                write!(formatter, "unexpected argument: {argument}")
            }
            Self::InvalidReplArgument(argument) => {
                write!(formatter, "unsupported repl argument: {argument}")
            }
            Self::InvalidProcessId(value) => write!(formatter, "invalid process id: {value}"),
            Self::InvalidUiStyle(value) => write!(
                formatter,
                "unknown UI style: {value}; use 1, 2, or 3 (debug view-ui-style for details)"
            ),
        }
    }
}

impl std::error::Error for CliError {}

pub fn parse_args<I, S>(args: I) -> Result<CliCommand, CliError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();
    if args.is_empty() {
        return Ok(CliCommand::Help);
    };
    let command = args.remove(0);

    // UI text values can be "help" or contain command-like text.
    if command == "ui" {
        return crate::cli::ui_command::parse_ui(&args)
            .map(CliCommand::Ui)
            .map_err(CliError::InvalidUiArgument);
    }

    if command == "help" && !args.is_empty() {
        return crate::cli::help_text::parse_help_topic(&args);
    }
    if args
        .last()
        .is_some_and(|arg| matches!(arg.as_str(), "help" | "--help" | "-h"))
    {
        let mut topic = vec![command.clone()];
        topic.extend_from_slice(&args[..args.len() - 1]);
        if let Ok(help) = crate::cli::help_text::parse_help_topic(&topic) {
            return Ok(help);
        }
    }

    match command.as_str() {
        "services" | "processes" | "packages" | "network" | "disks" | "users" | "system-config"
        | "operations" | "firewall" | "ssh" | "backups" | "scheduled-tasks" => {
            crate::cli::management_command::parse_management(&command, &args)
                .map(CliCommand::Management)
        }
        "launcher" => crate::cli::launcher_command::parse_launcher(&args).map(CliCommand::Launcher),
        "logs" => crate::cli::logs_command::parse_logs(&args).map(CliCommand::Logs),
        "watchdog" => crate::cli::watchdog_command::parse_watchdog(&args).map(CliCommand::Watchdog),
        "debug" => parse_debug_args(&args),
        "doctor" => parse_no_extra_args(&args, CliCommand::Doctor),
        "cls" => parse_no_extra_args(&args, CliCommand::Cls),
        "config" => parse_config_args(&args).map(CliCommand::Config),
        "reset" => parse_no_extra_args(&args, CliCommand::Reset),
        "repl" => parse_repl_args(&args),
        "__update-probe" => parse_no_extra_args(&args, CliCommand::UpdateProbe),
        "__apply-update" => parse_internal_update_args(&args, false),
        "__recover-update" => parse_internal_update_args(&args, true),
        "-h" | "--help" | "help" => parse_no_extra_args(&args, CliCommand::Help),
        "-V" | "--version" => parse_no_extra_args(&args, CliCommand::Version),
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
        "explain" => CliCommand::Explain,
        "test-frost" => CliCommand::TestFrost,
        "test-aa-style1" => CliCommand::TestAaStyle(crate::AutoAdminPreviewStyle::Caution),
        "test-aa-style2" => CliCommand::TestAaStyle(crate::AutoAdminPreviewStyle::Danger),
        "test-aa-style3" => CliCommand::TestAaStyle(crate::AutoAdminPreviewStyle::Authorization),
        "screen-keyboard" => CliCommand::ScreenKeyboard,
        "ui-test" => CliCommand::UiTest,
        "test-rainbow-text" => CliCommand::TestRainbowText,
        "test-matrix" => CliCommand::TestMatrix,
        "view-ui-style" => return parse_ui_style_args(rest),
        "test-watchdog-error" => CliCommand::TestWatchdogError,
        "test-watchdog-critical" => CliCommand::TestWatchdogCritical,
        "test-watchdog-panic" => CliCommand::TestWatchdogPanic,
        other => return Err(CliError::UnknownDebugCommand(other.to_string())),
    };
    parse_no_extra_args(rest, command)
}

fn parse_ui_style_args(args: &[String]) -> Result<CliCommand, CliError> {
    match args {
        [] => Ok(CliCommand::UiStyleHelp),
        [help] if matches!(help.as_str(), "help" | "-h" | "--help") => Ok(CliCommand::UiStyleHelp),
        [version] => crate::UiStyleVersion::ALL
            .into_iter()
            .find(|style| style.number().to_string() == *version)
            .map(CliCommand::ViewUiStyle)
            .ok_or_else(|| CliError::InvalidUiStyle(version.clone())),
        [_, extra, ..] => Err(CliError::UnexpectedArgument(extra.clone())),
    }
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
        [_, option, unexpected, ..]
            if option == "-a" || (option.starts_with("--") && option.len() > 2) =>
        {
            Err(CliError::UnexpectedArgument(unexpected.clone()))
        }
        [_, unexpected, ..] => Err(CliError::UnexpectedArgument(unexpected.clone())),
    }
}

fn parse_repl_args(args: &[String]) -> Result<CliCommand, CliError> {
    match args {
        [] => Ok(CliCommand::Repl { embedded: false }),
        [flag] if flag == "--embedded" => Ok(CliCommand::Repl { embedded: true }),
        [argument, ..] => Err(CliError::InvalidReplArgument(argument.clone())),
    }
}

fn parse_no_extra_args(args: &[String], command: CliCommand) -> Result<CliCommand, CliError> {
    if let Some(extra) = args.first() {
        return Err(CliError::UnexpectedArgument(extra.clone()));
    }

    Ok(command)
}

fn parse_config_args(args: &[String]) -> Result<ConfigAction, CliError> {
    let Some(command) = args.first().map(String::as_str) else {
        return Ok(ConfigAction::Get(None));
    };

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
                .ok_or(CliError::MissingArgument("config value")),
            (_, [extra, ..]) => Err(CliError::UnexpectedArgument(extra.clone())),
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
            [] => Err(CliError::MissingArgument("config field; run config help")),
            [_, extra, ..] => Err(CliError::UnexpectedArgument(extra.clone())),
        },
        "options" => match &args[1..] {
            [] => Ok(ConfigAction::Options(None)),
            [field] => parse_config_field(field).map(|field| ConfigAction::Options(Some(field))),
            [_, extra, ..] => Err(CliError::UnexpectedArgument(extra.clone())),
        },
        other => Err(CliError::UnknownConfigCommand(other.to_string())),
    }
}

fn parse_config_get(args: &[String]) -> Result<ConfigAction, CliError> {
    match args {
        [] => Ok(ConfigAction::Get(None)),
        [field] => parse_config_field(field).map(|field| ConfigAction::Get(Some(field))),
        [_, extra, ..] => Err(CliError::UnexpectedArgument(extra.clone())),
    }
}

fn parse_config_set(args: &[String]) -> Result<ConfigAction, CliError> {
    let field = args
        .first()
        .ok_or(CliError::MissingArgument("config field"))?;
    let value = joined_config_value(&args[1..]).ok_or(CliError::MissingArgument("config value"))?;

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
