use crate::{Record, Text};
use std::collections::BTreeMap;

/// Start at one and increase per application instance. Cancellation reuses the original ID.
pub type RequestId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageScope {
    Installed,
    Updates,
    Search,
    Sources,
    Conflicts,
    Status,
}

/// Package page rules used by a native package service adapter.
pub struct PackageRules {
    pub scope_id: fn(PackageScope) -> &'static str,
    pub available: fn(PackageOperation, PackageScope) -> bool,
    pub label: fn(PackageOperation, &str) -> Text,
    pub target_label: fn(&str, &str) -> String,
    pub message: fn(PackageServiceMessage) -> Text,
}

#[derive(Clone, Copy)]
pub enum PackageServiceMessage {
    MissingDetails,
    InvalidSelection,
    OperationUnavailable,
    NoUpdates,
    DangerousOperation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageOperation {
    Install,
    Remove,
    Upgrade,
    UpgradeAll,
    RefreshSources,
    CheckDatabase,
    ConfigurePending,
    RepairDependencies,
    AddSource,
    EditSource,
    EnableSource,
    DisableSource,
    RemoveSource,
    CompareConfig,
}

impl PackageOperation {
    pub fn global(self) -> bool {
        matches!(
            self,
            Self::UpgradeAll
                | Self::RefreshSources
                | Self::CheckDatabase
                | Self::ConfigurePending
                | Self::RepairDependencies
                | Self::AddSource
        )
    }

    pub fn configuration(self) -> bool {
        matches!(
            self,
            Self::AddSource
                | Self::EditSource
                | Self::EnableSource
                | Self::DisableSource
                | Self::RemoveSource
                | Self::CompareConfig
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capability {
    pub operation: PackageOperation,
    pub label: Text,
    pub disabled: Option<Text>,
    pub dangerous: bool,
    pub batch: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackageList {
    /// Empty for already normalized records. Native services pass their backend and original fields.
    pub backend: String,
    pub columns: Vec<String>,
    pub rows: Vec<Record>,
    pub actions: BTreeMap<String, Vec<Capability>>,
    pub global: Vec<Capability>,
    pub maintenance: Vec<PackageScope>,
    pub installed: Vec<String>,
    pub notices: Vec<Text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemRequest {
    List {
        scope: PackageScope,
        filter: String,
    },
    Details {
        scope: PackageScope,
        target: String,
    },
    Execute {
        list: RequestId,
        operation: PackageOperation,
        targets: Vec<String>,
    },
    LauncherCommands {
        target: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceResult {
    List(PackageList),
    Details(Record),
    LauncherCommands(Vec<String>),
    Progress(Text),
    Completed(Text),
    ConfigurationOpened,
    Cancelled,
    Denied(Text),
    Failed(Text),
    Unknown(Text),
}
