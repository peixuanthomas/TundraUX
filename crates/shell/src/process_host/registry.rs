//! This is the one place where the executable links concrete App crates.
use app::BuiltInApplicationDescriptor;
use platform::{PlatformKind, management::ManagementKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SdkApp {
    Packages,
    Music,
}

pub(crate) enum Factory {
    List(fn() -> Box<dyn tundra_sdk::App>),
    Player(fn() -> Box<dyn tundra_sdk::App<tundra_sdk::media::PlayerTemplate>>),
}

pub(crate) struct Registration {
    pub descriptor: BuiltInApplicationDescriptor,
    pub launcher_commands: bool,
    pub factory: Factory,
}

impl Registration {
    pub fn key(&self) -> &'static str {
        self.descriptor.id.trim_start_matches("builtin.")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Sdk(SdkApp),
    Browser,
    Clock,
    CommandLine,
    Editor,
    ScriptEditor,
    Explorer,
    Logs,
    Management(ManagementKind),
    Settings,
    SystemStatus,
    Setup,
    Home,
    Launcher,
}

impl Entry {
    pub fn registration(self) -> Option<&'static Application> {
        APPLICATIONS.iter().find(|app| app.entry == self)
    }

    pub fn id(self) -> &'static str {
        // Management also hosts system dialogs without standalone launch entries.
        if let Self::Management(kind) = self {
            return kind.id();
        }
        self.registration()
            .expect("registered application")
            .descriptor
            .id
            .trim_start_matches("builtin.")
    }

    pub fn is_layer(self) -> bool {
        matches!(self, Self::Setup | Self::Home | Self::Launcher)
    }

    pub fn single_instance(self) -> bool {
        self.is_layer() || matches!(self, Self::Browser | Self::Sdk(SdkApp::Music))
    }
}

pub(crate) struct Application {
    pub descriptor: BuiltInApplicationDescriptor,
    pub entry: Entry,
    resources: tundra_sdk::ApplicationResources,
    pub help: Option<fn() -> tundra_sdk::help::Help>,
    pub split_order: Option<u8>,
}

const DESKTOP: &[PlatformKind] = &[
    PlatformKind::Windows,
    PlatformKind::Macos,
    PlatformKind::Linux,
];
const ALL: &[PlatformKind] = &[
    PlatformKind::Windows,
    PlatformKind::Macos,
    PlatformKind::Linux,
    PlatformKind::Unsupported,
];
const LINUX: &[PlatformKind] = &[PlatformKind::Linux];

macro_rules! applications {
    ($($key:literal, $app:ident, $create:ident, $target:expr, $platforms:ident $(, $rank:literal)?;)+) => {
        $(pub(crate) use $app::create as $create;)+
        pub(crate) static APPLICATIONS: &[Application] = &[$(
            Application {
                descriptor: BuiltInApplicationDescriptor {
                    id: concat!("builtin.", $key),
                    name: concat!("app-", $key, "-name"),
                    description: concat!("app-", $key, "-description"),
                    type_label: "Built-in application",
                    admin_only: matches!($target, Entry::CommandLine),
                    platforms: $platforms,
                },
                entry: $target,
                resources: $app::RESOURCES,
                help: applications!(@help $app),
                split_order: applications!(@rank $($rank)?),
            },
        )+];

        #[test]
        fn every_factory_supports_a_display_independent_lifecycle() {
            use tundra_sdk::App as _;
            $({
                let mut instance = $create();
                let _ = instance.start(Default::default());
                let _ = instance.page();
                let entry = $target;
                let expected = if entry == Entry::CommandLine {
                    tundra_sdk::Close::Wait
                } else if entry == Entry::Setup {
                    tundra_sdk::Close::Cancel
                } else {
                    tundra_sdk::Close::Allow
                };
                assert_eq!(instance.request_close(), expected, $key);
            })+
        }
    };
    // List and media templates already build help from their active commands.
    (@help app_music) => { None };
    (@help app_packages) => { None };
    (@help $app:ident) => { Some($app::help) };
    (@rank) => { None };
    (@rank $rank:literal) => { Some($rank) };
}

applications! {
    "command-line", app_command_line, command_line, Entry::CommandLine, ALL;
    "editor", app_editor, editor, Entry::Editor, ALL;
    "script-editor", app_script_editor, script_editor, Entry::ScriptEditor, LINUX;
    "explorer", app_explorer, explorer, Entry::Explorer, ALL, 0;
    "settings", app_settings, settings, Entry::Settings, ALL, 13;
    "system-status", app_system_status, system_status, Entry::SystemStatus, ALL, 14;
    "music", app_music, music, Entry::Sdk(SdkApp::Music), DESKTOP;
    "browser", app_browser, browser, Entry::Browser, ALL;
    "clock", app_clock, clock, Entry::Clock, ALL;
    "users", app_users, users, Entry::Management(ManagementKind::Users), LINUX, 8;
    "logs", app_logs, logs, Entry::Logs, ALL, 11;
    "services", app_services, services, Entry::Management(ManagementKind::Services), LINUX, 2;
    "processes", app_processes, processes, Entry::Management(ManagementKind::Processes), LINUX, 3;
    "packages", app_packages, packages, Entry::Sdk(SdkApp::Packages), DESKTOP, 1;
    "network", app_network, network, Entry::Management(ManagementKind::Network), LINUX, 4;
    "disks", app_disks, disks, Entry::Management(ManagementKind::Disks), LINUX, 5;
    "firewall", app_firewall, firewall, Entry::Management(ManagementKind::Firewall), LINUX, 6;
    "ssh", app_ssh, ssh, Entry::Management(ManagementKind::Ssh), LINUX, 7;
    "backups", app_backups, backups, Entry::Management(ManagementKind::Backups), LINUX, 12;
    "scheduled-tasks", app_scheduled_tasks, scheduled_tasks, Entry::Management(ManagementKind::ScheduledTasks), LINUX, 9;
    "tasks", app_tasks, tasks, Entry::Management(ManagementKind::Tasks), DESKTOP, 10;
    "setup", app_setup, setup, Entry::Setup, ALL;
    "home", app_home, home, Entry::Home, ALL;
    "launcher", app_launcher, launcher, Entry::Launcher, ALL;
}

pub(crate) fn available(
    platform: PlatformKind,
    admin: bool,
) -> impl Iterator<Item = &'static Application> {
    APPLICATIONS.iter().filter(move |app| {
        !app.entry.is_layer()
            && app.descriptor.available_on_platform(platform)
            && (admin || !app.descriptor.admin_only)
    })
}

pub(crate) fn preferences() -> impl Iterator<Item = tundra_sdk::settings::Preferences> {
    APPLICATIONS.iter().filter_map(|app| match app.entry {
        Entry::Explorer => Some(app_explorer::PREFERENCES),
        Entry::Editor => Some(app_editor::PREFERENCES),
        Entry::CommandLine => Some(app_command_line::PREFERENCES),
        Entry::Browser => Some(app_browser::PREFERENCES),
        _ => None,
    })
}

pub(crate) fn management(kind: ManagementKind) -> Option<tundra_sdk::management::Application> {
    use ManagementKind::*;
    Some(match kind {
        Users => users(),
        Services => services(),
        Processes => processes(),
        Network => network(),
        Disks => disks(),
        Firewall => firewall(),
        Ssh => ssh(),
        Backups => backups(),
        ScheduledTasks => scheduled_tasks(),
        Tasks => tasks(),
        Packages => app_packages::configuration(),
        SystemConfig | SystemSettings | FilePermissions => return None,
    })
}

pub(crate) fn find(id: &str) -> Option<&'static Application> {
    let key = SdkApp::canonical_key(id.strip_prefix("builtin.").unwrap_or(id));
    APPLICATIONS
        .iter()
        .find(|app| app.descriptor.id.strip_prefix("builtin.") == Some(key))
}

impl SdkApp {
    pub fn registration(self) -> Registration {
        let descriptor = Entry::Sdk(self).registration().unwrap().descriptor;
        Registration {
            descriptor,
            launcher_commands: self == Self::Packages,
            factory: match self {
                Self::Packages => Factory::List(packages),
                Self::Music => Factory::Player(music),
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
            "music-next" => "music",
            "packages-next" => "packages",
            "system_status" => "system-status",
            _ => key,
        }
    }
}

pub(crate) fn add_resources(
    snapshot: &mut i18n::LanguageSnapshot,
) -> Result<(), i18n::LanguageError> {
    for app in APPLICATIONS {
        snapshot.add_application(app.resources)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) use app_packages::RESOURCES as PACKAGE_RESOURCES;

#[cfg(test)]
#[path = "../../tests/unit/application_catalog.rs"]
mod tests;
