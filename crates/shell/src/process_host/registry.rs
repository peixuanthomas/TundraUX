//! The only link from the generic SDK host to concrete application factories.
use app::BuiltInApplicationDescriptor;
use platform::PlatformKind;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SdkApp {
    PackagesNext,
    Music,
}

pub(crate) enum Factory {
    List(fn() -> Box<dyn tundra_sdk::App>),
    Player(fn() -> Box<dyn tundra_sdk::App<tundra_sdk::media::PlayerTemplate>>),
}

pub(crate) struct Registration {
    pub descriptor: BuiltInApplicationDescriptor,
    pub resources: tundra_sdk::ApplicationResources,
    pub reuse: bool,
    pub launcher_commands: bool,
    pub factory: Factory,
}

impl Registration {
    pub fn key(&self) -> &'static str {
        self.descriptor.id.trim_start_matches("builtin.")
    }
}

impl SdkApp {
    pub const ALL: &[Self] = &[Self::PackagesNext, Self::Music];

    pub fn registration(self) -> Registration {
        match self {
            Self::PackagesNext => Registration {
                descriptor: BuiltInApplicationDescriptor {
                    id: "builtin.packages-next",
                    name: "app-packages-name",
                    description: "app-packages-description",
                    type_label: "Built-in application",
                    admin_only: false,
                    platforms: &[
                        PlatformKind::Linux,
                        PlatformKind::Macos,
                        PlatformKind::Windows,
                    ],
                },
                resources: app_packages::RESOURCES,
                reuse: true,
                launcher_commands: true,
                factory: Factory::List(app_packages::create),
            },
            Self::Music => Registration {
                descriptor: BuiltInApplicationDescriptor {
                    id: "builtin.music",
                    name: "app-music-name",
                    description: "app-music-description",
                    type_label: "Built-in application",
                    admin_only: false,
                    platforms: &[
                        PlatformKind::Linux,
                        PlatformKind::Macos,
                        PlatformKind::Windows,
                    ],
                },
                resources: app_music::RESOURCES,
                reuse: true,
                launcher_commands: false,
                factory: Factory::Player(app_music::create),
            },
        }
    }

    pub fn key(self) -> &'static str {
        self.registration().key()
    }

    pub fn player() -> Self {
        Self::Music
    }

    pub fn canonical_key(key: &str) -> &str {
        match key {
            "music-next" => Self::player().key(),
            _ => key,
        }
    }

    pub fn find(key: &str) -> Option<Self> {
        let key = Self::canonical_key(key);
        Self::ALL.iter().copied().find(|app| app.key() == key)
    }
}

pub(crate) fn add_resources(
    snapshot: &mut i18n::LanguageSnapshot,
) -> Result<(), i18n::LanguageError> {
    for app in SdkApp::ALL {
        snapshot.add_application(app.registration().resources)?;
    }
    Ok(())
}
