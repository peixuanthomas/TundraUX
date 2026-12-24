//! Dashboard navigation, versioned layout changes and health reports.
use crate::{RequestId, Template, Text};
use std::collections::{BTreeMap, VecDeque};
use std::time::SystemTime;

pub mod diagnostics;
mod layout;
pub mod metrics;
pub mod report;
pub use layout::{
    DashboardLayout, DashboardProfile, LayoutRules, SystemStatusDashboardConfig,
    SystemStatusWidgetKind as Metric, SystemStatusWidgetSize, WidgetPlacement,
};

pub struct DashboardTemplate;

impl Template for DashboardTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressure {
    Low,
    Critical,
    Normal,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    pub pressure: Pressure,
    pub available: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub observed_at: SystemTime,
    pub value: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub cpu: VecDeque<Point>,
    pub memory: VecDeque<Point>,
    pub network_received: VecDeque<Point>,
    pub network_transmitted: VecDeque<Point>,
    pub temperature: VecDeque<Point>,
}

pub struct Reading {
    pub observed_at: SystemTime,
    pub uptime_seconds: Option<u64>,
    pub cpu_percent: Option<f32>,
    pub memory_used_total: Option<(u64, u64)>,
    pub bytes_per_second: Option<(f64, f64)>,
    pub temperatures_celsius: Vec<f32>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Health {
    pub storage: Option<Pressure>,
    pub connected: Option<bool>,
    pub failed: bool,
    pub warned: bool,
    pub stale: bool,
    pub unavailable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Healthy,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SystemStatusProcessSortColumn {
    Pid,
    Name,
    #[default]
    Cpu,
    Memory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemStatusProcessSort {
    pub column: SystemStatusProcessSortColumn,
    pub descending: bool,
}

impl Default for SystemStatusProcessSort {
    fn default() -> Self {
        Self {
            column: SystemStatusProcessSortColumn::Cpu,
            descending: true,
        }
    }
}

impl SystemStatusProcessSort {
    pub fn toggle(&mut self, column: SystemStatusProcessSortColumn) {
        self.descending = if self.column == column {
            !self.descending
        } else {
            matches!(
                column,
                SystemStatusProcessSortColumn::Cpu | SystemStatusProcessSortColumn::Memory
            )
        };
        self.column = column;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    pub severity: Severity,
    pub message: Text,
    pub stale: Option<Text>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    Unsupported,
    Warning,
    Fail,
}

/// Identity of a repair offered by the current authorized scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepairTarget<'a> {
    Directory(&'a std::path::Path),
    Theme(&'a std::path::Path, &'a str),
    Storage(&'a str),
}

pub enum PlacementChange {
    CycleSize,
    Resize(SystemStatusWidgetSize),
    MoveBy {
        columns: i16,
        rows: i16,
    },
    Place {
        expected: SystemStatusDashboardConfig,
        column: u8,
        row: u16,
    },
}

pub enum Event {
    Record(Reading),
    Refresh(u64),
    Refreshed(u64),
    RefreshFailed,
    Include(Metric),
    Exclude(Metric),
    Sample {
        volumes: Option<Vec<Volume>>,
        connected: Option<bool>,
    },
    Reset,
    Open(Metric),
    Back,
    Edit {
        revision: Option<u64>,
        dashboard: SystemStatusDashboardConfig,
    },
    Arrange {
        profile: DashboardProfile,
        metric: Metric,
        change: PlacementChange,
    },
    Cancel,
    Discard,
    Continue,
    Save,
    Saved(RequestId, Result<Option<u64>, Text>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Refresh,
    Alert {
        key: String,
        message: Text,
        critical: bool,
    },
    Resolve(String),
    Save {
        request: RequestId,
        revision: Option<u64>,
        dashboard: SystemStatusDashboardConfig,
    },
    Status(Text),
    Error(Text),
}

pub struct Page<'a> {
    pub metrics: &'a [Metric],
    pub assess: fn(Health) -> Assessment,
    pub refresh_revision: Option<u64>,
    pub history: &'a History,
    pub draft: Option<&'a SystemStatusDashboardConfig>,
    pub sizes: &'a [SystemStatusWidgetSize],
    pub dirty: bool,
    pub overview: &'a [Metric],
    pub detail: Option<Metric>,
    pub editing: bool,
    pub can_save: bool,
    pub confirm_discard: bool,
    pub saving: bool,
    pub storage_alerts: &'a BTreeMap<String, Pressure>,
    pub network: Option<bool>,
}
