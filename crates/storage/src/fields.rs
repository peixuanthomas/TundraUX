//! Field names and values shared by the CLI and per-run configuration.
use crate::StorageConfig;
use serde_json::{Value, json};

pub fn canonical(name: &str) -> &str {
    match name {
        "border-shape" | "border_shape" => "appearance.border_shape",
        "border-color" | "border_color" => "appearance.border_color",
        "accent-color" | "accent_color" => "appearance.accent_color",
        "locale" => "language",
        "timezone" | "time-zone" | "tz" | "address" | "location" => "timezone",
        "icon-mode" | "icon_mode" => "appearance.icon_display_mode",
        "motion" => "appearance.motion_preference",
        "animation-speed" | "animation_speed" => "appearance.animation_speed_percent",
        "weather-location" => "weather_location",
        "update-mode" | "update_mode" => "linux_update_mode",
        other => other,
    }
}

pub fn values(config: &StorageConfig) -> Value {
    let mut tree = json!(config);
    tree["appearance"]["animation_timings"] = json!(config.appearance.animation_timings);
    tree["appearance"]["color_scheme"] = json!(config.appearance.color_scheme);
    tree["time_sync"]["server_url"] = json!(config.time_sync.server_url);
    tree["editor"]["explorer_open_extensions"] = json!(config.editor.explorer_open_extensions);
    tree["file_associations"] = json!(config.file_associations);
    tree["weather_location"] = json!(config.weather_location);
    tree
}

pub(crate) fn parts(path: &str) -> Vec<&str> {
    if let Some(key) = path.strip_prefix("shortcuts.") {
        vec!["shortcuts", key]
    } else {
        path.split('.').collect()
    }
}

pub fn at<'a>(tree: &'a Value, path: &str) -> Option<&'a Value> {
    parts(path).into_iter().try_fold(tree, |v, key| v.get(key))
}

pub(crate) fn put(tree: &mut Value, path: &str, value: Option<&Value>) {
    let keys = parts(path);
    let (last, parent) = keys.split_last().expect("nonempty path");
    let mut node = tree;
    for key in parent {
        if value.is_none() && node.get(*key).is_none() {
            return;
        }
        node = &mut node[*key];
    }
    if let Some(value) = value {
        node[*last] = value.clone();
    } else if let Some(table) = node.as_object_mut() {
        table.remove(*last);
    }
}

pub fn fields() -> &'static [String] {
    static LIST: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        fn visit(prefix: &str, value: &Value, keys: &mut Vec<String>) {
            if let Some(table) = value
                .as_object()
                .filter(|_| !matches!(prefix, "shortcuts" | "file_associations"))
            {
                for (key, val) in table {
                    let key = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    if !matches!(
                        key.as_str(),
                        "schema_version" | "editor.explorer_open_extensions_version"
                    ) {
                        visit(&key, val, keys);
                    }
                }
            } else {
                keys.push(prefix.into());
            }
        }
        let mut keys = Vec::new();
        visit("", &values(&StorageConfig::default()), &mut keys);
        keys
    });
    &LIST
}

pub fn supported(key: &str) -> bool {
    key.strip_prefix("shortcuts.")
        .is_some_and(|name| !name.is_empty())
        || fields().iter().any(|field| field == key)
}

pub fn options(key: &str) -> String {
    let choices = match key {
        "auto_admin" => "automatic | manual | deny",
        "linux_update_mode" => "release | beta",
        "top_bar.status_alignment" => "left | center | right",
        "time_sync.source" => "network_server | operating_system",
        "appearance.color_mode" => "full | classic",
        "appearance.border_shape" => "rounded | square",
        "appearance.icon_display_mode" => "ascii | image",
        "appearance.motion_preference" => "full | reduced",
        "appearance.animation_speed_percent" => "50 | 75 | 100 | 125 | 150 | 175 | 200",
        "appearance.accent_color" | "appearance.border_color" => "color name | #RRGGBB",
        "command_line.shell" | "command_line.launcher_shell" => {
            if cfg!(windows) {
                "default | cmd | powershell | pwsh"
            } else {
                "default | sh | bash | zsh | fish"
            }
        }
        "explorer.size_format" => "human_binary | bytes",
        "explorer.date_zone" => "configured_timezone | utc",
        "explorer.sort_field" => "name | type | size | modified",
        "explorer.sort_direction" => "ascending | descending",
        "file_associations" => {
            r#"{ "d.ts" = "editor", htm = "html", wav = "music", zip = "archive", pdf = "system_default", mp3 = { command = "mpv {file}" } }"#
        }
        _ => "",
    };
    let defaults = values(&StorageConfig::default());
    let kind = match at(&defaults, key) {
        Some(Value::Bool(_)) => "bool (true | false)",
        Some(Value::Number(_)) => "integer",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "table",
        _ => "string",
    };
    if choices.is_empty() {
        kind.into()
    } else {
        format!("{kind} ({choices})")
    }
}

pub fn locked(path: &str) -> bool {
    platform::LaunchOptions::current()
        .settings
        .iter()
        .any(|(key, _)| {
            let key = canonical(key);
            key == path
                || key.strip_prefix(path).is_some_and(|s| s.starts_with('.'))
                || path.strip_prefix(key).is_some_and(|s| s.starts_with('.'))
        })
}

pub fn set(config: &mut StorageConfig, name: &str, input: Option<&str>) -> Result<(), String> {
    let key = canonical(name);
    if !supported(key) {
        return Err(i18n::tr!("launch-unknown-setting", field = key));
    }
    let defaults = values(&StorageConfig::default());
    let mut tree = values(config);
    let default = at(&defaults, key);
    let val = if let Some(raw) = input {
        let raw = raw.trim();
        if key == "weather_location" && raw.eq_ignore_ascii_case("auto") {
            Some(Value::Null)
        } else if default.is_none_or(|v| v.is_string() || v.is_null())
            && !raw.starts_with(['"', '\''])
        {
            Some(json!(raw))
        } else {
            let mut table = toml::from_str::<toml::Table>(&format!("value = {raw}"))
                .map_err(|e| e.to_string())?;
            if table.len() != 1 {
                return Err(i18n::tr!("launch-setting-syntax"));
            }
            Some(json!(
                table
                    .remove("value")
                    .ok_or_else(|| i18n::tr!("launch-setting-syntax"))?
            ))
        }
    } else {
        default.cloned()
    };
    put(&mut tree, key, val.as_ref());
    let mut changed: StorageConfig =
        serde_json::from_value(tree).map_err(|e| format!("{key}: {e}"))?;
    changed.normalize_checked()?;
    let normalized = values(&changed);
    if at(&normalized, key) != val.as_ref()
        && !matches!(
            key,
            "language"
                | "file_associations"
                | "appearance.border_color"
                | "appearance.accent_color"
        )
    {
        return Err(i18n::tr!("launch-invalid-setting", field = key));
    }
    validate_choice(&changed, key)?;
    changed.session_revision = config.session_revision;
    changed.session_authorization_revision = config.session_authorization_revision;
    *config = changed;
    Ok(())
}

pub(crate) fn validate_choice(config: &StorageConfig, key: &str) -> Result<(), String> {
    let shell = match key {
        "command_line.shell" => Some(config.command_line.shell),
        "command_line.launcher_shell" => Some(config.command_line.launcher_shell),
        _ => None,
    };
    if shell.is_some_and(|shell| !platform::SystemCommandShell::choices().contains(&shell)) {
        return Err(i18n::tr!("launch-invalid-setting", field = key));
    }
    if key == "appearance.animation_speed_percent"
        && config.appearance.animation_speed_percent % crate::ANIMATION_SPEED_STEP_PERCENT != 0
    {
        return Err(i18n::tr!("launch-invalid-setting", field = key));
    }
    Ok(())
}

pub(crate) fn overlay(config: &mut StorageConfig) -> Result<(), String> {
    for (key, value) in &platform::LaunchOptions::current().settings {
        set(config, key, Some(value))?;
    }
    Ok(())
}
