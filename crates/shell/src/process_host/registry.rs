//! This is the one place where the executable links concrete App crates.
pub(crate) use app_browser::{
    downloads as browser_downloads, engine as browser_engine, view as browser_view,
};
pub(crate) use app_clock::{PendingReminders, TimeInput as ClockInput};
pub(crate) use app_command_line::{
    RESOURCES as COMMAND_LINE_RESOURCES, lifecycle as command_lifecycle,
};
pub(crate) use app_editor::{
    config as editor_config, cursor as editor_cursor, dialog as editor_dialog,
    files as editor_files, pdf as editor_pdf, recovery as editor_recovery, search as editor_search,
    table as editor_table, video as editor_video,
};
pub(crate) const EXPLORER_ARCHIVE: tundra_sdk::files::archive::ArchiveRules =
    app_explorer::ARCHIVE_RULES;
pub(crate) const EXPLORER_LOCATIONS: tundra_sdk::files::LocationRules =
    app_explorer::LOCATION_RULES;
pub(crate) const EXPLORER_PROPERTIES: tundra_sdk::files::properties::PropertyRules =
    app_explorer::PROPERTY_RULES;
pub(crate) use app_home::default_shortcuts as default_home_shortcuts;
pub(crate) use app_launcher::{entries as launcher_entries, plan_launch};
pub(crate) use app_logs::{live as log_live, query as log_query};
pub(crate) use app_packages::operations as package_operations;
pub(crate) use app_scheduled_tasks::draft as schedule_draft;
pub(crate) use app_script_editor::runnable_path as runnable_script_path;
pub(crate) const SETTINGS_FORMS: tundra_sdk::settings::forms::FormRules = app_settings::FORM_RULES;
pub(crate) const SETTINGS_TIME: tundra_sdk::settings::system_time::TimeRules =
    app_settings::TIME_RULES;
pub(crate) const SETTINGS_UPDATE: tundra_sdk::settings::update::UpdateRules =
    app_settings::UPDATE_RULES;
pub(crate) use app_setup::{FIELD_KEYS as SETUP_FIELDS, activate as activate_setup_field};
pub(crate) const STATUS_DIAGNOSTICS: tundra_sdk::dashboard::diagnostics::DiagnosticRules =
    app_system_status::DIAGNOSTIC_RULES;
pub(crate) const STATUS_LAYOUT: tundra_sdk::dashboard::LayoutRules =
    app_system_status::LAYOUT_RULES;
pub(crate) const STATUS_METRICS: tundra_sdk::dashboard::metrics::MetricRules =
    app_system_status::METRIC_RULES;
pub(crate) const STATUS_REPORT: tundra_sdk::dashboard::report::ReportRules =
    app_system_status::REPORT_RULES;
pub(crate) use app_tasks::history as task_history;
use launch_service::BuiltInApplicationDescriptor;
use platform::{PlatformKind, management::ManagementKind};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tundra_sdk::help::{Binding as CommandBinding, Key};

pub(crate) const FILE_TYPES: tundra_sdk::files::FileTypes = tundra_sdk::files::FileTypes {
    audio: audio_runtime::is_audio_path,
    pdf: document_engine::is_pdf_path,
    log: document_engine::is_log_document_path,
    read_only: document_engine::is_read_only_preview_path,
    named_document: document_engine::has_named_file_association,
};

pub fn explorer_rules() -> &'static dyn tundra_sdk::files::BrowserRules {
    static RULES: app_explorer::Rules = app_explorer::rules(FILE_TYPES);
    &RULES
}

#[derive(Clone, Copy)]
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

    pub fn commands(self, key: Key) -> impl Iterator<Item = &'static str> {
        self.registration()
            .into_iter()
            .flat_map(|app| {
                app.commands.get_or_init(|| {
                    // Localized rows are rebuilt for F1. Only keep language-independent bindings.
                    app.help.map_or_else(Vec::new, |help| help().bindings())
                })
            })
            .filter(move |binding| binding.keys.contains(&key))
            .map(|binding| binding.id)
    }

    pub fn command(self, key: Key) -> Option<&'static str> {
        self.commands(key).next()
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

    pub fn needs(self, service: HostService) -> bool {
        self.registration()
            .is_some_and(|app| app.services.contains(&service))
    }

    pub fn single_instance(self) -> bool {
        self.is_layer() || self.needs(HostService::Web) || self.needs(HostService::Playback)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HostService {
    Directory,
    Document,
    Script,
    Terminal,
    Diagnostics,
    SystemSettings,
    LaunchCatalog,
    LauncherCommands,
    Web,
    Playback,
}

enum Binding {
    Standard,
    Preferences(tundra_sdk::settings::Preferences),
    Table(fn() -> tundra_sdk::management::Application),
    Direct(Factory),
}

pub(crate) struct Application {
    binding: Binding,
    services: &'static [HostService],
    commands: OnceLock<Vec<CommandBinding>>,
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
    ($($key:literal, $app:ident, $create:ident, $target:expr, $platforms:ident $(, $rank:literal)? $(=> $binding:ident)? $(($direct:ident))? $([$($service:ident),+])?;)+) => {
        $(pub(crate) use $app::create as $create;)+

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum SdkApp {
            $($(#[serde(rename = $key)] $direct,)?)+
        }

        static CATALOG: [Application; [$($key),+].len()] = [$(
            Application {
                services: &[$($(HostService::$service),+)?],
                commands: OnceLock::new(),
                descriptor: BuiltInApplicationDescriptor {
                    id: concat!("builtin.", $key),
                    name: concat!("app-", $key, "-name"),
                    description: concat!("app-", $key, "-description"),
                    type_label: "Built-in application",
                    admin_only: matches!($target $((SdkApp::$direct))?, Entry::CommandLine),
                    platforms: $platforms,
                },
                entry: $target $((SdkApp::$direct))?,
                resources: $app::RESOURCES,
                binding: applications!(@bind $app $create $($binding)?),
                help: applications!(@help $app $($binding)?),
                split_order: applications!(@rank $($rank)?),
            },
        )+];
        pub(crate) static APPLICATIONS: &[Application] = &CATALOG;

        #[test]
        fn every_factory_supports_a_display_independent_lifecycle() {
            use tundra_sdk::App as _;
            $({
                let mut instance = $create();
                let _ = instance.start(Default::default());
                let _ = instance.page();
                let entry = $target $((SdkApp::$direct))?;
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
    (@bind $app:ident $create:ident) => { Binding::Standard };
    (@bind $app:ident $create:ident Preferences) => { Binding::Preferences($app::PREFERENCES) };
    (@bind $app:ident $create:ident Table) => { Binding::Table($create) };
    (@bind $app:ident $create:ident $kind:ident) => { Binding::Direct(Factory::$kind($create)) };
    // List and player templates derive help from their active commands.
    (@help $app:ident List) => { None };
    (@help $app:ident Player) => { None };
    (@help $app:ident $($kind:ident)?) => { Some($app::help) };
    (@rank) => { None };
    (@rank $rank:literal) => { Some($rank) };
}

applications! {
    "command-line", app_command_line, command_line, Entry::CommandLine, ALL => Preferences [Terminal];
    "editor", app_editor, editor, Entry::Editor, ALL => Preferences [Document, Script];
    "script-editor", app_script_editor, script_editor, Entry::ScriptEditor, LINUX [Document, Script];
    "explorer", app_explorer, explorer, Entry::Explorer, ALL, 0 => Preferences [Directory];
    "settings", app_settings, settings, Entry::Settings, ALL, 13 [SystemSettings, Diagnostics];
    "system-status", app_system_status, system_status, Entry::SystemStatus, ALL, 14 [Diagnostics];
    "music", app_music, music, Entry::Sdk, DESKTOP => Player(Music) [Playback];
    "browser", app_browser, browser, Entry::Browser, ALL => Preferences [Web];
    "clock", app_clock, clock, Entry::Clock, ALL;
    "users", app_users, users, Entry::Management(ManagementKind::Users), LINUX, 8 => Table;
    "logs", app_logs, logs, Entry::Logs, ALL, 11 [Diagnostics];
    "services", app_services, services, Entry::Management(ManagementKind::Services), LINUX, 2 => Table;
    "processes", app_processes, processes, Entry::Management(ManagementKind::Processes), LINUX, 3 => Table;
    "packages", app_packages, packages, Entry::Sdk, DESKTOP, 1 => List(Packages) [LauncherCommands];
    "network", app_network, network, Entry::Management(ManagementKind::Network), LINUX, 4 => Table;
    "disks", app_disks, disks, Entry::Management(ManagementKind::Disks), LINUX, 5 => Table;
    "firewall", app_firewall, firewall, Entry::Management(ManagementKind::Firewall), LINUX, 6 => Table;
    "ssh", app_ssh, ssh, Entry::Management(ManagementKind::Ssh), LINUX, 7 => Table;
    "backups", app_backups, backups, Entry::Management(ManagementKind::Backups), LINUX, 12 => Table;
    "scheduled-tasks", app_scheduled_tasks, scheduled_tasks, Entry::Management(ManagementKind::ScheduledTasks), LINUX, 9 => Table;
    "tasks", app_tasks, tasks, Entry::Management(ManagementKind::Tasks), DESKTOP, 10 => Table;
    "setup", app_setup, setup, Entry::Setup, ALL;
    "home", app_home, home, Entry::Home, ALL;
    "launcher", app_launcher, launcher, Entry::Launcher, ALL [LaunchCatalog];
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
    APPLICATIONS.iter().filter_map(|app| match app.binding {
        Binding::Preferences(preferences) => Some(preferences),
        _ => None,
    })
}

pub(crate) fn management(kind: ManagementKind) -> Option<tundra_sdk::management::Application> {
    if kind == ManagementKind::Packages {
        return Some(app_packages::configuration());
    }
    match Entry::Management(kind).registration()?.binding {
        Binding::Table(create) => Some(create()),
        _ => None,
    }
}

pub(crate) fn find(id: &str) -> Option<&'static Application> {
    let key = SdkApp::canonical_key(id.strip_prefix("builtin.").unwrap_or(id));
    APPLICATIONS
        .iter()
        .find(|app| app.descriptor.id.strip_prefix("builtin.") == Some(key))
}

impl SdkApp {
    pub fn registration(self) -> Registration {
        let app = Entry::Sdk(self)
            .registration()
            .expect("registered SDK application");
        let Binding::Direct(factory) = app.binding else {
            unreachable!("an SDK entry requires a list or player template");
        };
        Registration {
            descriptor: app.descriptor,
            launcher_commands: app.services.contains(&HostService::LauncherCommands),
            factory,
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
