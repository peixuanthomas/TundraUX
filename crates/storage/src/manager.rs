use std::path::{Path, PathBuf};

use platform::{AppPaths, Platform};
use sha2::{Digest, Sha256};
use workspace_protocol::NativePath;

use crate::clock_document::ClockDocument;
use crate::config_document::StorageConfig;
use crate::descriptors::{CLOCK_DESCRIPTOR, CONFIG_DESCRIPTOR, PROFILES_DESCRIPTOR};
use crate::document_io::{
    load_json_document, load_toml_document, save_json_document, save_toml_document,
};
use crate::error::StorageError;
use crate::layout::StorageLayout;
use crate::profile_document::{ProfilesDocument, UserProfile};
use crate::state_documents::{RecentFilesDocument, SessionsDocument, StateDocument};
use crate::trash_document::TrashDocument;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageManager {
    pub(crate) layout: StorageLayout,
}

impl StorageManager {
    pub fn open(app_paths: AppPaths) -> Result<StorageOpen, StorageError> {
        let layout = StorageLayout::from_app_paths(&app_paths);
        let manager = Self { layout };
        let report = manager.initialize()?;

        Ok(StorageOpen { manager, report })
    }

    pub fn open_from_platform(platform: &dyn Platform) -> Result<StorageOpen, StorageError> {
        let app_paths = platform
            .app_paths()
            .map_err(|error| StorageError::Platform {
                message: error.to_string(),
            })?;

        Self::open(app_paths)
    }

    pub fn from_layout(layout: StorageLayout) -> Self {
        Self { layout }
    }

    pub fn layout(&self) -> &StorageLayout {
        &self.layout
    }

    pub fn load_config(&self) -> Result<StorageConfig, StorageError> {
        if let Some(store) = crate::session_store::session_config_store(&self.layout.config_path) {
            return store.load_config();
        }
        self.load_persisted_config()
    }

    /// Read the selected configuration and apply this process's launch settings.
    pub fn load_persisted_config(&self) -> Result<StorageConfig, StorageError> {
        let mut config: StorageConfig =
            if crate::selected_config::external(&self.layout.config_path) {
                crate::selected_config::SelectedConfig::read(&self.layout.config_path)?.config
            } else {
                load_toml_document(&self.layout.config_path, CONFIG_DESCRIPTOR.name)?
            };
        config.normalize();
        crate::fields::overlay(&mut config).map_err(crate::selected_config::error)?;
        Ok(config)
    }

    pub fn save_user_config_field(
        &self,
        username: &str,
        key: &str,
        config: &StorageConfig,
    ) -> Result<(), StorageError> {
        let path = &self.layout.config_path;
        if !key.starts_with("appearance.")
            || crate::selected_config::external(path)
            || !self.layout.profiles_path.exists()
            || self.load_profile(username)?.is_none()
        {
            return self.save_config_field(key, config);
        }
        let old = self.load_config()?;
        self.save_config_field(key, config)?;
        let values = crate::fields::values(config);
        if let Err(error) = self.update_profile(username, |profile| {
            let mut next = crate::fields::values(&StorageConfig {
                appearance: profile.appearance.clone(),
                ..StorageConfig::default()
            });
            crate::fields::put(&mut next, key, crate::fields::at(&values, key));
            profile.appearance =
                serde_json::from_value(next["appearance"].clone()).expect("typed appearance field");
        }) {
            self.save_config_field(key, &old)?;
            return Err(error);
        }
        Ok(())
    }

    fn save_config_field(&self, key: &str, config: &StorageConfig) -> Result<(), StorageError> {
        let path = &self.layout.config_path;
        if !crate::fields::supported(key) || crate::fields::locked(key) {
            return Err(crate::selected_config::error(i18n::tr!(
                "launch-invalid-setting",
                field = key
            )));
        }
        if crate::selected_config::external(path) {
            return crate::selected_config::SelectedConfig::read(path)?
                .save_field(path, key, config);
        }
        self.save_config(config)
    }

    pub fn save_config(&self, config: &StorageConfig) -> Result<(), StorageError> {
        if let Some(store) = crate::session_store::session_config_store(&self.layout.config_path) {
            return store.save_config(config);
        }
        let path = &self.layout.config_path;
        if crate::selected_config::external(path) {
            let selected = crate::selected_config::SelectedConfig::read(path)?;
            let next = crate::selected_config::saved_config(&selected.config, config)?;
            let previous = selected.config.clone();
            return selected.save(path, &previous, &next);
        }
        let mut config = if !platform::LaunchOptions::current().settings.is_empty() {
            let before = if path.exists() {
                load_toml_document(path, CONFIG_DESCRIPTOR.name)?
            } else {
                StorageConfig::default()
            };
            crate::selected_config::saved_config(&before, config)?
        } else {
            config.clone()
        };
        config.normalize();
        save_toml_document(&self.layout.config_path, CONFIG_DESCRIPTOR.name, &config)
    }

    pub fn commit_session_config(
        &self,
        previous: &StorageConfig,
        next: StorageConfig,
    ) -> Result<StorageConfig, StorageError> {
        let path = &self.layout.config_path;
        if crate::selected_config::external(path) {
            let selected = crate::selected_config::SelectedConfig::read(path)?;
            let filtered = crate::selected_config::saved_config(previous, &next)?;
            selected.save(path, previous, &filtered)?;
            return self.load_config();
        }
        self.save_config(&next)?;
        if platform::LaunchOptions::current().settings.is_empty() {
            Ok(next)
        } else {
            self.load_config()
        }
    }

    pub fn load_profile(&self, username: &str) -> Result<Option<UserProfile>, StorageError> {
        let mut document: ProfilesDocument =
            load_json_document(&self.layout.profiles_path, PROFILES_DESCRIPTOR.name)?;
        document
            .profiles
            .remove(username)
            .map(|mut profile| {
                profile.system_status_dashboard.normalize();
                profile.appearance = crate::selected_config::appearance(
                    &self.layout.config_path,
                    &profile.appearance,
                )?;
                Ok(profile)
            })
            .transpose()
    }

    pub fn update_profile(
        &self,
        username: &str,
        update: impl FnOnce(&mut UserProfile),
    ) -> Result<UserProfile, StorageError> {
        let path = &self.layout.profiles_path;
        let mut document: ProfilesDocument = load_json_document(path, PROFILES_DESCRIPTOR.name)?;
        let profile = document.profiles.entry(username.to_owned()).or_default();
        let config_path = &self.layout.config_path;
        let original = profile.appearance.clone();
        let effective = crate::selected_config::appearance(config_path, &original)?;
        profile.appearance = effective.clone();
        update(profile);
        if crate::selected_config::external(config_path)
            || !platform::LaunchOptions::current().settings.is_empty()
        {
            profile.appearance = crate::selected_config::save_appearance(
                config_path,
                &original,
                &effective,
                &profile.appearance,
            )?;
        }
        profile.system_status_dashboard.normalize();
        let mut saved = profile.clone();
        saved.appearance = crate::selected_config::appearance(config_path, &saved.appearance)?;
        save_json_document(path, PROFILES_DESCRIPTOR.name, &document)?;
        Ok(saved)
    }

    pub fn load_state(&self) -> Result<StateDocument, StorageError> {
        load_json_document(&self.layout.state_path, "state")
    }

    pub fn save_state(&self, state: &StateDocument) -> Result<(), StorageError> {
        save_json_document(&self.layout.state_path, "state", state)
    }

    pub fn load_explorer_directory(&self, user_id: &str) -> Option<PathBuf> {
        let path = self.explorer_directory_record(user_id);
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice::<NativePath>(&bytes)
            .ok()
            .map(|path| path.0)
    }

    pub fn save_explorer_directory(
        &self,
        user_id: &str,
        directory: &Path,
    ) -> Result<(), StorageError> {
        let bytes = serde_json::to_vec(&NativePath(directory.to_path_buf())).map_err(|error| {
            StorageError::JsonSerialize {
                document: "explorer-directory",
                message: error.to_string(),
            }
        })?;
        crate::atomic_write::atomic_write(&self.explorer_directory_record(user_id), &bytes)
    }

    fn explorer_directory_record(&self, user_id: &str) -> PathBuf {
        let user_key = Sha256::digest(user_id.as_bytes());
        self.layout
            .data_path
            .join(format!("explorer-directory-{user_key:x}.json"))
    }

    pub fn load_recent_files(&self) -> Result<RecentFilesDocument, StorageError> {
        load_json_document(&self.layout.recent_files_path, "recent-files")
    }

    pub fn load_recent(&self) -> Result<RecentFilesDocument, StorageError> {
        self.load_recent_files()
    }

    pub fn save_recent_files(
        &self,
        recent_files: &RecentFilesDocument,
    ) -> Result<(), StorageError> {
        save_json_document(&self.layout.recent_files_path, "recent-files", recent_files)
    }

    pub fn save_recent(&self, recent_files: &RecentFilesDocument) -> Result<(), StorageError> {
        self.save_recent_files(recent_files)
    }

    pub fn load_sessions(&self) -> Result<SessionsDocument, StorageError> {
        load_json_document(&self.layout.sessions_path, "sessions")
    }

    pub fn save_sessions(&self, sessions: &SessionsDocument) -> Result<(), StorageError> {
        save_json_document(&self.layout.sessions_path, "sessions", sessions)
    }

    pub fn load_clock(&self) -> Result<ClockDocument, StorageError> {
        load_json_document(&self.layout.clock_path, CLOCK_DESCRIPTOR.name)
    }

    pub fn save_clock(&self, clock: &ClockDocument) -> Result<(), StorageError> {
        save_json_document(&self.layout.clock_path, CLOCK_DESCRIPTOR.name, clock)
    }

    pub fn load_trash(&self) -> Result<TrashDocument, StorageError> {
        load_json_document(&self.layout.trash_manifest_path, "trash")
    }

    pub fn save_trash(&self, trash: &TrashDocument) -> Result<(), StorageError> {
        save_json_document(&self.layout.trash_manifest_path, "trash", trash)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageOpen {
    pub manager: StorageManager,
    pub report: StorageLoadReport,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageLoadReport {
    pub warnings: Vec<String>,
    pub created_files: Vec<PathBuf>,
    pub migrated_files: Vec<PathBuf>,
    pub recovered_files: Vec<RecoveredFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredFile {
    pub original_path: PathBuf,
    pub recovered_path: PathBuf,
}
