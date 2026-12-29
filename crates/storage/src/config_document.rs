use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tundra_sdk::associations::FileHandler;

use crate::schema::{SCHEMA_VERSION, VersionedDocument};

pub const DEFAULT_LANGUAGE: &str = "en-US";
pub const DEFAULT_ANIMATION_SPEED_PERCENT: u16 = 100;
pub const MIN_ANIMATION_SPEED_PERCENT: u16 = 50;
pub const MAX_ANIMATION_SPEED_PERCENT: u16 = 200;
pub const ANIMATION_SPEED_STEP_PERCENT: u16 = 25;
pub use tundra_sdk::settings::{
    AutoAdminPolicy, DEFAULT_SCREEN_TIMEOUT_SECONDS, LinuxUpdateMode, StatusTextAlignment,
};

fn default_screen_timeout_seconds() -> u64 {
    DEFAULT_SCREEN_TIMEOUT_SECONDS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StorageConfig {
    /// The shared services revision used for conditional writes; never persisted.
    #[serde(skip)]
    pub session_revision: Option<u64>,
    #[serde(skip)]
    pub session_authorization_revision: Option<u64>,
    pub schema_version: u32,
    #[serde(default = "default_screen_timeout_seconds")]
    pub screen_timeout_seconds: u64,
    #[serde(default)]
    pub top_bar: TopBarConfig,
    #[serde(default)]
    pub automation: AutomationConfig,
    #[serde(default)]
    pub auto_admin: AutoAdminPolicy,
    #[serde(default)]
    pub linux_update_mode: LinuxUpdateMode,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    #[serde(default)]
    pub time_sync: TimeSyncConfig,
    /// Optional English address text used only by Weathr.
    /// `None` keeps weather tied to the configured timezone location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather_location: Option<String>,
    #[serde(default)]
    pub shortcuts: BTreeMap<String, String>,
    #[serde(default)]
    pub appearance: AppearanceConfig,
    #[serde(default)]
    pub explorer: ExplorerConfig,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub file_associations: BTreeMap<String, FileHandler>,
    #[serde(default)]
    pub editor: EditorConfig,
    #[serde(default)]
    pub command_line: CommandLineConfig,
    #[serde(default)]
    pub launcher: LauncherConfig,
    #[serde(default)]
    pub system_status: SystemStatusConfig,
    #[serde(default)]
    pub runtime_logs: RuntimeLogsConfig,
}

impl StorageConfig {
    pub fn normalize(&mut self) -> bool {
        // Loading keeps usable entries. Explicit edits report any rule that would be dropped.
        self.normalize_checked().unwrap_or(true)
    }

    pub(crate) fn normalize_checked(&mut self) -> Result<bool, String> {
        let mut changed = false;
        changed |= self.editor.normalize();
        changed |= self.time_sync.normalize();
        changed |= self.system_status.normalize();
        changed |= self.runtime_logs.normalize();
        // Resource availability is checked by the host, never by normalizing a
        // stored preference back to English when its pack is temporarily absent.
        if let Ok(code) = i18n::canonicalize_locale(&self.language) {
            if code != self.language {
                self.language = code;
                changed = true;
            }
        }
        changed |= crate::associations::normalize(&mut self.file_associations)?;
        Ok(changed)
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            session_revision: None,
            session_authorization_revision: None,
            schema_version: SCHEMA_VERSION,
            screen_timeout_seconds: DEFAULT_SCREEN_TIMEOUT_SECONDS,
            top_bar: TopBarConfig::default(),
            automation: AutomationConfig::default(),
            linux_update_mode: LinuxUpdateMode::default(),
            auto_admin: AutoAdminPolicy::default(),
            theme: default_theme(),
            language: default_language(),
            timezone: default_timezone(),
            time_sync: TimeSyncConfig::default(),
            weather_location: None,
            shortcuts: BTreeMap::new(),
            appearance: AppearanceConfig::default(),
            explorer: ExplorerConfig::default(),
            file_associations: BTreeMap::new(),
            editor: EditorConfig::default(),
            command_line: CommandLineConfig::default(),
            launcher: LauncherConfig::default(),
            system_status: SystemStatusConfig::default(),
            runtime_logs: RuntimeLogsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CommandLineConfig {
    pub shell: platform::SystemCommandShell,
    /// Default follows the Command Line selection at launch time.
    pub launcher_shell: platform::SystemCommandShell,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TopBarConfig {
    pub status_alignment: StatusTextAlignment,
    pub show_help: bool,
    pub show_time: bool,
    pub show_esc: bool,
}

impl Default for TopBarConfig {
    fn default() -> Self {
        Self {
            status_alignment: StatusTextAlignment::Center,
            show_help: true,
            show_time: true,
            show_esc: true,
        }
    }
}

pub const SYSTEM_STATUS_MIN_AVAILABLE_GIB: u16 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RuntimeLogsConfig {
    pub max_age_days: u64,
    pub max_total_mib: u64,
    pub segment_mib: u64,
}

impl RuntimeLogsConfig {
    fn normalize(&mut self) -> bool {
        let before = self.clone();
        self.max_age_days = self.max_age_days.max(1);
        self.max_total_mib = self.max_total_mib.max(1);
        self.segment_mib = self.segment_mib.max(1).min(self.max_total_mib);
        *self != before
    }
}

impl Default for RuntimeLogsConfig {
    fn default() -> Self {
        Self {
            max_age_days: 30,
            max_total_mib: 200,
            segment_mib: 10,
        }
    }
}
pub const SYSTEM_STATUS_MAX_AVAILABLE_GIB: u16 = 1024;
pub const SYSTEM_STATUS_MIN_PERCENTAGE: u8 = 1;
pub const SYSTEM_STATUS_MAX_PERCENTAGE: u8 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SystemStatusConfig {
    pub low_available_gib: u16,
    pub low_percentage: u8,
    pub critical_available_gib: u16,
    pub critical_percentage: u8,
}

impl Default for SystemStatusConfig {
    fn default() -> Self {
        Self {
            low_available_gib: 5,
            low_percentage: 10,
            critical_available_gib: 1,
            critical_percentage: 5,
        }
    }
}

impl SystemStatusConfig {
    pub fn normalize(&mut self) -> bool {
        let original = self.clone();
        self.low_available_gib = self.low_available_gib.clamp(
            SYSTEM_STATUS_MIN_AVAILABLE_GIB,
            SYSTEM_STATUS_MAX_AVAILABLE_GIB,
        );
        self.critical_available_gib = self.critical_available_gib.clamp(
            SYSTEM_STATUS_MIN_AVAILABLE_GIB,
            SYSTEM_STATUS_MAX_AVAILABLE_GIB,
        );
        self.low_percentage = self
            .low_percentage
            .clamp(SYSTEM_STATUS_MIN_PERCENTAGE, SYSTEM_STATUS_MAX_PERCENTAGE);
        self.critical_percentage = self
            .critical_percentage
            .clamp(SYSTEM_STATUS_MIN_PERCENTAGE, SYSTEM_STATUS_MAX_PERCENTAGE);
        self.critical_available_gib = self.critical_available_gib.min(self.low_available_gib);
        self.critical_percentage = self.critical_percentage.min(self.low_percentage);
        *self != original
    }
}

impl VersionedDocument for StorageConfig {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TimeSyncConfig {
    pub source: TimeSyncSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
}

impl Default for TimeSyncConfig {
    fn default() -> Self {
        Self {
            source: TimeSyncSource::NetworkServer,
            server_url: None,
        }
    }
}

impl TimeSyncConfig {
    fn normalize(&mut self) -> bool {
        let normalized = self
            .server_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if normalized == self.server_url {
            false
        } else {
            self.server_url = normalized;
            true
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimeSyncSource {
    #[default]
    NetworkServer,
    OperatingSystem,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppearanceConfig {
    pub border_shape: BorderShape,
    pub border_color: BorderColor,
    pub accent_color: AccentColor,
    pub icon_display_mode: IconDisplayMode,
    pub color_mode: ColorMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<String>,
    /// Controls terminal UI transitions.  It is deliberately per-user so an
    /// accessibility preference never changes another user's session.
    #[serde(default)]
    pub motion_preference: MotionPreference,
    #[serde(
        default = "default_animation_speed_percent",
        deserialize_with = "deserialize_animation_speed_percent"
    )]
    pub animation_speed_percent: u16,
    #[serde(
        deserialize_with = "crate::animation::deserialize_timings",
        skip_serializing_if = "crate::AnimationTimingsConfig::is_default"
    )]
    pub animation_timings: crate::AnimationTimingsConfig,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            border_shape: BorderShape::Rounded,
            border_color: BorderColor::Rgb(0x29, 0x43, 0x4e),
            accent_color: BorderColor::Rgb(0x63, 0xd3, 0xe5),
            icon_display_mode: IconDisplayMode::default(),
            color_mode: ColorMode::default(),
            color_scheme: None,
            motion_preference: MotionPreference::Full,
            animation_speed_percent: DEFAULT_ANIMATION_SPEED_PERCENT,
            animation_timings: crate::AnimationTimingsConfig::DEFAULT,
        }
    }
}

impl AppearanceConfig {
    pub fn normalized_animation_speed_percent(&self) -> u16 {
        self.animation_speed_percent
            .clamp(MIN_ANIMATION_SPEED_PERCENT, MAX_ANIMATION_SPEED_PERCENT)
    }
}

const fn default_animation_speed_percent() -> u16 {
    DEFAULT_ANIMATION_SPEED_PERCENT
}

fn deserialize_animation_speed_percent<'de, DeserializerType>(
    deserializer: DeserializerType,
) -> Result<u16, DeserializerType::Error>
where
    DeserializerType: Deserializer<'de>,
{
    Ok(u16::deserialize(deserializer)?
        .clamp(MIN_ANIMATION_SPEED_PERCENT, MAX_ANIMATION_SPEED_PERCENT))
}

pub use tundra_sdk::settings::{
    BorderShape, ColorMode, ExplorerConfig, ExplorerDateZone, ExplorerSizeFormat,
    ExplorerSortDirection, ExplorerSortField, MotionPreference,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IconDisplayMode {
    Ascii,
    Image,
}

impl IconDisplayMode {
    pub fn default_for_platform(kind: platform::PlatformKind) -> Self {
        match kind {
            platform::PlatformKind::Linux => Self::Ascii,
            _ => Self::Image,
        }
    }
}

impl Default for IconDisplayMode {
    fn default() -> Self {
        Self::default_for_platform(platform::native_platform().kind())
    }
}

pub const DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS: &[&str] = &[
    "md",
    "markdown",
    "mdown",
    "mkd",
    "txt",
    "log",
    "json",
    "jsonl",
    "toml",
    "yaml",
    "yml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "csv",
    "tsv",
    "docx",
    "xlsx",
    "c",
    "h",
    "automount",
    "bash",
    "bash_profile",
    "bashrc",
    "cc",
    "cjs",
    "cpp",
    "cs",
    "csproj",
    "csproj.user",
    "csx",
    "cxx",
    "diff",
    "directory",
    "dnssd",
    "editorconfig",
    "fs",
    "fsi",
    "fsscript",
    "fsx",
    "gemspec",
    "gitattributes",
    "gitconfig",
    "gitmodules",
    "go",
    "hh",
    "hpp",
    "hxx",
    "i",
    "ixx",
    "java",
    "js",
    "jsonc",
    "jsx",
    "link",
    "lsh",
    "lua",
    "luau",
    "mjs",
    "mount",
    "mssql",
    "ndjson",
    "netdev",
    "network",
    "nspawn",
    "nuspec",
    "odin",
    "patch",
    "path",
    "pgsql",
    "profile",
    "proj",
    "properties",
    "props",
    "ps1",
    "psd1",
    "psm1",
    "py",
    "pyi",
    "pyw",
    "rake",
    "rb",
    "repo",
    "rs",
    "rss",
    "ru",
    "service",
    "sh",
    "slice",
    "slnx",
    "socket",
    "sql",
    "svg",
    "swap",
    "systemd",
    "target",
    "targets",
    "timer",
    "vcxproj",
    "vcxproj.filters",
    "xaml",
    "xhtml",
    "zig",
    "zon",
    "zsh",
    "zshrc",
    // Older releases persisted these entries plus html in this order.
    "doc",
    "dot",
    "docm",
    "dotx",
    "dotm",
    "xls",
    "xlt",
    "xla",
    "xlsm",
    "xltx",
    "xltm",
    "xlam",
    "xlsb",
    "ppt",
    "pot",
    "pps",
    "pptx",
    "pptm",
    "potx",
    "potm",
    "ppsx",
    "ppsm",
    "bmp",
    "gif",
    "ico",
    "jpeg",
    "jpg",
    "jfif",
    "png",
    "tif",
    "tiff",
    "webp",
    "heic",
];
const EDITOR_EXTENSIONS_VERSION: u8 = 5;
pub use tundra_sdk::settings::{
    MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN, MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS,
    normalize_editor_explorer_open_extension,
};

pub fn uses_default_editor_explorer_extensions(extensions: &[impl AsRef<str>]) -> bool {
    extensions
        .iter()
        .map(AsRef::as_ref)
        .eq(DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS.iter().copied())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct EditorConfig {
    pub vim_mode_enabled: bool,
    /// Filename suffixes that Explorer routes to the built-in editor.
    ///
    /// Values omit the leading dot, are matched case-insensitively, and may
    /// contain multiple components such as `d.ts`.
    #[serde(skip_serializing_if = "uses_default_editor_explorer_extensions")]
    pub explorer_open_extensions: Vec<String>,
    /// Distinguishes explicit suffix choices from older persisted defaults.
    #[serde(default)]
    pub explorer_open_extensions_version: u8,
    pub cursor_acceleration_enabled: bool,
    pub cursor_acceleration_delay_ms: u32,
    pub cursor_acceleration_ramp_ms: u32,
    pub cursor_horizontal_max_step: u8,
    pub cursor_vertical_max_step: u8,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            vim_mode_enabled: false,
            explorer_open_extensions: DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS
                .iter()
                .map(|extension| (*extension).to_string())
                .collect(),
            explorer_open_extensions_version: EDITOR_EXTENSIONS_VERSION,
            cursor_acceleration_enabled: true,
            cursor_acceleration_delay_ms: 750,
            cursor_acceleration_ramp_ms: 1_250,
            cursor_horizontal_max_step: 8,
            cursor_vertical_max_step: 3,
        }
    }
}

impl EditorConfig {
    fn normalize(&mut self) -> bool {
        let version = self.explorer_open_extensions_version;
        let needs_upgrade = version < EDITOR_EXTENSIONS_VERSION;
        if needs_upgrade {
            self.explorer_open_extensions_version = EDITOR_EXTENSIONS_VERSION;
            // Compare the exact historical order so a custom HTML association survives.
            let mut previous = DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS.to_vec();
            previous.extend_from_slice(tundra_sdk::associations::VIDEO_EXTENSIONS);
            if version == 4 && self.explorer_open_extensions == previous {
                self.explorer_open_extensions = Self::default().explorer_open_extensions;
                return true;
            }
            previous.insert(48, "html");
            let before_office = previous[..108]
                .iter()
                .copied()
                .filter(|ext| !matches!(*ext, "docx" | "xlsx"));
            if (version <= 3 && self.explorer_open_extensions == previous)
                || (version <= 2 && self.explorer_open_extensions == previous[..141])
                || (version <= 1 && self.explorer_open_extensions == previous[..140])
                || (version == 0
                    && (self.explorer_open_extensions == previous[..108]
                        || self
                            .explorer_open_extensions
                            .iter()
                            .map(String::as_str)
                            .eq(before_office)))
            {
                self.explorer_open_extensions = Self::default().explorer_open_extensions;
                return true;
            }
        }
        let normalized = self
            .explorer_open_extensions
            .iter()
            .filter_map(|extension| normalize_editor_explorer_open_extension(extension))
            .fold(Vec::new(), |mut extensions, extension| {
                if extensions.len() < MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS
                    && !extensions.contains(&extension)
                {
                    extensions.push(extension);
                }
                extensions
            });
        if normalized == self.explorer_open_extensions {
            needs_upgrade
        } else {
            self.explorer_open_extensions = normalized;
            true
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LauncherConfig {
    pub show_example: bool,
    pub order: Vec<String>,
    pub entries: Vec<LauncherEntryRecord>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BorderColor {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Gray,
    DarkGray,
    LightRed,
    LightGreen,
    LightYellow,
    LightBlue,
    LightMagenta,
    LightCyan,
    #[default]
    White,
    Rgb(u8, u8, u8),
}

/// A semantic alias for colors used to emphasize selected and focused UI elements.
///
/// Accent and border colors intentionally share the same serialized color vocabulary.
pub type AccentColor = BorderColor;

impl BorderColor {
    pub const NAMED_VALUES: &'static [&'static str] = &[
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "magenta",
        "cyan",
        "gray",
        "dark-gray",
        "light-red",
        "light-green",
        "light-yellow",
        "light-blue",
        "light-magenta",
        "light-cyan",
        "white",
    ];

    pub const fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            Self::Rgb(red, green, blue) => Some((red, green, blue)),
            _ => None,
        }
    }
}

impl fmt::Display for BorderColor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Black => "black",
            Self::Red => "red",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Blue => "blue",
            Self::Magenta => "magenta",
            Self::Cyan => "cyan",
            Self::Gray => "gray",
            Self::DarkGray => "dark-gray",
            Self::LightRed => "light-red",
            Self::LightGreen => "light-green",
            Self::LightYellow => "light-yellow",
            Self::LightBlue => "light-blue",
            Self::LightMagenta => "light-magenta",
            Self::LightCyan => "light-cyan",
            Self::White => "white",
            Self::Rgb(red, green, blue) => {
                return write!(formatter, "#{red:02X}{green:02X}{blue:02X}");
            }
        };
        formatter.write_str(name)
    }
}

impl FromStr for BorderColor {
    type Err = BorderColorParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        let normalized = value.to_ascii_lowercase();
        let color = match normalized.as_str() {
            "black" => Self::Black,
            "red" => Self::Red,
            "green" => Self::Green,
            "yellow" => Self::Yellow,
            "blue" => Self::Blue,
            "magenta" => Self::Magenta,
            "cyan" => Self::Cyan,
            "gray" => Self::Gray,
            "dark-gray" => Self::DarkGray,
            "light-red" => Self::LightRed,
            "light-green" => Self::LightGreen,
            "light-yellow" => Self::LightYellow,
            "light-blue" => Self::LightBlue,
            "light-magenta" => Self::LightMagenta,
            "light-cyan" => Self::LightCyan,
            "white" | "default" => Self::White,
            _ => parse_rgb(value)?,
        };
        Ok(color)
    }
}

impl Serialize for BorderColor {
    fn serialize<SerializerType>(
        &self,
        serializer: SerializerType,
    ) -> Result<SerializerType::Ok, SerializerType::Error>
    where
        SerializerType: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for BorderColor {
    fn deserialize<DeserializerType>(
        deserializer: DeserializerType,
    ) -> Result<Self, DeserializerType::Error>
    where
        DeserializerType: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorderColorParseError {
    value: String,
}

impl fmt::Display for BorderColorParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "unsupported border color {:?}; use #RRGGBB or one of: {}",
            self.value,
            BorderColor::NAMED_VALUES.join(", ")
        )
    }
}

impl std::error::Error for BorderColorParseError {}

fn parse_rgb(value: &str) -> Result<BorderColor, BorderColorParseError> {
    let invalid = || BorderColorParseError {
        value: value.to_string(),
    };
    let hex = value
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.is_ascii())
        .ok_or_else(invalid)?;
    let red = u8::from_str_radix(&hex[0..2], 16).map_err(|_| invalid())?;
    let green = u8::from_str_radix(&hex[2..4], 16).map_err(|_| invalid())?;
    let blue = u8::from_str_radix(&hex[4..6], 16).map_err(|_| invalid())?;
    Ok(BorderColor::Rgb(red, green, blue))
}

/// A globally-managed application approved for Launcher execution.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LauncherEntryRecord {
    pub custom: Option<LauncherCustomCommand>,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub ico_path: Option<String>,
    pub id: String,
    /// A canonical, absolute path recorded by the admin approval workflow.
    pub path: String,
    pub executable_kind: Option<LauncherExecutableKind>,
    pub added_by_user_id: String,
    pub added_at_epoch_ms: i64,
    /// Present when this entry runs in an embedded terminal instead of the system launcher.
    pub terminal: Option<LauncherTerminalSettings>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LauncherTerminalSettings {
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub wait_for_enter: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LauncherCustomCommand {
    pub name: String,
    pub icon: String,
    pub command: String,
    pub wait_for_enter: bool,
}

/// The executable classification persisted with a Launcher approval.
///
/// This mirrors `platform::ExecutableKind` without making storage serialization depend on
/// a platform-facing enum. Application code converts between the two at its boundary.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LauncherExecutableKind {
    NativeBinary,
    Installer,
    Script,
    Shortcut,
    ApplicationBundle,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomationConfig {
    pub enabled: bool,
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_language() -> String {
    DEFAULT_LANGUAGE.to_string()
}

fn default_timezone() -> String {
    "UTC".to_string()
}

#[cfg(test)]
#[path = "../tests/unit/config_document/appearance_tests.rs"]
mod appearance_tests;

#[cfg(test)]
#[path = "../tests/unit/config_document/runtime_log_config_tests.rs"]
mod runtime_log_config_tests;

#[cfg(test)]
mod update_mode_tests {
    use super::*;

    #[test]
    fn old_configuration_defaults_to_release_and_beta_roundtrips() {
        let mut config = StorageConfig::default();
        let old = toml::to_string(&config)
            .unwrap()
            .replace("linux_update_mode = \"release\"\n", "");
        assert_eq!(
            toml::from_str::<StorageConfig>(&old)
                .unwrap()
                .linux_update_mode,
            LinuxUpdateMode::Release
        );
        config.linux_update_mode = LinuxUpdateMode::Beta;
        assert_eq!(
            toml::from_str::<StorageConfig>(&toml::to_string(&config).unwrap())
                .unwrap()
                .linux_update_mode,
            LinuxUpdateMode::Beta
        );
    }
}

#[cfg(test)]
mod automation_tests {
    use super::*;
    #[test]
    fn old_configuration_disables_control_and_enabled_setting_roundtrips() {
        let mut config = StorageConfig::default();
        let old = toml::to_string(&config)
            .unwrap()
            .replace("[automation]\nenabled = false\n", "");
        assert!(
            !toml::from_str::<StorageConfig>(&old)
                .unwrap()
                .automation
                .enabled
        );
        config.automation.enabled = true;
        assert!(
            toml::from_str::<StorageConfig>(&toml::to_string(&config).unwrap())
                .unwrap()
                .automation
                .enabled
        );
    }
}
