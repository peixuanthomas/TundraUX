use std::io::Write;

use platform::Platform;
use storage::{BorderShape, StorageConfig, StorageLayout, StorageManager};

use crate::cli::arguments::{ConfigAction, ConfigField, ConfigUpdate};

pub(crate) fn run_config<Stdout: Write, Stderr: Write>(
    platform: &dyn Platform,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
    action: ConfigAction,
    input: crate::cli::diagnostic::Input<'_>,
) -> i32 {
    if let ConfigAction::FieldOptions(key) = &action {
        let _ = writeln!(stdout, "{key}: {}", storage::fields::options(key));
        if key == "appearance.color_scheme" {
            for scheme in ascii_assets::color_schemes() {
                let _ = writeln!(stdout, "{}", scheme.id);
            }
        }
        return 0;
    }
    if let ConfigAction::Options(field) = action {
        write_config_options(stdout, field, input.prefix);
        return 0;
    }
    if platform.kind() != platform::PlatformKind::Linux
        && matches!(
            action,
            ConfigAction::Set(ConfigUpdate::UpdateMode(_))
                | ConfigAction::Reset(ConfigField::UpdateMode)
        )
    {
        let _ = writeln!(
            stderr,
            "{}",
            input.error(2, &i18n::tr!("launch-linux-only", field = "update-mode"))
        );
        return 1;
    }
    let storage = match config_storage(platform) {
        Ok(storage) => storage,
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: {error}");
            return 1;
        }
    };

    let mut config = match load_or_default_config(&storage) {
        Ok(config) => config,
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: could not load config: {error}");
            return 1;
        }
    };

    if matches!(action, ConfigAction::FieldGet(_) | ConfigAction::Get(_)) {
        match profile_appearance(platform, &storage, None) {
            Ok(Some(appearance)) => config.appearance = appearance,
            Ok(None) => {}
            Err(e) => {
                let _ = writeln!(stderr, "{e}");
                return 1;
            }
        }
    }
    match &action {
        ConfigAction::FieldGet(key) => {
            let _ = writeln!(
                stdout,
                "{key} = {}{}",
                display_value(&config, key),
                lock_note(key)
            );
            return 0;
        }
        ConfigAction::FieldSet(key, _) | ConfigAction::FieldReset(key) => {
            if key == "linux_update_mode" && platform.kind() != platform::PlatformKind::Linux {
                let _ = writeln!(
                    stderr,
                    "{}",
                    input.error(2, &i18n::tr!("launch-linux-only", field = key.as_str()))
                );
                return 1;
            }
            let value = match &action {
                ConfigAction::FieldSet(_, v) => Some(v.as_str()),
                _ => None,
            };
            if let Err(e) = change_field(&mut config, key, value) {
                let index = if value.is_some() && !storage::fields::locked(key) {
                    3
                } else {
                    2
                };
                let _ = writeln!(stderr, "{}", input.error(index, &e));
                return 1;
            }
            return save_config(platform, &storage, key, &config, stdout, stderr);
        }
        _ => {}
    }
    let action = if let ConfigAction::Reset(field) = action {
        if let Err(error) = change_field(&mut config, field_key(field), None) {
            let _ = writeln!(stderr, "{}", input.error(2, &error));
            return 1;
        }
        return save_config(
            platform,
            &storage,
            field_key(field),
            &config,
            stdout,
            stderr,
        );
    } else {
        action
    };
    match action {
        ConfigAction::FieldGet(_)
        | ConfigAction::FieldSet(_, _)
        | ConfigAction::FieldReset(_)
        | ConfigAction::FieldOptions(_)
        | ConfigAction::Options(_)
        | ConfigAction::Reset(_) => unreachable!(),
        ConfigAction::Get(field) => {
            write_config_value(stdout, &config, field);
            if let Some(field) = field
                && storage::fields::locked(field_key(field))
            {
                let _ = writeln!(stdout, "{}", i18n::tr!("launch-locked"));
            }
            0
        }
        ConfigAction::Set(update) => match apply_config_update(&mut config, update) {
            Ok((key, message)) => {
                let code = save_config(platform, &storage, key, &config, stdout, stderr);
                if code == 0 {
                    let _ = writeln!(stdout, "{message}");
                }
                code
            }
            Err(error) => {
                let index = if storage::fields::locked(storage::fields::canonical(&input.args[2])) {
                    2
                } else {
                    3
                };
                let _ = writeln!(stderr, "{}", input.error(index, &error));
                1
            }
        },
    }
}

pub(crate) fn config_storage(platform: &dyn Platform) -> Result<StorageManager, String> {
    platform
        .app_paths()
        .map(|paths| StorageManager::from_layout(StorageLayout::from_app_paths(&paths)))
        .map_err(|error| error.to_string())
}

pub(crate) fn profile_appearance(
    platform: &dyn Platform,
    storage: &StorageManager,
    username: Option<String>,
) -> Result<Option<storage::AppearanceConfig>, String> {
    if !storage.layout().profiles_path.exists() {
        return Ok(None);
    }
    let user = username
        .or_else(|| platform::LaunchOptions::current().user.clone())
        .map(Ok)
        .unwrap_or_else(|| platform.current_username())
        .map_err(|e| e.to_string())?;
    storage
        .load_profile(&user)
        .map(|profile| profile.map(|profile| profile.appearance))
        .map_err(|e| e.to_string())
}

pub(crate) fn load_or_default_config(storage: &StorageManager) -> Result<StorageConfig, String> {
    if storage.layout().config_path.exists() || platform::LaunchOptions::current().config.is_some()
    {
        storage.load_config().map_err(|error| error.to_string())
    } else {
        Ok(StorageConfig::default())
    }
}

fn write_config_value(output: &mut impl Write, config: &StorageConfig, field: Option<ConfigField>) {
    match field {
        Some(ConfigField::AutomationEnabled) => {
            let _ = writeln!(output, "automation.enabled = {}", config.automation.enabled);
        }
        Some(ConfigField::Theme) => {
            let _ = writeln!(output, "theme = {}", config.theme);
            write_theme_summary(output, config);
        }
        Some(ConfigField::BorderShape) => {
            let _ = writeln!(
                output,
                "border-shape = {}",
                border_shape_name(config.appearance.border_shape)
            );
        }
        Some(ConfigField::BorderColor) => {
            let _ = writeln!(output, "border-color = {}", config.appearance.border_color);
        }
        Some(ConfigField::AccentColor) => {
            let _ = writeln!(output, "accent-color = {}", config.appearance.accent_color);
        }
        Some(ConfigField::Language) => {
            let _ = writeln!(output, "language = {}", config.language);
        }
        Some(ConfigField::Timezone) => {
            let _ = writeln!(output, "timezone = {}", config.timezone);
        }
        Some(ConfigField::Address) => {
            let _ = writeln!(output, "address = {}", config_address_summary(config));
        }
        Some(ConfigField::IconMode) => {
            let _ = writeln!(
                output,
                "icon-mode = {}",
                match config.appearance.icon_display_mode {
                    storage::IconDisplayMode::Ascii => "ascii",
                    storage::IconDisplayMode::Image => "image",
                }
            );
        }
        Some(ConfigField::Motion) => {
            let _ = writeln!(
                output,
                "motion = {}",
                match config.appearance.motion_preference {
                    storage::MotionPreference::Full => "full",
                    storage::MotionPreference::Reduced => "reduced",
                }
            );
        }
        Some(ConfigField::AnimationSpeed) => {
            let _ = writeln!(
                output,
                "animation-speed = {}",
                config.appearance.animation_speed_percent
            );
        }
        Some(ConfigField::WeatherLocation) => {
            let _ = writeln!(
                output,
                "weather-location = {}",
                config.weather_location.as_deref().unwrap_or("auto")
            );
        }
        Some(ConfigField::UpdateMode) => {
            let _ = writeln!(
                output,
                "update-mode = {} (Linux)",
                match config.linux_update_mode {
                    storage::LinuxUpdateMode::Release => "release",
                    storage::LinuxUpdateMode::Beta => "beta",
                }
            );
        }
        None => {
            for key in storage::fields::fields() {
                let _ = writeln!(
                    output,
                    "{key} = {}{}",
                    display_value(config, key),
                    lock_note(key)
                );
            }
            for field in [
                ConfigField::IconMode,
                ConfigField::Motion,
                ConfigField::AnimationSpeed,
                ConfigField::WeatherLocation,
                ConfigField::UpdateMode,
            ] {
                write_config_value(output, config, Some(field));
            }
            write_theme_summary(output, config);
            let _ = writeln!(output, "address = {}", config_address_summary(config));
        }
    }
}

fn field_key(field: ConfigField) -> &'static str {
    match field {
        ConfigField::AutomationEnabled => "automation.enabled",
        ConfigField::Theme => "theme",
        ConfigField::BorderShape => "appearance.border_shape",
        ConfigField::BorderColor => "appearance.border_color",
        ConfigField::AccentColor => "appearance.accent_color",
        ConfigField::Language => "language",
        ConfigField::Timezone => "timezone",
        ConfigField::Address => "timezone",
        ConfigField::IconMode => "appearance.icon_display_mode",
        ConfigField::Motion => "appearance.motion_preference",
        ConfigField::AnimationSpeed => "appearance.animation_speed_percent",
        ConfigField::WeatherLocation => "weather_location",
        ConfigField::UpdateMode => "linux_update_mode",
    }
}

fn change_field(config: &mut StorageConfig, key: &str, value: Option<&str>) -> Result<(), String> {
    if storage::fields::locked(key) {
        return Err(i18n::tr!("launch-locked"));
    }
    // TOML and serde errors can include the raw value. Supply the field's usage instead.
    value
        .map(|text| crate::normalize_setting_value(key, text))
        .transpose()
        .and_then(|input| storage::fields::set(config, key, input.as_deref()))
        .map_err(|_| i18n::tr!("launch-invalid-setting", field = key))
}

fn apply_config_update(
    config: &mut StorageConfig,
    update: ConfigUpdate,
) -> Result<(&'static str, String), String> {
    let (field, raw) = match update {
        ConfigUpdate::AutomationEnabled(raw) => (ConfigField::AutomationEnabled, raw),
        ConfigUpdate::BorderShape(raw) => (ConfigField::BorderShape, raw),
        ConfigUpdate::Language(raw) => (ConfigField::Language, raw),
        ConfigUpdate::Timezone(raw) => (ConfigField::Timezone, raw),
        ConfigUpdate::Address(raw) => (ConfigField::Address, raw),
        ConfigUpdate::IconMode(raw) => (ConfigField::IconMode, raw),
        ConfigUpdate::Motion(raw) => (ConfigField::Motion, raw),
        ConfigUpdate::AnimationSpeed(raw) => (ConfigField::AnimationSpeed, raw),
        ConfigUpdate::WeatherLocation(raw) => (ConfigField::WeatherLocation, raw),
        ConfigUpdate::UpdateMode(raw) => (ConfigField::UpdateMode, raw),
    };
    let key = field_key(field);
    change_field(config, key, Some(&raw))?;
    Ok((
        key,
        match field {
            ConfigField::Address => format!("Updated address: {}", config_address_summary(config)),
            ConfigField::BorderShape => format!(
                "Updated border shape: {}",
                border_shape_name(config.appearance.border_shape)
            ),
            _ => format!("{key} = {}", display_value(config, key)),
        },
    ))
}

fn lock_note(key: &str) -> String {
    if storage::fields::locked(key) {
        format!(" ({})", i18n::tr!("launch-locked"))
    } else {
        String::new()
    }
}

fn display_value(config: &StorageConfig, key: &str) -> String {
    let tree = storage::fields::values(config);
    match storage::fields::at(&tree, key) {
        None | Some(serde_json::Value::Null) => String::from("—"),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(value) => {
            toml::Value::try_from(value).map_or_else(|_| value.to_string(), |v| v.to_string())
        }
    }
}

fn write_theme_summary(output: &mut impl Write, config: &StorageConfig) {
    let _ = writeln!(
        output,
        "border-shape = {}",
        border_shape_name(config.appearance.border_shape)
    );
    let _ = writeln!(output, "border-color = {}", config.appearance.border_color);
    let _ = writeln!(output, "accent-color = {}", config.appearance.accent_color);
}

const fn border_shape_name(border_shape: BorderShape) -> &'static str {
    match border_shape {
        BorderShape::Rounded => "rounded",
        BorderShape::Square => "square",
    }
}

fn config_address_summary(config: &StorageConfig) -> String {
    tundra_sdk::wizard::setup_timezone_options()
        .into_iter()
        .find(|timezone| timezone.id == config.timezone)
        .map(|timezone| timezone_summary(&timezone))
        .unwrap_or_else(|| format!("unmapped timezone ({})", config.timezone))
}

fn timezone_summary(timezone: &tundra_sdk::wizard::SetupTimezoneOption) -> String {
    format!(
        "{} ({}, {:.4}, {:.4})",
        timezone.label, timezone.id, timezone.latitude, timezone.longitude
    )
}

fn save_config(
    platform: &dyn Platform,
    storage: &StorageManager,
    key: &str,
    config: &StorageConfig,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let result = platform::LaunchOptions::current()
        .user
        .clone()
        .map(Ok)
        .unwrap_or_else(|| platform.current_username())
        .map_err(|e| e.to_string())
        .and_then(|user| {
            storage
                .save_user_config_field(&user, key, config)
                .map_err(|e| e.to_string())
        });
    match result {
        Ok(()) => {
            let _ = writeln!(stdout, "{}", i18n::tr!("startup-brand-config-saved"));
            0
        }
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: could not save config: {error}");
            1
        }
    }
}

pub(crate) fn value_choices(field: &str) -> &'static [&'static str] {
    match storage::fields::canonical(field) {
        "automation.enabled" => &["true", "false"],
        "appearance.border_shape" => &["rounded", "square"],
        "appearance.icon_display_mode" => &["ascii", "image"],
        "appearance.motion_preference" => &["full", "reduced"],
        "appearance.animation_speed_percent" => &["50", "75", "100", "125", "150", "175", "200"],
        "linux_update_mode" => &["release", "beta"],
        _ => &[],
    }
}

pub(crate) fn value_help(field: &str, prefix: &str) -> String {
    match storage::fields::canonical(field) {
        "language" => i18n::tr!("cli-value-language", prefix = prefix),
        "timezone" => i18n::tr!("cli-value-timezone", prefix = prefix),
        "weather_location" => i18n::tr!("cli-value-weather"),
        "linux_update_mode" => i18n::tr!(
            "cli-value-update",
            choices = value_choices(field).join(", ")
        ),
        "appearance.animation_speed_percent" => {
            i18n::tr!("cli-value-speed", choices = value_choices(field).join(", "))
        }
        "appearance.color_scheme" => ascii_assets::color_schemes()
            .iter()
            .map(|scheme| scheme.id.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        key if !value_choices(key).is_empty() => value_choices(key).join(" | "),
        key => storage::fields::options(key),
    }
}

fn write_config_options(output: &mut impl Write, field: Option<ConfigField>, prefix: &str) {
    match field {
        Some(ConfigField::Language) => {
            let catalog = ascii_assets::asset_root_for_recovery_from_env_or_current_exe()
                .ok()
                .and_then(|root| i18n::LanguageCatalog::discover(&root).ok())
                .unwrap_or_else(i18n::LanguageCatalog::built_in);
            for option in catalog.options() {
                let _ = writeln!(output, "{}  {}", option.code, option.native_name);
            }
        }
        Some(ConfigField::Timezone | ConfigField::Address) => {
            for option in tundra_sdk::wizard::setup_timezone_options() {
                let _ = writeln!(output, "{}  {}", option.id, option.label);
            }
        }
        Some(field) => {
            let values = match field {
                ConfigField::BorderColor | ConfigField::AccentColor => {
                    i18n::tr!("cli-value-read-only")
                }
                ConfigField::AutomationEnabled
                | ConfigField::BorderShape
                | ConfigField::IconMode
                | ConfigField::Motion => value_choices(field_key(field)).join(", "),
                _ => value_help(field_key(field), prefix),
            };
            let _ = writeln!(output, "{values}");
        }
        None => {
            let _ = writeln!(
                output,
                "{}",
                crate::cli::help_text::render("config options", prefix)
            );
            for key in storage::fields::fields() {
                let _ = writeln!(output, "{key}: {}", storage::fields::options(&key));
            }
        }
    }
}
