pub(crate) mod banner;
pub(crate) mod first_run_banner;
pub(crate) mod launch_args;
#[cfg(target_os = "linux")]
pub(crate) mod linux_startup;
pub(crate) mod provision;
#[cfg(target_os = "linux")]
pub use provision::initialize_linux_profile;
pub(crate) mod startup_banner;
pub(crate) mod terminal_size;
use crate::{ShellComponent, ShellPopup};
use identity::{AuthSession, DebugPolicy};
use platform::{
    AppPaths, Platform, PlatformCapabilities, PlatformError, PlatformKind, StartupPermissionStatus,
};
use std::path::PathBuf;
use storage::{StorageError, StorageLoadReport, StorageManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeModeOverride {
    BuildDefault,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellLaunchConfig {
    pub home_mode_override: HomeModeOverride,
}

impl Default for ShellLaunchConfig {
    fn default() -> Self {
        Self {
            home_mode_override: Self::profile_home_mode_override(),
        }
    }
}

impl ShellLaunchConfig {
    const fn profile_home_mode_override() -> HomeModeOverride {
        if cfg!(debug_assertions) {
            HomeModeOverride::Debug
        } else {
            HomeModeOverride::BuildDefault
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellHomeMode {
    Debug,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellScreen {
    FirstRunSetup,
    Home,
    Clock,
    Diagnostics,
    Logs,
    Management,
    SystemStatus,
    Explorer,
    Launcher,
    CommandLine,
    Editor,
    Settings,
    ExitConfirm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellAppConfig {
    pub home_mode: Option<ShellHomeMode>,
    pub border_shape: ui::BorderShape,
    pub border_color: ratatui::style::Color,
    pub accent_color: ratatui::style::Color,
}

impl Default for ShellAppConfig {
    fn default() -> Self {
        let theme = ui::TundraTheme::default_dark();
        Self {
            home_mode: None,
            border_shape: ui::BorderShape::Rounded,
            border_color: theme.border_color,
            accent_color: theme.accent_color,
        }
    }
}

pub(crate) fn appearance_theme(appearance: &storage::AppearanceConfig) -> ui::TundraTheme {
    let theme = match appearance.color_scheme.as_deref() {
        Some(id) => ascii_assets::color_scheme(id)
            .map(ui::TundraTheme::from_color_scheme)
            .unwrap_or_default(),
        None => ui::TundraTheme::default_dark()
            .with_border_color(ui_theme_color(appearance.border_color))
            .with_accent_color(ui_theme_color(appearance.accent_color)),
    };
    let theme = if storage::fields::locked("appearance.border_color")
        || (!storage::fields::locked("appearance.color_scheme")
            && storage::selected_at_launch("appearance.border_color"))
    {
        theme.with_border_color(ui_theme_color(appearance.border_color))
    } else {
        theme
    };
    let theme = if storage::fields::locked("appearance.accent_color")
        || (!storage::fields::locked("appearance.color_scheme")
            && storage::selected_at_launch("appearance.accent_color"))
    {
        theme.with_accent_color(ui_theme_color(appearance.accent_color))
    } else {
        theme
    };
    theme.with_border_shape(match appearance.border_shape {
        storage::BorderShape::Rounded => ui::BorderShape::Rounded,
        storage::BorderShape::Square => ui::BorderShape::Square,
    })
}

pub(crate) const fn ui_theme_color(color: storage::BorderColor) -> ratatui::style::Color {
    use ratatui::style::Color;
    use storage::BorderColor;

    match color {
        BorderColor::Black => Color::Black,
        BorderColor::Red => Color::Red,
        BorderColor::Green => Color::Green,
        BorderColor::Yellow => Color::Yellow,
        BorderColor::Blue => Color::Blue,
        BorderColor::Magenta => Color::Magenta,
        BorderColor::Cyan => Color::Cyan,
        BorderColor::Gray => Color::Gray,
        BorderColor::DarkGray => Color::DarkGray,
        BorderColor::LightRed => Color::LightRed,
        BorderColor::LightGreen => Color::LightGreen,
        BorderColor::LightYellow => Color::LightYellow,
        BorderColor::LightBlue => Color::LightBlue,
        BorderColor::LightMagenta => Color::LightMagenta,
        BorderColor::LightCyan => Color::LightCyan,
        BorderColor::White => Color::White,
        BorderColor::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellStorageWarning {
    RecoveredDefaults(String),
}

impl ShellStorageWarning {
    pub fn recovered_defaults(message: impl Into<String>) -> Self {
        Self::RecoveredDefaults(message.into())
    }

    fn is_recovery_warning(&self) -> bool {
        matches!(self, Self::RecoveredDefaults(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShellStorageReport {
    pub app_paths: Option<AppPaths>,
    pub warnings: Vec<ShellStorageWarning>,
    pub created_files: Vec<PathBuf>,
    pub migrated_files: Vec<PathBuf>,
    pub recovered_files: Vec<ShellRecoveredStorageFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellRecoveredStorageFile {
    pub original_path: PathBuf,
    pub recovered_path: PathBuf,
}

impl ShellStorageReport {
    pub fn clean(app_paths: Option<AppPaths>) -> Self {
        Self {
            app_paths,
            warnings: Vec::new(),
            created_files: Vec::new(),
            migrated_files: Vec::new(),
            recovered_files: Vec::new(),
        }
    }

    pub fn recovered_defaults(app_paths: Option<AppPaths>) -> Self {
        Self {
            app_paths,
            warnings: vec![ShellStorageWarning::recovered_defaults(
                "storage recovered defaults",
            )],
            created_files: Vec::new(),
            migrated_files: Vec::new(),
            recovered_files: Vec::new(),
        }
    }

    pub fn has_recovery_warnings(&self) -> bool {
        self.warnings
            .iter()
            .any(ShellStorageWarning::is_recovery_warning)
    }

    fn from_storage_load_report(app_paths: Option<AppPaths>, report: StorageLoadReport) -> Self {
        Self {
            app_paths,
            warnings: report
                .warnings
                .into_iter()
                .map(ShellStorageWarning::RecoveredDefaults)
                .collect(),
            created_files: report.created_files,
            migrated_files: report.migrated_files,
            recovered_files: report
                .recovered_files
                .into_iter()
                .map(|recovered| ShellRecoveredStorageFile {
                    original_path: recovered.original_path,
                    recovered_path: recovered.recovered_path,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellRestoredSession {
    pub active_screen: ShellScreen,
    pub focused_component: ShellComponent,
    pub display_mode: ShellHomeMode,
    pub active_popup: Option<ShellPopup>,
}

impl ShellRestoredSession {
    pub fn new(display_mode: ShellHomeMode, focused_component: ShellComponent) -> Self {
        Self {
            active_screen: ShellScreen::Home,
            focused_component,
            display_mode,
            active_popup: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellStartupState {
    pub app_config: ShellAppConfig,
    pub storage_report: ShellStorageReport,
    pub platform_kind: PlatformKind,
    pub platform_capabilities: PlatformCapabilities,
    pub restored_session: Option<ShellRestoredSession>,
    pub storage_manager: Option<StorageManager>,
    pub system_session: Option<AuthSession>,
    pub debug_policy: DebugPolicy,
}

impl ShellStartupState {
    pub fn clean(platform_kind: PlatformKind, platform_capabilities: PlatformCapabilities) -> Self {
        Self {
            app_config: ShellAppConfig::default(),
            storage_report: ShellStorageReport::default(),
            platform_kind,
            platform_capabilities,
            restored_session: None,
            storage_manager: None,
            system_session: None,
            debug_policy: DebugPolicy::default(),
        }
    }

    pub(crate) fn current_process_defaults() -> Self {
        let platform = platform::native_platform();
        Self::clean(platform.kind(), platform.capabilities())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellStartupError {
    Platform(PlatformError),
    Storage(StorageError),
    Identity(String),
}

impl std::fmt::Display for ShellStartupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Identity(error) => write!(formatter, "startup identity error: {error}"),
            Self::Platform(error) => write!(formatter, "startup platform error: {error}"),
            Self::Storage(error) => write!(formatter, "startup storage error: {error}"),
        }
    }
}

impl std::error::Error for ShellStartupError {}

impl From<PlatformError> for ShellStartupError {
    fn from(value: PlatformError) -> Self {
        Self::Platform(value)
    }
}

impl From<StorageError> for ShellStartupError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}

pub fn prepare_shell_startup(
    platform: &dyn Platform,
) -> Result<ShellStartupState, ShellStartupError> {
    ensure_startup_permissions(platform)?;
    let platform_kind = platform.kind();
    let platform_capabilities = platform.capabilities();
    let storage_open = StorageManager::open_from_platform(platform)?;
    let app_paths = app_paths_from_storage_layout(storage_open.manager.layout())?;
    let mut system_session = AuthSession::current(platform)
        .map_err(|error| ShellStartupError::Identity(error.to_string()))?;
    if let Some(user) = &platform::LaunchOptions::current().user {
        system_session.username.clone_from(user);
        system_session.user_id.clone_from(user);
    }
    let sessions = storage_open.manager.load_sessions()?;
    let storage_report =
        ShellStorageReport::from_storage_load_report(Some(app_paths), storage_open.report);
    let debug_policy = DebugPolicy::current_build();
    Ok(ShellStartupState {
        app_config: ShellAppConfig::default(),
        storage_report,
        platform_kind,
        platform_capabilities,
        restored_session: restored_session_from_storage(&sessions),
        storage_manager: Some(storage_open.manager),
        system_session: Some(system_session),
        debug_policy,
    })
}

fn ensure_startup_permissions(platform: &dyn Platform) -> Result<(), ShellStartupError> {
    let StartupPermissionStatus::ActionRequired { name, message } =
        platform.startup_permission_status()?
    else {
        return Ok(());
    };

    let request_error = platform.request_startup_permissions().err();
    let request_detail = request_error
        .map(|error| {
            format!(
                " {}",
                i18n::render_diagnostic(&i18n::msg!(
                    "early-permission-screen-unavailable",
                    error = error.to_string()
                ))
            )
        })
        .unwrap_or_default();
    Err(ShellStartupError::Platform(PlatformError::Native {
        operation: "startup permission check",
        message: i18n::render_diagnostic(&i18n::msg!(
            "early-permission-required",
            name = name,
            message = message,
            detail = request_detail
        )),
    }))
}

pub(crate) fn app_paths_from_storage_layout(
    layout: &storage::StorageLayout,
) -> Result<AppPaths, ShellStartupError> {
    AppPaths::from_parts(
        layout.config_path.clone(),
        layout.data_path.clone(),
        layout.cache_path.clone(),
        layout.logs_path.clone(),
        layout.temp_path.clone(),
    )
    .map_err(|error| ShellStartupError::Platform(PlatformError::PathResolution(error)))
}

fn restored_session_from_storage(
    _sessions: &storage::SessionsDocument,
) -> Option<ShellRestoredSession> {
    None
}
