use super::super::controller::system_status::format_bytes;
use super::super::window_launch::{WindowApplication, WindowOwner};
use super::super::*;

#[cfg(test)]
thread_local! {
    static EXPLORER_FORMATTED_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl ShellSession {
    pub fn to_system_status_view_model(&self) -> Option<ui::SystemStatusViewModel> {
        let _language = i18n::enter_snapshot(self.language.clone());
        use system_services::*;
        let role = self.app.auth_session()?.role;
        if role == UserRole::Guest {
            return None;
        }
        let mut diagnostics = self.to_diagnostics_view_model();
        if let ui::SystemStatusRoute::Detail(detail) = self.pages.system_status.system_status_route
            && let Some(tab) = detail.diagnostics_tab()
        {
            diagnostics.tab = tab;
            diagnostics.sort = self
                .pages
                .common
                .table_sorts
                .get(&format!("diagnostics.{tab:?}"))
                .copied();
        }
        let snapshot = self.app.system_status_snapshot();
        let (storage_state, storage) = match snapshot.map(|s| &s.storage) {
            Some(StorageState::Ready(v)) => (ui::SystemStatusSectionState::Ready, Some(v)),
            Some(StorageState::Stale { last_good, error }) => (
                ui::SystemStatusSectionState::Stale {
                    message: error.clone(),
                },
                Some(last_good),
            ),
            Some(StorageState::Unavailable { reason }) => (
                ui::SystemStatusSectionState::Unavailable {
                    message: reason.clone(),
                },
                None,
            ),
            _ => (ui::SystemStatusSectionState::Loading, None),
        };
        let pressure = storage
            .map(|s| s.overall_pressure)
            .unwrap_or(StoragePressure::Unknown);
        let system_volume =
            storage.and_then(|s| s.system_volume_index.and_then(|i| s.volumes.get(i)));
        let usage = system_volume
            .map(volume_usage)
            .unwrap_or_else(|| i18n::tr!("shell-unknown"));
        let system_volume_used_percentage = system_volume
            .and_then(used_percentage)
            .map(|percentage| percentage.round().clamp(0.0, 100.0) as u8);
        let refreshed = snapshot
            .and_then(successful_system_status_sampled_at)
            .map(format_sample_age)
            .unwrap_or_else(|| i18n::tr!("shell-not-yet"));
        let (network_status, network_tone) = match snapshot.map(|s| &s.network) {
            None | Some(NetworkState::Loading) => (
                i18n::tr!("shell-loading"),
                ui::components::ComponentTone::Muted,
            ),
            Some(NetworkState::Unavailable { .. }) => (
                i18n::tr!("shell-unavailable"),
                ui::components::ComponentTone::Muted,
            ),
            Some(NetworkState::Ready(n)) => (
                if n.has_active_link {
                    i18n::tr!("shell-connected")
                } else {
                    i18n::tr!("shell-disconnected")
                }
                .into(),
                if n.has_active_link {
                    ui::components::ComponentTone::Success
                } else {
                    ui::components::ComponentTone::Warning
                },
            ),
            Some(NetworkState::Stale { last_good, .. }) => (
                i18n::tr!(
                    "shell-arg1-stale",
                    arg1 = if last_good.has_active_link {
                        i18n::tr!("shell-connected")
                    } else {
                        i18n::tr!("shell-disconnected")
                    }
                ),
                ui::components::ComponentTone::Warning,
            ),
        };
        let dashboard = self.to_system_status_dashboard_view_model(
            role,
            snapshot,
            storage,
            &diagnostics,
            &refreshed,
        );
        let (network_state, network) = match snapshot.map(|s| &s.network) {
            Some(NetworkState::Ready(v)) => (ui::SystemStatusSectionState::Ready, Some(v)),
            Some(NetworkState::Stale { last_good, error }) => (
                ui::SystemStatusSectionState::Stale {
                    message: error.clone(),
                },
                Some(last_good),
            ),
            Some(NetworkState::Unavailable { reason }) => (
                ui::SystemStatusSectionState::Unavailable {
                    message: reason.clone(),
                },
                None,
            ),
            _ => (ui::SystemStatusSectionState::Loading, None),
        };
        let fallback_index = storage
            .filter(|s| s.system_volume_source == SystemVolumeSource::FixedVolumeFallback)
            .and_then(|s| s.system_volume_index);
        let usage = if fallback_index.is_some() {
            i18n::tr!(
                "shell-usage-fixed-volume-fallback-source-unknown",
                usage = usage
            )
        } else {
            usage
        };
        let storage_rows = storage
            .map(|s| {
                s.volumes
                    .iter()
                    .enumerate()
                    .map(|(index, v)| ui::StorageVolumeRowViewModel {
                        volume: v.identifier.clone(),
                        kind: storage_kind_label(v.kind),
                        system_volume: if Some(index) == fallback_index {
                            i18n::tr!("shell-fallback-source-unknown")
                        } else if v.is_system {
                            i18n::tr!("shell-yes")
                        } else {
                            i18n::tr!("shell-no")
                        }
                        .into(),
                        access: storage_access_label(v.access),
                        usage: volume_usage(v),
                        used_percentage: used_percentage(v)
                            .map(|p| format!("{p:.1}%"))
                            .unwrap_or_else(|| i18n::tr!("shell-unknown")),
                        pressure: pressure_label(v.pressure).into(),
                        tone: pressure_tone(v.pressure),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let network_io = snapshot.and_then(|snapshot| metric_value(&snapshot.metrics.network_io));
        let network_rows = network
            .map(|n| {
                n.interfaces
                    .iter()
                    .map(|i| {
                        let rates = network_io.and_then(|io| {
                            io.interfaces
                                .iter()
                                .find(|interface| interface.name == i.name)
                        });
                        ui::NetworkInterfaceRowViewModel {
                            name: i.name.clone(),
                            display_name: i.display_name.clone().unwrap_or_default(),
                            kind: network_kind_label(i.kind),
                            link_state: network_link_label(i.link_state),
                            received_rate: rates
                                .map(|rate| format_rate(rate.received_bytes_per_second))
                                .unwrap_or_else(|| i18n::tr!("shell-unavailable")),
                            transmitted_rate: rates
                                .map(|rate| format_rate(rate.transmitted_bytes_per_second))
                                .unwrap_or_else(|| i18n::tr!("shell-unavailable")),
                            addresses: i.addresses.join(", "),
                            tone: if i.link_state == NetworkLinkState::Up {
                                ui::components::ComponentTone::Success
                            } else {
                                ui::components::ComponentTone::Muted
                            },
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut model = ui::SystemStatusViewModel {
            show_title: self.window_owner != WindowOwner::App(WindowApplication::SystemStatus),
            content: ui::SystemStatusContentViewModel::Admin(ui::AdminSystemStatusViewModel {
                overview: ui::SystemStatusOverviewViewModel {
                    storage_status: pressure_label(pressure).into(),
                    storage_tone: pressure_tone(pressure),
                    system_volume_usage: usage,
                    system_volume_used_percentage,
                    network_status,
                    network_tone,
                    active_link_count: network
                        .map(|n| n.active_link_count.to_string())
                        .unwrap_or_else(|| i18n::tr!("shell-unknown")),
                    last_refreshed: refreshed,
                },
                storage_state,
                storage_rows,
                network_state,
                network_rows,
            }),
            diagnostics,
            route: self.pages.system_status.system_status_route,
            dashboard,
            process_sort: self.pages.system_status.system_status_process_sort,
            table_sort: self
                .pages
                .common
                .table_sorts
                .get(&format!(
                    "system-status.{:?}",
                    self.pages.system_status.system_status_route
                ))
                .copied(),
            selected_row: self.pages.system_status.system_status_selected_row,
            scroll_offset: self.pages.system_status.system_status_scroll_offset,
            refreshing: self
                .pages
                .system_status
                .system_status_refresh_requested_revision
                .is_some(),
            feedback: None,
        };
        self.sort_system_status_view_model(&mut model);
        Some(model)
    }

    fn to_system_status_dashboard_view_model(
        &self,
        role: UserRole,
        snapshot: Option<&app::AppSystemStatusSnapshot>,
        storage_snapshot: Option<&system_services::StorageSnapshot>,
        diagnostics: &ui::DiagnosticsViewModel,
        refreshed: &str,
    ) -> ui::SystemStatusDashboardViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let dashboard = self.system_status_dashboard_config();
        let widgets_for = |profile: storage::DashboardProfile| {
            dashboard
                .layout(profile)
                .placements
                .iter()
                .filter(|placement| self.system_status_widget_allowed(placement.kind))
                .map(|placement| {
                    self.to_system_status_widget_view_model(
                        role,
                        placement,
                        snapshot,
                        storage_snapshot,
                        diagnostics,
                        refreshed,
                    )
                })
                .collect::<Vec<_>>()
        };
        let picker = self
            .pages
            .system_status
            .system_status_add_picker
            .as_ref()
            .map(|picker| {
                let items = super::super::controller::system_status::SYSTEM_STATUS_WIDGET_KINDS
                    .iter()
                    .copied()
                    .map(|kind| {
                        let already_added = dashboard.widgets.contains(&kind);
                        let reason = if already_added {
                            Some(i18n::tr!("shell-already-added"))
                        } else {
                            self.system_status_widget_unavailable_reason(kind)
                                .map(|text| text.render_current())
                        };
                        ui::SystemStatusPickerItemViewModel {
                            kind: super::super::controller::system_status::ui_widget_kind(kind),
                            label: super::super::controller::system_status::ui_widget_kind(kind)
                                .label()
                                .to_string(),
                            detail: reason.clone().unwrap_or_default(),
                            enabled: !already_added
                                && reason.is_none()
                                && self.system_status_picker_kind_enabled(kind),
                        }
                    })
                    .collect();
                ui::SystemStatusPickerViewModel {
                    query: picker.query.clone(),
                    editing: picker.editing.clone(),
                    title: i18n::tr!("shell-add-widget"),
                    items,
                    selected: picker.selected,
                }
            });
        let dirty = self.system_status_dashboard_is_dirty();
        let overview_metrics = if self.pages.system_status.system_status_route
            == ui::SystemStatusRoute::Detail(ui::SystemStatusDetail::Overview)
        {
            use storage::SystemStatusWidgetKind as Kind;
            [
                Kind::Cpu,
                Kind::Memory,
                Kind::Storage,
                Kind::Network,
                Kind::Temperature,
                Kind::Battery,
                Kind::UptimeLoad,
                Kind::TopProcesses,
            ]
            .into_iter()
            .map(|kind| {
                let mut metric = self.to_system_status_widget_view_model(
                    role,
                    &storage::WidgetPlacement {
                        kind,
                        size: storage::SystemStatusWidgetSize::Small,
                        column: 0,
                        row: 0,
                    },
                    snapshot,
                    storage_snapshot,
                    diagnostics,
                    refreshed,
                );
                if kind == Kind::Network {
                    metric.secondary = metric
                        .secondary
                        .iter()
                        .flat_map(|line| line.split(" · ").map(str::to_string))
                        .collect();
                }
                metric
            })
            .collect()
        } else {
            Vec::new()
        };
        ui::SystemStatusDashboardViewModel {
            overview_metrics,
            wide_widgets: widgets_for(storage::DashboardProfile::Wide),
            narrow_widgets: widgets_for(storage::DashboardProfile::Narrow),
            selected: self
                .pages
                .system_status
                .system_status_selected_widget
                .map(super::super::controller::system_status::ui_widget_kind),
            focus: self.pages.system_status.system_status_dashboard_focus,
            scroll_row: self.pages.system_status.system_status_dashboard_scroll_row,
            editing: self
                .pages
                .system_status
                .system_status_dashboard_draft
                .is_some(),
            dirty,
            feedback: self
                .pages
                .system_status
                .system_status_dashboard_feedback
                .as_ref()
                .map(i18n::LocalizedText::render_current),
            picker,
            size_picker: self
                .pages
                .system_status
                .system_status_size_picker
                .as_ref()
                .map(|picker| ui::SystemStatusSizePickerViewModel {
                    query: picker.query.clone(),
                    editing: picker.editing.clone(),
                    selected: picker.selected,
                }),
            picker_window_start: self.pages.system_status.system_status_picker_window_start,
            picker_anchor: self
                .pages
                .system_status
                .system_status_add_picker
                .as_ref()
                .and_then(|picker| picker.anchor)
                .or_else(|| {
                    self.pages
                        .system_status
                        .system_status_size_picker
                        .as_ref()
                        .and_then(|picker| picker.anchor)
                }),
            dialog: self
                .pages
                .system_status
                .system_status_discard_dialog
                .then(|| ui::SystemStatusDialogViewModel {
                    title: i18n::tr!("shell-discard-dashboard-changes"),
                    message: i18n::tr!("shell-your-unsaved-widget-layout-changes-will-be-lost"),
                    confirm_label: i18n::tr!("shell-discard"),
                    cancel_label: i18n::tr!("shell-continue-editing"),
                    selected_action: usize::from(
                        !self
                            .pages
                            .system_status
                            .system_status_discard_confirm_selected,
                    ),
                }),
            dragging: None,
            actions: ui::SystemStatusActionState {
                refresh_disabled: self
                    .pages
                    .system_status
                    .system_status_refresh_requested_revision
                    .is_some(),
                edit_disabled: false,
                add_disabled: !self.system_status_has_addable_widget(),
                size_disabled: self
                    .pages
                    .system_status
                    .system_status_selected_widget
                    .is_none(),
                remove_disabled: self
                    .pages
                    .system_status
                    .system_status_selected_widget
                    .is_none(),
                save_disabled: !dirty,
            },
            updated: refreshed.to_string(),
        }
    }

    fn to_system_status_widget_view_model(
        &self,
        role: UserRole,
        placement: &storage::WidgetPlacement,
        snapshot: Option<&app::AppSystemStatusSnapshot>,
        storage_snapshot: Option<&system_services::StorageSnapshot>,
        diagnostics: &ui::DiagnosticsViewModel,
        _refreshed: &str,
    ) -> ui::SystemStatusWidgetViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        use system_services::MetricState;
        use ui::components::ComponentTone;

        let can_view_all = role != UserRole::Guest;
        let metrics = snapshot.map(|snapshot| &snapshot.metrics);
        let kind = super::super::controller::system_status::ui_widget_kind(placement.kind);
        let size = super::super::controller::system_status::ui_widget_size(placement.size);
        let mut model = ui::SystemStatusWidgetViewModel {
            kind,
            size,
            column: u16::from(placement.column),
            row: placement.row,
            state: ui::SystemStatusWidgetState::Loading,
            tone: ComponentTone::Accent,
            primary: String::new(),
            secondary: Vec::new(),
            trend: None,
            progress_percent: None,
            display_basis_points: None,
            bars: Vec::new(),
            compact_rows: Vec::new(),
            openable: self.system_status_widget_detail_allowed(placement.kind),
        };

        match placement.kind {
            storage::SystemStatusWidgetKind::SystemOverview => {
                let failed = diagnostics
                    .checks
                    .iter()
                    .any(|check| check.status == ui::DiagnosticsStatus::Fail);
                let warned = diagnostics
                    .checks
                    .iter()
                    .any(|check| check.status == ui::DiagnosticsStatus::Warning);
                let critical = storage_snapshot.is_some_and(|storage| {
                    storage.overall_pressure == system_services::StoragePressure::Critical
                });
                let low = storage_snapshot.is_some_and(|storage| {
                    storage.overall_pressure == system_services::StoragePressure::Low
                });
                let disconnected = snapshot
                    .and_then(successful_network_snapshot)
                    .is_some_and(|network| !network.has_active_link);
                let stale = snapshot.is_some_and(|snapshot| {
                    matches!(
                        snapshot.storage,
                        system_services::StorageState::Stale { .. }
                    ) || matches!(
                        snapshot.network,
                        system_services::NetworkState::Stale { .. }
                    ) || matches!(snapshot.metrics.identity, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.cpu, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.memory, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.load, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.uptime, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.network_io, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.thermal, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.batteries, MetricState::Stale { .. })
                        || matches!(snapshot.metrics.processes, MetricState::Stale { .. })
                });
                let unavailable = snapshot.is_some_and(|snapshot| {
                    matches!(
                        snapshot.storage,
                        system_services::StorageState::Unavailable { .. }
                    ) || matches!(
                        snapshot.network,
                        system_services::NetworkState::Unavailable { .. }
                    ) || matches!(snapshot.metrics.identity, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.cpu, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.memory, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.load, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.uptime, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.network_io, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.thermal, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.batteries, MetricState::Unavailable { .. })
                        || matches!(snapshot.metrics.processes, MetricState::Unavailable { .. })
                });
                if snapshot.is_none() {
                    model.state = ui::SystemStatusWidgetState::Loading;
                } else if critical || failed {
                    model.state = ui::SystemStatusWidgetState::Ready;
                    model.primary = i18n::tr!("shell-needs-attention");
                    model.tone = ComponentTone::Danger;
                } else if low || disconnected || warned {
                    model.state = ui::SystemStatusWidgetState::Ready;
                    model.primary = i18n::tr!("shell-needs-attention");
                    model.tone = ComponentTone::Warning;
                } else if stale {
                    model.state = ui::SystemStatusWidgetState::Stale {
                        message: i18n::tr!("shell-some-system-data-is-stale"),
                    };
                    model.primary = i18n::tr!("shell-degraded");
                    model.tone = ComponentTone::Warning;
                } else if unavailable {
                    model.state = ui::SystemStatusWidgetState::Ready;
                    model.primary = i18n::tr!("shell-degraded");
                    model.tone = ComponentTone::Warning;
                } else {
                    model.state = ui::SystemStatusWidgetState::Ready;
                    model.primary = i18n::tr!("shell-healthy");
                    model.tone = ComponentTone::Success;
                }
                if let Some(metrics) = metrics {
                    let mut core = Vec::new();
                    if let Some(cpu) = metric_value(&metrics.cpu) {
                        core.push(i18n::tr!(
                            "shell-cpu-arg1",
                            arg1 = format!("{:.0}", cpu.usage_percent)
                        ));
                    }
                    if let Some(memory) = metric_value(&metrics.memory) {
                        core.push(i18n::tr!(
                            "shell-memory-arg1-arg2",
                            arg1 = format_bytes(memory.used_bytes),
                            arg2 = format_bytes(memory.total_bytes)
                        ));
                    }
                    if !core.is_empty() {
                        model.secondary.push(core.join(" · "));
                    }
                }
                let mut subsystem = Vec::new();
                if let Some(storage) = storage_snapshot {
                    subsystem.push(i18n::tr!(
                        "shell-storage-arg1",
                        arg1 = pressure_label(storage.overall_pressure)
                    ));
                }
                if let Some(network) = snapshot.and_then(successful_network_snapshot) {
                    subsystem.push(if network.has_active_link {
                        i18n::tr!("shell-network-connected")
                    } else {
                        i18n::tr!("shell-network-disconnected")
                    });
                }
                if !subsystem.is_empty() {
                    model.secondary.push(subsystem.join(" · "));
                }
                if let Some(metrics) = metrics {
                    if let Some(identity) = metric_value(&metrics.identity) {
                        let os = [identity.os_name.as_deref(), identity.os_version.as_deref()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" ");
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-system"),
                            identity
                                .host_name
                                .clone()
                                .unwrap_or_else(|| i18n::tr!("shell-unavailable")),
                        ]);
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-os"),
                            if os.is_empty() {
                                i18n::tr!("shell-unavailable")
                            } else {
                                os
                            },
                        ]);
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-kernel"),
                            identity
                                .kernel_version
                                .clone()
                                .unwrap_or_else(|| i18n::tr!("shell-unavailable")),
                        ]);
                    }
                    if let Some(uptime) = metric_value(&metrics.uptime) {
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-uptime"),
                            format_duration(uptime.seconds),
                        ]);
                        let booted = metrics.sampled_at
                            - chrono::Duration::seconds(
                                i64::try_from(uptime.seconds).unwrap_or(i64::MAX),
                            );
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-booted"),
                            booted.format("%Y-%m-%d %H:%M UTC").to_string(),
                        ]);
                    }
                    if let Some(cpu) = metric_value(&metrics.cpu) {
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-cpu"),
                            i18n::tr!(
                                "shell-arg1-used",
                                arg1 = format!("{:.0}", cpu.usage_percent)
                            ),
                        ]);
                    }
                    if let Some(memory) = metric_value(&metrics.memory) {
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-memory"),
                            format!(
                                "{} / {}",
                                format_bytes(memory.used_bytes),
                                format_bytes(memory.total_bytes)
                            ),
                        ]);
                    }
                }
                if let Some(storage) = storage_snapshot {
                    model.compact_rows.push(vec![
                        i18n::tr!("shell-storage"),
                        pressure_label(storage.overall_pressure).to_string(),
                    ]);
                }
                if let Some(network) = snapshot.and_then(successful_network_snapshot) {
                    model.compact_rows.push(vec![
                        i18n::tr!("shell-network"),
                        if network.has_active_link {
                            i18n::tr!("shell-connected")
                        } else {
                            i18n::tr!("shell-disconnected")
                        }
                        .to_string(),
                    ]);
                }
            }
            storage::SystemStatusWidgetKind::Cpu => {
                let state = metrics.map(|metrics| &metrics.cpu);
                let (widget_state, cpu) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                if let Some(cpu) = cpu {
                    model.progress_percent =
                        Some(cpu.usage_percent.round().clamp(0.0, 100.0) as u16);
                    model.bars = cpu
                        .per_core_percent
                        .iter()
                        .enumerate()
                        .map(|(index, value)| ui::SystemStatusBarItem {
                            label: format!("C{}", index + 1),
                            value: value.round().clamp(0.0, 100.0) as u64,
                        })
                        .collect();
                    model.primary = i18n::tr!(
                        "shell-arg1-used",
                        arg1 = format!("{:.0}", cpu.usage_percent)
                    );
                    model.secondary.push(i18n::tr!(
                        "shell-arg1-logical-coresarg2",
                        arg1 = cpu.logical_core_count,
                        arg2 = cpu
                            .physical_core_count
                            .map(|count| i18n::tr!("shell-count-physical", count = count))
                            .unwrap_or_default()
                    ));
                    if let Some(load) = metrics.and_then(|metrics| metric_value(&metrics.load)) {
                        model.secondary.push(i18n::tr!(
                            "shell-load-arg1-arg2-arg3",
                            arg1 = format!("{:.2}", load.one),
                            arg2 = format!("{:.2}", load.five),
                            arg3 = format!("{:.2}", load.fifteen)
                        ));
                    }
                    model.compact_rows = cpu
                        .per_core_percent
                        .iter()
                        .enumerate()
                        .map(|(index, value)| {
                            vec![
                                i18n::tr!("shell-core-arg1", arg1 = index + 1),
                                format!("{value:.0}%"),
                            ]
                        })
                        .collect();
                }
                model.trend = Some(
                    self.system_status_history
                        .cpu
                        .iter()
                        .map(|point| point.value)
                        .collect(),
                );
            }
            storage::SystemStatusWidgetKind::Memory => {
                let state = metrics.map(|metrics| &metrics.memory);
                let (widget_state, memory) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                if let Some(memory) = memory {
                    let percentage = if memory.total_bytes == 0 {
                        0
                    } else {
                        memory.used_bytes.saturating_mul(100) / memory.total_bytes
                    };
                    model.primary = i18n::tr!("shell-percentage-used", percentage = percentage);
                    model.progress_percent = Some(percentage.min(100) as u16);
                    if memory.total_bytes > 0 {
                        model.bars.push(ui::SystemStatusBarItem {
                            label: i18n::tr!("shell-ram"),
                            value: percentage.min(100),
                        });
                    }
                    if memory.swap_total_bytes > 0 {
                        model.bars.push(ui::SystemStatusBarItem {
                            label: i18n::tr!("shell-swap"),
                            value: memory
                                .swap_used_bytes
                                .saturating_mul(100)
                                .checked_div(memory.swap_total_bytes)
                                .unwrap_or(0)
                                .min(100),
                        });
                    }
                    model.secondary.push(format!(
                        "{} / {}",
                        format_bytes(memory.used_bytes),
                        format_bytes(memory.total_bytes)
                    ));
                    model.secondary.push(i18n::tr!(
                        "shell-arg1-available-swap-arg2-arg3",
                        arg1 = format_bytes(memory.available_bytes),
                        arg2 = format_bytes(memory.swap_used_bytes),
                        arg3 = format_bytes(memory.swap_total_bytes)
                    ));
                    model.compact_rows = vec![
                        vec![
                            i18n::tr!("shell-available"),
                            format_bytes(memory.available_bytes),
                        ],
                        vec![
                            i18n::tr!("shell-swap-used"),
                            format_bytes(memory.swap_used_bytes),
                        ],
                    ];
                }
                model.trend = Some(
                    self.system_status_history
                        .memory
                        .iter()
                        .map(|point| point.value)
                        .collect(),
                );
            }
            storage::SystemStatusWidgetKind::Storage => {
                let state = snapshot.map(|snapshot| &snapshot.storage);
                model.state = storage_widget_state(state, can_view_all);
                if let Some(storage) = storage_snapshot {
                    let system = storage
                        .system_volume_index
                        .and_then(|index| storage.volumes.get(index));
                    model.primary = system
                        .and_then(used_percentage)
                        .map(|value| i18n::tr!("shell-value-used", value = format!("{:.0}", value)))
                        .unwrap_or_else(|| pressure_label(storage.overall_pressure).to_string());
                    model.progress_percent = system
                        .and_then(used_percentage)
                        .map(|value| value.round().clamp(0.0, 100.0) as u16);
                    model.bars = storage
                        .volumes
                        .iter()
                        .filter_map(|volume| {
                            used_percentage(volume).map(|value| ui::SystemStatusBarItem {
                                label: if can_view_all {
                                    volume.identifier.clone()
                                } else {
                                    i18n::tr!("shell-storage")
                                },
                                value: value.round().clamp(0.0, 100.0) as u64,
                            })
                        })
                        .collect();
                    if let Some(system) = system {
                        model.secondary.push(volume_usage(system));
                        if let Some(available) = system.available_bytes {
                            model.secondary.push(i18n::tr!(
                                "shell-arg1-available",
                                arg1 = format_bytes(available)
                            ));
                        }
                    }
                    model.compact_rows = storage
                        .volumes
                        .iter()
                        .map(|volume| {
                            vec![
                                if can_view_all {
                                    volume.identifier.clone()
                                } else {
                                    i18n::tr!("shell-device-storage")
                                },
                                volume_usage(volume),
                            ]
                        })
                        .collect();
                    model.tone = pressure_tone(storage.overall_pressure);
                }
            }
            storage::SystemStatusWidgetKind::Network => {
                let state = metrics.map(|metrics| &metrics.network_io);
                let (widget_state, io) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                let network = snapshot.and_then(successful_network_snapshot);
                model.primary = network
                    .map(|network| {
                        if network.has_active_link {
                            i18n::tr!("shell-connected")
                        } else {
                            i18n::tr!("shell-disconnected")
                        }
                    })
                    .unwrap_or_else(|| i18n::tr!("shell-link-unavailable"));
                if let Some(io) = io {
                    model.secondary.push(i18n::tr!(
                        "shell-down-arg1-up-arg2",
                        arg1 = format_rate(io.total_received_bytes_per_second),
                        arg2 = format_rate(io.total_transmitted_bytes_per_second)
                    ));
                    if can_view_all {
                        model.compact_rows = io
                            .interfaces
                            .iter()
                            .map(|interface| {
                                vec![
                                    interface.name.clone(),
                                    format_rate(interface.received_bytes_per_second),
                                    format_rate(interface.transmitted_bytes_per_second),
                                ]
                            })
                            .collect();
                    }
                }
                model.trend = Some(
                    self.system_status_history
                        .network_received
                        .iter()
                        .map(|point| point.value)
                        .collect(),
                );
                model.tone = if network.is_some_and(|network| network.has_active_link) {
                    ComponentTone::Success
                } else {
                    ComponentTone::Warning
                };
            }
            storage::SystemStatusWidgetKind::Temperature => {
                let state = metrics.map(|metrics| &metrics.thermal);
                let (widget_state, sensors) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                if let Some(sensors) = sensors {
                    if sensors.is_empty() {
                        model.primary = i18n::tr!("startup-temperature-unavailable");
                    }
                    let hottest = sensors
                        .iter()
                        .filter(|sensor| sensor.temperature_celsius.is_finite())
                        .max_by(|left, right| {
                            left.temperature_celsius
                                .total_cmp(&right.temperature_celsius)
                        });
                    if let Some(hottest) = hottest {
                        model.primary = format!("{:.1} °C", hottest.temperature_celsius);
                        model.secondary.push(hottest.label.clone());
                    }
                    model.compact_rows = sensors
                        .iter()
                        .map(|sensor| {
                            vec![
                                sensor.label.clone(),
                                format!("{:.1} °C", sensor.temperature_celsius),
                                sensor
                                    .critical_celsius
                                    .map(|value| {
                                        i18n::tr!(
                                            "shell-critical-value-c",
                                            value = format!("{:.1}", value)
                                        )
                                    })
                                    .unwrap_or_default(),
                            ]
                        })
                        .collect();
                }
                model.trend = Some(
                    self.system_status_history
                        .temperature
                        .iter()
                        .map(|point| point.value)
                        .collect(),
                );
            }
            storage::SystemStatusWidgetKind::Battery => {
                let state = metrics.map(|metrics| &metrics.batteries);
                let (widget_state, batteries) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                if let Some(batteries) = batteries {
                    if batteries.is_empty() {
                        model.primary = i18n::tr!("startup-battery-unavailable");
                    }
                    if let Some(battery) = batteries.first() {
                        model.progress_percent =
                            Some(battery.charge_percent.round().clamp(0.0, 100.0) as u16);
                        model.primary = format!(
                            "{:.0}% · {}",
                            battery.charge_percent,
                            battery_state_label(battery.state)
                        );
                        let time = battery
                            .time_to_empty_seconds
                            .or(battery.time_to_full_seconds);
                        if let Some(seconds) = time {
                            model.secondary.push(format_duration(seconds));
                        }
                    }
                    model.bars = batteries
                        .iter()
                        .enumerate()
                        .map(|(index, battery)| ui::SystemStatusBarItem {
                            label: battery
                                .model
                                .clone()
                                .unwrap_or_else(|| format!("B{}", index + 1)),
                            value: battery.charge_percent.round().clamp(0.0, 100.0) as u64,
                        })
                        .collect();
                    model.compact_rows = batteries
                        .iter()
                        .enumerate()
                        .map(|(index, battery)| {
                            vec![
                                battery.model.clone().unwrap_or_else(|| {
                                    i18n::tr!("shell-battery-arg1", arg1 = index + 1)
                                }),
                                format!("{:.0}%", battery.charge_percent),
                                battery_state_label(battery.state),
                            ]
                        })
                        .collect();
                }
            }
            storage::SystemStatusWidgetKind::UptimeLoad => {
                let state = metrics.map(|metrics| &metrics.uptime);
                let (widget_state, uptime) = metric_widget_state(state, can_view_all);
                model.state = widget_state;
                if let Some(uptime) = uptime {
                    model.primary = format_duration(uptime.seconds);
                    if let Some(metrics) = metrics {
                        let booted = metrics.sampled_at
                            - chrono::Duration::seconds(
                                i64::try_from(uptime.seconds).unwrap_or(i64::MAX),
                            );
                        model.compact_rows.push(vec![
                            i18n::tr!("shell-booted"),
                            booted.format("%Y-%m-%d %H:%M UTC").to_string(),
                        ]);
                    }
                }
                if let Some(metrics) = metrics {
                    match &metrics.load {
                        MetricState::Ready(load)
                        | MetricState::Stale {
                            last_good: load, ..
                        } => {
                            model.secondary.push(i18n::tr!(
                                "shell-load-arg1-arg2-arg3",
                                arg1 = format!("{:.2}", load.one),
                                arg2 = format!("{:.2}", load.five),
                                arg3 = format!("{:.2}", load.fifteen)
                            ));
                            model.compact_rows.extend(vec![
                                vec![i18n::tr!("shell-1-minute"), format!("{:.2}", load.one)],
                                vec![i18n::tr!("shell-5-minutes"), format!("{:.2}", load.five)],
                                vec![
                                    i18n::tr!("shell-15-minutes"),
                                    format!("{:.2}", load.fifteen),
                                ],
                            ]);
                        }
                        MetricState::Unavailable { reason } => {
                            model.secondary.push(reason.clone());
                        }
                        MetricState::Loading => {}
                    }
                }
            }
            storage::SystemStatusWidgetKind::TopProcesses => {
                let state = metrics.map(|metrics| &metrics.processes);
                let (widget_state, processes) = metric_widget_state(state, true);
                model.state = widget_state;
                if let Some(processes) = processes {
                    if let Some(process) = processes.top_cpu.first() {
                        model.primary =
                            format!("{} · {:.1}% CPU", process.name, process.cpu_percent);
                    }
                    model.secondary = processes
                        .top_cpu
                        .iter()
                        .take(3)
                        .map(|process| {
                            format!(
                                "{} · {:.1}% · {}",
                                process.name,
                                process.cpu_percent,
                                format_bytes(process.memory_bytes)
                            )
                        })
                        .collect();
                    // The sampler supplies overlapping top CPU and memory lists.
                    // Merge by PID before sorting raw values, never formatted units.
                    let mut seen = std::collections::HashSet::new();
                    let mut rows = processes
                        .top_cpu
                        .iter()
                        .take(20)
                        .chain(processes.top_memory.iter().take(20))
                        .filter(|process| seen.insert(process.pid))
                        .collect::<Vec<_>>();
                    let sort = self.pages.system_status.system_status_process_sort;
                    rows.sort_by(|a, b| {
                        let order = match sort.column {
                            ui::SystemStatusProcessSortColumn::Pid => a.pid.cmp(&b.pid),
                            ui::SystemStatusProcessSortColumn::Name => {
                                a.name.to_lowercase().cmp(&b.name.to_lowercase())
                            }
                            ui::SystemStatusProcessSortColumn::Cpu => {
                                a.cpu_percent.total_cmp(&b.cpu_percent)
                            }
                            ui::SystemStatusProcessSortColumn::Memory => {
                                a.memory_bytes.cmp(&b.memory_bytes)
                            }
                        };
                        let order = if sort.descending {
                            order.reverse()
                        } else {
                            order
                        };
                        order.then_with(|| a.pid.cmp(&b.pid))
                    });
                    model.compact_rows = rows
                        .into_iter()
                        .map(|process| {
                            vec![
                                process.pid.to_string(),
                                process.name.clone(),
                                format!("{:.1}%", process.cpu_percent),
                                format_bytes(process.memory_bytes),
                            ]
                        })
                        .collect();
                }
            }
            storage::SystemStatusWidgetKind::Diagnostics => {
                model.state = if diagnostics.scanned_at.is_some() {
                    ui::SystemStatusWidgetState::Ready
                } else if diagnostics.scanning {
                    ui::SystemStatusWidgetState::Loading
                } else if let Some(message) = diagnostics.feedback.clone() {
                    ui::SystemStatusWidgetState::Unavailable { message }
                } else {
                    ui::SystemStatusWidgetState::Ready
                };
                let warnings = diagnostics
                    .checks
                    .iter()
                    .filter(|check| check.status == ui::DiagnosticsStatus::Warning)
                    .count();
                let failures = diagnostics
                    .checks
                    .iter()
                    .filter(|check| check.status == ui::DiagnosticsStatus::Fail)
                    .count();
                model.primary = if failures == 0 && warnings == 0 {
                    i18n::tr!("shell-no-issues")
                } else {
                    i18n::tr!(
                        "shell-failures-failures-warnings-warnings",
                        failures = failures,
                        warnings = warnings
                    )
                };
                model.secondary = diagnostics
                    .checks
                    .iter()
                    .filter(|check| check.status != ui::DiagnosticsStatus::Pass)
                    .take(3)
                    .map(|check| check.summary.clone())
                    .collect();
                model.compact_rows = diagnostics
                    .checks
                    .iter()
                    .map(|check| vec![check.label.clone(), format!("{:?}", check.status)])
                    .collect();
                model.tone = if failures > 0 {
                    ComponentTone::Danger
                } else if warnings > 0 {
                    ComponentTone::Warning
                } else {
                    ComponentTone::Success
                };
            }
        }
        model
    }

    pub fn to_home_view_model(&self) -> ui::HomeViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let user = self
            .current_home_username()
            .map(str::to_owned)
            .unwrap_or_else(|| i18n::tr!("shell-unauthenticated"));
        let mut model = ui::HomeViewModel::user_with_selection_and_icon_assets(
            user,
            self.current_time_label(),
            self.user_home_entries(),
            self.selected_home_entry_index(),
            self.ascii_assets.clone(),
        )
        .with_viewport_offset(self.pages.home.home_viewport_offset);
        model.editing = self.pages.home.editing;
        model.edit_selected = self.pages.common.focused_component == ShellComponent::HomeEdit;
        model.drop_target = self.pages.home.drag.as_ref().and_then(|drag| drag.target);
        match self.home_mode {
            ShellHomeMode::Debug => model.with_debug_diagnostics(ui::DebugDiagnosticsViewModel {
                tick_count: self.tick_count,
                last_key_event: self.last_key_event.clone(),
                last_mouse_event: self.last_mouse_event.clone(),
                last_resize_event: self.last_resize_event.clone(),
                mouse_coordinates: self.interaction.pointer_position,
                scroll_direction: self.mouse_scroll_direction.clone(),
                drag_direction: self.mouse_drag_direction.clone(),
                terminal_flags: terminal_flag_labels(self.terminal_flags),
                platform_capability_summary: self.platform_capability_summary.render_current(),
            }),
            ShellHomeMode::User => model,
        }
    }

    pub fn to_diagnostics_view_model(&self) -> ui::DiagnosticsViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let can_view_details = self.diagnostics_can_view_details();
        let can_repair = self.diagnostics_can_repair();
        let (checks, logs, incidents, scanned_at) = self
            .app
            .diagnostics_snapshot()
            .map(|snapshot| {
                let checks = snapshot
                    .checks
                    .iter()
                    .map(|check| ui::DiagnosticsCheckViewModel {
                        id: check.id.clone(),
                        label: check.localized_label().render_current(),
                        category: check.category.localized_label().render_current(),
                        status: diagnostics_status_to_ui(check.status),
                        summary: if can_view_details {
                            check.localized_summary().render_current()
                        } else {
                            diagnostics_public_check_summary(check)
                        },
                        detail: if can_view_details {
                            format!(
                                "{}: {}\n{}",
                                check.status.localized_label().render_current(),
                                check.localized_summary().render_current(),
                                check.detail
                            )
                        } else {
                            String::new()
                        },
                        remediation: check
                            .localized_remediation()
                            .map(|message| message.render_current())
                            .unwrap_or_default(),
                        repairable: check.repair.is_some(),
                    })
                    .collect();
                let incidents = snapshot
                    .incidents
                    .iter()
                    .map(|incident| {
                        let app = incident
                            .app
                            .as_ref()
                            .map(|app| app.display_name.clone())
                            .unwrap_or_else(|| i18n::tr!("shell-tundraux-process"));
                        let recovery = if can_view_details {
                            format!("{:?}", incident.recovery)
                        } else {
                            diagnostics_recovery_label(&incident.recovery)
                        };
                        let detail = if can_view_details {
                            i18n::tr!(
                                "shell-boundary-arg1-component-arg2",
                                arg1 = &incident.boundary,
                                arg2 = incident.component.as_deref().unwrap_or("none")
                            )
                        } else {
                            String::new()
                        };
                        ui::DiagnosticsIncidentViewModel {
                            id: if can_view_details {
                                incident.incident_id.clone()
                            } else {
                                String::new()
                            },
                            occurred_at: incident
                                .occurred_at
                                .format("%Y-%m-%d %H:%M:%S UTC")
                                .to_string(),
                            app,
                            severity: diagnostics_incident_severity_to_ui(incident.severity),
                            recovery,
                            summary: if can_view_details {
                                incident.summary.clone()
                            } else {
                                String::new()
                            },
                            detail,
                            report_path: if can_view_details {
                                incident
                                    .text_report_path
                                    .as_ref()
                                    .unwrap_or(&incident.json_report_path)
                                    .display()
                                    .to_string()
                            } else {
                                String::new()
                            },
                            restricted: !can_view_details,
                        }
                    })
                    .collect();
                let logs = if can_view_details {
                    snapshot
                        .logs
                        .iter()
                        .map(|log| ui::DiagnosticsLogViewModel {
                            relative_path: log.relative_path.display().to_string(),
                            path: log.path.display().to_string(),
                            modified_at: log
                                .modified_at
                                .format("%Y-%m-%d %H:%M:%S UTC")
                                .to_string(),
                            size_bytes: log.size_bytes,
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                (
                    checks,
                    logs,
                    incidents,
                    Some(
                        snapshot
                            .scanned_at
                            .format("%Y-%m-%d %H:%M:%S UTC")
                            .to_string(),
                    ),
                )
            })
            .unwrap_or_else(|| (Vec::new(), Vec::new(), Vec::new(), None));

        let repair_dialog =
            (!self.pages.diagnostics.diagnostics_repair_preview.is_empty()).then(|| {
                ui::DiagnosticsRepairDialogViewModel {
                    items: self
                        .pages
                        .diagnostics
                        .diagnostics_repair_preview
                        .iter()
                        .enumerate()
                        .map(|(index, action)| ui::DiagnosticsRepairItemViewModel {
                            id: index.to_string(),
                            label: action.localized_label().render_current(),
                        })
                        .collect(),
                    selected: self.pages.diagnostics.diagnostics_repair_selected,
                    confirm_selected: self.pages.diagnostics.diagnostics_repair_confirm_selected,
                    scroll_offset: self.pages.diagnostics.diagnostics_repair_scroll_offset,
                }
            });

        ui::DiagnosticsViewModel {
            tab: self.pages.diagnostics.diagnostics_tab,
            sort: self
                .pages
                .common
                .table_sorts
                .get(&format!(
                    "diagnostics.{:?}",
                    self.pages.diagnostics.diagnostics_tab
                ))
                .copied(),
            table_columns: Vec::new(),
            table_rows: Vec::new(),
            checks,
            logs,
            incidents,
            selected_check: self.pages.diagnostics.diagnostics_selected_check,
            selected_log: self.pages.diagnostics.diagnostics_selected_log,
            selected_incident: self.pages.diagnostics.diagnostics_selected_incident,
            list_window_start: self.pages.diagnostics.diagnostics_list_window_start,
            list_window_is_explicit: self.pages.diagnostics.diagnostics_list_window_is_explicit,
            detail_scroll: self.pages.diagnostics.diagnostics_detail_scroll,
            scanning: self.pages.diagnostics.diagnostics_scanning
                || self
                    .diagnostics_task_runtime
                    .as_ref()
                    .is_some_and(ShellDiagnosticsTaskRuntime::is_busy),
            can_view_details,
            can_repair,
            restart_required: self.diagnostics_restart_is_required(),
            repair_dialog,
            feedback: self
                .pages
                .diagnostics
                .diagnostics_feedback
                .as_ref()
                .map(i18n::LocalizedText::render_current),
            scanned_at,
        }
    }

    pub(in crate::session) fn current_home_username(&self) -> Option<&str> {
        self.app
            .auth_session()
            .map(|session| session.username.as_str())
    }

    pub fn to_clock_view_model(&self) -> ui::ClockViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let snapshot = self.app.snapshot().clock;
        self.to_clock_view_model_at(&snapshot, Instant::now())
    }

    pub(in crate::session) fn to_clock_view_model_at(
        &self,
        snapshot: &time::ClockSnapshot,
        now: Instant,
    ) -> ui::ClockViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let mut alarms = Vec::new();
        let mut countdowns = Vec::new();
        if let Some(scheduler) = &self.clock_scheduler {
            for entry in scheduler.entries(now) {
                let label = match entry.kind {
                    ScheduledClockEntryKind::DailyAlarm => {
                        if entry.snoozed {
                            i18n::tr!("shell-arg1-daily-snoozed", arg1 = entry.display_time)
                        } else {
                            i18n::tr!("shell-arg1-daily", arg1 = entry.display_time)
                        }
                    }
                    ScheduledClockEntryKind::Countdown => {
                        i18n::tr!("shell-arg1-left", arg1 = entry.display_time)
                    }
                };
                let view = ui::ClockEntryViewModel::new(entry.id, label, entry.strong);
                match entry.kind {
                    ScheduledClockEntryKind::DailyAlarm => alarms.push(view),
                    ScheduledClockEntryKind::Countdown => countdowns.push(view),
                }
            }
        }

        let mut model = ui::ClockViewModel::at(
            snapshot.date.to_string(),
            snapshot.time.format("%H:%M:%S").to_string(),
            snapshot.time.hour() as u8,
            snapshot.time.minute() as u8,
            snapshot.time.second() as u8,
        )
        .with_ascii_assets(self.ascii_assets.clone())
        .with_read_only(self.is_strict_guest());
        model.alarm_sort = self.pages.common.table_sorts.get("clock.0").copied();
        model.countdown_sort = self.pages.common.table_sorts.get("clock.1").copied();
        if let Some(sort) = model.alarm_sort {
            alarms.sort_by(|a, b| sort.compare(&a.label, &b.label));
        }
        if let Some(sort) = model.countdown_sort {
            countdowns.sort_by(|a, b| sort.compare(&a.label, &b.label));
        }
        model.alarms = alarms;
        model.countdowns = countdowns;
        model.selected_entry_id = (self.pages.common.focused_component
            == ShellComponent::ClockEntryList)
            .then_some(self.pages.clock.clock_selected_entry_id)
            .flatten();
        model.entry_window_start = self.pages.clock.clock_entry_window_start;
        model.create_dialog = self.pages.clock.clock_create_state.as_ref().map(|state| {
            ui::ClockCreateDialogViewModel {
                interaction: state.interaction.clone(),
                cursor: state.cursor,
                values: state.values,
                active_field: state.active_field,
                error: state
                    .error
                    .as_ref()
                    .map(i18n::LocalizedText::render_current),
                focus: state.focus,
            }
        });
        model
    }

    pub fn to_time_sync_dialog_view_model(&self) -> Option<ui::TimeSyncDialogViewModel> {
        let _language = i18n::enter_snapshot(self.language.clone());
        self.time_sync_dialog_visible
            .then(ui::TimeSyncDialogViewModel::new)
    }

    pub fn to_setup_view_model(&self) -> ui::SetupViewModel {
        use ui::{SetupField as Field, SetupStep};

        let _language = i18n::enter_snapshot(self.language.clone());
        let setup = &self.pages.setup;
        let setup_fields: &[(&str, Option<Field>)] = match setup.setup_step {
            SetupStep::LanguageTime => &[
                ("language", Some(Field::Language)),
                ("timezone", Some(Field::Timezone)),
            ],
            SetupStep::ThemeFrame => &[
                ("appearance.color_mode", Some(Field::ColorMode)),
                ("appearance.color_scheme", Some(Field::Theme)),
                ("appearance.border_shape", Some(Field::Border)),
                ("appearance.border_color", None),
                ("appearance.accent_color", None),
            ],
            SetupStep::IconsMotion => &[
                ("appearance.icon_display_mode", Some(Field::Icons)),
                ("appearance.motion_preference", Some(Field::Motion)),
            ],
        };
        let locked: Vec<_> = setup_fields
            .iter()
            .copied()
            .filter(|(key, _)| storage::fields::locked(key))
            .collect();
        let locked_fields: Vec<_> = locked.iter().filter_map(|(_, field)| *field).collect();
        let system_timezone =
            self.platform_kind == PlatformKind::Linux && !storage::selected_at_launch("timezone");
        let full_color_available = self.setup_full_color_available();
        let timezones = self.setup_timezone_options();
        let selected_timezone_index =
            if !system_timezone && locked_fields.contains(&Field::Timezone) {
                let id = &self.app.storage_config().timezone;
                timezones
                    .iter()
                    .position(|option| option.id == *id)
                    .unwrap_or(setup.setup_selected_timezone_index)
            } else {
                setup.setup_selected_timezone_index
            };
        let now = Utc::now();
        let local_time = if system_timezone {
            now.with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string()
        } else {
            let timezone = timezones
                .get(selected_timezone_index)
                .and_then(|zone| zone.id.parse::<chrono_tz::Tz>().ok())
                .unwrap_or(chrono_tz::UTC);
            now.with_timezone(&timezone).format("%H:%M").to_string()
        };

        let launch_note = (!locked.is_empty()).then(|| {
            let keys = locked.iter().map(|(key, _)| *key).collect::<Vec<_>>();
            format!("{} · {}", i18n::tr!("launch-locked"), keys.join(", "))
        });
        let color_mode = if setup.setup_color_mode == storage::ColorMode::Full
            && (full_color_available || locked_fields.contains(&Field::ColorMode))
        {
            ui::SetupColorMode::Full
        } else {
            ui::SetupColorMode::Classic
        };
        ui::SetupViewModel {
            preview_theme: storage::selected_at_launch("appearance").then(|| {
                let mut appearance = self.app.storage_config().appearance.clone();
                appearance.color_scheme = Some(
                    ascii_assets::color_schemes()[self.pages.setup.setup_color_scheme]
                        .id
                        .clone(),
                );
                crate::startup::appearance_theme(&appearance)
            }),
            launch_note,
            locked_fields,
            scroll_offset: self.pages.common.page_touch.setup_scroll,
            step: self.pages.setup.setup_step,
            last_completed_step: setup.setup_last_completed_step,
            languages: self.language_options(),
            timezones: timezones
                .into_iter()
                .map(|mut option| {
                    option.label = option.localized_label().render_current();
                    option.description = option.localized_description().render_current();
                    option
                })
                .collect(),
            selected_language_index: self.pages.setup.setup_selected_language_index,
            selected_timezone_index,
            timezone_window_start: self.pages.setup.setup_timezone_window_start,
            focused_field: self.pages.setup.setup_focused_field,

            border_shape: match self.pages.setup.setup_border_shape {
                storage::BorderShape::Rounded => ui::BorderShape::Rounded,
                storage::BorderShape::Square => ui::BorderShape::Square,
            },
            color_scheme: self.pages.setup.setup_color_scheme,
            theme_window_start: self.pages.setup.setup_theme_window_start,
            full_color_available,
            color_mode,
            icon_support: self.setup_icon_support(),
            image_icons: self.setup_icon_support() == ui::SetupIconSupport::Available
                && setup.setup_icon_display_mode == storage::IconDisplayMode::Image,
            icon_assets: Some(self.ascii_assets.clone()),
            reduced_motion: setup.setup_motion_preference.reduced(),
            system_timezone,
            local_time,
            saving: setup.setup_saving,
            error: self
                .pages
                .common
                .error_message
                .as_ref()
                .map(i18n::LocalizedText::render_current),
        }
    }

    pub fn to_explorer_view_model(&self) -> ui::ExplorerViewModel {
        let mut model = self.to_explorer_layout_view_model();
        let count = model.entry_count();
        self.populate_explorer_entries(&mut model, 0, count);
        model
    }

    #[cfg(test)]
    pub(in crate::session) fn take_explorer_formatted_row_count(&self) -> usize {
        EXPLORER_FORMATTED_ROWS.with(|count| count.replace(0))
    }

    pub(in crate::session) fn explorer_view_with_visible_entries(
        &self,
        model: &ui::ExplorerViewModel,
        layout: &ui::ExplorerLayout,
    ) -> ui::ExplorerViewModel {
        let mut model = model.clone();
        self.populate_explorer_entries(&mut model, layout.visible_start, layout.rows.len());
        model
    }

    fn populate_explorer_entries(
        &self,
        model: &mut ui::ExplorerViewModel,
        offset: usize,
        capacity: usize,
    ) {
        let Some(state) = self.app.explorer_state() else {
            return;
        };
        let _language = i18n::enter_snapshot(self.language.clone());
        let timezone = self.app.snapshot().clock_timezone_id;
        let rows = state
            .entries
            .iter()
            .skip(offset)
            .take(capacity)
            .enumerate()
            .map(|(index, entry)| {
                #[cfg(test)]
                EXPLORER_FORMATTED_ROWS.with(|count| count.set(count.get() + 1));
                let name = explorer_display_name(entry, state.show_extensions);
                let name = if state.include_subfolders
                    && !state.query.is_empty()
                    && let Some(parent) = entry
                        .path
                        .strip_prefix(&state.current_path)
                        .ok()
                        .and_then(std::path::Path::parent)
                {
                    parent.join(name).display().to_string()
                } else {
                    name
                };
                let selected = state.is_selected(&entry.path);
                let row = ui::ExplorerEntryViewModel {
                    name,
                    kind: entry.localized_type_label().render_current(),
                    size: (entry.kind == app::explorer::ExplorerEntryKind::File)
                        .then(|| explorer_size_label(entry.size, state.size_format)),
                    modified: entry.modified.map(|modified| {
                        explorer_system_time_label(modified, state.date_zone, timezone)
                    }),
                    attributes: explorer_attribute_labels(&entry.attributes),
                    selected,
                };
                let path = entry.path.display().to_string();
                let mut presentation = ui::ExplorerEntryPresentationViewModel::new(
                    path.clone(),
                    path,
                    entry.icon_key.clone(),
                    entry.kind == app::explorer::ExplorerEntryKind::Directory,
                );
                presentation.selected = selected;
                presentation.focused = offset + index == state.selected_index;
                presentation.cut = state.clipboard.as_ref().is_some_and(|clipboard| {
                    clipboard.mode == app::explorer::ExplorerClipboardMode::Cut
                        && clipboard.paths.contains(&entry.path)
                });
                presentation.drop_target = state
                    .drag
                    .as_ref()
                    .and_then(|drag| drag.target.as_ref())
                    .is_some_and(|target| target == &entry.path);
                presentation.metadata_warning = entry.metadata_warning.clone();
                presentation.original_path = entry
                    .original_path
                    .as_ref()
                    .map(|path| path.display().to_string());
                (row, presentation)
            });
        model.set_entry_window(offset, state.entries.len(), rows);
    }

    pub(in crate::session) fn to_explorer_layout_view_model(&self) -> ui::ExplorerViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let purpose = &self.pages.explorer.explorer_purpose;
        let browse_title_id = match purpose {
            ExplorerPurpose::EditorOpen | ExplorerPurpose::Pick(_) => {
                Some(i18n::ids::UI_EXPLORER_OPEN_TITLE)
            }
            _ if self.window_owner == WindowOwner::App(WindowApplication::Explorer) => None,
            _ => Some(i18n::ids::SHELL_EXPLORER),
        };
        let Some(state) = self.app.explorer_state() else {
            let mut model = ui::ExplorerViewModel::new(
                i18n::tr!("shell-explorer-unavailable"),
                Vec::new(),
                None,
            );
            model.browse_title_id = browse_title_id;
            return model;
        };
        let is_trash = state.current_location.is_trash();
        let display_path = if is_trash {
            i18n::tr!("shell-trash")
        } else {
            state.current_path.display().to_string()
        };

        let selected_index = (!state.entries.is_empty()).then_some(state.selected_index);
        let mut model = ui::ExplorerViewModel::with_ascii_assets(
            display_path.clone(),
            Vec::new(),
            selected_index,
            self.ascii_assets.clone(),
        );
        model.set_entry_window(0, state.entries.len(), std::iter::empty());
        model.browse_title_id = browse_title_id;
        model.is_trash = is_trash;
        model.focus = self.pages.explorer.explorer_focus;
        if let ExplorerPurpose::EditorSaveAs { input, .. } = purpose {
            model.save_picker = Some(ui::ExplorerSavePickerViewModel {
                input: input.clone(),
            });
        }
        model.quick_location_viewport_offset = self.pages.explorer.explorer_locations_scroll;
        model.address_editing =
            self.pages.explorer.explorer_input_mode == ExplorerInputMode::Address;
        model.address_value = if model.address_editing {
            self.pages.explorer.explorer_input.clone()
        } else {
            display_path
        };
        if model.address_editing {
            model.address_cursor = Some(self.pages.explorer.explorer_address_cursor);
            model.address_selection_anchor = self.pages.explorer.explorer_address_selection_anchor;
        }
        model.quick_locations = state
            .quick_locations
            .iter()
            .map(|location| {
                let mut model = ui::ExplorerQuickLocationViewModel::new(
                    location.id.clone(),
                    location.localized_label().render_current(),
                    location.path.display().to_string(),
                    location.icon_key.clone(),
                );
                model.kind = location.kind;
                model.current = if location.is_trash() {
                    is_trash
                } else {
                    !is_trash && location.path == state.current_path
                };
                model.enabled = location.enabled
                    && !(location.is_trash()
                        && matches!(
                            self.pages.explorer.explorer_purpose,
                            ExplorerPurpose::EditorSaveAs { .. }
                        ));
                model.drop_target = !location.is_trash()
                    && state
                        .drag
                        .as_ref()
                        .and_then(|drag| drag.target.as_ref())
                        .is_some_and(|target| target == &location.path);
                model
            })
            .collect();
        if model.focus == ui::ExplorerFocus::Sidebar {
            let focused = self.pages.explorer.explorer_location_focus.as_deref();
            model.quick_location_focus = model
                .quick_locations
                .iter()
                .position(|location| location.enabled && Some(location.id.as_str()) == focused)
                .or_else(|| {
                    model
                        .quick_locations
                        .iter()
                        .position(|location| location.enabled && location.current)
                })
                .or_else(|| {
                    model
                        .quick_locations
                        .iter()
                        .position(|location| location.enabled)
                });
        }
        model.breadcrumbs = if is_trash {
            Vec::new()
        } else {
            explorer_breadcrumb_view_models(&state.current_path, state)
        };
        model.sort_column = match state.sort_field {
            app::explorer::ExplorerSortField::Name => ui::ExplorerSortColumn::Name,
            app::explorer::ExplorerSortField::Type => ui::ExplorerSortColumn::Type,
            app::explorer::ExplorerSortField::Size => ui::ExplorerSortColumn::Size,
            app::explorer::ExplorerSortField::Modified => ui::ExplorerSortColumn::Modified,
        };
        model.sort_direction = state.sort_direction;
        model.viewport_offset = state.viewport_offset;
        model.viewport_follows_focus = state.viewport_follows_focus;
        model.show_sidebar = state.show_sidebar;
        model.selected_count = state.effective_selected_count();
        model.selection_mode = state.selection_mode;
        model.listing_warning_count = state.listing_warning_count;
        model.set_history_availability(
            !state.back_history.is_empty(),
            !state.forward_history.is_empty(),
        );
        let busy = state.operation.is_some();
        if is_trash {
            model.toolbar = ui::ExplorerToolbarViewModel::trash(
                !state.back_history.is_empty(),
                !state.forward_history.is_empty(),
                model.selected_count == 1 && !busy,
                !state.entries.is_empty() && !busy,
            );
        }
        for button in &mut model.toolbar.buttons {
            if button.action == ui::ExplorerToolbarAction::SelectionMode {
                if state.selection_mode {
                    button.label = i18n::tr!("ui-explorer-select-done");
                }
                button.active = state.selection_mode;
            }
            if button.action == ui::ExplorerToolbarAction::Subfolders {
                button.active = state.include_subfolders;
            }
            button.enabled = match button.action {
                ui::ExplorerToolbarAction::Back => !state.back_history.is_empty(),
                ui::ExplorerToolbarAction::Forward => !state.forward_history.is_empty(),
                ui::ExplorerToolbarAction::Up => !is_trash && state.current_path.parent().is_some(),
                ui::ExplorerToolbarAction::Open => {
                    !is_trash
                        && (model.selected_count == 1
                            || (model.selected_count > 1
                                && state
                                    .entries
                                    .iter()
                                    .filter(|e| state.is_selected(&e.path))
                                    .all(|e| {
                                        audio_runtime::is_audio_path(&e.path)
                                            && matches!(
                                                e.open_policy,
                                                platform::FileOpenPolicy::SystemDefault
                                            )
                                    })))
                }
                ui::ExplorerToolbarAction::New => !is_trash && !busy,
                ui::ExplorerToolbarAction::Cut
                | ui::ExplorerToolbarAction::Copy
                | ui::ExplorerToolbarAction::Delete => model.selected_count > 0 && !busy,
                ui::ExplorerToolbarAction::Paste => state.clipboard.is_some() && !busy,
                ui::ExplorerToolbarAction::Undo => state.can_undo && !busy,
                ui::ExplorerToolbarAction::Rename => {
                    !is_trash && model.selected_count == 1 && !busy
                }
                ui::ExplorerToolbarAction::Restore => {
                    is_trash && model.selected_count == 1 && !busy
                }
                ui::ExplorerToolbarAction::DumpTrash => {
                    is_trash && !state.entries.is_empty() && !busy
                }
                _ => true,
            };
        }
        if let ExplorerPurpose::Pick(mode) = purpose {
            use ui::ExplorerToolbarAction::*;
            use window_launch::PickMode;
            model.toolbar.buttons.retain(|b| {
                matches!(b.action, Back | Forward | Up | Open)
                    || (b.action == SelectionMode
                        && matches!(mode, PickMode::Files { multiple: true, .. }))
            });
            if let Some(button) = model.toolbar.buttons.iter_mut().find(|b| b.action == Open) {
                button.label = if *mode == PickMode::Folder {
                    i18n::tr!("picker-use-folder")
                } else {
                    i18n::tr!("picker-use-files")
                };
                button.enabled =
                    !is_trash && (*mode == PickMode::Folder || model.selected_count > 0);
            }
        }
        model.operation = state.operation.as_ref().map(|operation| {
            let phase = match operation.phase {
                app::explorer::ExplorerOperationPhase::Scanning => {
                    ui::ExplorerProgressStage::Scanning
                }
                app::explorer::ExplorerOperationPhase::WaitingForConflict => {
                    ui::ExplorerProgressStage::CheckingConflicts
                }
                app::explorer::ExplorerOperationPhase::Executing => match operation.operation {
                    app::explorer_tasks::ExplorerTaskOperation::Compress => {
                        ui::ExplorerProgressStage::Compressing
                    }
                    app::explorer_tasks::ExplorerTaskOperation::Extract => {
                        ui::ExplorerProgressStage::Extracting
                    }
                    app::explorer_tasks::ExplorerTaskOperation::Move => {
                        ui::ExplorerProgressStage::Moving
                    }
                    app::explorer_tasks::ExplorerTaskOperation::DeleteToTrash => {
                        ui::ExplorerProgressStage::Deleting
                    }
                    app::explorer_tasks::ExplorerTaskOperation::Copy => {
                        ui::ExplorerProgressStage::Copying
                    }
                },
                app::explorer::ExplorerOperationPhase::Completed
                | app::explorer::ExplorerOperationPhase::Cancelled
                | app::explorer::ExplorerOperationPhase::Failed => {
                    ui::ExplorerProgressStage::Finishing
                }
            };
            ui::ExplorerOperationProgressViewModel {
                phase,
                label: operation.label.render_current(),
                completed_items: operation.completed_items as u64,
                total_items: operation.total_items.map(|value| value as u64),
                completed_bytes: operation.completed_bytes,
                total_bytes: operation.total_bytes,
                cancellable: operation.cancellable,
                cancel_label: i18n::tr!("shell-cancel"),
            }
        });
        model.show_hidden = state.show_hidden;
        model.search_status = match &state.subfolder_results {
            Some(result) if result.skipped > 0 => Some(i18n::tr!(
                "ui-explorer-search-skipped",
                count = result.skipped
            )),
            None if self.pages.explorer.search_task.busy()
                && self.pages.explorer.search_request.is_some() =>
            {
                Some(i18n::tr!("ui-explorer-searching-subfolders"))
            }
            _ => None,
        };
        model.message = if is_trash && model.selected_count > 0 {
            state.selected_entry().map(|entry| {
                entry.original_path.as_ref().map_or_else(
                    || i18n::tr!("shell-original-location-unavailable"),
                    |path| {
                        i18n::tr!(
                            "shell-original-location-arg1",
                            arg1 = path.display().to_string()
                        )
                    },
                )
            })
        } else {
            state
                .message
                .as_ref()
                .map(i18n::LocalizedText::render_current)
        };
        model.error = state
            .error
            .as_ref()
            .map(i18n::LocalizedText::render_current);
        model.search = if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Search {
            Some(ui::ExplorerSearchViewModel::new(
                self.pages.explorer.explorer_input.clone(),
                true,
                Some(state.entries.len()),
            ))
        } else if !state.query.is_empty() {
            Some(ui::ExplorerSearchViewModel::new(
                state.query.clone(),
                false,
                Some(state.entries.len()),
            ))
        } else {
            None
        };
        if let Some(search) = model.search.as_mut().filter(|search| search.active) {
            search.cursor = self.pages.explorer.explorer_address_cursor;
            search.selection_anchor = self.pages.explorer.explorer_address_selection_anchor;
        }
        model.overlay_selection = self.pages.explorer.explorer_overlay_selection;
        model.overlay = if let Some(conflict) = state.pending_restore.as_ref() {
            Some(ui::ExplorerOverlayViewModel::Conflict(
                ui::ExplorerConflictViewModel {
                    title: i18n::tr!("shell-restore-conflict"),
                    source: i18n::tr!("shell-trash-arg1", arg1 = &conflict.display_name),
                    destination: conflict.target.display().to_string(),
                    choices: vec![
                        ui::ExplorerConflictChoice::KeepBoth,
                        ui::ExplorerConflictChoice::Replace,
                        ui::ExplorerConflictChoice::Cancel,
                    ],
                    selected_choice: ui::ExplorerConflictChoice::KeepBoth,
                    apply_to_remaining: false,
                    allow_apply_to_remaining: false,
                },
            ))
        } else if let Some(conflict) = state.pending_conflict.as_ref() {
            Some(ui::ExplorerOverlayViewModel::Conflict(
                ui::ExplorerConflictViewModel {
                    title: i18n::tr!("shell-name-conflict"),
                    source: conflict.source.display().to_string(),
                    destination: conflict.target.display().to_string(),
                    choices: vec![
                        ui::ExplorerConflictChoice::KeepBoth,
                        ui::ExplorerConflictChoice::Replace,
                        ui::ExplorerConflictChoice::Skip,
                        ui::ExplorerConflictChoice::Cancel,
                    ],
                    selected_choice: ui::ExplorerConflictChoice::KeepBoth,
                    apply_to_remaining: self.pages.explorer.explorer_conflict_apply_to_remaining,
                    allow_apply_to_remaining: self.pages.explorer.archive_dialog.is_none(),
                },
            ))
        } else if let Some(dialog) = &self.pages.explorer.archive_dialog {
            Some(ui::ExplorerOverlayViewModel::Archive(dialog.form.clone()))
        } else if matches!(
            self.pages.explorer.explorer_input_mode,
            ExplorerInputMode::NewFolder
                | ExplorerInputMode::NewTextFile
                | ExplorerInputMode::Rename
                | ExplorerInputMode::RestoreDestination
        ) {
            let (kind, title, prompt, confirm_label) = match self.pages.explorer.explorer_input_mode
            {
                ExplorerInputMode::NewFolder => (
                    ui::ExplorerNameDialogKind::NewFolder,
                    i18n::tr!("shell-new-folder"),
                    i18n::tr!("shell-folder-name"),
                    i18n::tr!("shell-create"),
                ),
                ExplorerInputMode::NewTextFile => (
                    ui::ExplorerNameDialogKind::NewTextFile,
                    i18n::tr!("shell-new-text-file"),
                    i18n::tr!("shell-file-name"),
                    i18n::tr!("shell-create"),
                ),
                ExplorerInputMode::Rename => (
                    ui::ExplorerNameDialogKind::Rename,
                    i18n::tr!("shell-rename"),
                    i18n::tr!("shell-new-name"),
                    i18n::tr!("shell-rename"),
                ),
                ExplorerInputMode::RestoreDestination => (
                    ui::ExplorerNameDialogKind::RestoreDestination,
                    i18n::tr!("shell-restore-item"),
                    i18n::tr!("shell-absolute-destination-directory"),
                    i18n::tr!("shell-restore"),
                ),
                ExplorerInputMode::Browse
                | ExplorerInputMode::Address
                | ExplorerInputMode::Search => unreachable!(),
            };
            Some(ui::ExplorerOverlayViewModel::Name(
                ui::ExplorerNameDialogViewModel {
                    kind,
                    title: title.to_string(),
                    prompt: prompt.to_string(),
                    value: self.pages.explorer.explorer_input.clone(),
                    cursor: self.pages.explorer.explorer_address_cursor,
                    selection_anchor: self.pages.explorer.explorer_address_selection_anchor,
                    error: state
                        .error
                        .as_ref()
                        .map(i18n::LocalizedText::render_current),
                    confirm_label: confirm_label.to_string(),
                    cancel_label: i18n::tr!("shell-cancel"),
                },
            ))
        } else if let Some(overlay_mode) = self.pages.explorer.explorer_overlay_mode {
            Some(match overlay_mode {
                ExplorerOverlayMode::ContextMenu { .. } | ExplorerOverlayMode::MoreActions => {
                    let (anchor, centered) =
                        if let ExplorerOverlayMode::ContextMenu { anchor } = overlay_mode {
                            (anchor, false)
                        } else {
                            ((0, 0), true)
                        };
                    let selected_entry = state.single_selected_entry();
                    explorer_context_menu_view_model(ExplorerContextMenuInput {
                        anchor,
                        centered,
                        selected_count: model.selected_count,
                        entry_count: state.entries.len(),
                        clipboard_available: state.clipboard.is_some(),
                        undo_available: state.can_undo && !busy,
                        archive_busy: busy,
                        selected_archive: selected_entry.is_some_and(|entry| {
                            entry.attributes.is_file
                                && app::explorer::archive::is_recognized_archive(&entry.path)
                        }),
                        is_trash,
                        trash_has_items: !state.entries.is_empty(),
                        focused_index: self.pages.explorer.explorer_overlay_selection,
                        show_add_to_launcher: model.selected_count > 0
                            && !is_trash
                            && self.can_manage_launcher()
                            && if model.selected_count == 1 {
                                selected_entry
                                    .is_some_and(|entry| entry.open_policy.requires_launcher())
                            } else {
                                state.entries.iter().any(|entry| {
                                    entry.open_policy.requires_launcher()
                                        && state.is_selected(&entry.path)
                                })
                            },
                        can_execute_command_line: self.can_execute_command_line(),
                    })
                }
                ExplorerOverlayMode::Sort { anchor } => explorer_sort_menu_view_model(
                    anchor,
                    model.sort_column,
                    self.pages.explorer.explorer_overlay_selection,
                ),
                ExplorerOverlayMode::Options => explorer_options_view_model(
                    state,
                    self.pages.explorer.explorer_overlay_selection,
                    self.can_change_explorer_settings(),
                ),
                ExplorerOverlayMode::Properties => {
                    explorer_properties_view_model(state, self.app.snapshot().clock_timezone_id)
                }
            })
        } else {
            None
        };

        if let Some(ui::ExplorerOverlayViewModel::Conflict(conflict)) = &mut model.overlay
            && let Some(choice) = conflict
                .choices
                .get(self.pages.explorer.explorer_overlay_selection)
        {
            conflict.selected_choice = *choice;
        }

        model
    }

    pub fn to_shell_chrome_view_model(&self) -> ui::ShellChromeViewModel {
        let _language = i18n::enter_snapshot(self.language.clone());
        let status = if cfg!(debug_assertions) && self.home_mode == ShellHomeMode::Debug {
            let mouse_position = self
                .interaction
                .pointer_position
                .map(|(x, y)| format!("{x},{y}"))
                .unwrap_or_else(|| "none".to_string());
            format!(
                "{} | Last Key: {} | Mouse position: {} | Size: {}x{} | Scroll: {} | Drag: {}",
                self.status(),
                self.last_key_event.as_deref().unwrap_or("none"),
                mouse_position,
                self.terminal_size.0,
                self.terminal_size.1,
                self.mouse_scroll_direction.as_deref().unwrap_or("none"),
                self.mouse_drag_direction.as_deref().unwrap_or("none")
            )
        } else {
            self.status().to_string()
        };
        ui::ShellChromeViewModel {
            back_button_hovered: self.hovered_component == Some(ShellComponent::BackButton),
            title_focused: self.pages.common.focused_component == ShellComponent::TopBar,
            help_available: self.help_button_visible(),
            help_button_hovered: self.hovered_component == Some(ShellComponent::HelpButton),
            help_button_focused: self.pages.common.focused_component == ShellComponent::HelpButton,
            build_mode: build_mode_label().to_string(),
            display_mode: self.home_display_mode(),
            terminal_size: self.terminal_size,
            status: ui::StatusViewModel {
                status,
                toast: self
                    .app
                    .notification_center()
                    .toast()
                    .map(i18n::LocalizedText::render_current),
                error: self
                    .app
                    .notification_center()
                    .alert()
                    .map(i18n::LocalizedText::render_current),
                alert_tone: self
                    .app
                    .notification_center()
                    .alert_tone()
                    .unwrap_or(ui::NotificationTone::Info),
                time_button_label: self.status_time_button_label(),
                time_button_selected: self.time_button_selected(),
            },
        }
    }
}

fn metric_value<T>(state: &system_services::MetricState<T>) -> Option<&T> {
    match state {
        system_services::MetricState::Ready(value)
        | system_services::MetricState::Stale {
            last_good: value, ..
        } => Some(value),
        system_services::MetricState::Loading
        | system_services::MetricState::Unavailable { .. } => None,
    }
}

fn metric_widget_state<'a, T>(
    state: Option<&'a system_services::MetricState<T>>,
    expose_error: bool,
) -> (ui::SystemStatusWidgetState, Option<&'a T>) {
    match state {
        None | Some(system_services::MetricState::Loading) => {
            (ui::SystemStatusWidgetState::Loading, None)
        }
        Some(system_services::MetricState::Ready(value)) => {
            (ui::SystemStatusWidgetState::Ready, Some(value))
        }
        Some(system_services::MetricState::Stale { last_good, error }) => (
            ui::SystemStatusWidgetState::Stale {
                message: if expose_error {
                    error.clone()
                } else {
                    i18n::tr!("shell-metric-data-is-stale")
                },
            },
            Some(last_good),
        ),
        Some(system_services::MetricState::Unavailable { reason }) => (
            ui::SystemStatusWidgetState::Unavailable {
                message: if expose_error {
                    reason.clone()
                } else {
                    i18n::tr!("shell-metric-is-unavailable")
                },
            },
            None,
        ),
    }
}

fn storage_widget_state(
    state: Option<&system_services::StorageState>,
    expose_error: bool,
) -> ui::SystemStatusWidgetState {
    match state {
        None | Some(system_services::StorageState::Loading) => ui::SystemStatusWidgetState::Loading,
        Some(system_services::StorageState::Ready(_)) => ui::SystemStatusWidgetState::Ready,
        Some(system_services::StorageState::Stale { error, .. }) => {
            ui::SystemStatusWidgetState::Stale {
                message: if expose_error {
                    error.clone()
                } else {
                    i18n::tr!("shell-storage-data-is-stale")
                },
            }
        }
        Some(system_services::StorageState::Unavailable { reason }) => {
            ui::SystemStatusWidgetState::Unavailable {
                message: if expose_error {
                    reason.clone()
                } else {
                    i18n::tr!("shell-storage-is-unavailable")
                },
            }
        }
    }
}

fn successful_network_snapshot(
    snapshot: &app::AppSystemStatusSnapshot,
) -> Option<&system_services::NetworkSnapshot> {
    match &snapshot.network {
        system_services::NetworkState::Ready(value)
        | system_services::NetworkState::Stale {
            last_good: value, ..
        } => Some(value),
        system_services::NetworkState::Loading
        | system_services::NetworkState::Unavailable { .. } => None,
    }
}

fn format_rate(bytes_per_second: f64) -> String {
    let rate = bytes_per_second.max(0.0).round() as u64;
    format!(
        "{}/s",
        super::super::controller::system_status::format_bytes(rate)
    )
}

fn format_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = seconds % 86_400 / 3_600;
    let minutes = seconds % 3_600 / 60;
    if days > 0 {
        i18n::tr!(
            "shell-daysd-hoursh-minutesm",
            days = days,
            hours = hours,
            minutes = minutes
        )
    } else if hours > 0 {
        i18n::tr!("shell-hoursh-minutesm", hours = hours, minutes = minutes)
    } else {
        i18n::tr!("shell-minutesm", minutes = minutes)
    }
}

fn used_percentage(v: &system_services::StorageVolumeSnapshot) -> Option<f64> {
    let (Some(total), Some(avail)) = (v.total_bytes, v.available_bytes) else {
        return None;
    };
    (total > 0 && avail <= total).then(|| (total - avail) as f64 * 100.0 / total as f64)
}
fn successful_system_status_sampled_at(
    snapshot: &app::AppSystemStatusSnapshot,
) -> Option<chrono::DateTime<Utc>> {
    let storage = match &snapshot.storage {
        system_services::StorageState::Ready(value) => Some(value.sampled_at),
        system_services::StorageState::Stale { last_good, .. } => Some(last_good.sampled_at),
        _ => None,
    };
    let network = match &snapshot.network {
        system_services::NetworkState::Ready(value) => Some(value.sampled_at),
        system_services::NetworkState::Stale { last_good, .. } => Some(last_good.sampled_at),
        _ => None,
    };
    let metrics = (metric_has_sample(&snapshot.metrics.cpu)
        || metric_has_sample(&snapshot.metrics.identity)
        || metric_has_sample(&snapshot.metrics.memory)
        || metric_has_sample(&snapshot.metrics.load)
        || metric_has_sample(&snapshot.metrics.uptime)
        || metric_has_sample(&snapshot.metrics.network_io)
        || metric_has_sample(&snapshot.metrics.thermal)
        || metric_has_sample(&snapshot.metrics.batteries)
        || metric_has_sample(&snapshot.metrics.processes))
    .then_some(snapshot.metrics.sampled_at);
    storage.into_iter().chain(network).chain(metrics).max()
}
fn metric_has_sample<T>(state: &system_services::MetricState<T>) -> bool {
    matches!(
        state,
        system_services::MetricState::Ready(_) | system_services::MetricState::Stale { .. }
    )
}
fn format_sample_age(sampled_at: chrono::DateTime<Utc>) -> String {
    let seconds = Utc::now()
        .signed_duration_since(sampled_at)
        .num_seconds()
        .max(0) as u64;
    match seconds {
        0..=1 => i18n::tr!("shell-just-now"),
        2..=59 => i18n::tr!("shell-secondss-ago", seconds = seconds),
        60..=3_599 => i18n::tr!("shell-arg1m-ago", arg1 = seconds / 60),
        3_600..=86_399 => i18n::tr!("shell-arg1h-ago", arg1 = seconds / 3_600),
        _ => i18n::tr!("shell-arg1d-ago", arg1 = seconds / 86_400),
    }
}
fn volume_usage(v: &system_services::StorageVolumeSnapshot) -> String {
    match (v.total_bytes, v.available_bytes, used_percentage(v)) {
        (Some(total), Some(avail), Some(_)) => format!(
            "{} / {}",
            super::super::controller::system_status::format_bytes(total - avail),
            super::super::controller::system_status::format_bytes(total)
        ),
        _ => i18n::tr!("shell-unknown"),
    }
}
fn pressure_label(v: system_services::StoragePressure) -> String {
    match v {
        system_services::StoragePressure::Unknown => i18n::tr!("shell-unknown"),
        system_services::StoragePressure::Normal => i18n::tr!("shell-normal"),
        system_services::StoragePressure::Low => i18n::tr!("shell-low"),
        system_services::StoragePressure::Critical => i18n::tr!("shell-critical"),
    }
}
fn pressure_tone(v: system_services::StoragePressure) -> ui::components::ComponentTone {
    match v {
        system_services::StoragePressure::Normal => ui::components::ComponentTone::Success,
        system_services::StoragePressure::Low => ui::components::ComponentTone::Warning,
        system_services::StoragePressure::Critical => ui::components::ComponentTone::Danger,
        _ => ui::components::ComponentTone::Muted,
    }
}

fn storage_kind_label(value: system_services::StorageVolumeKind) -> String {
    match value {
        system_services::StorageVolumeKind::Fixed => i18n::tr!("shell-storage-kind-fixed"),
        system_services::StorageVolumeKind::Removable => i18n::tr!("shell-storage-kind-removable"),
    }
}

fn storage_access_label(value: system_services::StorageVolumeAccess) -> String {
    match value {
        system_services::StorageVolumeAccess::ReadWrite => {
            i18n::tr!("shell-storage-access-readwrite")
        }
        system_services::StorageVolumeAccess::ReadOnly => {
            i18n::tr!("shell-storage-access-readonly")
        }
        system_services::StorageVolumeAccess::Unavailable => {
            i18n::tr!("shell-storage-access-unavailable")
        }
    }
}

fn network_kind_label(value: system_services::NetworkInterfaceKind) -> String {
    match value {
        system_services::NetworkInterfaceKind::Wired => i18n::tr!("shell-network-kind-wired"),
        system_services::NetworkInterfaceKind::Wireless => i18n::tr!("shell-network-kind-wireless"),
        system_services::NetworkInterfaceKind::Virtual => i18n::tr!("shell-network-kind-virtual"),
        system_services::NetworkInterfaceKind::Unknown => i18n::tr!("shell-network-kind-unknown"),
    }
}

fn network_link_label(value: system_services::NetworkLinkState) -> String {
    match value {
        system_services::NetworkLinkState::Up => i18n::tr!("shell-network-link-up"),
        system_services::NetworkLinkState::Down => i18n::tr!("shell-network-link-down"),
        system_services::NetworkLinkState::Unknown => i18n::tr!("shell-network-link-unknown"),
    }
}

fn battery_state_label(state: system_services::BatteryState) -> String {
    match state {
        system_services::BatteryState::Charging => i18n::tr!("shell-battery-charging"),
        system_services::BatteryState::Discharging => i18n::tr!("shell-battery-discharging"),
        system_services::BatteryState::Full => i18n::tr!("shell-battery-full"),
        system_services::BatteryState::Empty => i18n::tr!("shell-battery-empty"),
        system_services::BatteryState::Unknown => i18n::tr!("shell-battery-unknown"),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/session/presentation/view_models/localization_tests.rs"]
mod localization_tests;
