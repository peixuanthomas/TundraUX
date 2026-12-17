use i18n::{LocalizedText, msg};
use platform::PlatformKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupLanguageOption {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupTimezoneOption {
    pub id: String,
    pub label: String,
    pub description: String,
    pub longitude: f64,
    pub latitude: f64,
}

impl SetupTimezoneOption {
    pub fn localized_name(&self) -> LocalizedText {
        match self.id.as_str() {
            "UTC" => msg!("app-catalog-timezone-utc-name").into(),
            "America/Los_Angeles" => msg!("app-catalog-timezone-america-los-angeles-name").into(),
            "America/Denver" => msg!("app-catalog-timezone-america-denver-name").into(),
            "America/Chicago" => msg!("app-catalog-timezone-america-chicago-name").into(),
            "America/New_York" => msg!("app-catalog-timezone-america-new-york-name").into(),
            "America/Sao_Paulo" => msg!("app-catalog-timezone-america-sao-paulo-name").into(),
            "Europe/London" => msg!("app-catalog-timezone-europe-london-name").into(),
            "Europe/Berlin" => msg!("app-catalog-timezone-europe-berlin-name").into(),
            "Africa/Johannesburg" => msg!("app-catalog-timezone-africa-johannesburg-name").into(),
            "Asia/Dubai" => msg!("app-catalog-timezone-asia-dubai-name").into(),
            "Asia/Kolkata" => msg!("app-catalog-timezone-asia-kolkata-name").into(),
            "Asia/Shanghai" => msg!("app-catalog-timezone-asia-shanghai-name").into(),
            "Asia/Tokyo" => msg!("app-catalog-timezone-asia-tokyo-name").into(),
            "Australia/Sydney" => msg!("app-catalog-timezone-australia-sydney-name").into(),
            "Pacific/Auckland" => msg!("app-catalog-timezone-pacific-auckland-name").into(),
            _ => LocalizedText::Raw(self.label.clone()),
        }
    }
    pub fn localized_description(&self) -> LocalizedText {
        match self.id.as_str() {
            "UTC" => msg!("app-catalog-timezone-utc-description").into(),
            "America/Los_Angeles" => {
                msg!("app-catalog-timezone-america-los-angeles-description").into()
            }
            "America/Denver" => msg!("app-catalog-timezone-america-denver-description").into(),
            "America/Chicago" => msg!("app-catalog-timezone-america-chicago-description").into(),
            "America/New_York" => msg!("app-catalog-timezone-america-new-york-description").into(),
            "America/Sao_Paulo" => {
                msg!("app-catalog-timezone-america-sao-paulo-description").into()
            }
            "Europe/London" => msg!("app-catalog-timezone-europe-london-description").into(),
            "Europe/Berlin" => msg!("app-catalog-timezone-europe-berlin-description").into(),
            "Africa/Johannesburg" => {
                msg!("app-catalog-timezone-africa-johannesburg-description").into()
            }
            "Asia/Dubai" => msg!("app-catalog-timezone-asia-dubai-description").into(),
            "Asia/Kolkata" => msg!("app-catalog-timezone-asia-kolkata-description").into(),
            "Asia/Shanghai" => msg!("app-catalog-timezone-asia-shanghai-description").into(),
            "Asia/Tokyo" => msg!("app-catalog-timezone-asia-tokyo-description").into(),
            "Australia/Sydney" => msg!("app-catalog-timezone-australia-sydney-description").into(),
            "Pacific/Auckland" => msg!("app-catalog-timezone-pacific-auckland-description").into(),
            _ => LocalizedText::Raw(self.description.clone()),
        }
    }
    pub fn localized_label(&self) -> LocalizedText {
        self.localized_name()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltInApplicationDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub type_label: &'static str,
    pub admin_only: bool,
    pub platforms: &'static [PlatformKind],
}

fn catalog_text(value: &'static str) -> LocalizedText {
    if value.starts_with("app-") {
        msg!(value).into()
    } else {
        value.into()
    }
}

impl BuiltInApplicationDescriptor {
    pub fn localized_name(&self) -> LocalizedText {
        catalog_text(self.name)
    }

    pub fn localized_description(&self) -> LocalizedText {
        catalog_text(self.description)
    }

    pub fn localized_type_label(&self) -> LocalizedText {
        msg!("app-catalog-builtin-type").into()
    }

    pub fn available_on_platform(&self, platform: PlatformKind) -> bool {
        self.platforms.contains(&platform)
    }
}

pub const COMMAND_LINE_ID: &str = "builtin.command-line";
pub const EDITOR_ID: &str = "builtin.editor";
pub const SCRIPT_EDITOR_ID: &str = "builtin.script-editor";

pub fn setup_language_options() -> Vec<SetupLanguageOption> {
    i18n::LanguageCatalog::built_in()
        .options()
        .iter()
        .map(|option| SetupLanguageOption {
            code: option.code.clone(),
            label: option.native_name.clone(),
        })
        .collect()
}

pub fn setup_timezone_options() -> Vec<SetupTimezoneOption> {
    vec![
        timezone("UTC", "UTC", "Coordinated Universal Time", 0.0, 0.0),
        timezone(
            "America/Los_Angeles",
            "Los Angeles",
            "Pacific Time",
            -118.2437,
            34.0522,
        ),
        timezone(
            "America/Denver",
            "Denver",
            "Mountain Time",
            -104.9903,
            39.7392,
        ),
        timezone(
            "America/Chicago",
            "Chicago",
            "Central Time",
            -87.6298,
            41.8781,
        ),
        timezone(
            "America/New_York",
            "New York",
            "Eastern Time",
            -74.0060,
            40.7128,
        ),
        timezone(
            "America/Sao_Paulo",
            "Sao Paulo",
            "Brasilia Time",
            -46.6333,
            -23.5505,
        ),
        timezone(
            "Europe/London",
            "London",
            "United Kingdom",
            -0.1276,
            51.5072,
        ),
        timezone(
            "Europe/Berlin",
            "Berlin",
            "Central Europe",
            13.4050,
            52.5200,
        ),
        timezone(
            "Africa/Johannesburg",
            "Johannesburg",
            "South Africa",
            28.0473,
            -26.2041,
        ),
        timezone(
            "Asia/Dubai",
            "Dubai",
            "Gulf Standard Time",
            55.2708,
            25.2048,
        ),
        timezone(
            "Asia/Kolkata",
            "Kolkata",
            "India Standard Time",
            88.3639,
            22.5726,
        ),
        timezone(
            "Asia/Shanghai",
            "Shanghai",
            "China Standard Time",
            121.4737,
            31.2304,
        ),
        timezone(
            "Asia/Tokyo",
            "Tokyo",
            "Japan Standard Time",
            139.6917,
            35.6895,
        ),
        timezone(
            "Australia/Sydney",
            "Sydney",
            "Australian Eastern Time",
            151.2093,
            -33.8688,
        ),
        timezone(
            "Pacific/Auckland",
            "Auckland",
            "New Zealand Time",
            174.7633,
            -36.8485,
        ),
    ]
}

fn timezone(
    id: &'static str,
    label: &'static str,
    description: &'static str,
    longitude: f64,
    latitude: f64,
) -> SetupTimezoneOption {
    SetupTimezoneOption {
        id: id.to_string(),
        label: label.to_string(),
        description: description.to_string(),
        longitude,
        latitude,
    }
}
