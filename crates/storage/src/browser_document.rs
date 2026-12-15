use crate::{SCHEMA_VERSION, StorageError, StorageManager, schema};
use platform::DocumentFingerprint;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const DOCUMENT: &str = "browser";
const HISTORY_LIMIT: usize = 500;
const DOWNLOAD_LIMIT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    DuckDuckGo,
    Bing,
    #[default]
    Google,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserData {
    pub bookmarks: Vec<Bookmark>,
    /// Latest visit first. Only the first 500 visits are kept.
    pub history: Vec<Bookmark>,
    /// Only published files are recorded, never temporary paths or signed source URLs.
    #[serde(default)]
    pub downloads: Vec<PathBuf>,
    /// None follows the effective icon mode, even after a history or bookmark save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<bool>,
    #[serde(default)]
    pub search_engine: SearchEngine,
    #[serde(default)]
    pub restore_tabs: bool,
    /// Web addresses in tab order when the browser window closed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last_tabs: Vec<String>,
}

impl BrowserData {
    pub fn record_download(&mut self, path: &Path) {
        if path.is_absolute() && path.to_str().is_some() {
            self.downloads.retain(|saved| saved != path);
            self.downloads.insert(0, path.to_owned());
            self.downloads.truncate(DOWNLOAD_LIMIT);
        }
    }

    fn limit_records(&mut self) {
        if !self.restore_tabs {
            self.last_tabs.clear();
        }
        self.history.truncate(HISTORY_LIMIT);
        self.downloads.retain(|path| path.is_absolute());
        self.downloads.truncate(DOWNLOAD_LIMIT);
    }
}

#[derive(Serialize, Deserialize)]
struct BrowserDocument {
    schema_version: u32,
    #[serde(default)]
    view_selected: bool,
    data: BrowserData,
}

fn platform_error(error: impl ToString) -> StorageError {
    StorageError::Platform {
        message: error.to_string(),
    }
}

fn read(path: &Path) -> Result<(BrowserData, Option<DocumentFingerprint>), StorageError> {
    platform::validate_no_follow_path(path, false).map_err(platform_error)?;
    if !path.try_exists().map_err(platform_error)? {
        return Ok((BrowserData::default(), None));
    }
    let file = platform::read_document_bytes_limited(path, platform::MAX_DOCUMENT_BYTES)
        .map_err(platform_error)?;
    let mut document: BrowserDocument =
        serde_json::from_slice(&file.bytes).map_err(|error| StorageError::JsonDeserialize {
            document: DOCUMENT,
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    schema::ensure_supported_schema(DOCUMENT, path, document.schema_version)?;
    // Older versions wrote false even when the only change was a history entry.
    if !document.view_selected && document.data.graphics == Some(false) {
        document.data.graphics = None;
    }
    document.data.limit_records();
    Ok((document.data, Some(file.fingerprint)))
}

impl StorageManager {
    /// Private browser profile and temporary downloads for this account.
    pub fn browser_profile(&self, user_id: &str) -> PathBuf {
        let key = Sha256::digest(user_id.as_bytes());
        self.layout.data_path.join(format!("browser-{key:x}"))
    }

    fn browser_record(&self, user_id: &str) -> PathBuf {
        self.browser_profile(user_id).with_extension("v1.json")
    }

    pub fn load_browser_data(&self, user_id: &str) -> Result<BrowserData, StorageError> {
        read(&self.browser_record(user_id)).map(|(data, _)| data)
    }

    /// Remove only this account's private profile and record after explicit confirmation.
    pub fn delete_browser_data(&self, user_id: &str) -> Result<(), StorageError> {
        fn present(path: &Path, expected: fn(&fs::Metadata) -> bool) -> Result<bool, StorageError> {
            platform::validate_no_follow_path(path, false).map_err(platform_error)?;
            match fs::symlink_metadata(path) {
                Ok(meta) if expected(&meta) => Ok(true),
                Ok(_) => Err(platform_error(io::Error::from(io::ErrorKind::InvalidInput))),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(platform_error(error)),
            }
        }

        // Validate both paths before removing either. A damaged record need not be parsed.
        let profile = self.browser_profile(user_id);
        let record = self.browser_record(user_id);
        let has_profile = present(&profile, fs::Metadata::is_dir)?;
        let has_record = present(&record, fs::Metadata::is_file)?;
        if has_profile {
            fs::remove_dir_all(profile).map_err(platform_error)?;
        }
        if has_record {
            fs::remove_file(record).map_err(platform_error)?;
        }
        Ok(())
    }

    pub fn save_browser_data(&self, user_id: &str, data: &BrowserData) -> Result<(), StorageError> {
        let path = self.browser_record(user_id);
        let (_, expected) = read(&path)?;
        let mut document = BrowserDocument {
            schema_version: SCHEMA_VERSION,
            view_selected: data.graphics.is_some(),
            data: data.clone(),
        };
        document.data.limit_records();
        let bytes = serde_json::to_vec(&document).map_err(|error| StorageError::JsonSerialize {
            document: DOCUMENT,
            message: error.to_string(),
        })?;
        platform::atomic_write_document_if_unchanged(&path, &bytes, expected)
            .map_err(platform_error)?;
        Ok(())
    }
}
