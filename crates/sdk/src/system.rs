use crate::{Record, Text};
use std::collections::BTreeMap;

/// Start at one and increase per application instance. Cancellation reuses the original ID.
pub type RequestId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageScope {
    Installed,
    Updates,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageOperation {
    Install,
    Remove,
    Upgrade,
    UpgradeAll,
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
    pub columns: Vec<String>,
    pub rows: Vec<Record>,
    pub actions: BTreeMap<String, Vec<Capability>>,
    pub global: Vec<Capability>,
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
    Cancelled,
    Denied(Text),
    Failed(Text),
    Unknown(Text),
}
