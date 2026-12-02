#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellLaunchCommand {
    Run,
    RunWith(platform::LaunchOptions),
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellArgError {
    ArgumentNotAllowed(String),
    InvalidOption(String),
}

impl std::fmt::Display for ShellArgError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidOption(message) => formatter.write_str(message),
            Self::ArgumentNotAllowed(argument) => {
                write!(
                    formatter,
                    "unsupported tundra-shell argument: {argument}; use --help for usage"
                )
            }
        }
    }
}

impl std::error::Error for ShellArgError {}

/// Validates the `tundra-shell` process boundary.
///
/// Launch options select application data before the guardian opens storage.
pub fn parse_shell_args<I, S>(args: I) -> Result<ShellLaunchCommand, ShellArgError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let arguments: Vec<_> = args.into_iter().map(|s| s.as_ref().to_owned()).collect();
    let (options, rest) = platform::LaunchOptions::parse_prefix(&arguments, true)
        .map_err(ShellArgError::InvalidOption)?;
    if options != platform::LaunchOptions::default() {
        return match rest {
            [] => Ok(ShellLaunchCommand::RunWith(options)),
            [flag] if flag == "--help" || flag == "-h" => Ok(ShellLaunchCommand::Help),
            [flag] if flag == "--version" || flag == "-V" => Ok(ShellLaunchCommand::Version),
            _ => Err(ShellArgError::ArgumentNotAllowed(rest[0].clone())),
        };
    }
    let mut args = arguments.iter().map(String::as_str);
    let Some(argument) = args.next() else {
        return Ok(ShellLaunchCommand::Run);
    };
    let command = match argument {
        "-h" | "--help" => ShellLaunchCommand::Help,
        "-V" | "--version" => ShellLaunchCommand::Version,
        other => return Err(ShellArgError::ArgumentNotAllowed(other.to_string())),
    };
    if let Some(extra) = args.next() {
        return Err(ShellArgError::ArgumentNotAllowed(extra.to_string()));
    }
    Ok(command)
}
pub fn normalize_setting_value(name: &str, text: &str) -> Result<String, String> {
    let key = storage::fields::canonical(name);
    let text = text.trim();
    match key {
        "language" => resolve_language(text).map(|value| value.code),
        "timezone" => resolve_timezone(text).map(|value| value.id),
        "weather_location"
            if text.is_empty()
                || text.len() > 120
                || !text.chars().all(|c| {
                    c.is_ascii_alphanumeric()
                        || matches!(c, ' ' | ',' | '.' | '-' | '\'' | '/' | '(' | ')')
                }) =>
        {
            Err(i18n::tr!("launch-invalid-setting", field = key))
        }
        "appearance.color_scheme"
            if !ascii_assets::color_schemes()
                .iter()
                .any(|scheme| scheme.id == text) =>
        {
            Err(i18n::tr!("launch-invalid-setting", field = key))
        }
        _ => Ok(text.to_owned()),
    }
}

pub fn install_launch_options(mut options: platform::LaunchOptions) -> Result<(), String> {
    for (field, value) in &mut options.settings {
        *field = storage::fields::canonical(field).to_owned();
        if field == "linux_update_mode" && !cfg!(target_os = "linux") {
            return Err(i18n::tr!("launch-linux-only", field = field.as_str()));
        }
        *value = normalize_setting_value(field, value)?;
    }
    let check_config = options.config.is_some() || !options.settings.is_empty();
    let platform = platform::native_platform();
    options.install(platform.as_ref())?;
    if let Some(path) = platform::LaunchOptions::current().config.as_deref() {
        storage::read_selected_file_fields(path).map_err(|error| error.to_string())?;
    }
    if check_config {
        let paths = platform.app_paths().map_err(|e| e.to_string())?;
        let manager =
            storage::StorageManager::from_layout(storage::StorageLayout::from_app_paths(&paths));
        if paths.config_path().exists() || platform::LaunchOptions::current().config.is_some() {
            manager.load_config().map_err(|e| e.to_string())?;
        } else {
            let mut config = storage::StorageConfig::default();
            for (key, value) in &platform::LaunchOptions::current().settings {
                storage::fields::set(&mut config, key, Some(value))?;
            }
        }
    }
    Ok(())
}

pub fn enter_launch_language() -> Option<i18n::SnapshotGuard> {
    let options = platform::LaunchOptions::current();
    if options == &platform::LaunchOptions::default() {
        return None;
    }
    let paths = platform::native_platform().app_paths().ok()?;
    let manager =
        storage::StorageManager::from_layout(storage::StorageLayout::from_app_paths(&paths));
    let language = options
        .settings
        .iter()
        .rev()
        .find(|(key, _)| key == "language")
        .map(|(_, value)| value.clone())
        .or_else(|| manager.load_config().ok().map(|config| config.language))?;
    if language == i18n::DEFAULT_LANGUAGE {
        return None;
    }
    let root = ascii_assets::asset_root_for_recovery_from_env_or_current_exe().ok()?;
    let snapshot = i18n::LanguageSnapshot::load_startup(root, &language, 1).snapshot;
    Some(i18n::enter_snapshot(std::sync::Arc::new(snapshot)))
}

fn clean_config_value(name: &str, value: &str) -> Result<String, String> {
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(format!("{name} cannot be empty"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{name} cannot contain control characters"));
    }

    Ok(value)
}

fn resolve_language(value: &str) -> Result<app::SetupLanguageOption, String> {
    let value = clean_config_value("language", value)?;
    let root = ascii_assets::asset_root_for_recovery_from_env_or_current_exe()
        .map_err(|error| error.to_string())?;
    let catalog = i18n::LanguageCatalog::discover(&root)
        .unwrap_or_else(|_| i18n::LanguageCatalog::built_in());
    let code = i18n::canonicalize_locale(&value).unwrap_or_else(|_| value.clone());
    let option = catalog
        .options()
        .iter()
        .find(|option| option.code == code || option.native_name.eq_ignore_ascii_case(&value))
        .ok_or_else(|| {
            format!(
                "unsupported language {value:?}; available values: {}",
                catalog
                    .options()
                    .iter()
                    .map(|option| option.code.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    i18n::LanguageSnapshot::load(&root, &option.code, 1).map_err(|error| error.to_string())?;
    Ok(app::SetupLanguageOption {
        code: option.code.clone(),
        label: option.native_name.clone(),
    })
}

fn resolve_timezone(value: &str) -> Result<app::SetupTimezoneOption, String> {
    let value = clean_config_value("address", value)?;
    app::setup_timezone_options()
        .into_iter()
        .find(|timezone| {
            timezone.id == value || timezone.label.eq_ignore_ascii_case(value.as_str())
        })
        .ok_or_else(|| {
            format!(
                "unsupported address/timezone {value:?}; available values: {}",
                app::setup_timezone_options()
                    .into_iter()
                    .map(|timezone| timezone.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}
