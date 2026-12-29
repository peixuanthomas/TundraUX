use super::tasks::EditorSaveTaskRequest;
use crate::session::*;
use crate::session_services::SessionServicesClient;
use workspace_protocol::{ServiceOperation, ServiceValue};

/// Keep the session and authorization that owned this edit when the user pressed Save.
pub(in crate::session) struct ConfigEdit {
    client: Option<Arc<SessionServicesClient>>,
    previous: storage::StorageConfig,
    language: Arc<i18n::LanguageSnapshot>,
    catalog: i18n::LanguageCatalog,
}

impl ShellSession {
    pub(in crate::session) fn is_config_document(&self, path: &std::path::Path) -> bool {
        self.storage_manager
            .as_ref()
            .is_some_and(|manager| manager.layout().config_path == path)
    }

    pub(super) fn config_edit(
        &self,
        path: &std::path::Path,
    ) -> Result<Option<ConfigEdit>, i18n::LocalizedText> {
        if !self.is_config_document(path) {
            return Ok(None);
        }
        if !self.can_change_global_settings() {
            return Err(i18n::msg!("settings-admin-required").into());
        }
        let client = SessionServicesClient::current();
        let previous = match &client {
            Some(client) => {
                client
                    .read_config()
                    .map_err(|error| i18n::LocalizedText::from(error.to_string()))?
                    .1
            }
            None => self.app.storage_config().clone(),
        };
        Ok(Some(ConfigEdit {
            client,
            previous,
            language: self.language.clone(),
            catalog: self.language_catalog.clone(),
        }))
    }

    pub(super) fn refresh_edited_config(&mut self, path: &std::path::Path) {
        if !self.is_config_document(path) {
            return;
        }
        let config = match self.storage_manager.as_ref().unwrap().load_config() {
            Ok(config) => config,
            Err(error) => {
                self.notify_page_error(i18n::msg!(
                    "settings-load-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        if config.language != self.language_code()
            && let Ok((catalog, loaded)) = self.prepare_language(&config.language)
        {
            self.publish_language(catalog, loaded);
        }
        if self.app.storage_config().automation.enabled != config.automation.enabled
            && let (Some(revision), Some(authorization_revision)) = (
                config.session_revision,
                config.session_authorization_revision,
            )
        {
            self.record_automation_commit(workspace_protocol::AutomationCommit {
                enabled: config.automation.enabled,
                revision,
                authorization_revision,
                authorization_session: self.app.auth_session().map(|auth| auth.session_id.clone()),
            });
        }
        self.replace_storage_config(config);
    }
}

impl ConfigEdit {
    pub(super) fn save(
        &self,
        request: &EditorSaveTaskRequest,
    ) -> Result<DocumentFingerprint, EditorSaveTaskError> {
        let _language = i18n::enter_snapshot(self.language.clone());
        let ignored = |reason: String| {
            EditorSaveTaskError::Write(i18n::tr!(
                "settings-invalid-config-ignored",
                reason = reason
            ))
        };
        let expected = request
            .expected
            .ok_or(EditorSaveTaskError::ExternalModification)?;
        let bytes = request
            .snapshot
            .to_bytes()
            .map_err(|e| ignored(e.to_string()))?;
        let text = String::from_utf8(bytes).map_err(|e| ignored(e.to_string()))?;
        let config = storage::validate_config_edit(&request.path, &text).map_err(|e| {
            ignored(match e {
                storage::StorageError::TomlDeserialize { message, .. } => message,
                storage::StorageError::InvalidSchemaVersion {
                    found, supported, ..
                }
                | storage::StorageError::UnsupportedSchema {
                    found, supported, ..
                } => i18n::tr!(
                    "launch-config-schema-error",
                    found = found,
                    supported = supported
                ),
                error => error.to_string(),
            })
        })?;
        if let Some(field) = self.invalid_field(&config) {
            return Err(ignored(i18n::tr!("launch-invalid-setting", field = field)));
        }
        if let Some(client) = &self.client {
            let (Some(revision), Some(authorization)) = (
                self.previous.session_revision,
                self.previous.session_authorization_revision,
            ) else {
                return Err(EditorSaveTaskError::Write(i18n::tr!(
                    "workspace-services-unavailable"
                )));
            };
            let operation = ServiceOperation::WriteConfigDocument {
                revision,
                text,
                expected: serde_json::to_value(expected).map_err(|e| ignored(e.to_string()))?,
            };
            let response = client
                .request(SessionServicesClient::authorized(operation, authorization))
                .map_err(|error| EditorSaveTaskError::Write(error.to_string()))?;
            let ServiceValue::Versioned { value, .. } = response else {
                return Err(EditorSaveTaskError::Write(i18n::tr!(
                    "workspace-services-unavailable"
                )));
            };
            return serde_json::from_value(value)
                .map_err(|error| EditorSaveTaskError::Write(error.to_string()));
        }
        platform::atomic_write_document_if_unchanged(&request.path, text.as_bytes(), Some(expected))
            .map_err(|error| match error {
                platform::DocumentWriteError::ExternalModification { .. } => {
                    EditorSaveTaskError::ExternalModification
                }
                _ => EditorSaveTaskError::Write(error.to_string()),
            })
    }

    fn invalid_field(&self, config: &storage::StorageConfig) -> Option<&'static str> {
        let editor = &config.editor;
        if editor != &self.previous.editor {
            let cursor = super::cursor_preferences(editor);
            if cursor.delay_ms != editor.cursor_acceleration_delay_ms {
                return Some("editor.cursor_acceleration_delay_ms");
            }
            if cursor.ramp_ms != editor.cursor_acceleration_ramp_ms {
                return Some("editor.cursor_acceleration_ramp_ms");
            }
            if cursor.horizontal != editor.cursor_horizontal_max_step {
                return Some("editor.cursor_horizontal_max_step");
            }
            if cursor.vertical != editor.cursor_vertical_max_step {
                return Some("editor.cursor_vertical_max_step");
            }
        }
        if config.timezone != self.previous.timezone
            && config.timezone.parse::<chrono_tz::Tz>().is_err()
        {
            return Some("timezone");
        }
        if config.language != self.previous.language
            && !self
                .catalog
                .options()
                .iter()
                .any(|language| language.code == config.language)
        {
            return Some("language");
        }
        if config.time_sync.server_url != self.previous.time_sync.server_url
            && let Some(url) = &config.time_sync.server_url
            && time::normalize_time_server_url(url).is_err()
        {
            return Some("time_sync.server_url");
        }
        for (key, value, previous) in [
            (
                "weather_location",
                &config.weather_location,
                &self.previous.weather_location,
            ),
            (
                "appearance.color_scheme",
                &config.appearance.color_scheme,
                &self.previous.appearance.color_scheme,
            ),
        ] {
            if value != previous
                && let Some(value) = value
                && crate::normalize_setting_value(key, value).is_err()
            {
                return Some(key);
            }
        }
        None
    }
}
