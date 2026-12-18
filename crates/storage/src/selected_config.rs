use crate::{AppearanceConfig, StorageConfig, StorageError, fields};
use platform::{DocumentFingerprint, LaunchOptions};
use serde_json::Value;
use std::path::Path;

pub(crate) fn error(message: impl ToString) -> StorageError {
    StorageError::Platform {
        message: message.to_string(),
    }
}

static EXPLICIT_FIELDS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

pub fn read_selected_file_fields(path: &Path) -> Result<(), StorageError> {
    let selected = SelectedConfig::read(path)?;
    let fields = fields::fields()
        .iter()
        .filter(|key| fields::at(&selected.document, key).is_some())
        .cloned()
        .collect();
    let _ = EXPLICIT_FIELDS.set(fields);
    Ok(())
}

pub fn read_selected_config(path: &Path) -> Result<StorageConfig, StorageError> {
    Ok(SelectedConfig::read(path)?.config)
}

pub fn selected_at_launch(path: &str) -> bool {
    fields::locked(path)
        || EXPLICIT_FIELDS.get().is_some_and(|keys| {
            keys.iter().any(|key| {
                key == path || key.strip_prefix(path).is_some_and(|s| s.starts_with('.'))
            })
        })
}

pub(crate) fn external(path: &Path) -> bool {
    LaunchOptions::current().config.as_deref() == Some(path)
}

pub(crate) struct SelectedConfig {
    document: Value,
    fingerprint: DocumentFingerprint,
    pub config: StorageConfig,
}

impl SelectedConfig {
    pub fn read(path: &Path) -> Result<Self, StorageError> {
        let bytes = platform::read_document_bytes_limited(path, platform::MAX_DOCUMENT_BYTES)
            .map_err(error)?;
        let invalid = |message: String| StorageError::TomlDeserialize {
            document: "config",
            path: path.into(),
            message,
        };
        let text = std::str::from_utf8(&bytes.bytes).map_err(|e| invalid(e.to_string()))?;
        let version = crate::schema::toml_schema_version(text, path, "config")?;
        crate::schema::ensure_supported_schema("config", path, version)?;
        let toml: toml::Value =
            toml::from_str(text).map_err(|e: toml::de::Error| invalid(e.to_string()))?;
        let document = serde_json::to_value(&toml).map_err(|e| invalid(e.to_string()))?;
        let mut config: StorageConfig = toml
            .try_into()
            .map_err(|e: toml::de::Error| invalid(e.to_string()))?;
        config.normalize();
        Ok(Self {
            document,
            fingerprint: bytes.fingerprint,
            config,
        })
    }

    pub fn save_field(
        mut self,
        path: &Path,
        key: &str,
        config: &StorageConfig,
    ) -> Result<(), StorageError> {
        let values = fields::values(config);
        let value = fields::at(&values, key).filter(|v| !v.is_null());
        if fields::at(&self.document, key) != value {
            fields::put(&mut self.document, key, value);
            self.write(path)?;
        }
        Ok(())
    }

    fn write(&self, path: &Path) -> Result<(), StorageError> {
        let text = toml::to_string_pretty(&self.document).map_err(error)?;
        platform::atomic_write_document_if_unchanged(path, text.as_bytes(), Some(self.fingerprint))
            .map_err(error)?;
        Ok(())
    }

    pub fn save(
        mut self,
        path: &Path,
        previous: &StorageConfig,
        next: &StorageConfig,
    ) -> Result<(), StorageError> {
        let before = fields::values(previous);
        let after = fields::values(next);
        if self.patch(&before, &after, "") {
            self.write(path)?;
        }
        Ok(())
    }

    fn patch(&mut self, before: &Value, after: &Value, prefix: &str) -> bool {
        let mut changed = false;
        for key in fields::fields() {
            if !key.starts_with(prefix) {
                continue;
            }
            let new = fields::at(after, &key);
            if fields::at(before, &key) != new {
                fields::put(&mut self.document, &key, new.filter(|v| !v.is_null()));
                changed = true;
            }
        }
        changed
    }
}

pub(crate) fn saved_config(
    previous: &StorageConfig,
    next: &StorageConfig,
) -> Result<StorageConfig, StorageError> {
    let mut tree = fields::values(next);
    let saved = fields::values(previous);
    for (key, _) in &LaunchOptions::current().settings {
        fields::put(&mut tree, key, fields::at(&saved, key));
    }
    let mut config: StorageConfig = serde_json::from_value(tree).map_err(error)?;
    config.normalize();
    Ok(config)
}

pub(crate) fn appearance(
    path: &Path,
    original: &AppearanceConfig,
) -> Result<AppearanceConfig, StorageError> {
    let options = LaunchOptions::current();
    if !external(path) && options.settings.is_empty() {
        return Ok(original.clone());
    }
    let mut config = StorageConfig {
        appearance: original.clone(),
        ..StorageConfig::default()
    };
    if external(path) {
        let selected = SelectedConfig::read(path)?;
        let mut tree = fields::values(&config);
        let values = fields::values(&selected.config);
        for key in fields::fields()
            .iter()
            .filter(|s| s.starts_with("appearance."))
        {
            if fields::at(&selected.document, key).is_some() {
                fields::put(&mut tree, key, fields::at(&values, key));
            }
        }
        config = serde_json::from_value(tree).map_err(error)?;
    }
    for (key, val) in options
        .settings
        .iter()
        .filter(|(key, _)| key.starts_with("appearance."))
    {
        fields::set(&mut config, key, Some(val)).map_err(error)?;
    }
    Ok(config.appearance)
}

pub(crate) fn save_appearance(
    path: &Path,
    original: &AppearanceConfig,
    effective: &AppearanceConfig,
    next: &AppearanceConfig,
) -> Result<AppearanceConfig, StorageError> {
    let config = |app: &AppearanceConfig| StorageConfig {
        appearance: app.clone(),
        ..StorageConfig::default()
    };
    if external(path) {
        let mut selected = SelectedConfig::read(path)?;
        let next = saved_config(&config(effective), &config(next))?;
        if selected.patch(
            &fields::values(&config(effective)),
            &fields::values(&next),
            "appearance.",
        ) {
            selected.write(path)?;
        }
        Ok(original.clone())
    } else {
        Ok(saved_config(&config(original), &config(next))?.appearance)
    }
}
