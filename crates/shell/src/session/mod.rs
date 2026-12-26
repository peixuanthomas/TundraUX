use crate::clock_scheduler::{
    ClockEntryKind as ScheduledClockEntryKind, ClockScheduler, ClockSchedulerError, DueEvent,
};
use crate::*;
use document_engine::{EditorState, is_log_document_path};
use file_service::{
    ExplorerCommand, ExplorerConflictAction, ExplorerEffect, ExplorerOpenTarget, ExplorerState,
};
use identity::{AuthSession, DebugPolicy, PermissionAction, PermissionService, UserRole};
use launch_service::{
    LauncherAddOutcome, LauncherCommand, LauncherController, LauncherEffect, LauncherItemStatus,
    LauncherState,
};
use session_core::DEFAULT_ALERT_KEY;
use storage::{ClockProfile, LauncherExecutableKind, StorageManager};
use ui::components::AppShortcut;

use chrono::{DateTime, Timelike, Utc};
use crossterm::event;
use platform::{
    CapabilityStatus, DocumentFingerprint, FileAttributes, Platform, PlatformCapabilities,
    PlatformIcon, PlatformKind, PlatformLifecycleEvent, TerminalControlHandler,
};
use ratatui::layout::Rect;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use time::TimeSyncResult;
use ui::components::ScrollbarOrientation;
use ui::components::TextClipboard;
use watchdog::{
    AppWatchdog, ManagedTaskGroup, ManagedThreadHandle, ProcessWatchdog, TaskId, TaskSpec,
};
#[cfg(test)]
use watchdog::{IncidentKind, IncidentReceipt, RecoveryOutcome};

const MAX_NOTIFICATION_FOLLOW_UP_STEPS: usize = 64;
const NOTIFICATION_FOLLOW_UP_ALERT_KEY: &str = "shell.notification-follow-up";
const EXIT_CONFIRM_NOTIFICATION_KEY: &str = "shell.exit-confirm";
const TIME_SYNC_NOTIFICATION_KEY: &str = "shell.time-sync-failure";
const EXPLORER_DELETE_NOTIFICATION_KEY: &str = "explorer.delete-confirm";
const EXPLORER_CONFLICT_NOTIFICATION_KEY: &str = "explorer.name-conflict";
const EXPLORER_ALERT_KEY: &str = "explorer.operation";
const EDITOR_CLOSE_NOTIFICATION_KEY: &str = "editor.close-confirm";
const EDITOR_OPEN_NOTIFICATION_KEY: &str = "editor.open-confirm";
const EDITOR_ALERT_KEY: &str = "editor.operation";
const CLOCK_STORAGE_ALERT_KEY: &str = "clock.storage";
const CLOCK_MANAGE_NOTIFICATION_KEY_PREFIX: &str = "clock.manage";
const CLOCK_DUE_NOTIFICATION_KEY_PREFIX: &str = "clock.due";
#[path = "../app_host/mod.rs"]
mod app_host;
mod automation;
mod browser_host;
mod browser_settings;
use browser_settings::BrowserSettings;
mod clock_workspace;
pub use app_host::run_app_host;
mod command_line_runtime;
mod compositor;
mod script_host;
mod vim_host;
mod window_launch;
mod window_state;
#[path = "../workspace/mod.rs"]
mod workspace;
pub(crate) use compositor::ScreenCompositor;
#[cfg(test)]
use compositor::sync_shell_toast;
use window_launch::{WindowLaunch, WindowRequest};
pub(crate) type AppToShell =
    workspace_protocol::AppToShell<WindowRequest, session_core::NotificationReport>;
pub(crate) type ShellToApp = workspace_protocol::ShellToApp<WindowLaunch>;
type WindowInit = workspace_protocol::WindowInit<WindowLaunch>;
mod construction;
mod controller;
mod localization;
mod motion_effects;
mod navigation;
mod notification_history;
mod panel_motion;
use navigation::{NavigationCheckpoint, ShellNavigation};
mod page_state;
use page_state::TemplateBindings;
mod overlay_focus;
mod overlay_input;
mod overlays;
use overlay_focus::ShellOverlayManager;
#[cfg(test)]
#[path = "../../tests/unit/session/help.rs"]
mod help_tests;
#[cfg(test)]
#[path = "../../tests/unit/session/personalization.rs"]
mod personalization_tests;
mod presentation;
mod queries;
mod redraw;
mod runtime;
mod screen_keyboard;
mod screen_saver;
pub(crate) mod services_client;
mod spring_progress;
mod terminal_clipboard;
#[cfg(test)]
#[path = "../../tests/unit/session/workflows/mod.rs"]
mod tests;
pub(crate) mod text_clipboard;
mod ui_state;

use command_line_runtime::*;
use controller::*;
use localization::PreparedLanguage;
use motion_effects::*;
use presentation::*;
use redraw::*;
use runtime::*;
pub use runtime::*;
use ui_state::*;
pub use ui_state::{ShellSession, UiSessionState};

struct WindowSession {
    auth: Option<AuthSession>,
    config: (u64, storage::StorageConfig),
    profile: Option<(u64, crate::session_services::SessionProfile)>,
}

pub(in crate::session) struct ShellRuntimeServices {
    language: Option<PreparedLanguage>,
    terminal_capabilities: ui::RenderCapabilities,
    explorer: Option<ShellExplorerTaskRuntime>,
    diagnostics: Option<ShellDiagnosticsTaskRuntime>,
    editor: ShellEditorTaskRuntime,
    settings: ShellSettingsTaskRuntime,
    window_owner: window_launch::WindowOwner,
    window_session: Option<WindowSession>,
}

mod tasks;
use tasks::{ShellTasks, TaskClass, TaskControl, TaskDomain, TaskOwner};

mod page_lifecycle;

#[cfg(test)]
fn seed_system_profile(
    storage: &StorageManager,
    username: &str,
    appearance: storage::AppearanceConfig,
) -> AuthSession {
    storage
        .update_profile(username, |profile| profile.appearance = appearance)
        .unwrap();
    AuthSession {
        source: identity::IdentitySource::SystemCurrentProcess,
        session_id: format!("{username}-session"),
        user_id: username.to_owned(),
        username: username.to_owned(),
        role: UserRole::Admin,
        started_at_epoch_ms: 1,
    }
}
