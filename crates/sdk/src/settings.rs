//! Data and actions for the grouped settings template.
use std::sync::Arc;

use crate::{Template, Text, install::UpdateGitRow, web};

pub mod forms;
pub mod system_time;
pub mod update;

pub const DEFAULT_SCREEN_TIMEOUT_SECONDS: u64 = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum AutoAdminPolicy {
    Automatic,
    #[default]
    Manual,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum StatusTextAlignment {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum LinuxUpdateMode {
    #[default]
    Release,
    Beta,
}

pub struct SettingsTemplate;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Application {
    #[default]
    FileExplorer,
    Editor,
    CommandLine,
    Browser,
}

/// A registered application chooses which preferences to expose when it is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub owner: Application,
    pub name: &'static str,
    pub fields: &'static [Field],
}

impl Preferences {
    pub fn label(&self) -> String {
        crate::msg!(self.name).render_current()
    }
}

impl Template for SettingsTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserField {
    SearchEngine,
    RestoreTabs,
    ClearSites,
    DeleteData,
    Install,
    Check,
    Restart,
    Rollback,
    Uninstall,
    CancelJob,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    ColorScheme,
    ApplicationList,
    Browser(BrowserField),
    CommandLineShell,
    LauncherShell,
    AutoAdmin,
    AutomationEnabled,
    ScreenTimeout,
    TopBarStatusAlignment,
    TopBarHelp,
    TopBarTime,
    TopBarEsc,
    SoundOutputDevice,
    SoundOutputVolume,
    SoundOutputMute,
    SoundInputDevice,
    SoundInputVolume,
    SoundInputMute,
    DisplayDevice,
    DisplayBrightness,
    DisplayAutomaticBrightness,
    WifiEnabled,
    WifiConnection,
    WifiAvailableNetworks,
    WifiSavedNetworks,
    WifiRefresh,
    WifiConnect,
    WifiDisconnect,
    WifiForget,
    BluetoothEnabled,
    BluetoothDiscoverable,
    BluetoothConnectedDevices,
    BluetoothPairedDevices,
    BluetoothNearbyDevices,
    BluetoothSearch,
    BluetoothPair,
    BluetoothConnect,
    BluetoothDisconnect,
    BluetoothUnpair,
    Theme,
    BorderShape,
    BorderColor,
    AccentColor,
    BackgroundColor,
    ColorMode,
    MotionPreference,
    AnimationSpeed,
    AnimationAdvanced,
    PageAcceleration,
    PageCruise,
    PageDeceleration,
    DialogAcceleration,
    DialogCruise,
    DialogDeceleration,
    MenuAcceleration,
    MenuCruise,
    MenuDeceleration,
    ResetAnimationSpeed,
    Language,
    Timezone,
    TimeSyncSource,
    TimeSyncServer,
    RefreshSystemTime,
    WeatherLocation,
    SystemLowAvailable,
    SystemLowPercentage,
    SystemCriticalAvailable,
    SystemCriticalPercentage,
    ReopenLastDirectory,
    ShowHidden,
    ShowSystem,
    ShowExtensions,
    FoldersFirst,
    ShowSidebar,
    CaseSensitiveSort,
    SizeFormat,
    DateZone,
    SortField,
    SortDirection,
    ConfirmDelete,
    ConfirmNameConflicts,
    ExplorerOpenExtensions,
    CursorAcceleration,
    CursorDelay,
    CursorRamp,
    CursorHorizontalStep,
    CursorVerticalStep,
    RestoreDefaults,
    ResetAllSettings,
    ResetUserData,
    ShowExample,
    InstalledVersion,
    RemoteVersion,
    CheckUpdates,
    StartUpdate,
    UpdateMode,
    UpdateGitTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Toggle,
    Cycle,
    Slider { selected: usize },
    Picker,
    Palette,
    Stepper,
    ReadOnly,
    Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub field: Field,
    pub label: String,
    pub value: String,
    pub description: String,
    pub kind: Kind,
    pub enabled: bool,
    pub unavailable_reason: Option<String>,
    pub checked: Option<bool>,
    pub options: Vec<String>,
}

impl Item {
    pub fn new(
        field: Field,
        label: impl Into<String>,
        value: impl Into<String>,
        description: impl Into<String>,
        kind: Kind,
    ) -> Self {
        Self {
            field,
            label: label.into(),
            value: value.into(),
            description: description.into(),
            kind,
            enabled: true,
            unavailable_reason: None,
            checked: None,
            options: Vec::new(),
        }
    }

    pub fn unavailable(mut self, reason: impl Into<String>) -> Self {
        self.enabled = false;
        self.unavailable_reason = Some(reason.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn options(mut self, options: Vec<String>) -> Self {
        self.options = options;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    pub items: Vec<Item>,
}

impl Group {
    pub fn new(title: impl Into<String>, items: Vec<Item>) -> Self {
        Self {
            title: title.into(),
            items,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ColorMode {
    #[default]
    Full,
    Classic,
}

/// Accessibility preference for Frost Motion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MotionPreference {
    #[default]
    Full,
    Reduced,
}

impl MotionPreference {
    pub const fn reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum BorderShape {
    #[default]
    Rounded,
    Square,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ExplorerConfig {
    pub reopen_last_directory: bool,
    pub show_hidden: bool,
    pub show_system: bool,
    pub show_extensions: bool,
    pub folders_first: bool,
    pub case_sensitive_sort: bool,
    pub size_format: ExplorerSizeFormat,
    pub date_zone: ExplorerDateZone,
    pub confirm_delete: bool,
    pub confirm_name_conflicts: bool,
    pub show_sidebar: bool,
    pub sort_field: ExplorerSortField,
    pub sort_direction: ExplorerSortDirection,
}

pub const MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS: usize = 256;
pub const MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN: usize = 64;

/// Normalizes one configurable Explorer suffix. The leading dot is optional;
/// path separators and empty compound-extension components are rejected.
pub fn normalize_editor_explorer_open_extension(value: &str) -> Option<String> {
    let value = value.trim().trim_start_matches('.').to_ascii_lowercase();
    if value.is_empty()
        || value.len() > MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN
        || value.starts_with('.')
        || value.ends_with('.')
        || value.contains("..")
        || !value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '+' | '.')
        })
    {
        return None;
    }
    Some(value)
}

impl Default for ExplorerConfig {
    fn default() -> Self {
        Self {
            reopen_last_directory: false,
            show_hidden: false,
            show_system: false,
            show_extensions: true,
            folders_first: true,
            case_sensitive_sort: false,
            size_format: ExplorerSizeFormat::HumanBinary,
            date_zone: ExplorerDateZone::ConfiguredTimezone,
            confirm_delete: true,
            confirm_name_conflicts: true,
            show_sidebar: true,
            sort_field: ExplorerSortField::Name,
            sort_direction: ExplorerSortDirection::Ascending,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ExplorerSizeFormat {
    #[default]
    HumanBinary,
    Bytes,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ExplorerDateZone {
    #[default]
    ConfiguredTimezone,
    Utc,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ExplorerSortField {
    #[default]
    Name,
    Type,
    Size,
    Modified,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ExplorerSortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    ColorScheme,
    AutoAdmin,
    ScreenTimeout,
    TopBarStatusAlignment,
    CommandLineShell,
    LauncherShell,
    BrowserSearchEngine,
    Theme,
    DefaultThemeIcons,
    Language,
    Timezone,
    SystemTimeServers,
    BorderColor,
    AccentColor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Flag(bool),
    Explorer(ExplorerConfig),
    ColorMode(ColorMode),
    BorderShape(BorderShape),
    Motion(MotionPreference),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Sound,
    Display,
    Wifi,
    Bluetooth,
}

/// Current values supplied by the host. The application decides which fields to offer.
pub enum Section {
    Device {
        device: Device,
        linux: bool,
    },
    Reset {
        show_example: bool,
    },
    Appearance {
        custom_theme: Option<String>,
        image_icons: bool,
        supports_full_color: bool,
        full_color: bool,
        scheme: Option<String>,
        rounded: bool,
        border: String,
        accent: String,
        background: String,
        motion: bool,
        speed: u16,
    },
    RegionTime {
        language: String,
        system_zone: bool,
        zone: Option<String>,
        zone_unavailable: Option<String>,
        weather: Option<String>,
        sync: TimeSync,
    },
    System {
        policy: String,
        automation: bool,
        timeout: u64,
        low_available_gib: u16,
        low_percentage: u8,
        critical_available_gib: u16,
        critical_percentage: u8,
        alignment: String,
        show_help: bool,
        show_time: bool,
        show_esc: bool,
    },
    Explorer(ExplorerConfig),
    CommandLine {
        shell: String,
        launcher: String,
    },
    Editor {
        extensions: Vec<String>,
        accelerated: bool,
        delay: u32,
        ramp: u32,
        horizontal_step: u8,
        vertical_step: u8,
    },
}

pub enum TimeSync {
    Local {
        network: bool,
        server: Option<String>,
    },
    System {
        automatic: Option<bool>,
        loading: bool,
        busy: bool,
        servers: Vec<String>,
        source_unavailable: Option<String>,
        servers_unavailable: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Release,
    Beta,
    Source,
    Unsupported,
}

pub struct Build<'a> {
    pub channel: Channel,
    pub version: &'a str,
    pub revision: Option<&'a str>,
    pub remote: Option<RemoteBuild<'a>>,
    pub git_tree: Option<&'a Result<Arc<[UpdateGitRow]>, String>>,
    pub selected: Option<&'a str>,
    pub confirmed: Option<&'a str>,
    pub dirty: bool,
    pub busy: bool,
    pub supported: bool,
    pub admin: bool,
}

pub struct RemoteBuild<'a> {
    pub branch: &'a str,
    pub revision: &'a str,
    pub version: Option<&'a str>,
    pub identical: bool,
    pub behind: bool,
}

pub struct Update {
    pub groups: Vec<Group>,
    pub history: Option<UpdateHistory>,
    pub action: Option<Item>,
    pub confirmation: Option<Confirmation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateHistory {
    pub rows: Arc<[UpdateGitRow]>,
    pub selected: Option<String>,
    pub unavailable: Option<Text>,
    pub selection_enabled: bool,
}

pub struct Confirmation {
    pub title: String,
    pub message: String,
    pub accept: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thresholds {
    pub low: u32,
    pub critical: u32,
}

pub struct Animation {
    pub title: String,
    pub phases: [Item; 9],
    pub reset_label: String,
}

pub trait Sections {
    fn update_available(&self, build: &Build<'_>) -> bool;
    fn update(&self, build: &Build<'_>) -> Update;
    fn groups(&self, section: Section, global_enabled: bool) -> Vec<Group>;
    fn picker(&self, field: Field) -> Option<Picker>;
    fn number(&self, input: &str, minimum: u32, maximum: u32) -> Result<u32, Text>;
    fn thresholds(&self, field: Field, current: Thresholds, value: u32) -> Option<Thresholds>;
    fn phase_index(&self, field: Field) -> Option<usize>;
    fn animation(&self, enabled: bool, milliseconds: [[u16; 3]; 3]) -> Animation;
    fn animation_values(
        &self,
        inputs: [&str; 9],
        minimum: u16,
        maximum: u16,
    ) -> Result<[[u16; 3]; 3], (usize, Text)>;
    fn change(&self, field: Field, current: Value) -> Option<Value>;
}

pub struct Page<'a> {
    pub sections: &'a dyn Sections,
    pub applications: &'a [Preferences],
    pub id: &'static str,
    pub browser: Option<&'a web::Status>,
    pub groups: Vec<Group>,
    pub status: Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Register(Vec<Preferences>),
    BrowserStatus(Option<web::Status>),
    Activate(BrowserField),
    SelectProvider(web::Provider),
    ResetBrowser,
    Confirm(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    PickProvider,
    Apply(web::Request),
    Confirm {
        id: u64,
        title: Text,
        prompt: Text,
        accept: Text,
        cancel: Text,
    },
}
