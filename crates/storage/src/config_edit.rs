use crate::{StorageConfig, StorageError, fields, schema};
use std::{collections::BTreeSet, path::Path};
use tundra_sdk::associations::normalize_extension;

/// Check an editor draft without saving it or changing the active configuration.
/// Unchanged fields from older files and extensions can survive an unrelated edit.
pub fn validate_config_edit(path: &Path, text: &str) -> Result<StorageConfig, StorageError> {
    let invalid = |message| StorageError::TomlDeserialize {
        document: "config",
        path: path.to_path_buf(),
        message,
    };
    if text.len() as u64 > platform::MAX_DOCUMENT_BYTES {
        return Err(invalid(i18n::tr!(
            "launch-config-too-large",
            limit = platform::MAX_DOCUMENT_BYTES.to_string()
        )));
    }
    // Deserialize from the original text so TOML can point to the exact line and column.
    let parse_error = |error: toml::de::Error| {
        let Some(span) = error.span() else {
            return invalid(error.to_string());
        };
        let before = &text[..text.floor_char_boundary(span.start)];
        let line = before.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count()
            + 1;
        invalid(i18n::tr!(
            "launch-config-parse-error",
            line = line,
            column = column,
            reason = error.message()
        ))
    };
    let mut config: StorageConfig = toml::from_str(text).map_err(parse_error)?;
    schema::ensure_supported_schema("config", path, config.schema_version)?;
    let draft: toml::Value = toml::from_str(text).map_err(parse_error)?;
    let original = platform::read_document_bytes_limited(path, platform::MAX_DOCUMENT_BYTES)
        .ok()
        .and_then(|doc| toml::from_str(std::str::from_utf8(&doc.bytes).ok()?).ok());

    if let Some(before) = &original {
        for (name, _) in &platform::LaunchOptions::current().settings {
            let field = fields::canonical(name);
            if toml_field(before, field) != toml_field(&draft, field) {
                return Err(invalid(i18n::tr!("launch-locked-setting", field = field)));
            }
        }
    }
    config.normalize_checked().map_err(invalid)?;
    check_fields(
        &config,
        "",
        &draft,
        original.as_ref(),
        &fields::values(&config),
    )
    .map_err(invalid)?;
    fields::overlay(&mut config).map_err(invalid)?;
    Ok(config)
}

fn toml_field<'a>(tree: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    fields::parts(key)
        .into_iter()
        .try_fold(tree, |value, part| value.get(part))
}

fn check_fields(
    config: &StorageConfig,
    key: &str,
    draft: &toml::Value,
    original: Option<&toml::Value>,
    normalized: &serde_json::Value,
) -> Result<(), String> {
    // A changed sibling can lower the allowed value of an unchanged numeric field.
    if (original == Some(draft) && !draft.is_integer())
        || matches!(
            key,
            "file_associations" | "editor.explorer_open_extensions_version"
        )
    {
        return Ok(());
    }
    fields::validate_choice(config, key)?;
    let invalid = || i18n::tr!("launch-invalid-setting", field = key);
    match draft {
        toml::Value::Table(table) => {
            for (name, value) in table {
                let field = if key.is_empty() {
                    name.clone()
                } else {
                    format!("{key}.{name}")
                };
                let before = original.and_then(|v| v.get(name));
                if field == "top_bar.show_tasks" {
                    continue;
                }
                let Some(known) = normalized.get(name) else {
                    if before == Some(value) {
                        continue;
                    }
                    return Err(i18n::tr!("launch-unknown-setting", field = field.as_str()));
                };
                check_fields(config, &field, value, before, known)?;
            }
        }
        toml::Value::Array(list) if key == "editor.explorer_open_extensions" => {
            let mut seen = BTreeSet::new();
            if list.len() > crate::MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS
                || list.iter().any(|value| {
                    !value
                        .as_str()
                        .and_then(normalize_extension)
                        .is_some_and(|ext| seen.insert(ext))
                })
            {
                return Err(invalid());
            }
        }
        toml::Value::Array(list) => {
            for (i, value) in list.iter().enumerate() {
                check_fields(
                    config,
                    &format!("{key}[{i}]"),
                    value,
                    original.and_then(|v| v.get(i)),
                    &normalized[i],
                )?;
            }
        }
        toml::Value::Integer(n) if normalized.as_i64() != Some(*n) => return Err(invalid()),
        toml::Value::String(value)
            if key == "language" && i18n::canonicalize_locale(value).is_err() =>
        {
            return Err(invalid());
        }
        toml::Value::String(value)
            if matches!(key, "timezone" | "time_sync.server_url") && value.trim().is_empty() =>
        {
            return Err(invalid());
        }
        _ => {}
    }
    Ok(())
}
