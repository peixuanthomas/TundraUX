pub(in crate::session) mod details;
mod input;
use crate::process_host::registry::STATUS_LAYOUT;
use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use system_services::{MetricState, NetworkState, StoragePressure, StorageState};
use tundra_sdk::dashboard::{
    DashboardTemplate, Effect, Event, History, Metric, PlacementChange, Pressure, Reading, Volume,
};
use tundra_sdk::{App, Instance, Launch, RequestId};

fn new_dashboard() -> Instance<DashboardTemplate> {
    let mut app = crate::process_host::registry::system_status();
    app.start(Launch::default());
    app
}

impl ShellSession {
    pub(in crate::session) fn dashboard_model(&self) -> tundra_sdk::dashboard::Page<'_> {
        self.pages
            .system_status
            .dashboard_app
            .get_or_init(new_dashboard)
            .page()
    }

    pub(in crate::session) fn system_status_widget_kinds(
        &self,
    ) -> Vec<storage::SystemStatusWidgetKind> {
        self.dashboard_model().metrics.to_vec()
    }

    pub(in crate::session) fn system_status_history(&self) -> &History {
        static EMPTY: std::sync::LazyLock<History> = std::sync::LazyLock::new(History::default);
        self.system_status_monitor
            .as_ref()
            .map(|app| app.page().history)
            .unwrap_or(&EMPTY)
    }

    pub(in crate::session) fn system_status_refresh_revision(&self) -> Option<u64> {
        self.pages
            .system_status
            .dashboard_app
            .get()?
            .page()
            .refresh_revision
    }

    pub(in crate::session) fn system_status_overview_metrics(
        &self,
    ) -> impl Iterator<Item = storage::SystemStatusWidgetKind> + '_ {
        self.dashboard_model().overview.iter().copied()
    }

    pub(in crate::session) fn dashboard_update(&mut self, event: Event) -> Option<Effect> {
        let app = &mut self.pages.system_status.dashboard_app;
        app.get_or_init(new_dashboard);
        app.get_mut().unwrap().update(event).pop()
    }

    fn navigate_dashboard(&mut self, detail: Option<Metric>) {
        self.dashboard_update(detail.map_or(Event::Back, Event::Open));
        let kind = self.dashboard_model().detail;
        self.pages.system_status.system_status_route = match kind {
            Some(kind) => ui::SystemStatusRoute::Detail(ui_widget_kind(kind).detail()),
            None => ui::SystemStatusRoute::Dashboard,
        };
        self.pages.system_status.system_status_tab = match kind {
            Some(storage::SystemStatusWidgetKind::Storage) => ui::SystemStatusTab::Storage,
            Some(storage::SystemStatusWidgetKind::Network) => ui::SystemStatusTab::Network,
            Some(storage::SystemStatusWidgetKind::Diagnostics) => ui::SystemStatusTab::Health,
            _ => ui::SystemStatusTab::Overview,
        };
        self.pages.system_status.system_status_selected_row = 0;
        self.pages.system_status.system_status_scroll_offset = 0;
        self.clear_system_status_scrollbar_drag();
    }

    pub(in crate::session) fn open_system_status(&mut self) {
        let Some(session) = self.app.auth_session() else {
            return;
        };
        if session.role == UserRole::Guest {
            return;
        }
        if self.route_window_launch(WindowLaunch::SystemStatus) {
            return;
        }
        if self
            .settings_task_runtime
            .set_system_status_active(true)
            .is_err()
        {
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "shell-system-status-service-unavailable"
            )));
            return;
        }
        self.enter_new_page(ShellScreen::SystemStatus);
        self.navigate_dashboard(None);
        self.pages.system_status.system_status_dashboard_scroll_row = 0;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
        self.pages.system_status.system_status_widget_drag = None;
        self.ensure_system_status_widget_selection();
        self.restore_system_status_widget_focus();
        self.clamp_system_status_dashboard_scroll();
        self.pages.system_status.system_status_selected_row = 0;
        self.pages.system_status.system_status_scroll_offset = 0;
        self.pages.diagnostics.diagnostics_tab = ui::DiagnosticsTab::Health;
        self.pages.diagnostics.diagnostics_list_window_start = 0;
        self.pages.diagnostics.diagnostics_list_window_is_explicit = false;
        self.pages.diagnostics.jobs.progress = None;
        self.diagnostics_restart_required = self.diagnostics_restart_is_required();
        if self.diagnostics_task_runtime.is_some() {
            self.request_diagnostics_scan();
        } else if self.app.diagnostics_snapshot().is_none() {
            self.notify_page_error(i18n::msg!("shell-diagnostics-runtime-is-unavailable"));
        }
    }

    pub(in crate::session) fn close_system_status(&mut self) {
        self.return_from_screen(ShellScreen::SystemStatus);
    }

    pub(in crate::session) fn refresh_system_status(&mut self) {
        let revision = self
            .app
            .system_status_snapshot()
            .map(|s| s.revision)
            .unwrap_or(0);
        if let Some(Effect::Refresh) = self.dashboard_update(Event::Refresh(revision))
            && self.settings_task_runtime.refresh_system_status().is_err()
        {
            self.dashboard_update(Event::RefreshFailed);
            self.notify_status(i18n::LocalizedText::from(i18n::msg!(
                "shell-system-status-service-unavailable"
            )));
        }
    }

    pub(in crate::session) fn apply_system_status_snapshot(
        &mut self,
        snapshot: crate::host_state::StatusSnapshot,
    ) -> bool {
        let selected_key = if self.active_screen() == ShellScreen::SystemStatus {
            self.to_system_status_view_model().and_then(|m| {
                m.table_data()
                    .1
                    .get(self.pages.system_status.system_status_selected_row)
                    .and_then(|row| row.first().cloned())
            })
        } else {
            None
        };
        if self.system_status_refresh_revision().is_some() {
            self.dashboard_update(Event::Refreshed(snapshot.revision));
        }
        if self.system_status_monitor_enabled() {
            self.record_system_status_history(&snapshot);
        }
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetSystemStatusSnapshot(Some(snapshot.clone())),
            Instant::now(),
        );
        if let Some(key) = selected_key {
            self.pages.system_status.system_status_selected_row = self
                .to_system_status_view_model()
                .and_then(|m| {
                    m.table_data()
                        .1
                        .iter()
                        .position(|row| row.first() == Some(&key))
                })
                .unwrap_or(0);
        }
        self.evaluate_system_status_alerts(&snapshot)
            || self.active_screen() == ShellScreen::SystemStatus
    }

    fn system_status_monitor_enabled(&self) -> bool {
        matches!(
            self.window_owner,
            WindowOwner::Local
                | WindowOwner::Shell
                | WindowOwner::App(WindowApplication::SystemStatus)
        ) && self
            .app
            .auth_session()
            .is_some_and(|session| session.role != UserRole::Guest)
    }

    pub(in crate::session) fn evaluate_system_status_alerts(
        &mut self,
        snapshot: &crate::host_state::StatusSnapshot,
    ) -> bool {
        if !self.system_status_monitor_enabled() {
            return false;
        }
        let volumes = match &snapshot.storage {
            StorageState::Ready(value) => Some(&value.volumes),
            StorageState::Stale { last_good, .. } => Some(&last_good.volumes),
            _ => None,
        }
        .map(|volumes| {
            volumes
                .iter()
                .map(|volume| Volume {
                    id: volume.identifier.clone(),
                    pressure: match volume.pressure {
                        StoragePressure::Low => Pressure::Low,
                        StoragePressure::Critical => Pressure::Critical,
                        StoragePressure::Normal => Pressure::Normal,
                        StoragePressure::Unknown => Pressure::Unknown,
                    },
                    available: volume.available_bytes.map(tundra_sdk::files::format_bytes),
                })
                .collect()
        });
        let connected = match &snapshot.network {
            NetworkState::Ready(value) => Some(value.has_active_link),
            NetworkState::Stale { last_good, .. } => Some(last_good.has_active_link),
            _ => None,
        };
        let effects = self
            .system_status_monitor
            .get_or_insert_with(new_dashboard)
            .update(Event::Sample { volumes, connected });
        self.apply_system_status_alerts(effects)
    }

    fn apply_system_status_alerts(&mut self, effects: Vec<Effect>) -> bool {
        let mut changed = false;
        for effect in effects {
            match effect {
                Effect::Alert {
                    key,
                    message,
                    critical,
                } => {
                    let tone = if critical {
                        ui::NotificationTone::Critical
                    } else {
                        ui::NotificationTone::Warning
                    };
                    self.notify_alert_with_key(&key, message, tone);
                    changed = true;
                }
                Effect::Resolve(key) => {
                    changed |= self
                        .app
                        .notification_center()
                        .alert_message_for_key(&key)
                        .is_some();
                    self.resolve_notification_alert(&key);
                }
                _ => {}
            }
        }
        changed
    }

    pub(in crate::session) fn reset_system_status_trackers(&mut self) {
        if let Some(mut monitor) = self.system_status_monitor.take() {
            self.apply_system_status_alerts(monitor.update(Event::Reset));
        }
        self.pages.system_status.dashboard_app.take();
        self.pages.system_status.system_status_route = ui::SystemStatusRoute::Dashboard;
        self.pages.system_status.system_status_selected_widget = None;
        self.pages.system_status.system_status_dashboard_focus =
            ui::SystemStatusDashboardFocus::default();
        self.pages.system_status.system_status_dashboard_scroll_row = 0;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
        self.pages.system_status.system_status_widget_drag = None;
        self.clear_system_status_scrollbar_drag();
    }

    pub(in crate::session) fn set_system_status_tab(&mut self, tab: ui::SystemStatusTab) {
        self.navigate_dashboard(match tab {
            ui::SystemStatusTab::Overview => None,
            ui::SystemStatusTab::Storage => Some(Metric::Storage),
            ui::SystemStatusTab::Network => Some(Metric::Network),
            ui::SystemStatusTab::Health => Some(Metric::Diagnostics),
        });
        self.clear_diagnostics_scrollbar_drag();
        if let Some(diagnostics_tab) = tab.diagnostics_tab() {
            self.pages.diagnostics.diagnostics_tab = diagnostics_tab;
            self.pages.diagnostics.diagnostics_list_window_start = 0;
            self.pages.diagnostics.diagnostics_list_window_is_explicit = false;
            self.clamp_diagnostics_selection();
        }
    }

    pub(in crate::session) fn open_system_status_detail(
        &mut self,
        kind: storage::SystemStatusWidgetKind,
    ) {
        if !self.system_status_widget_detail_allowed(kind) {
            self.notify_status((STATUS_LAYOUT.detail_denied)(kind));
            return;
        }
        self.pages.system_status.system_status_selected_widget = Some(kind);
        self.navigate_dashboard(Some(kind));
        if let Some(tab) = ui_widget_kind(kind).detail().diagnostics_tab() {
            self.pages.diagnostics.diagnostics_tab = tab;
            self.clear_diagnostics_scrollbar_drag();
            self.pages.diagnostics.diagnostics_list_window_start = 0;
            self.pages.diagnostics.diagnostics_list_window_is_explicit = false;
            self.clamp_diagnostics_selection();
        }
    }

    pub(in crate::session) fn back_from_system_status_detail(&mut self) {
        self.navigate_dashboard(None);
        self.clear_diagnostics_scrollbar_drag();
    }

    pub(in crate::session) fn begin_system_status_dashboard_edit(&mut self) {
        if !matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) || self.dashboard_model().editing
        {
            return;
        }
        let dashboard = self.system_status_dashboard_config();
        let Some(Effect::Status(message)) = self.dashboard_update(Event::Edit {
            revision: self.workspace_profile_revision(),
            dashboard,
        }) else {
            return;
        };
        self.begin_workspace_draft();
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
        self.notify_status(message);
        self.ensure_system_status_widget_selection();
        self.restore_system_status_widget_focus();
    }

    pub(in crate::session) fn request_cancel_system_status_dashboard_edit(&mut self) {
        if let Some(Effect::Status(message)) = self.dashboard_update(Event::Cancel) {
            self.end_system_status_dashboard_edit(message);
        } else if self.dashboard_model().confirm_discard {
            self.pages
                .system_status
                .system_status_discard_confirm_selected = true;
        }
    }

    pub(in crate::session) fn finish_cancel_system_status_dashboard_edit(&mut self) {
        if let Some(Effect::Status(message)) = self.dashboard_update(Event::Discard) {
            self.end_system_status_dashboard_edit(message);
        }
    }

    fn end_system_status_dashboard_edit(&mut self, message: i18n::LocalizedText) {
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
        self.pages.system_status.system_status_widget_drag = None;
        self.notify_status(message);
        self.ensure_system_status_widget_selection();
        self.restore_system_status_widget_focus();
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn continue_system_status_dashboard_edit(&mut self) {
        self.dashboard_update(Event::Continue);
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
    }

    pub(in crate::session) fn save_system_status_dashboard(&mut self) {
        if !self.dashboard_model().can_save {
            return;
        }
        let Some(storage) = self.storage_manager.clone() else {
            self.notify_page_error(i18n::msg!("shell-storage-unavailable"));
            return;
        };
        let Some(actor) = self.app.auth_session().cloned() else {
            self.notify_page_error(i18n::msg!("shell-login-required"));
            return;
        };
        let Some(Effect::Save {
            request,
            revision,
            dashboard,
        }) = self.dashboard_update(Event::Save)
        else {
            return;
        };
        if crate::session_services::SessionServicesClient::current().is_some() {
            let queued = (|| -> io::Result<()> {
                let revision = revision
                    .ok_or_else(|| io::Error::other(i18n::tr!("workspace-services-unavailable")))?;
                let patch = crate::session_services::SessionProfile {
                    appearance: None,
                    dashboard: Some(dashboard),
                };
                let operation = workspace_protocol::ServiceOperation::WriteProfile {
                    revision,
                    profile: crate::session_services::SessionServicesClient::encode(&patch)?,
                };
                let draft = self.pages.common.workspace_draft;
                self.submit_workspace_write(operation, true, move |state, result| {
                    let result = result
                        .and_then(|value| match value {
                            workspace_protocol::ServiceValue::Versioned { value, .. } => {
                                serde_json::from_value(value).map_err(io::Error::other)
                            }
                            workspace_protocol::ServiceValue::Empty => {
                                Err(io::ErrorKind::InvalidData.into())
                            }
                        })
                        .map(|profile| state.apply_workspace_profile(profile))
                        .map_err(|error| error.to_string().into());
                    if state.pages.common.workspace_draft == draft {
                        state.finish_system_status_dashboard_save(request, result);
                    }
                })
            })();
            if let Err(error) = queued {
                self.finish_system_status_dashboard_save(request, Err(error.to_string().into()));
            }
            return;
        }
        let saved = storage
            .update_profile(&actor.username, |profile| {
                profile.system_status_dashboard = dashboard
            })
            .map(|profile| {
                self.app.dispatch_at(
                    crate::host_state::SessionCommand::SetActiveSystemStatusDashboard(Some(
                        profile.system_status_dashboard,
                    )),
                    Instant::now(),
                )
            })
            .map(|_| ())
            .map_err(|error| error.to_string().into());
        self.finish_system_status_dashboard_save(request, saved);
    }

    fn finish_system_status_dashboard_save(
        &mut self,
        request: RequestId,
        saved: Result<(), i18n::LocalizedText>,
    ) {
        let saved = saved.map(|()| self.workspace_profile_revision());
        match self.dashboard_update(Event::Saved(request, saved)) {
            Some(Effect::Status(message)) => self.end_system_status_dashboard_edit(message),
            Some(Effect::Error(error)) => self.notify_page_error(error),
            _ => {}
        }
    }

    pub(in crate::session) fn open_system_status_add_picker(&mut self) {
        self.open_system_status_add_picker_at(None);
    }

    fn open_system_status_add_picker_at(&mut self, anchor: Option<CellPosition>) {
        if !matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) || !self.system_status_has_addable_widget()
        {
            return;
        }
        if self.dashboard_model().editing {
            self.pages.system_status.system_status_dashboard_focus =
                ui::SystemStatusDashboardFocus::Add;
        }
        self.pages.system_status.system_status_size_picker = None;
        let selected = self
            .system_status_widget_kinds()
            .iter()
            .position(|kind| self.system_status_picker_kind_enabled(*kind))
            .expect("addable widget checked");
        self.pages.system_status.system_status_picker_window_start = None;
        self.pages.system_status.system_status_add_picker = Some(SystemStatusAddPickerState {
            selected,
            anchor,
            ..Default::default()
        });
    }

    pub(in crate::session) fn open_system_status_add_quick_menu(&mut self, anchor: CellPosition) {
        if !matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) || !self.system_status_has_addable_widget()
        {
            return;
        }
        self.open_system_status_add_picker_at(Some(anchor));
    }

    pub(in crate::session) fn close_system_status_add_picker(&mut self) {
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
    }

    pub(in crate::session) fn edit_system_status_picker(&mut self, input: InputEvent) {
        self.pages.system_status.system_status_picker_window_start = None;
        if let Some(picker) = self.pages.system_status.system_status_add_picker.as_mut() {
            picker
                .editing
                .handle_event(&mut picker.query, input, Rect::default());
            let next = self
                .to_system_status_view_model()
                .and_then(|model| model.dashboard.picker)
                .and_then(|picker| {
                    picker
                        .visible_indices()
                        .into_iter()
                        .find(|index| picker.items[*index].enabled)
                });
            if let Some(next) = next {
                self.pages
                    .system_status
                    .system_status_add_picker
                    .as_mut()
                    .unwrap()
                    .selected = next;
            }
        } else if let Some(picker) = self.pages.system_status.system_status_size_picker.as_mut() {
            picker
                .editing
                .handle_event(&mut picker.query, input, Rect::default());
            if let Some(next) = picker.visible_indices().first() {
                picker.selected = *next;
            }
        }
    }

    pub(in crate::session) fn move_system_status_add_picker(&mut self, delta: isize) {
        self.pages.system_status.system_status_picker_window_start = None;
        let Some(current) = self
            .pages
            .system_status
            .system_status_add_picker
            .as_ref()
            .map(|picker| picker.selected)
        else {
            return;
        };
        let kinds = self.system_status_widget_kinds();
        let count = kinds.len();
        for step in 1..=count {
            let next =
                (current as isize + delta * step as isize).rem_euclid(count as isize) as usize;
            if self.system_status_picker_kind_enabled(kinds[next])
                && self
                    .to_system_status_view_model()
                    .and_then(|model| model.dashboard.picker)
                    .is_some_and(|picker| picker.visible_indices().contains(&next))
            {
                if let Some(picker) = self.pages.system_status.system_status_add_picker.as_mut() {
                    picker.selected = next;
                }
                return;
            }
        }
    }

    pub(in crate::session) fn select_system_status_picker_item(&mut self, index: usize) {
        if self
            .system_status_widget_kinds()
            .get(index)
            .is_some_and(|kind| self.system_status_picker_kind_enabled(*kind))
        {
            if let Some(picker) = self.pages.system_status.system_status_add_picker.as_mut() {
                picker.selected = index;
            }
        }
    }

    pub(in crate::session) fn activate_system_status_picker_item(&mut self, index: usize) {
        let Some(kind) = self.system_status_widget_kinds().get(index).copied() else {
            return;
        };
        if !self.system_status_picker_kind_enabled(kind) {
            return;
        }
        if let Some(picker) = self.pages.system_status.system_status_add_picker.as_mut() {
            picker.selected = index;
        }
        self.add_selected_system_status_widget();
    }

    pub(in crate::session) fn add_selected_system_status_widget(&mut self) {
        let Some(index) = self
            .pages
            .system_status
            .system_status_add_picker
            .as_ref()
            .map(|picker| picker.selected)
        else {
            return;
        };
        let Some(kind) = self.system_status_widget_kinds().get(index).copied() else {
            return;
        };
        if !self.system_status_picker_kind_enabled(kind)
            || !self
                .to_system_status_view_model()
                .and_then(|model| model.dashboard.picker)
                .is_some_and(|picker| picker.visible_indices().contains(&index))
        {
            return;
        }
        if !self.dashboard_model().editing {
            self.begin_system_status_dashboard_edit();
        }
        if let Some(Effect::Status(message)) = self.dashboard_update(Event::Include(kind)) {
            self.pages.system_status.system_status_selected_widget = Some(kind);
            self.pages.system_status.system_status_dashboard_focus =
                ui::SystemStatusDashboardFocus::Widget(ui_widget_kind(kind));
            self.notify_status(message);
            self.scroll_system_status_focused_widget_into_view(ui_widget_kind(kind));
        }
        self.pages.system_status.system_status_add_picker = None;
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn remove_selected_system_status_widget(&mut self) {
        let Some(kind) = self.pages.system_status.system_status_selected_widget else {
            return;
        };
        if let Some(Effect::Status(message)) = self.dashboard_update(Event::Exclude(kind)) {
            self.notify_status(message);
            self.pages.system_status.system_status_selected_widget = None;
            self.ensure_system_status_widget_selection();
            self.pages.system_status.system_status_dashboard_focus = self
                .pages
                .system_status
                .system_status_selected_widget
                .map(ui_widget_kind)
                .map(ui::SystemStatusDashboardFocus::Widget)
                .unwrap_or(ui::SystemStatusDashboardFocus::Add);
            if let Some(selected) = self.pages.system_status.system_status_selected_widget {
                self.scroll_system_status_focused_widget_into_view(ui_widget_kind(selected));
            }
            self.clamp_system_status_dashboard_scroll();
        }
    }

    pub(in crate::session) fn cycle_selected_system_status_widget_size(&mut self) {
        let Some(kind) = self.pages.system_status.system_status_selected_widget else {
            return;
        };
        let Some((_, layout)) = self.system_status_layout() else {
            return;
        };
        self.dashboard_update(Event::Arrange {
            profile: storage_profile(layout.profile),
            metric: kind,
            change: PlacementChange::CycleSize,
        });
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn open_system_status_size_picker(&mut self) {
        self.open_system_status_size_picker_at(None);
    }

    fn open_system_status_size_picker_at(&mut self, anchor: Option<CellPosition>) {
        let (Some(kind), Some((_, layout))) = (
            self.pages.system_status.system_status_selected_widget,
            self.system_status_layout(),
        ) else {
            return;
        };
        let model = self.dashboard_model();
        let Some(selected) = model
            .draft
            .and_then(|draft| draft.placement(storage_profile(layout.profile), kind))
            .and_then(|item| model.sizes.iter().position(|size| *size == item.size))
        else {
            return;
        };
        let picker = ui::SystemStatusSizePickerViewModel {
            sizes: model.sizes.to_vec(),
            selected,
            anchor,
            ..Default::default()
        };
        self.pages.system_status.system_status_dashboard_focus =
            ui::SystemStatusDashboardFocus::Size;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_picker_window_start = None;
        self.pages.system_status.system_status_size_picker = Some(picker);
    }

    pub(in crate::session) fn open_system_status_widget_quick_menu(
        &mut self,
        kind: ui::SystemStatusWidgetKind,
        anchor: CellPosition,
    ) {
        if !matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) {
            return;
        }
        if !self.dashboard_model().editing {
            self.begin_system_status_dashboard_edit();
        }
        self.select_system_status_widget(kind);
        self.open_system_status_size_picker_at(Some(anchor));
    }

    pub(in crate::session) fn close_system_status_size_picker(&mut self) {
        self.pages.system_status.system_status_size_picker = None;
        self.pages.system_status.system_status_dashboard_focus =
            ui::SystemStatusDashboardFocus::Size;
    }

    pub(in crate::session) fn move_system_status_size_picker(&mut self, delta: isize) {
        self.pages.system_status.system_status_picker_window_start = None;
        if let Some(picker) = self.pages.system_status.system_status_size_picker.as_mut() {
            let indices = picker.visible_indices();
            if indices.is_empty() {
                return;
            }
            let index = indices
                .iter()
                .position(|index| *index == picker.selected)
                .unwrap_or(0);
            picker.selected =
                indices[(index as isize + delta).rem_euclid(indices.len() as isize) as usize];
        }
    }

    pub(in crate::session) fn select_system_status_size_picker_item(&mut self, index: usize) {
        if let Some(picker) = self.pages.system_status.system_status_size_picker.as_mut()
            && index < picker.sizes.len()
        {
            picker.selected = index;
        }
    }

    pub(in crate::session) fn apply_system_status_size_picker(&mut self) {
        let Some(picker) = &self.pages.system_status.system_status_size_picker else {
            return;
        };
        if !picker.visible_indices().contains(&picker.selected) {
            return;
        }
        let size = picker.sizes[picker.selected];
        let (Some(kind), Some((_, layout))) = (
            self.pages.system_status.system_status_selected_widget,
            self.system_status_layout(),
        ) else {
            return;
        };
        self.dashboard_update(Event::Arrange {
            profile: storage_profile(layout.profile),
            metric: kind,
            change: PlacementChange::Resize(size),
        });
        self.close_system_status_size_picker();
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn move_selected_system_status_widget(
        &mut self,
        column_delta: i16,
        row_delta: i16,
    ) {
        let Some(kind) = self.pages.system_status.system_status_selected_widget else {
            return;
        };
        let Some((_, layout)) = self.system_status_layout() else {
            return;
        };
        self.dashboard_update(Event::Arrange {
            profile: storage_profile(layout.profile),
            metric: kind,
            change: PlacementChange::MoveBy {
                columns: column_delta,
                rows: row_delta,
            },
        });
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn select_system_status_widget_direction(
        &mut self,
        column_delta: i8,
        row_delta: i8,
    ) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let focused = self
            .pages
            .system_status
            .system_status_selected_widget
            .map(ui_widget_kind);
        if let Some(candidate) = layout.widget_neighbor(&model, focused, column_delta, row_delta) {
            self.select_system_status_widget(candidate);
            self.scroll_system_status_focused_widget_into_view(candidate);
        } else if model.dashboard.widgets(layout.profile).is_empty() {
            self.pages.system_status.system_status_selected_widget = None;
            self.pages.system_status.system_status_dashboard_focus = if model.dashboard.editing {
                ui::SystemStatusDashboardFocus::Add
            } else {
                ui::SystemStatusDashboardFocus::Edit
            };
        }
    }

    pub(in crate::session) fn system_status_dashboard_focus_order(
        &self,
    ) -> Vec<ui::SystemStatusDashboardFocus> {
        self.system_status_layout()
            .map_or_else(Vec::new, |(model, layout)| {
                layout.dashboard_focus_order(&model)
            })
    }

    pub(in crate::session) fn move_system_status_dashboard_focus(&mut self, delta: isize) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(focus) = layout.step_dashboard_focus(&model, delta) else {
            return;
        };
        self.pages.system_status.system_status_dashboard_focus = focus;
        if let ui::SystemStatusDashboardFocus::Widget(kind) = focus {
            self.pages.system_status.system_status_selected_widget =
                Some(storage_widget_kind(kind));
            self.scroll_system_status_focused_widget_into_view(kind);
        }
    }

    pub(in crate::session) fn scroll_system_status_focused_widget_into_view(
        &mut self,
        kind: ui::SystemStatusWidgetKind,
    ) {
        if let Some((model, layout)) = self.system_status_layout()
            && let Some(offset) = layout.reveal_widget(&model, kind)
        {
            self.pages.system_status.system_status_dashboard_scroll_row = offset;
        }
    }

    pub(in crate::session) fn activate_system_status_dashboard_focus(&mut self) {
        use ui::SystemStatusDashboardFocus as Focus;
        if !self
            .system_status_dashboard_focus_order()
            .contains(&self.pages.system_status.system_status_dashboard_focus)
        {
            return;
        }
        let editing = self.dashboard_model().editing;
        match (
            editing,
            self.pages.system_status.system_status_dashboard_focus,
        ) {
            (false, Focus::Widget(kind)) => {
                self.open_system_status_detail(storage_widget_kind(kind))
            }
            (false, Focus::Edit) => self.begin_system_status_dashboard_edit(),
            (false, Focus::Refresh) => self.refresh_system_status(),
            (true, Focus::Add) => self.open_system_status_add_picker(),
            (true, Focus::Size) => self.open_system_status_size_picker(),
            (true, Focus::Remove) => self.remove_selected_system_status_widget(),
            (true, Focus::Save) => self.save_system_status_dashboard(),
            (true, Focus::Cancel) => self.request_cancel_system_status_dashboard_edit(),
            (false, Focus::Diagnostics) => {
                self.open_system_status_detail(storage::SystemStatusWidgetKind::Diagnostics)
            }
            _ => {}
        }
    }

    pub(in crate::session) fn select_system_status_widget(
        &mut self,
        kind: ui::SystemStatusWidgetKind,
    ) {
        self.pages.system_status.system_status_selected_widget = Some(storage_widget_kind(kind));
        self.pages.system_status.system_status_dashboard_focus =
            ui::SystemStatusDashboardFocus::Widget(kind);
    }

    pub(in crate::session) fn begin_system_status_widget_drag(
        &mut self,
        kind: ui::SystemStatusWidgetKind,
        coordinates: CellPosition,
    ) {
        if !self.dashboard_model().editing {
            return;
        }
        let Some((_, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(grab) = layout.grab_widget(kind, coordinates) else {
            return;
        };
        self.select_system_status_widget(kind);
        self.pages.system_status.system_status_widget_drag = Some(SystemStatusWidgetDragState {
            kind: storage_widget_kind(kind),
            profile: storage_profile(layout.profile),
            origin: self
                .dashboard_model()
                .draft
                .cloned()
                .expect("dashboard edit draft checked"),
            grab,
        });
    }

    pub(in crate::session) fn update_system_status_widget_drag(
        &mut self,
        coordinates: CellPosition,
    ) {
        let Some(drag) = self.pages.system_status.system_status_widget_drag.clone() else {
            return;
        };
        let Some((_, layout)) = self.system_status_layout() else {
            return;
        };
        let Some((column, row)) = layout.widget_drop(drag.grab, coordinates) else {
            return;
        };
        self.dashboard_update(Event::Arrange {
            profile: drag.profile,
            metric: drag.kind,
            change: PlacementChange::Drag {
                origin: drag.origin,
                column,
                row,
            },
        });
    }

    pub(in crate::session) fn finish_system_status_widget_drag(
        &mut self,
        coordinates: CellPosition,
    ) {
        self.update_system_status_widget_drag(coordinates);
        self.pages.system_status.system_status_widget_drag = None;
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn system_status_picker_kind_enabled(
        &self,
        kind: storage::SystemStatusWidgetKind,
    ) -> bool {
        self.system_status_widget_unavailable_reason(&self.system_status_dashboard_config(), kind)
            .is_none()
    }

    pub(in crate::session) fn system_status_has_addable_widget(&self) -> bool {
        let dashboard = self.system_status_dashboard_config();
        self.dashboard_model().metrics.iter().any(|kind| {
            self.system_status_widget_unavailable_reason(&dashboard, *kind)
                .is_none()
        })
    }

    pub(in crate::session) fn system_status_widget_unavailable_reason(
        &self,
        dashboard: &storage::SystemStatusDashboardConfig,
        kind: Metric,
    ) -> Option<i18n::LocalizedText> {
        fn unavailable<T>(state: &MetricState<T>) -> Option<&str> {
            match state {
                MetricState::Unavailable { reason } => Some(reason.as_str()),
                _ => None,
            }
        }
        let allowed = self.system_status_widget_allowed(kind);
        let metrics = self
            .app
            .system_status_snapshot()
            .filter(|_| allowed)
            .map(|snapshot| &snapshot.metrics);
        (STATUS_LAYOUT.disabled_reason)(
            dashboard,
            kind,
            allowed,
            metrics.and_then(|m| unavailable(&m.thermal)),
            metrics.and_then(|m| unavailable(&m.batteries)),
        )
    }

    pub(in crate::session) fn system_status_dashboard_config(
        &self,
    ) -> storage::SystemStatusDashboardConfig {
        self.dashboard_model()
            .draft
            .cloned()
            .unwrap_or_else(|| self.system_status_dashboard_baseline())
    }

    fn system_status_dashboard_baseline(&self) -> storage::SystemStatusDashboardConfig {
        self.app
            .active_system_status_dashboard()
            .cloned()
            .unwrap_or_else(|| {
                storage::SystemStatusDashboardConfig::for_role(
                    self.app
                        .auth_session()
                        .map(|session| session.role.as_str())
                        .unwrap_or("User"),
                )
            })
    }

    pub(in crate::session) fn system_status_widget_allowed(
        &self,
        _kind: storage::SystemStatusWidgetKind,
    ) -> bool {
        let role = self.app.auth_session().map(|session| session.role);
        role.is_some_and(|role| role != UserRole::Guest)
    }

    pub(in crate::session) fn system_status_widget_detail_allowed(
        &self,
        kind: storage::SystemStatusWidgetKind,
    ) -> bool {
        self.system_status_widget_allowed(kind)
    }

    pub(in crate::session) fn ensure_system_status_widget_selection(&mut self) {
        let dashboard = self.system_status_dashboard_config();
        let selected_valid = self
            .pages
            .system_status
            .system_status_selected_widget
            .is_some_and(|selected| {
                dashboard.widgets.contains(&selected) && self.system_status_widget_allowed(selected)
            });
        if !selected_valid {
            self.pages.system_status.system_status_selected_widget = dashboard
                .widgets
                .into_iter()
                .find(|kind| self.system_status_widget_allowed(*kind));
        }
    }

    pub(in crate::session) fn restore_system_status_widget_focus(&mut self) {
        self.pages.system_status.system_status_dashboard_focus = self
            .pages
            .system_status
            .system_status_selected_widget
            .map(ui_widget_kind)
            .map(ui::SystemStatusDashboardFocus::Widget)
            .unwrap_or(if self.dashboard_model().editing {
                ui::SystemStatusDashboardFocus::Add
            } else {
                ui::SystemStatusDashboardFocus::Edit
            });
    }

    fn record_system_status_history(&mut self, snapshot: &crate::host_state::StatusSnapshot) {
        let metrics = &snapshot.metrics;
        self.system_status_monitor
            .get_or_insert_with(new_dashboard)
            .update(Event::Record(Reading {
                observed_at: metrics.sampled_at.into(),
                uptime_seconds: match &metrics.uptime {
                    MetricState::Ready(value) => Some(value.seconds),
                    _ => None,
                },
                cpu_percent: match &metrics.cpu {
                    MetricState::Ready(value) => Some(value.usage_percent),
                    _ => None,
                },
                memory_used_total: match &metrics.memory {
                    MetricState::Ready(value) => Some((value.used_bytes, value.total_bytes)),
                    _ => None,
                },
                bytes_per_second: match &metrics.network_io {
                    MetricState::Ready(value) => Some((
                        value.total_received_bytes_per_second,
                        value.total_transmitted_bytes_per_second,
                    )),
                    _ => None,
                },
                temperatures_celsius: match &metrics.thermal {
                    MetricState::Ready(values) => values
                        .iter()
                        .map(|value| value.temperature_celsius)
                        .collect(),
                    _ => Vec::new(),
                },
            }));
    }

    pub(in crate::session) fn system_status_layout(
        &self,
    ) -> Option<(ui::SystemStatusViewModel, ui::SystemStatusLayout)> {
        let ui::ShellLayout::Full { main, .. } =
            self.shell_layout_for(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1))
        else {
            return None;
        };
        let model = self.to_system_status_view_model()?;
        let layout = ui::system_status_layout(main, &model);
        Some((model, layout))
    }
    pub(in crate::session) fn clamp_system_status_dashboard_scroll(&mut self) {
        if let Some((_, layout)) = self.system_status_layout() {
            self.pages.system_status.system_status_dashboard_scroll_row = layout.visible_row_start;
        }
    }

    pub(in crate::session) fn navigate_system_status(
        &mut self,
        command: ui::components::ListNavigation,
    ) {
        if let Some((model, layout)) = self.system_status_layout() {
            self.pages.system_status.system_status_selected_row =
                layout.navigate_detail(&model, command);
        }
    }

    pub(in crate::session) fn scroll_system_status(&mut self, delta: i8, page: bool) {
        if let Some((model, layout)) = self.system_status_layout() {
            self.apply_system_status_scroll(layout.scroll(&model, delta, page));
        }
    }

    fn apply_system_status_scroll(&mut self, next: ui::SystemStatusScrollPosition) {
        match next {
            ui::SystemStatusScrollPosition::Dashboard(row) => {
                self.pages.system_status.system_status_dashboard_scroll_row = row;
            }
            ui::SystemStatusScrollPosition::Detail { offset, focused } => {
                self.pages.system_status.system_status_scroll_offset = offset;
                self.pages.system_status.system_status_selected_row = focused;
            }
        }
    }

    pub(in crate::session) fn begin_system_status_scrollbar_drag(
        &mut self,
        coordinates: CellPosition,
    ) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(bar) = layout.scrollbar_layout(&model) else {
            return;
        };
        let grab_offset = if (bar.thumb.y..bar.thumb.bottom()).contains(&coordinates.1) {
            bar.grab_at(coordinates)
        } else {
            bar.thumb.height / 2
        };
        self.scrollbar_drag = Some(ScrollbarDragState::SystemStatus { grab_offset });
        self.apply_system_status_scroll(
            layout.scroll_position(&model, bar.offset_at(coordinates, grab_offset)),
        );
    }

    pub(in crate::session) fn drag_system_status_scrollbar(&mut self, coordinates: CellPosition) {
        let Some(ScrollbarDragState::SystemStatus { grab_offset }) = self.scrollbar_drag else {
            return;
        };
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(bar) = layout.scrollbar_layout(&model) else {
            self.clear_system_status_scrollbar_drag();
            return;
        };
        self.apply_system_status_scroll(
            layout.scroll_position(&model, bar.offset_at(coordinates, grab_offset)),
        );
    }

    pub(in crate::session) fn clear_system_status_scrollbar_drag(&mut self) -> bool {
        if matches!(
            self.scrollbar_drag,
            Some(ScrollbarDragState::SystemStatus { .. })
        ) {
            self.scrollbar_drag = None;
            true
        } else {
            false
        }
    }
}

pub(in crate::session) const fn ui_widget_kind(
    kind: storage::SystemStatusWidgetKind,
) -> ui::SystemStatusWidgetKind {
    match kind {
        storage::SystemStatusWidgetKind::SystemOverview => {
            ui::SystemStatusWidgetKind::SystemOverview
        }
        storage::SystemStatusWidgetKind::Cpu => ui::SystemStatusWidgetKind::Cpu,
        storage::SystemStatusWidgetKind::Memory => ui::SystemStatusWidgetKind::Memory,
        storage::SystemStatusWidgetKind::Storage => ui::SystemStatusWidgetKind::Storage,
        storage::SystemStatusWidgetKind::Network => ui::SystemStatusWidgetKind::Network,
        storage::SystemStatusWidgetKind::Temperature => ui::SystemStatusWidgetKind::Temperature,
        storage::SystemStatusWidgetKind::Battery => ui::SystemStatusWidgetKind::Battery,
        storage::SystemStatusWidgetKind::UptimeLoad => ui::SystemStatusWidgetKind::UptimeLoad,
        storage::SystemStatusWidgetKind::TopProcesses => ui::SystemStatusWidgetKind::TopProcesses,
        storage::SystemStatusWidgetKind::Diagnostics => ui::SystemStatusWidgetKind::Diagnostics,
    }
}

pub(in crate::session) const fn storage_widget_kind(
    kind: ui::SystemStatusWidgetKind,
) -> storage::SystemStatusWidgetKind {
    match kind {
        ui::SystemStatusWidgetKind::SystemOverview => {
            storage::SystemStatusWidgetKind::SystemOverview
        }
        ui::SystemStatusWidgetKind::Cpu => storage::SystemStatusWidgetKind::Cpu,
        ui::SystemStatusWidgetKind::Memory => storage::SystemStatusWidgetKind::Memory,
        ui::SystemStatusWidgetKind::Storage => storage::SystemStatusWidgetKind::Storage,
        ui::SystemStatusWidgetKind::Network => storage::SystemStatusWidgetKind::Network,
        ui::SystemStatusWidgetKind::Temperature => storage::SystemStatusWidgetKind::Temperature,
        ui::SystemStatusWidgetKind::Battery => storage::SystemStatusWidgetKind::Battery,
        ui::SystemStatusWidgetKind::UptimeLoad => storage::SystemStatusWidgetKind::UptimeLoad,
        ui::SystemStatusWidgetKind::TopProcesses => storage::SystemStatusWidgetKind::TopProcesses,
        ui::SystemStatusWidgetKind::Diagnostics => storage::SystemStatusWidgetKind::Diagnostics,
    }
}

pub(in crate::session) const fn storage_profile(
    profile: ui::SystemStatusDashboardProfile,
) -> storage::DashboardProfile {
    match profile {
        ui::SystemStatusDashboardProfile::Wide => storage::DashboardProfile::Wide,
        ui::SystemStatusDashboardProfile::Narrow => storage::DashboardProfile::Narrow,
    }
}
