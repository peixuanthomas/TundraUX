use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NotificationPointerCapture {
    pub(super) notification_id: u64,
    pub(super) action_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DragTracker {
    pub(super) button: PointerButton,
    pub(super) origin_coordinates: CellPosition,
    pub(super) last_coordinates: CellPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrollbarDragState {
    ExplorerLocations {
        grab_offset: u16,
    },
    Home {
        grab_offset: u16,
    },
    Launcher {
        grab_offset: u16,
    },
    Explorer {
        grab_offset: u16,
    },
    Diagnostics {
        grab_offset: u16,
    },
    SystemStatus {
        grab_offset: u16,
    },
    Editor {
        axis: ScrollbarAxis,
        grab_offset: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrollbarAxis {
    Vertical,
    Horizontal,
}

pub(super) fn scrollbar_window_start(
    pointer_position: u16,
    grab_offset: u16,
    track_start: u16,
    track_length: u16,
    thumb_length: u16,
    content_length: usize,
    viewport_length: usize,
) -> usize {
    let travel = usize::from(track_length.saturating_sub(thumb_length));
    let maximum = content_length.saturating_sub(viewport_length);
    if travel == 0 || maximum == 0 {
        return 0;
    }
    let pointer_offset = usize::from(pointer_position.saturating_sub(track_start));
    let thumb_start = pointer_offset
        .saturating_sub(usize::from(grab_offset))
        .min(travel);
    maximum
        .saturating_mul(thumb_start)
        .saturating_add(travel / 2)
        / travel
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EditorTableResizeState {
    pub(super) table_id: ui::NodeId,
    pub(super) column_index: usize,
    pub(super) start_x: u16,
    pub(super) start_width: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditorCursorDirection {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EditorCursorAccelerationState {
    pub(super) direction: EditorCursorDirection,
    pub(super) started_at: Instant,
    pub(super) last_event_at: Instant,
    pub(super) reports_repeat: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorSettingsDialogState {
    pub(super) interaction: ui::components::FormInteraction,
    pub(super) draft: storage::EditorConfig,
    pub(super) selected: ui::EditorSettingsField,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsPickerState {
    pub(super) editing: ui::components::TextEditState,
    pub(super) options: Vec<(String, String)>,
    pub(super) kind: ui::SettingsPickerKind,
    pub(super) query: String,
    pub(super) selected_index: usize,
    pub(super) window_start: usize,
    pub(super) image_icons_supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsColorEditorState {
    pub(super) editing: ui::components::TextEditState,
    pub(super) kind: ui::SettingsPickerKind,
    pub(super) value: String,
    pub(super) error: Option<i18n::LocalizedText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsWeatherLocationEditorState {
    pub(super) editing: ui::components::TextEditState,
    pub(super) value: String,
    pub(super) error: Option<i18n::LocalizedText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsFileExtensionsEditorState {
    pub(super) editing: ui::components::TextEditState,
    pub(super) value: String,
    pub(super) error: Option<i18n::LocalizedText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsTimeSyncServerEditorState {
    pub(super) editing: ui::components::TextEditState,
    pub(super) value: String,
    pub(super) error: Option<i18n::LocalizedText>,
    pub(super) validating: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsAnimationEditorState {
    pub(super) form: ui::components::FormDialog,
    pub(super) reset_speed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsNumberEditorState {
    pub(super) field: ui::SettingsField,
    pub(super) title: String,
    pub(super) input: ui::components::TextInput,
    pub(super) minimum: u32,
    pub(super) maximum: u32,
    pub(super) step: u32,
    pub(super) error: Option<i18n::LocalizedText>,
    pub(super) selected_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsState {
    pub(super) focus: ui::SettingsFocus,
    pub(super) form_selected: usize,
    pub(super) form_interaction: ui::components::FormInteraction,
    pub(super) application: ui::SettingsApplication,
    pub(super) system_time: crate::session::controller::SystemTimeSettings,
    pub(super) animation_editor: Option<SettingsAnimationEditorState>,
    pub(super) number_editor: Option<SettingsNumberEditorState>,
    pub(super) category: ui::SettingsCategory,
    pub(super) selected_field: ui::SettingsField,
    pub(super) status: i18n::LocalizedText,
    pub(super) scroll_offset: u16,
    pub(super) picker: Option<SettingsPickerState>,
    pub(super) color_editor: Option<SettingsColorEditorState>,
    pub(super) weather_location_editor: Option<SettingsWeatherLocationEditorState>,
    pub(super) file_extensions_editor: Option<SettingsFileExtensionsEditorState>,
    pub(super) time_sync_server_editor: Option<SettingsTimeSyncServerEditorState>,
    pub(super) time_sync_validation_request_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SystemStatusAlertLevel {
    Low,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct SystemStatusMetricHistory {
    pub(super) cpu: VecDeque<SystemStatusHistoryPoint>,
    pub(super) memory: VecDeque<SystemStatusHistoryPoint>,
    pub(super) network_received: VecDeque<SystemStatusHistoryPoint>,
    pub(super) network_transmitted: VecDeque<SystemStatusHistoryPoint>,
    pub(super) temperature: VecDeque<SystemStatusHistoryPoint>,
    pub(super) last_uptime_seconds: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SystemStatusHistoryPoint {
    pub(super) observed_at: chrono::DateTime<chrono::Utc>,
    pub(super) value: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct SystemStatusAddPickerState {
    pub(super) query: String,
    pub(super) editing: ui::components::TextEditState,
    pub(super) selected: usize,
    pub(super) anchor: Option<CellPosition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SettingsUpdateState {
    pub(super) mode: storage::LinuxUpdateMode,
    pub(super) ubuntu_system: bool,
    pub(super) activity: Option<ui::components::UpdateActivityViewModel>,
    pub(super) check_result: Option<app::update::UpdateCheckResult>,
    pub(super) git_selected: Option<usize>,
    pub(super) git_offset: usize,
    pub(super) phase: Option<app::update::UpdatePhase>,
    pub(super) status: i18n::LocalizedText,
    pub(super) error: Option<i18n::LocalizedText>,
    pub(super) confirmed_sha: Option<String>,
    pub(super) confirm_selected: bool,
    pub(super) busy: bool,
}

impl Default for SettingsUpdateState {
    fn default() -> Self {
        Self {
            mode: storage::LinuxUpdateMode::default(),
            ubuntu_system: false,
            activity: None,
            check_result: None,
            git_selected: None,
            git_offset: 0,
            phase: None,
            status: i18n::msg!("startup-update-unchecked").into(),
            error: None,
            confirmed_sha: None,
            confirm_selected: true,
            busy: false,
        }
    }
}

impl SettingsUpdateState {
    pub(super) fn selected_build(&self) -> Option<&str> {
        let check = self.check_result.as_ref()?;
        if self.ubuntu_system && check.release.is_none() {
            return None;
        }
        Some(
            self.git_selected
                .and_then(|index| check.git_rows().get(index))
                .and_then(|row| row.commit.as_ref())
                .map_or(check.head_sha.as_str(), |commit| commit.sha.as_str()),
        )
    }

    pub(super) fn build_available(&self, identity: &app::update::BuildIdentity) -> bool {
        let Some(check) = &self.check_result else {
            return false;
        };
        if self.ubuntu_system {
            return check.release.is_some()
                && matches!(
                    check.relation,
                    app::update::UpdateRelation::Behind { .. }
                        | app::update::UpdateRelation::Unknown
                );
        }
        identity.dirty
            || if check.release.is_some() {
                check.relation != app::update::UpdateRelation::Identical
            } else {
                self.selected_build() != identity.commit_sha.as_deref()
            }
    }

    pub(super) fn append_output(&mut self, text: &str) {
        let activity = self.activity.get_or_insert_with(Default::default);
        for line in text.lines() {
            activity.output.push(
                line.chars()
                    .filter(|ch| !ch.is_control() || *ch == '\t')
                    .take(4096)
                    .collect(),
            );
        }
        let excess = activity.output.len().saturating_sub(200);
        activity.output.drain(..excess);
    }

    pub(super) fn apply_progress(&mut self, progress: app::update::UpdateProgress) {
        use app::update::UpdateProgressDetail as Detail;
        use ui::components::UpdateMeterViewModel as Meter;
        let percent = |done: u64, total: Option<u64>, finished: bool| {
            if finished {
                Some(100)
            } else {
                total
                    .filter(|total| *total > 0)
                    .map(|total| ((u128::from(done) * 100 / u128::from(total)).min(99)) as u16)
            }
        };
        match progress.detail {
            Detail::Output => {
                self.append_output(&progress.message);
                return;
            }
            Detail::Download {
                received,
                total,
                finished,
            } => {
                let percent = percent(received, total, finished);
                let size = format!("{:.2} MiB", received as f64 / 1048576.0);
                let label = match percent {
                    Some(value) => {
                        i18n::msg!("progress-download-known", percent = value, size = size).into()
                    }
                    None => i18n::msg!("progress-download-unknown", size = size).into(),
                };
                self.activity.get_or_insert_with(Default::default).download = Meter {
                    percent,
                    label,
                    display_basis_points: None,
                };
            }
            Detail::Compilation {
                completed,
                total,
                finished,
            } => {
                let percent = percent(completed, total, finished);
                let label = if finished {
                    i18n::msg!("progress-compile-complete").into()
                } else if let Some(total) = total {
                    i18n::msg!(
                        "progress-compile-known",
                        percent = percent.unwrap_or(0),
                        completed = completed,
                        total = total
                    )
                    .into()
                } else {
                    i18n::msg!("progress-compile-preparing").into()
                };
                self.activity
                    .get_or_insert_with(Default::default)
                    .compilation = Meter {
                    percent,
                    label,
                    display_basis_points: None,
                };
            }
            Detail::Status => {
                if self.activity.is_some() {
                    self.append_output(&progress.message);
                }
            }
        }
        self.phase = Some(progress.phase.clone());
        self.status = i18n::msg!(match progress.phase {
            app::update::UpdatePhase::Checking => "progress-phase-checking",
            app::update::UpdatePhase::Downloading => "progress-phase-downloading",
            app::update::UpdatePhase::CheckingToolchain => "progress-phase-toolchain",
            app::update::UpdatePhase::Compiling => "progress-phase-compiling",
            app::update::UpdatePhase::Staging => "progress-phase-staging",
            app::update::UpdatePhase::PreparingReplacement => "progress-phase-replacing",
            app::update::UpdatePhase::WaitingForRestart => "progress-phase-restart",
            app::update::UpdatePhase::Failed => "progress-phase-failed",
            app::update::UpdatePhase::Cancelling => "progress-phase-cancelling",
            app::update::UpdatePhase::Cancelled => "progress-phase-cancelled",
        })
        .into();
    }
}

#[cfg(test)]
#[path = "../../tests/unit/session/ui_state/update_progress_tests.rs"]
mod update_progress_tests;
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct SystemStatusSizePickerState {
    pub(super) query: String,
    pub(super) editing: ui::components::TextEditState,
    pub(super) selected: usize,
    pub(super) anchor: Option<CellPosition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SystemStatusWidgetDragState {
    pub(super) kind: storage::SystemStatusWidgetKind,
    pub(super) profile: storage::DashboardProfile,
    pub(super) origin: storage::SystemStatusDashboardConfig,
    pub(super) grab_column: u16,
    pub(super) grab_row: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EditorReloadPolicy {
    Log { path: std::path::PathBuf },
    DiagnosticsReport { path: std::path::PathBuf },
}

impl EditorReloadPolicy {
    pub(in crate::session) fn path(&self) -> &std::path::Path {
        match self {
            Self::Log { path } | Self::DiagnosticsReport { path } => path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorReadSession {
    pub(super) reload: EditorReloadPolicy,
    pub(super) total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditorLoadNavigation {
    Explorer,
    EditorPicker,
    Diagnostics,
    Editor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EditorLoadOperation {
    Open {
        navigation: EditorLoadNavigation,
        rollback: NavigationCheckpoint,
        reload: Option<EditorReloadPolicy>,
        replacing_dirty: bool,
    },
    Reload {
        session: EditorReadSession,
        was_at_bottom: bool,
        visible_capacity: usize,
        old_top_line: usize,
        old_left_column: usize,
        old_cursor: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorLoadState {
    pub(super) id: u64,
    pub(super) path: std::path::PathBuf,
    pub(super) stage: EditorTaskStage,
    pub(super) completed_bytes: u64,
    pub(super) total_bytes: Option<u64>,
    pub(super) operation: EditorLoadOperation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorSaveState {
    pub(super) id: u64,
    pub(super) path: std::path::PathBuf,
    pub(super) document_generation: u64,
    pub(super) revision: u64,
    pub(super) stage: EditorTaskStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorRichRenderCache {
    pub(super) revision: u64,
    pub(super) blocks: std::sync::Arc<[ui::EditorRenderBlock]>,
}

impl EditorRichRenderCache {
    pub(super) fn is_large(&self, state: &app::editor::EditorState) -> bool {
        state.embedded_preview_images().len() > 1
            || self.blocks.len() > 512
            || state.document.source().len() > 64 * 1024
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExplorerInputMode {
    Browse,
    Address,
    Search,
    NewFolder,
    NewTextFile,
    Rename,
    RestoreDestination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExplorerOverlayMode {
    ContextMenu { anchor: CellPosition },
    MoreActions,
    Sort { anchor: CellPosition },
    Options,
    Properties,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum ExplorerPurpose {
    #[default]
    Browse,
    DiagnosticsLogs,
    EditorOpen,
    EditorSaveAs {
        snapshot: Option<app::editor::SaveSnapshot>,
        input: ui::components::TextInput,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorFilePicker {
    pub(super) request: u64,
    pub(super) owner: PageInstanceId,
    pub(super) document_generation: u64,
    pub(super) snapshot: Option<app::editor::SaveSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LauncherPendingConfirmation {
    Launch {
        id: String,
        path: std::path::PathBuf,
        kind: LauncherExecutableKind,
        new_session: bool,
    },
    Remove {
        ids: Vec<String>,
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HomeDragState {
    pub(super) entry_id: String,
    pub(super) target: Option<ui::components::GridDropTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LauncherDragState {
    pub(super) item_id: String,
    pub(super) target: Option<ui::LauncherDropTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClockCreateState {
    pub(super) interaction: ui::components::FormInteraction,
    pub(super) values: [u8; 3],
    pub(super) active_field: usize,
    pub(super) pending_digit: bool,
    pub(super) cursor: usize,
    pub(super) error: Option<i18n::LocalizedText>,
    pub(super) focus: ui::ClockCreateDialogFocus,
}

impl Default for ClockCreateState {
    fn default() -> Self {
        Self {
            interaction: Default::default(),
            values: [0; 3],
            active_field: 0,
            pending_digit: false,
            cursor: 2,
            error: None,
            focus: ui::ClockCreateDialogFocus::Input,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ClickItem {
    File(PathBuf),
    Named(String),
    Widget(ui::SystemStatusWidgetKind),
    Cell(CellPosition),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TimedClick {
    pub(super) page: PageInstanceId,
    pub(super) target: Option<ShellComponent>,
    pub(super) item: ClickItem,
    pub(super) coordinates: CellPosition,
    pub(super) at: Instant,
    pub(super) released: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiSessionState {
    pub(super) pages: ShellPages,
    pub(super) window_owner: super::window_launch::WindowOwner,
    pub(super) window_launches: VecDeque<WindowRequest>,
    pub(super) editor_file_picker: Option<EditorFilePicker>,
    pub(super) window_picked_file: Option<PathBuf>,
    pub(super) window_delete_launcher: Option<workspace_protocol::SessionId>,
    pub(super) window_close: super::app_host::WindowClose,
    pub(super) window_close_explicit: bool,
    pub(super) window_global_request: Option<ShellCommand>,
    pub(super) window_language_reloaded: Option<String>,
    pub(super) automation_commit: Option<workspace_protocol::AutomationCommit>,
    pub(super) windows_active: bool,
    pub(super) window_task_ids: HashSet<String>,
    pub(super) window_task_action: Option<(String, bool)>,
    pub(super) window_tasks_requested: bool,
    pub(super) command_line_close_request: Option<(PageInstanceId, bool)>,
    pub(super) script_requests: VecDeque<(PageInstanceId, script_runtime::RuntimeCommand)>,
    pub(super) editor_vim_terminal: Option<Arc<ui::CommandLineTerminalSnapshot>>,
    pub(super) editor_vim_install: Option<(PageInstanceId, ui::EditorVimInstallViewModel)>,
    pub(super) editor_vim_toggle_requested: bool,
    pub(super) editor_vim_enabled: Option<bool>,
    pub(super) editor_vim_script_export: Option<PageInstanceId>,
    pub(super) editor_vim_close_requested: bool,

    pub(super) language: Arc<i18n::LanguageSnapshot>,
    pub(super) language_catalog: i18n::LanguageCatalog,
    pub(super) repaired_resource_paths: Vec<String>,
    pub(super) fallback_resource_paths: Vec<String>,
    pub(super) home_mode: ShellHomeMode,
    pub(super) ascii_assets: ui::RuntimeAsciiAssets,
    pub(super) navigation: ShellNavigation,
    pub(super) storage_manager: Option<StorageManager>,
    pub(super) last_time_sync_utc: Option<DateTime<Utc>>,
    pub(super) clock_scheduler: Option<ClockScheduler>,
    pub(super) workspace_clock: super::clock_workspace::WorkspaceClock,

    pub(super) clock_persist_pending: bool,
    pub(super) clock_pending_due_summary: Option<i18n::LocalizedText>,
    pub(super) clock_profile_pending_sync: Option<ClockProfile>,
    pub(super) time_sync_attempted: bool,
    pub(super) time_sync_dialog_visible: bool,
    pub(super) help_open: bool,
    pub(super) help_scroll: usize,
    pub(super) help_scrollbar_drag: Option<u16>,
    pub(super) time_sync_failure_message: Option<i18n::LocalizedText>,
    /// Retains the build-policy-selected debug home across authentication.
    /// This is internal session state and is not configurable by process args.
    pub(super) debug_home: bool,
    pub(super) debug_policy: DebugPolicy,
    pub(super) platform_kind: PlatformKind,

    pub(super) pending_personalization_session: Option<AuthSession>,
    pub(super) system_setup: Option<SystemSetup>,

    pub(super) system_settings_backend: app::system_settings::UnavailableSystemSettingsBackend,
    pub(super) tasks: ShellTasks,
    pub(super) pending_page_closes: HashSet<PageInstanceId>,
    pub(super) pending_session_exit: Option<ShellCommand>,
    pub(super) approved_editor_closes: BTreeMap<PageInstanceId, (Option<u64>, bool)>,
    pub(super) settings_update_request: Option<u64>,
    pub(super) settings_task_runtime: ShellSettingsTaskRuntime,
    pub(super) settings_update_state: SettingsUpdateState,
    pub(super) update_apply_manifest: Option<std::path::PathBuf>,
    pub(super) update_restart_requested: bool,

    pub(super) system_status_history: SystemStatusMetricHistory,

    pub(super) system_status_storage_alerts: BTreeMap<String, SystemStatusAlertLevel>,
    pub(super) system_status_network_baseline: Option<bool>,
    pub(super) system_status_disconnected_notified: bool,

    pub(super) launcher_task_runtime: Option<ShellLauncherTaskRuntime>,

    pub(super) explorer_task_runtime: Option<ShellExplorerTaskRuntime>,
    pub(super) editor_task_runtime: ShellEditorTaskRuntime,

    pub(super) diagnostics_task_runtime: Option<ShellDiagnosticsTaskRuntime>,

    pub(super) auto_admin: AutoAdminState,
    pub(super) screen_keyboard: super::screen_keyboard::InputKeyboard,
    pub(super) details_motion: Option<(PageInstanceId, ui::PanelMotion)>,
    #[cfg(target_os = "linux")]
    pub(super) privilege_session: super::controller::privilege_session::PrivilegeSession,
    pub(super) detached_management_operations: Vec<DetachedManagementOperation>,

    pub(super) diagnostics_restart_required: bool,
    pub(super) terminal_size: (u16, u16),
    pub(super) terminal_flags: ShellTerminalFlags,
    pub(super) default_icon_display_mode: storage::IconDisplayMode,
    pub(super) terminal_capabilities: ui::RenderCapabilities,
    pub(super) setup_icon_support: Option<ui::SetupIconSupport>,
    pub(super) terminal_image_cell_size: [u16; 2],
    pub(super) editor_media_colors: ([u8; 3], [u8; 3]),
    pub(super) terminal_text_sizing_support: bool,

    pub(super) interaction: super::controller::InteractionState,
    pub(super) screen_saver: super::screen_saver::ScreenSaverState,
    pub(super) button_regions: Vec<ui::components::ButtonRegion>,
    pub(super) notification_scrollbar_drag: Option<(u64, u16)>,

    pub(super) hovered_component: Option<ShellComponent>,

    pub(super) frame_layout: Option<ui::ShellFrameLayout>,
    /// Last message actually painted, retained before click diagnostics change it.
    pub(super) displayed_status: Option<String>,
    pub(super) notification_history: super::notification_history::NotificationHistory,
    pub(super) hit_map: ShellHitMap,
    pub(super) hit_map_generation: u64,
    pub(super) overlay_interaction_ready: bool,
    pub(super) tick_count: u64,
    pub(super) notification_bindings: NotificationBindings,
    pub(super) notification_pointer_capture: Option<NotificationPointerCapture>,
    pub(super) pending_notification_commands: VecDeque<ShellCommand>,

    pub(super) latest_watchdog_report: Option<std::path::PathBuf>,
    pub(super) latest_watchdog_summary: Option<String>,
    pub(super) shutdown_requested: bool,
    pub(super) restart_requested: bool,
    pub(super) requested_reset: Option<workspace_protocol::ResetTarget>,
    pub(super) last_command: Option<ShellCommand>,
    pub(super) last_routed_target: Option<RoutedTarget>,
    pub(super) last_key_event: Option<String>,
    pub(super) last_mouse_event: Option<String>,
    pub(super) last_resize_event: Option<String>,
    pub(super) mouse_scroll_direction: Option<String>,
    pub(super) mouse_drag_direction: Option<String>,
    pub(super) platform_capability_summary: i18n::LocalizedText,
    pub(super) last_click: Option<TimedClick>,
    pub(super) drag_tracker: Option<DragTracker>,
    pub(super) scrollbar_drag: Option<ScrollbarDragState>,
}
/// Coordinates the UI session with the UI-independent application state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellSession {
    pub(super) app: app::AppState,
    pub(super) ui: UiSessionState,
    pub(super) text_clipboard: super::text_clipboard::MemoryTextClipboard,
}

impl std::ops::Deref for ShellSession {
    type Target = UiSessionState;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl std::ops::DerefMut for ShellSession {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

impl ShellSession {
    pub(super) fn render_capabilities(&self) -> ui::RenderCapabilities {
        let mut capabilities = self.terminal_capabilities;
        if self
            .app
            .active_appearance()
            .is_some_and(|appearance| appearance.color_mode == storage::ColorMode::Classic)
        {
            capabilities.color = ui::ColorCapability::Ansi;
        }
        capabilities
    }

    pub fn app_state(&self) -> &app::AppState {
        &self.app
    }

    pub fn ui_state(&self) -> &UiSessionState {
        &self.ui
    }
}
