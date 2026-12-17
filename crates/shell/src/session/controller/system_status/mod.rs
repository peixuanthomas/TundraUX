pub(in crate::session) mod details;
mod input;
use crate::session::window_launch::{WindowApplication, WindowOwner};
use crate::session::*;
use system_services::{MetricState, NetworkState, StoragePressure, StorageState};
use tundra_sdk::dashboard::{
    DashboardTemplate, Effect, Event, History, Metric, Pressure, Reading, Volume,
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
        self.dashboard_model()
            .metrics
            .iter()
            .copied()
            .map(metric_kind)
            .collect()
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
        self.dashboard_model()
            .overview
            .iter()
            .copied()
            .map(metric_kind)
    }

    pub(in crate::session) fn dashboard_update(&mut self, event: Event) -> Option<Effect> {
        let app = &mut self.pages.system_status.dashboard_app;
        app.get_or_init(new_dashboard);
        app.get_mut().unwrap().update(event).pop()
    }

    fn navigate_dashboard(&mut self, detail: Option<Metric>) {
        self.dashboard_update(detail.map_or(Event::Back, Event::Open));
        let kind = self.dashboard_model().detail.map(metric_kind);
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
        self.pages.system_status.system_status_dashboard_draft = None;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages.system_status.system_status_discard_dialog = false;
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
        self.pages.diagnostics.repair_progress = None;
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
                    available: volume.available_bytes.map(format_bytes),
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
        self.pages.system_status.system_status_dashboard_draft = None;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages.system_status.system_status_discard_dialog = false;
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
            self.notify_status(
                if matches!(
                    kind,
                    storage::SystemStatusWidgetKind::Storage
                        | storage::SystemStatusWidgetKind::Network
                        | storage::SystemStatusWidgetKind::TopProcesses
                ) {
                    i18n::LocalizedText::from(i18n::msg!(
                        "shell-administrator-permission-is-required"
                    ))
                } else {
                    i18n::LocalizedText::from(i18n::msg!("shell-details-are-unavailable"))
                },
            );
            return;
        }
        self.pages.system_status.system_status_selected_widget = Some(kind);
        self.navigate_dashboard(Some(metric(kind)));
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
        ) || self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_some()
        {
            return;
        }
        let dashboard = self.system_status_dashboard_config();
        let Some(Effect::Status(message)) = self.dashboard_update(Event::Edit {
            revision: self.workspace_profile_revision(),
            metrics: dashboard.widgets.iter().copied().map(metric).collect(),
        }) else {
            return;
        };
        self.begin_workspace_draft();
        self.pages.system_status.system_status_dashboard_draft = Some(dashboard);
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages.system_status.system_status_discard_dialog = false;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
        self.notify_status(message);
        self.ensure_system_status_widget_selection();
        self.restore_system_status_widget_focus();
    }

    pub(in crate::session) fn request_cancel_system_status_dashboard_edit(&mut self) {
        let changed = self.system_status_dashboard_is_dirty();
        if let Some(Effect::Status(message)) = self.dashboard_update(Event::Cancel { changed }) {
            self.end_system_status_dashboard_edit(message);
        } else if self.dashboard_model().confirm_discard {
            self.pages.system_status.system_status_discard_dialog = true;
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
        self.pages.system_status.system_status_dashboard_draft = None;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_size_picker = None;
        self.pages.system_status.system_status_discard_dialog = false;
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
        self.pages.system_status.system_status_discard_dialog = false;
        self.pages
            .system_status
            .system_status_discard_confirm_selected = true;
    }

    pub(in crate::session) fn save_system_status_dashboard(&mut self) {
        let Some(dashboard) = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .clone()
        else {
            return;
        };
        if !self.system_status_save_enabled() {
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
        let Some(Effect::Save { request, revision }) =
            self.dashboard_update(Event::Save { changed: true })
        else {
            return;
        };
        if crate::session_services::SessionServicesClient::current().is_some() {
            let queued = (|| -> io::Result<()> {
                let revision = revision
                    .ok_or_else(|| io::Error::other(i18n::tr!("workspace-services-unavailable")))?;
                let patch = crate::session_services::SessionProfile {
                    appearance: None,
                    dashboard: Some(dashboard.clone()),
                };
                let operation = workspace_protocol::ServiceOperation::WriteProfile {
                    revision,
                    profile: crate::session_services::SessionServicesClient::encode(&patch)?,
                };
                let draft = (
                    self.pages.common.workspace_draft,
                    self.pages
                        .system_status
                        .system_status_dashboard_draft
                        .clone(),
                );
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
                    if (
                        state.pages.common.workspace_draft,
                        state
                            .pages
                            .system_status
                            .system_status_dashboard_draft
                            .clone(),
                    ) == draft
                    {
                        state.finish_system_status_dashboard_save(request, result);
                    } else if state.pages.common.workspace_draft == draft.0 {
                        let revision = result
                            .is_ok()
                            .then(|| state.workspace_profile_revision())
                            .flatten();
                        state.dashboard_update(Event::Superseded(request, revision));
                        if let Err(error) = result {
                            state.notify_page_error(error);
                        }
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
        if self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_some()
        {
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
            let model = ui::SystemStatusSizePickerViewModel {
                selected: picker.selected,
                query: picker.query.clone(),
                editing: picker.editing.clone(),
            };
            if let Some(next) = model.visible_indices().first() {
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
        if self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_none()
        {
            self.begin_system_status_dashboard_edit();
        }
        if let Some(Effect::Include(target, message)) =
            self.dashboard_update(Event::Include(metric(kind)))
            && let Some(dashboard) = self
                .pages
                .system_status
                .system_status_dashboard_draft
                .as_mut()
            && dashboard.add_widget(metric_kind(target))
        {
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
        if let Some(Effect::Exclude(target, message)) =
            self.dashboard_update(Event::Exclude(metric(kind)))
            && let Some(dashboard) = self
                .pages
                .system_status
                .system_status_dashboard_draft
                .as_mut()
            && dashboard.remove_widget(metric_kind(target))
        {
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
        let profile = storage_profile(layout.profile);
        let next = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .as_ref()
            .and_then(|dashboard| {
                dashboard
                    .layout(profile)
                    .placements
                    .iter()
                    .find(|placement| placement.kind == kind)
            })
            .map(|placement| placement.size.cycle());
        if let (Some(dashboard), Some(next)) = (
            self.pages
                .system_status
                .system_status_dashboard_draft
                .as_mut(),
            next,
        ) {
            dashboard.resize_widget(profile, kind, next);
        }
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
        if self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_none()
        {
            return;
        }
        let profile = storage_profile(layout.profile);
        let Some(size) = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .as_ref()
            .and_then(|dashboard| {
                dashboard
                    .layout(profile)
                    .placements
                    .iter()
                    .find(|placement| placement.kind == kind)
                    .map(|placement| placement.size)
            })
        else {
            return;
        };
        let selected = match size {
            storage::SystemStatusWidgetSize::Small => 0,
            storage::SystemStatusWidgetSize::Wide => 1,
            storage::SystemStatusWidgetSize::Large => 2,
        };
        self.pages.system_status.system_status_dashboard_focus =
            ui::SystemStatusDashboardFocus::Size;
        self.pages.system_status.system_status_add_picker = None;
        self.pages.system_status.system_status_picker_window_start = None;
        self.pages.system_status.system_status_size_picker = Some(SystemStatusSizePickerState {
            selected,
            anchor,
            ..Default::default()
        });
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
        if self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_none()
        {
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
            let model = ui::SystemStatusSizePickerViewModel {
                selected: picker.selected,
                query: picker.query.clone(),
                editing: picker.editing.clone(),
            };
            let indices = model.visible_indices();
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
        if index < 3 {
            if let Some(picker) = self.pages.system_status.system_status_size_picker.as_mut() {
                picker.selected = index;
            }
        }
    }

    pub(in crate::session) fn apply_system_status_size_picker(&mut self) {
        let Some(index) = self
            .pages
            .system_status
            .system_status_size_picker
            .as_ref()
            .map(|picker| picker.selected)
        else {
            return;
        };
        if !self
            .to_system_status_view_model()
            .and_then(|model| model.dashboard.size_picker)
            .is_some_and(|picker| picker.visible_indices().contains(&index))
        {
            return;
        }
        let (Some(kind), Some((_, layout))) = (
            self.pages.system_status.system_status_selected_widget,
            self.system_status_layout(),
        ) else {
            return;
        };
        let size = match index {
            0 => storage::SystemStatusWidgetSize::Small,
            1 => storage::SystemStatusWidgetSize::Wide,
            2 => storage::SystemStatusWidgetSize::Large,
            _ => return,
        };
        if let Some(dashboard) = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .as_mut()
        {
            dashboard.resize_widget(storage_profile(layout.profile), kind, size);
            self.pages.system_status.system_status_size_picker = None;
            self.pages.system_status.system_status_dashboard_focus =
                ui::SystemStatusDashboardFocus::Size;
        }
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
        let profile = storage_profile(layout.profile);
        let target = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .as_ref()
            .and_then(|dashboard| {
                dashboard
                    .layout(profile)
                    .placements
                    .iter()
                    .find(|placement| placement.kind == kind)
            })
            .map(|placement| {
                (
                    u8::try_from((i16::from(placement.column) + column_delta).max(0))
                        .unwrap_or(u8::MAX),
                    u16::try_from((i32::from(placement.row) + i32::from(row_delta)).max(0))
                        .unwrap_or(u16::MAX),
                )
            });
        if let (Some(dashboard), Some((column, row))) = (
            self.pages
                .system_status
                .system_status_dashboard_draft
                .as_mut(),
            target,
        ) {
            dashboard.move_widget(profile, kind, column, row);
        }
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
        let widgets = model.dashboard.widgets(layout.profile);
        if widgets.is_empty() {
            self.pages.system_status.system_status_selected_widget = None;
            self.pages.system_status.system_status_dashboard_focus = if self
                .pages
                .system_status
                .system_status_dashboard_draft
                .is_some()
            {
                ui::SystemStatusDashboardFocus::Add
            } else {
                ui::SystemStatusDashboardFocus::Edit
            };
            return;
        }
        let current = self
            .pages
            .system_status
            .system_status_selected_widget
            .map(ui_widget_kind)
            .and_then(|kind| widgets.iter().find(|widget| widget.kind == kind));
        let Some(current) = current else {
            self.pages.system_status.system_status_selected_widget =
                Some(storage_widget_kind(widgets[0].kind));
            self.pages.system_status.system_status_dashboard_focus =
                ui::SystemStatusDashboardFocus::Widget(widgets[0].kind);
            return;
        };
        // Logical bounds retain offscreen cards and are not distorted by viewport clipping.
        let bounds = |widget: &ui::SystemStatusWidgetViewModel| {
            let x = i32::from(widget.column);
            let y = i32::from(widget.row);
            let right = x + i32::from(widget.size.cols());
            let bottom = y + i32::from(widget.size.rows());
            if column_delta == 0 {
                (y, bottom, x, right)
            } else {
                (x, right, y, bottom)
            }
        };
        let (start, end, cross_start, cross_end) = bounds(current);
        let candidate = widgets
            .iter()
            .filter(|widget| widget.kind != current.kind)
            .filter_map(|widget| {
                let (other_start, other_end, other_cross_start, other_cross_end) = bounds(widget);
                let primary = match (column_delta, row_delta) {
                    (-1, 0) | (0, -1) => start - other_end,
                    (1, 0) | (0, 1) => other_start - end,
                    _ => return None,
                };
                if primary < 0 {
                    return None;
                }
                let aligned = other_cross_start < cross_end && other_cross_end > cross_start;
                let secondary = (cross_start - other_cross_end)
                    .max(other_cross_start - cross_end)
                    .max(0);
                let distance = i64::from(primary).pow(2) + i64::from(secondary).pow(2);
                let center_offset =
                    (cross_start + cross_end - other_cross_start - other_cross_end).abs();
                // Prefer neighbors across the same edge before considering diagonal cards.
                Some((
                    (!aligned, distance, center_offset, widget.row, widget.column),
                    widget.kind,
                ))
            })
            .min_by_key(|(score, _)| *score)
            .map(|(_, kind)| storage_widget_kind(kind));
        if let Some(candidate) = candidate {
            self.pages.system_status.system_status_selected_widget = Some(candidate);
            self.pages.system_status.system_status_dashboard_focus =
                ui::SystemStatusDashboardFocus::Widget(ui_widget_kind(candidate));
            self.scroll_system_status_focused_widget_into_view(ui_widget_kind(candidate));
        }
    }

    pub(in crate::session) fn system_status_dashboard_focus_order(
        &self,
    ) -> Vec<ui::SystemStatusDashboardFocus> {
        let Some((model, layout)) = self.system_status_layout() else {
            return Vec::new();
        };
        let mut widgets = model
            .dashboard
            .widgets(layout.profile)
            .iter()
            .collect::<Vec<_>>();
        widgets.sort_by_key(|widget| (widget.row, widget.column));
        let mut order = widgets
            .into_iter()
            .map(|widget| ui::SystemStatusDashboardFocus::Widget(widget.kind))
            .collect::<Vec<_>>();
        let actions = model.dashboard.actions;
        if model.dashboard.editing {
            for (disabled, focus) in [
                (actions.add_disabled, ui::SystemStatusDashboardFocus::Add),
                (actions.size_disabled, ui::SystemStatusDashboardFocus::Size),
                (
                    actions.remove_disabled,
                    ui::SystemStatusDashboardFocus::Remove,
                ),
                (actions.save_disabled, ui::SystemStatusDashboardFocus::Save),
                (false, ui::SystemStatusDashboardFocus::Cancel),
            ] {
                if !disabled {
                    order.push(focus);
                }
            }
        } else {
            if !actions.edit_disabled {
                order.push(ui::SystemStatusDashboardFocus::Edit);
            }
            if !actions.refresh_disabled {
                order.push(ui::SystemStatusDashboardFocus::Refresh);
            }
            order.push(ui::SystemStatusDashboardFocus::Diagnostics);
        }
        order
    }

    pub(in crate::session) fn move_system_status_dashboard_focus(&mut self, delta: isize) {
        let order = self.system_status_dashboard_focus_order();
        if order.is_empty() {
            return;
        }
        let current = order
            .iter()
            .position(|focus| *focus == self.pages.system_status.system_status_dashboard_focus)
            .unwrap_or_else(|| {
                if delta < 0 {
                    0
                } else {
                    order.len().saturating_sub(1)
                }
            });
        let next = (current as isize + delta).rem_euclid(order.len() as isize) as usize;
        self.pages.system_status.system_status_dashboard_focus = order[next];
        if let ui::SystemStatusDashboardFocus::Widget(kind) = order[next] {
            self.pages.system_status.system_status_selected_widget =
                Some(storage_widget_kind(kind));
            self.scroll_system_status_focused_widget_into_view(kind);
        }
    }

    pub(in crate::session) fn scroll_system_status_focused_widget_into_view(
        &mut self,
        kind: ui::SystemStatusWidgetKind,
    ) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(widget) = model
            .dashboard
            .widgets(layout.profile)
            .iter()
            .find(|widget| widget.kind == kind)
        else {
            return;
        };
        let capacity = layout
            .visible_row_end
            .saturating_sub(layout.visible_row_start);
        if widget.row < layout.visible_row_start {
            self.pages.system_status.system_status_dashboard_scroll_row = widget.row;
        } else if widget.row.saturating_add(widget.size.rows()) > layout.visible_row_end {
            self.pages.system_status.system_status_dashboard_scroll_row = widget
                .row
                .saturating_add(widget.size.rows())
                .saturating_sub(capacity);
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
        let editing = self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_some();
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
        if self
            .pages
            .system_status
            .system_status_dashboard_draft
            .is_none()
        {
            return;
        }
        self.select_system_status_widget(kind);
        let Some((_, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(widget) = layout
            .widgets
            .iter()
            .find(|widget| widget.kind == kind && !widget.preview)
        else {
            return;
        };
        let grab_column = coordinates
            .0
            .saturating_sub(widget.area.x)
            .checked_div(layout.column_stride.max(1))
            .unwrap_or(0)
            .min(widget.size.cols().saturating_sub(1));
        let hidden_rows = layout
            .visible_row_start
            .saturating_sub(widget.logical_row)
            .min(widget.size.rows().saturating_sub(1));
        let visible_grab_row = coordinates
            .1
            .saturating_sub(widget.area.y)
            .checked_div(ui::LOGICAL_ROW_HEIGHT + ui::LOGICAL_ROW_GAP)
            .unwrap_or(0);
        let grab_row = hidden_rows
            .saturating_add(visible_grab_row)
            .min(widget.size.rows().saturating_sub(1));
        self.pages.system_status.system_status_widget_drag = Some(SystemStatusWidgetDragState {
            kind: storage_widget_kind(kind),
            profile: storage_profile(layout.profile),
            origin: self
                .pages
                .system_status
                .system_status_dashboard_draft
                .clone()
                .expect("dashboard edit draft checked"),
            grab_column,
            grab_row,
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
        let pointer_column = coordinates
            .0
            .saturating_sub(layout.canvas.x)
            .checked_div(layout.column_stride.max(1))
            .unwrap_or(0)
            .min(layout.column_count.saturating_sub(1));
        let pointer_row = layout.visible_row_start.saturating_add(
            coordinates
                .1
                .saturating_sub(layout.canvas.y)
                .checked_div(ui::LOGICAL_ROW_HEIGHT + ui::LOGICAL_ROW_GAP)
                .unwrap_or(0),
        );
        let mut next = drag.origin;
        next.move_widget(
            drag.profile,
            drag.kind,
            u8::try_from(pointer_column.saturating_sub(drag.grab_column)).unwrap_or(u8::MAX),
            pointer_row.saturating_sub(drag.grab_row),
        );
        self.pages.system_status.system_status_dashboard_draft = Some(next);
    }

    pub(in crate::session) fn finish_system_status_widget_drag(
        &mut self,
        coordinates: CellPosition,
    ) {
        self.update_system_status_widget_drag(coordinates);
        self.pages.system_status.system_status_widget_drag = None;
        self.clamp_system_status_dashboard_scroll();
    }

    pub(in crate::session) fn system_status_save_enabled(&self) -> bool {
        self.pages
            .system_status
            .dashboard_app
            .get()
            .is_some_and(|app| app.page().can_save)
            && self.system_status_dashboard_is_dirty()
    }

    pub(in crate::session) fn system_status_dashboard_is_dirty(&self) -> bool {
        self.pages
            .system_status
            .system_status_dashboard_draft
            .as_ref()
            .is_some_and(|draft| *draft != self.system_status_dashboard_baseline())
    }

    pub(in crate::session) fn system_status_picker_kind_enabled(
        &self,
        kind: storage::SystemStatusWidgetKind,
    ) -> bool {
        self.system_status_widget_allowed(kind)
            && !self
                .system_status_dashboard_config()
                .widgets
                .contains(&kind)
            && self.system_status_widget_unavailable_reason(kind).is_none()
    }

    pub(in crate::session) fn system_status_has_addable_widget(&self) -> bool {
        self.system_status_widget_kinds()
            .iter()
            .copied()
            .any(|kind| self.system_status_picker_kind_enabled(kind))
    }

    pub(in crate::session) fn system_status_widget_unavailable_reason(
        &self,
        kind: storage::SystemStatusWidgetKind,
    ) -> Option<i18n::LocalizedText> {
        if !self.system_status_widget_allowed(kind) {
            return Some(i18n::LocalizedText::from(i18n::msg!(
                "shell-administrator-permission-is-required"
            )));
        }
        let metrics = &self.app.system_status_snapshot()?.metrics;
        match kind {
            storage::SystemStatusWidgetKind::Temperature => match &metrics.thermal {
                MetricState::Unavailable { reason } => Some(reason.clone().into()),
                _ => None,
            },
            storage::SystemStatusWidgetKind::Battery => match &metrics.batteries {
                MetricState::Unavailable { reason } => Some(reason.clone().into()),
                _ => None,
            },
            _ => None,
        }
    }

    pub(in crate::session) fn system_status_dashboard_config(
        &self,
    ) -> storage::SystemStatusDashboardConfig {
        self.pages
            .system_status
            .system_status_dashboard_draft
            .clone()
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
            .unwrap_or(
                if self
                    .pages
                    .system_status
                    .system_status_dashboard_draft
                    .is_some()
                {
                    ui::SystemStatusDashboardFocus::Add
                } else {
                    ui::SystemStatusDashboardFocus::Edit
                },
            );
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

    pub(in crate::session) fn scroll_system_status(&mut self, delta: i8) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        if matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) {
            let content_rows = model
                .dashboard
                .widgets(layout.profile)
                .iter()
                .map(|widget| widget.row.saturating_add(widget.size.rows()))
                .max()
                .unwrap_or(0);
            let visible_rows = layout
                .visible_row_end
                .saturating_sub(layout.visible_row_start);
            let maximum = content_rows.saturating_sub(visible_rows);
            self.pages.system_status.system_status_dashboard_scroll_row = if delta < 0 {
                layout
                    .visible_row_start
                    .saturating_sub(u16::from(delta.unsigned_abs()))
            } else {
                layout
                    .visible_row_start
                    .saturating_add(u16::from(delta as u8))
                    .min(maximum)
            };
            return;
        }
        let max = model.item_count().saturating_sub(layout.visible_capacity);
        self.pages.system_status.system_status_scroll_offset = if delta < 0 {
            layout
                .visible_start
                .saturating_sub(delta.unsigned_abs() as usize)
        } else {
            layout.visible_start.saturating_add(delta as usize).min(max)
        };
        if layout.visible_capacity > 0 {
            self.pages.system_status.system_status_selected_row =
                self.pages.system_status.system_status_selected_row.clamp(
                    self.pages.system_status.system_status_scroll_offset,
                    (self.pages.system_status.system_status_scroll_offset
                        + layout.visible_capacity
                        - 1)
                    .min(model.item_count().saturating_sub(1)),
                );
        }
    }

    pub(in crate::session) fn begin_system_status_scrollbar_drag(
        &mut self,
        coordinates: CellPosition,
    ) {
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(track) = layout.scrollbar else {
            return;
        };
        let (content_length, viewport_length, viewport_start) = if matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        ) {
            (
                model
                    .dashboard
                    .widgets(layout.profile)
                    .iter()
                    .map(|widget| widget.row.saturating_add(widget.size.rows()))
                    .max()
                    .unwrap_or(0) as usize,
                layout
                    .visible_row_end
                    .saturating_sub(layout.visible_row_start) as usize,
                layout.visible_row_start as usize,
            )
        } else {
            (
                model.item_count(),
                layout.visible_capacity,
                layout.visible_start,
            )
        };
        let scrollbar =
            ui::components::Scrollbar::new(content_length, viewport_length, viewport_start);
        let (relative_start, thumb_len) = scrollbar.thumb_range(track);
        let thumb_start = track.y.saturating_add(relative_start);
        let thumb_end = thumb_start.saturating_add(thumb_len);
        let grab_offset = if coordinates.1 >= thumb_start && coordinates.1 < thumb_end {
            coordinates.1 - thumb_start
        } else {
            thumb_len / 2
        };
        self.scrollbar_drag = Some(ScrollbarDragState::SystemStatus { grab_offset });
        self.drag_system_status_scrollbar(coordinates);
    }

    pub(in crate::session) fn drag_system_status_scrollbar(&mut self, coordinates: CellPosition) {
        let Some(ScrollbarDragState::SystemStatus { grab_offset }) = self.scrollbar_drag else {
            return;
        };
        let Some((model, layout)) = self.system_status_layout() else {
            return;
        };
        let Some(track) = layout.scrollbar else {
            self.clear_system_status_scrollbar_drag();
            return;
        };
        let dashboard = matches!(
            self.pages.system_status.system_status_route,
            ui::SystemStatusRoute::Dashboard
        );
        let (content_length, viewport_length, viewport_start) = if dashboard {
            (
                model
                    .dashboard
                    .widgets(layout.profile)
                    .iter()
                    .map(|widget| widget.row.saturating_add(widget.size.rows()))
                    .max()
                    .unwrap_or(0) as usize,
                layout
                    .visible_row_end
                    .saturating_sub(layout.visible_row_start) as usize,
                layout.visible_row_start as usize,
            )
        } else {
            (
                model.item_count(),
                layout.visible_capacity,
                layout.visible_start,
            )
        };
        let scrollbar =
            ui::components::Scrollbar::new(content_length, viewport_length, viewport_start);
        let (_, thumb_len) = scrollbar.thumb_range(track);
        let next = scrollbar_window_start(
            coordinates.1,
            grab_offset,
            track.y,
            track.height,
            thumb_len,
            content_length,
            viewport_length,
        );
        if dashboard {
            self.pages.system_status.system_status_dashboard_scroll_row =
                u16::try_from(next).unwrap_or(u16::MAX);
            return;
        }
        self.pages.system_status.system_status_scroll_offset = next;
        if layout.visible_capacity > 0 {
            self.pages.system_status.system_status_selected_row =
                self.pages.system_status.system_status_selected_row.clamp(
                    self.pages.system_status.system_status_scroll_offset,
                    (self.pages.system_status.system_status_scroll_offset
                        + layout.visible_capacity
                        - 1)
                    .min(model.item_count().saturating_sub(1)),
                );
        }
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

fn metric(kind: storage::SystemStatusWidgetKind) -> Metric {
    match kind {
        storage::SystemStatusWidgetKind::SystemOverview => Metric::Overview,
        storage::SystemStatusWidgetKind::Cpu => Metric::Cpu,
        storage::SystemStatusWidgetKind::Memory => Metric::Memory,
        storage::SystemStatusWidgetKind::Storage => Metric::Storage,
        storage::SystemStatusWidgetKind::Network => Metric::Network,
        storage::SystemStatusWidgetKind::Temperature => Metric::Temperature,
        storage::SystemStatusWidgetKind::Battery => Metric::Battery,
        storage::SystemStatusWidgetKind::UptimeLoad => Metric::UptimeLoad,
        storage::SystemStatusWidgetKind::TopProcesses => Metric::TopProcesses,
        storage::SystemStatusWidgetKind::Diagnostics => Metric::Diagnostics,
    }
}

fn metric_kind(metric: Metric) -> storage::SystemStatusWidgetKind {
    match metric {
        Metric::Overview => storage::SystemStatusWidgetKind::SystemOverview,
        Metric::Cpu => storage::SystemStatusWidgetKind::Cpu,
        Metric::Memory => storage::SystemStatusWidgetKind::Memory,
        Metric::Storage => storage::SystemStatusWidgetKind::Storage,
        Metric::Network => storage::SystemStatusWidgetKind::Network,
        Metric::Temperature => storage::SystemStatusWidgetKind::Temperature,
        Metric::Battery => storage::SystemStatusWidgetKind::Battery,
        Metric::UptimeLoad => storage::SystemStatusWidgetKind::UptimeLoad,
        Metric::TopProcesses => storage::SystemStatusWidgetKind::TopProcesses,
        Metric::Diagnostics => storage::SystemStatusWidgetKind::Diagnostics,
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

pub(in crate::session) const fn ui_widget_size(
    size: storage::SystemStatusWidgetSize,
) -> ui::SystemStatusWidgetSize {
    match size {
        storage::SystemStatusWidgetSize::Small => ui::SystemStatusWidgetSize::Small,
        storage::SystemStatusWidgetSize::Wide => ui::SystemStatusWidgetSize::Wide,
        storage::SystemStatusWidgetSize::Large => ui::SystemStatusWidgetSize::Large,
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

pub(in crate::session) fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
