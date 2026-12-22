#![doc = include_str!("../README.md")]

pub mod diagnostics;
pub use diagnostics::{CheckSummary, diagnostics_summary, repair_plan};
mod help;
pub mod layout;
use layout::Draft;
pub mod metrics;
pub mod report;
pub use help::help;

use std::collections::{BTreeMap, BTreeSet};
use tundra_sdk::dashboard::{
    Assessment, DashboardTemplate, Effect, Event, Health, History, Metric, Page, Point, Pressure,
    Reading, Severity, SystemStatusWidgetSize, Volume,
};
use tundra_sdk::{App, Close, Instance, Launch, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/system-status.ftl"),
    chinese: include_str!("../locales/zh-CN/system-status.ftl"),
};

pub fn create() -> Instance<DashboardTemplate> {
    Instance::new(Dashboard::default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Dashboard {
    history: History,
    uptime_seconds: Option<u64>,
    refresh_revision: Option<u64>,
    storage: BTreeMap<String, Pressure>,
    network: Option<bool>,
    disconnected: bool,
    detail: Option<Metric>,
    draft: Option<Draft>,
    request: RequestId,
}

const NETWORK: &str = "system-status.network";

fn storage_key(id: &str) -> String {
    format!("system-status.storage:{id}")
}

fn metric_label(metric: Metric) -> Text {
    match metric {
        Metric::SystemOverview => msg!("app-system-status-overview").into(),
        Metric::Cpu => msg!("app-system-status-cpu").into(),
        Metric::Memory => msg!("app-system-status-memory").into(),
        Metric::Storage => msg!("app-system-status-storage").into(),
        Metric::Network => msg!("app-system-status-network").into(),
        Metric::Temperature => msg!("app-system-status-temperature").into(),
        Metric::Battery => msg!("app-system-status-battery").into(),
        Metric::UptimeLoad => msg!("app-system-status-uptimeload").into(),
        Metric::TopProcesses => msg!("app-system-status-topprocesses").into(),
        Metric::Diagnostics => msg!("app-system-status-diagnostics").into(),
    }
}

fn assess(health: Health) -> Assessment {
    if health.failed || health.storage == Some(Pressure::Critical) {
        Assessment {
            severity: Severity::Critical,
            message: msg!("app-system-status-needs-attention").into(),
            stale: None,
        }
    } else if health.warned
        || health.storage == Some(Pressure::Low)
        || health.connected == Some(false)
    {
        Assessment {
            severity: Severity::Warning,
            message: msg!("app-system-status-needs-attention").into(),
            stale: None,
        }
    } else if health.stale || health.unavailable {
        Assessment {
            severity: Severity::Warning,
            message: msg!("app-system-status-degraded").into(),
            stale: health.stale.then(|| msg!("app-system-status-stale").into()),
        }
    } else {
        Assessment {
            severity: Severity::Healthy,
            message: msg!("app-system-status-healthy").into(),
            stale: None,
        }
    }
}

impl Dashboard {
    fn record(&mut self, reading: Reading) {
        let at = reading.observed_at;
        let h = &mut self.history;
        for series in [
            &mut h.cpu,
            &mut h.memory,
            &mut h.network_received,
            &mut h.network_transmitted,
            &mut h.temperature,
        ] {
            while series.front().is_some_and(|point| {
                at.duration_since(point.observed_at)
                    .is_ok_and(|age| age > std::time::Duration::from_secs(60))
            }) {
                series.pop_front();
            }
        }
        if reading.uptime_seconds.is_none() || reading.uptime_seconds == self.uptime_seconds {
            return;
        }
        self.uptime_seconds = reading.uptime_seconds;
        let append = |series: &mut std::collections::VecDeque<Point>, value| {
            if series.len() == 60 {
                series.pop_front();
            }
            series.push_back(Point {
                observed_at: at,
                value,
            });
        };
        if let Some(cpu) = reading.cpu_percent {
            append(&mut h.cpu, cpu.round().clamp(0.0, 100.0) as u64);
        }
        if let Some((used, total)) = reading.memory_used_total {
            append(&mut h.memory, metrics::memory_percent(used, total));
        }
        if let Some((received, sent)) = reading.bytes_per_second {
            append(&mut h.network_received, received.max(0.0).round() as u64);
            append(&mut h.network_transmitted, sent.max(0.0).round() as u64);
        }
        if let Some((_, hottest)) = metrics::hottest(reading.temperatures_celsius.into_iter()) {
            append(&mut h.temperature, (hottest.max(0.0) * 10.0).round() as u64);
        }
    }

    fn sample(&mut self, volumes: Option<Vec<Volume>>, connected: Option<bool>) -> Vec<Effect> {
        let mut effects = Vec::new();
        if let Some(volumes) = volumes {
            let present: BTreeSet<_> = volumes.iter().map(|volume| &volume.id).collect();
            self.storage.retain(|id, _| {
                if !present.contains(id) {
                    effects.push(Effect::Resolve(storage_key(id)));
                    return false;
                }
                true
            });
            for volume in volumes {
                let old = self.storage.get(&volume.id);
                let critical = volume.pressure == Pressure::Critical;
                match volume.pressure {
                    Pressure::Normal if old.is_some() => {
                        self.storage.remove(&volume.id);
                        effects.push(Effect::Resolve(storage_key(&volume.id)));
                    }
                    Pressure::Low | Pressure::Critical
                        if old.is_none() || (critical && old == Some(&Pressure::Low)) =>
                    {
                        let available = volume
                            .available
                            .map(Text::from)
                            .unwrap_or_else(|| msg!("app-system-status-unknown").into());
                        effects.push(Effect::Alert {
                            key: storage_key(&volume.id),
                            message: msg!(
                                "app-system-status-free-space",
                                arg1 = &volume.id,
                                available = available
                            )
                            .into(),
                            critical,
                        });
                        self.storage.insert(volume.id, volume.pressure);
                    }
                    _ => {}
                }
            }
        }
        if let Some(online) = connected {
            match self.network.replace(online) {
                Some(true) if !online => {
                    self.disconnected = true;
                    effects.push(Effect::Alert {
                        key: NETWORK.into(),
                        message: msg!("app-system-status-network-connection-was-lost").into(),
                        critical: false,
                    });
                }
                Some(false) if online && self.disconnected => {
                    self.disconnected = false;
                    effects.push(Effect::Resolve(NETWORK.into()));
                }
                _ => {}
            }
        }
        effects
    }
}

impl App<DashboardTemplate> for Dashboard {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Record(reading) => self.record(reading),
            Event::Refresh(revision) if self.refresh_revision.is_none() => {
                self.refresh_revision = Some(revision);
                return vec![Effect::Refresh];
            }
            Event::Refreshed(revision)
                if self.refresh_revision.is_some_and(|old| revision > old) =>
            {
                self.refresh_revision = None;
            }
            Event::RefreshFailed => self.refresh_revision = None,
            Event::Sample { volumes, connected } => return self.sample(volumes, connected),
            Event::Reset => {
                let mut effects: Vec<_> = self
                    .storage
                    .keys()
                    .map(|id| Effect::Resolve(storage_key(id)))
                    .collect();
                if self.disconnected {
                    effects.push(Effect::Resolve(NETWORK.into()));
                }
                *self = Self {
                    request: self.request,
                    ..Default::default()
                };
                return effects;
            }
            Event::Open(metric) => self.detail = Some(metric),
            Event::Back => self.detail = None,
            Event::Edit {
                revision,
                dashboard,
            } if self.detail.is_none() && self.draft.is_none() => {
                self.draft = Some(Draft::new(revision, dashboard));
                return vec![Effect::Status(
                    msg!("app-system-status-editing-dashboard").into(),
                )];
            }
            Event::Include(metric) => {
                if let Some(draft) = self.draft.as_mut()
                    && draft.current.add_widget(metric)
                {
                    return vec![Effect::Status(
                        msg!("app-system-status-added", name = metric_label(metric)).into(),
                    )];
                }
            }
            Event::Exclude(metric) => {
                if let Some(draft) = self.draft.as_mut()
                    && draft.current.remove_widget(metric)
                {
                    return vec![Effect::Status(
                        msg!("app-system-status-removed", name = metric_label(metric)).into(),
                    )];
                }
            }
            Event::Arrange {
                profile,
                metric,
                change,
            } => {
                if let Some(draft) = self.draft.as_mut() {
                    draft.current.arrange(profile, metric, change);
                }
            }
            Event::Cancel if self.draft.as_ref().is_some_and(Draft::dirty) => {
                if let Some(draft) = self.draft.as_mut() {
                    draft.confirm_discard = true;
                }
            }
            Event::Continue => {
                if let Some(draft) = self.draft.as_mut() {
                    draft.confirm_discard = false;
                }
            }
            Event::Discard | Event::Cancel if self.draft.take().is_some() => {
                return vec![Effect::Status(
                    msg!("app-system-status-dashboard-changes-cancelled").into(),
                )];
            }
            Event::Save => {
                if let Some(draft) = self.draft.as_mut()
                    && draft.can_save()
                {
                    self.request += 1;
                    draft.saving = Some(draft.current.clone());
                    return vec![Effect::Save {
                        request: self.request,
                        revision: draft.revision,
                        dashboard: draft.current.clone(),
                    }];
                }
            }
            Event::Saved(id, result) if id == self.request => {
                if let Some(draft) = self.draft.as_mut()
                    && let Some(saved) = draft.saving.take()
                {
                    let revision = match result {
                        Ok(revision) => revision,
                        Err(error) => {
                            return vec![Effect::Error(
                                msg!("app-system-status-save-error", arg1 = error).into(),
                            )];
                        }
                    };
                    if draft.current != saved {
                        draft.baseline = saved;
                        draft.revision = revision.or(draft.revision);
                        return Vec::new();
                    }
                    self.draft = None;
                    return vec![Effect::Status(
                        msg!("app-system-status-saved-dashboard").into(),
                    )];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            metrics: &[
                Metric::SystemOverview,
                Metric::Cpu,
                Metric::Memory,
                Metric::Storage,
                Metric::Network,
                Metric::Temperature,
                Metric::Battery,
                Metric::UptimeLoad,
                Metric::TopProcesses,
                Metric::Diagnostics,
            ],
            assess,
            refresh_revision: self.refresh_revision,
            history: &self.history,
            draft: self.draft.as_ref().map(|draft| &draft.current),
            sizes: &[
                SystemStatusWidgetSize::Small,
                SystemStatusWidgetSize::Wide,
                SystemStatusWidgetSize::Large,
            ],
            dirty: self.draft.as_ref().is_some_and(Draft::dirty),
            overview: &[
                Metric::Cpu,
                Metric::Memory,
                Metric::Storage,
                Metric::Network,
                Metric::Temperature,
                Metric::Battery,
                Metric::UptimeLoad,
                Metric::TopProcesses,
            ],
            detail: self.detail,
            editing: self.draft.is_some(),
            can_save: self.draft.as_ref().is_some_and(Draft::can_save),
            confirm_discard: self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.confirm_discard),
            saving: self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.saving.is_some()),
            storage_alerts: &self.storage,
            network: self.network,
        }
    }

    fn request_close(&mut self) -> Close {
        if self.page().saving {
            Close::Wait
        } else {
            Close::Allow
        }
    }
}
