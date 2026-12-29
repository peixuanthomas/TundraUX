use super::{Hello, SessionId, WorkerId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceClientMessage {
    Hello(Hello),
    Request(ServiceRequest),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceHostMessage {
    Welcome { worker: WorkerId },
    Reply(ServiceReply),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceRequest {
    pub id: u64,
    pub operation: ServiceOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceOperation {
    ReadSessionSnapshot {
        released_components: Vec<SessionId>,
    },
    Authorized {
        authorization_revision: u64,
        component: Option<SessionId>,
        operation: Box<ServiceOperation>,
    },
    ReadConfig,
    WriteConfig {
        revision: u64,
        config: Value,
    },
    /// Replace only the active configuration. The server supplies the path.
    WriteConfigDocument {
        revision: u64,
        text: String,
        expected: Value,
    },
    ReadAuthorization,
    WriteAuthorization {
        revision: u64,
        policy: Value,
    },
    ReadHome,
    WriteHome {
        revision: u64,
        update: HomeUpdate,
    },
    ReadProfile,
    WriteProfile {
        revision: u64,
        profile: Value,
    },
    ReadClockProfile,
    WriteClockProfile {
        revision: u64,
        profile: Value,
    },
    ReadClockTime,
    WriteClockTime {
        anchor: Value,
    },
    ReadFileStatus,
    ReadFileOperations,
    UpdateFileOperations {
        operation: Value,
    },
    ReadTextClipboard,
    WriteTextClipboard {
        text: String,
    },
    ReadSystemSnapshot,
    WriteSystemSnapshot {
        snapshot: Value,
    },
    RequestSystemStatus {
        active: Option<bool>,
        refresh: bool,
    },
    ReadSystemStatusRequests,
}

/// The periodic session snapshot never carries native clipboard paths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOperationStatus {
    pub has_clipboard: bool,
    pub can_undo: bool,
    pub busy: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomePreferences {
    pub order: Vec<String>,
    pub shortcuts: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HomeUpdate {
    Order(Vec<String>),
    Shortcuts(Vec<String>),
}

/// One atomic view of the domains this worker is allowed to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceSessionSnapshot {
    pub authorization: ServiceDomain,
    pub config: ServiceDomain,
    pub profile: ServiceDomain,
    pub home: ServiceDomain,
    pub clock_profile: ServiceDomain,
    pub clock_time: ServiceDomain,
    pub files: ServiceDomain,
    pub system: ServiceDomain,
    pub system_requests: ServiceDomain,
}

pub type ServiceDomain = Result<ServiceVersion, ServiceError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceVersion {
    pub revision: u64,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceReply {
    pub id: u64,
    pub result: Result<ServiceValue, ServiceError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceValue {
    Versioned { revision: u64, value: Value },
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceError {
    Conflict,
    Forbidden,
    InvalidRequest,
    Unavailable,
    OperationFailed { message: Value },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NativePath(#[serde(with = "native_path")] pub PathBuf);

/// Encodes native paths losslessly between processes on the same operating system.
pub mod native_path {
    #[cfg(unix)]
    use serde::Serialize;
    use serde::{Deserialize, Deserializer, Serializer};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[cfg(unix)]
    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().serialize(serializer)
    }

    #[cfg(unix)]
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        use std::os::unix::ffi::OsStringExt;
        Vec::<u8>::deserialize(deserializer).map(|bytes| PathBuf::from(OsString::from_vec(bytes)))
    }

    #[cfg(windows)]
    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        use std::os::windows::ffi::OsStrExt;
        serializer.collect_seq(path.as_os_str().encode_wide())
    }

    #[cfg(windows)]
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        use std::os::windows::ffi::OsStringExt;
        Vec::<u16>::deserialize(deserializer)
            .map(|units| PathBuf::from(OsString::from_wide(&units)))
    }
}

/// Serde adapter for a collection of native paths.
pub mod native_paths {
    use super::{NativePath, native_path};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::path::{Path, PathBuf};

    pub fn serialize<S: Serializer>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(transparent)]
        struct Borrowed<'a>(#[serde(with = "native_path")] &'a Path);

        serializer.collect_seq(paths.iter().map(|path| Borrowed(path.as_path())))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<PathBuf>, D::Error> {
        Vec::<NativePath>::deserialize(deserializer)
            .map(|paths| paths.into_iter().map(|path| path.0).collect())
    }
}
