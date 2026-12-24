//! This is the one place where the executable links concrete App crates.
pub(crate) const BROWSER_RULES: tundra_sdk::web::BrowserRules = app_browser::BROWSER_RULES;
pub(crate) const CLOCK_ERROR: fn(tundra_sdk::clock::ServiceError) -> tundra_sdk::Text =
    app_clock::service_error;
pub(crate) const COMMAND_LIFECYCLE: tundra_sdk::terminal::LifecycleRules =
    app_command_line::LIFECYCLE;
pub(crate) const DOCUMENT: tundra_sdk::document::Rules = app_editor::RULES;
pub(crate) const EXPLORER_ARCHIVE: tundra_sdk::files::archive::ArchiveRules =
    app_explorer::ARCHIVE_RULES;
pub(crate) const EXPLORER_LOCATIONS: tundra_sdk::files::LocationRules =
    app_explorer::LOCATION_RULES;
pub(crate) const EXPLORER_PROPERTIES: tundra_sdk::files::properties::PropertyRules =
    app_explorer::PROPERTY_RULES;
pub(crate) const HOME_SHORTCUTS: tundra_sdk::grid::ShortcutDefaults = app_home::SHORTCUTS;
pub(crate) const LOG_RULES: tundra_sdk::logs::LogRules = app_logs::LOG_RULES;
pub(crate) const PACKAGE_RULES: tundra_sdk::PackageRules = app_packages::SERVICE_RULES;
pub(crate) const SETTINGS_FORMS: tundra_sdk::settings::forms::FormRules = app_settings::FORM_RULES;
pub(crate) const SETTINGS_TIME: tundra_sdk::settings::system_time::TimeRules =
    app_settings::TIME_RULES;
pub(crate) const SETTINGS_UPDATE: tundra_sdk::settings::update::UpdateRules =
    app_settings::UPDATE_RULES;
pub(crate) const STATUS_DIAGNOSTICS: tundra_sdk::dashboard::diagnostics::DiagnosticRules =
    app_system_status::DIAGNOSTIC_RULES;
pub(crate) const STATUS_LAYOUT: tundra_sdk::dashboard::LayoutRules =
    app_system_status::LAYOUT_RULES;
pub(crate) const STATUS_METRICS: tundra_sdk::dashboard::metrics::MetricRules =
    app_system_status::METRIC_RULES;
pub(crate) const STATUS_REPORT: tundra_sdk::dashboard::report::ReportRules =
    app_system_status::REPORT_RULES;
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

use super::list::ListFactory;
use tundra_sdk::{Instance, Launch, Template};

pub(crate) trait RegisteredTemplate: Template + Sized + 'static {
    fn factory(factory: Factory) -> Option<fn() -> Instance<Self>>;
}

macro_rules! templates {
    ($($name:ident => $ty:ty;)+) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Factory {
            List(ListFactory),
            $($name(fn() -> Instance<$ty>),)+
        }

        $(impl RegisteredTemplate for $ty {
            fn factory(factory: Factory) -> Option<fn() -> Instance<Self>> {
                if let Factory::$name(create) = factory { Some(create) } else { None }
            }
        })+

        #[cfg(test)]
        impl Factory {
            fn check_lifecycle(self) -> tundra_sdk::Close {
                use tundra_sdk::App;
                match self {
                    Self::List(factory) => {
                        let mut app = factory.create(false);
                        app.start(Launch::default());
                        let _ = app.page();
                        app.request_close()
                    }
                    $(Self::$name(create) => {
                        let (mut app, _) = Instance::launch(create, Launch::default());
                        let _ = app.page();
                        app.request_close()
                    },)+
                }
            }
        }
    };
}

impl RegisteredTemplate for tundra_sdk::ListTemplate {
    fn factory(factory: Factory) -> Option<fn() -> Instance<Self>> {
        match factory {
            Factory::List(ListFactory::Standard(create)) => Some(create),
            _ => None,
        }
    }
}

templates! {
    Player => tundra_sdk::media::PlayerTemplate;
    Terminal => tundra_sdk::terminal::TerminalTemplate;
    Document => tundra_sdk::document::DocumentTemplate;
    Files => tundra_sdk::files::FileTemplate;
    Settings => tundra_sdk::settings::SettingsTemplate;
    Dashboard => tundra_sdk::dashboard::DashboardTemplate;
    Web => tundra_sdk::web::WebTemplate;
    Clock => tundra_sdk::clock::ClockTemplate;
    Table => tundra_sdk::management::ManagementTemplate;
    Logs => tundra_sdk::logs::LogTemplate;
    Wizard => tundra_sdk::wizard::WizardTemplate;
    Grid => tundra_sdk::grid::GridTemplate;
}

impl Entry {
    pub fn registration(self) -> Option<&'static Application> {
        APPLICATIONS.iter().find(|app| app.entry == self)
    }

    pub(crate) fn registered(self) -> &'static Application {
        self.registration().expect("registered application")
    }

    pub fn launch<T: RegisteredTemplate>(self) -> (Instance<T>, Vec<T::Effect>) {
        self.registered().launch(Launch::default())
    }

    pub fn start_in<T: RegisteredTemplate>(
        self,
        slot: &mut OnceLock<Instance<T>>,
    ) -> Vec<T::Effect> {
        let (app, effects) = self.launch();
        *slot = app.into();
        effects
    }

    pub fn model<T: RegisteredTemplate>(self) -> Instance<T> {
        self.launch::<T>().0
    }

    pub fn resources(self) -> tundra_sdk::ApplicationResources {
        self.registered().resources
    }

    pub fn name_key(self) -> &'static str {
        self.registered().descriptor.name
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
        self.registered().key()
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
    Clock,
    Directory,
    Document,
    Script,
    Terminal,
    Diagnostics,
    Management(ManagementKind),
    SystemSettings,
    LaunchCatalog,
    LauncherCommands,
    Web,
    Playback,
    Packages,
}

#[derive(Clone)]
pub(crate) struct Application {
    pub factory: Factory,
    preferences: Option<tundra_sdk::settings::Preferences>,
    pub services: &'static [HostService],
    commands: OnceLock<Vec<CommandBinding>>,
    pub descriptor: BuiltInApplicationDescriptor,
    pub entry: Entry,
    resources: tundra_sdk::ApplicationResources,
    pub help: Option<fn() -> tundra_sdk::help::Help>,
    pub split_order: Option<u8>,
}

impl Application {
    pub fn key(&self) -> &'static str {
        self.descriptor.id.trim_start_matches("builtin.")
    }

    pub fn management_scope(&self) -> Option<ManagementKind> {
        if let Entry::Management(kind) = self.entry {
            return Some(kind);
        }
        match self.services {
            [HostService::Management(kind)] => Some(*kind),
            _ => None,
        }
    }

    pub fn available_on(&self, platform: PlatformKind, can_execute_command_line: bool) -> bool {
        if !self.descriptor.available_on_platform(platform)
            || (self.descriptor.admin_only && !can_execute_command_line)
        {
            return false;
        }
        let required = match self.factory {
            Factory::List(_) | Factory::Wizard(_) | Factory::Clock(_) => return true,
            Factory::Player(_) => HostService::Playback,
            Factory::Terminal(_) => HostService::Terminal,
            Factory::Document(_) => HostService::Document,
            Factory::Files(_) => HostService::Directory,
            Factory::Settings(_) => HostService::SystemSettings,
            Factory::Dashboard(_) | Factory::Logs(_) => HostService::Diagnostics,
            Factory::Web(_) => HostService::Web,
            Factory::Grid(_) if self.entry == Entry::Home => return true,
            Factory::Grid(_) => HostService::LaunchCatalog,
            Factory::Table(_) => {
                return self
                    .management_scope()
                    .and_then(|kind| Entry::Management(kind).registration())
                    .is_some_and(|owner| owner.descriptor.available_on_platform(platform));
            }
        };
        self.services.contains(&required)
    }

    pub fn launch<T: RegisteredTemplate>(&self, launch: Launch) -> (Instance<T>, Vec<T::Effect>) {
        let create = T::factory(self.factory).expect("registered template matches its driver");
        Instance::launch(create, launch)
    }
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
    ($($key:literal, $app:ident, $template:ident $(($service_factory:path))? $(=> $direct:ident)? $(: $route:expr)?, $platforms:ident $(, $rank:literal)? $(+ $preferences:ident)? $([$($service:ident $(($scope:ident))?),+])?;)+) => {
        // Only plain launches travel as an ID. Layers and scoped requests need their own payload.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum Entry {
            $($(#[serde(rename = $key)] $direct,)?)+
            #[serde(skip)] Browser,
            #[serde(skip)] CommandLine,
            #[serde(skip)] ScriptEditor,
            #[serde(skip)] Management(ManagementKind),
            #[serde(skip)] Setup,
            #[serde(skip)] Home,
            #[serde(skip)] Launcher,
        }

        impl Entry {
            pub fn is_plain_launch(self) -> bool {
                match self {
                    $($(Self::$direct => true,)?)+
                    _ => false,
                }
            }
        }

        static CATALOG: [Application; [$($key),+].len()] = [$(
            Application {
                services: &[$($(HostService::$service $((ManagementKind::$scope))?),+)?],
                commands: OnceLock::new(),
                descriptor: BuiltInApplicationDescriptor {
                    id: concat!("builtin.", $key),
                    name: concat!("app-", $key, "-name"),
                    description: concat!("app-", $key, "-description"),
                    type_label: "Built-in application",
                    admin_only: matches!(applications!(@factory $app $template $(($service_factory))?), Factory::Terminal(_)),
                    platforms: $platforms,
                },
                entry: $(Entry::$direct)? $($route)?,
                resources: $app::RESOURCES,
                factory: applications!(@factory $app $template $(($service_factory))?),
                preferences: applications!(@preferences $app $($preferences)?),
                help: applications!(@help $app $template),
                split_order: applications!(@rank $($rank)?),
            },
        )+];
        pub(crate) static APPLICATIONS: &[Application] = &CATALOG;

        #[test]
        fn every_factory_supports_a_display_independent_lifecycle() {
            for app in APPLICATIONS {
                let expected = match app.entry {
                    Entry::CommandLine => tundra_sdk::Close::Wait,
                    Entry::Setup => tundra_sdk::Close::Cancel,
                    _ => tundra_sdk::Close::Allow,
                };
                assert_eq!(app.factory.check_lifecycle(), expected, "{}", app.key());
            }
        }
    };
    (@factory $app:ident List($service:path)) => {
        Factory::List(ListFactory::Bound(|| super::list::bind($app::create(), $service())))
    };
    (@factory $app:ident List) => { Factory::List(ListFactory::Standard($app::create)) };
    (@factory $app:ident $kind:ident) => { Factory::$kind($app::create) };
    (@preferences $app:ident) => { None };
    (@preferences $app:ident Preferences) => { Some($app::PREFERENCES) };
    // List and player templates derive help from their active commands.
    (@help $app:ident List) => { None };
    (@help $app:ident Player) => { None };
    (@help $app:ident $kind:ident) => { Some($app::help) };
    (@rank) => { None };
    (@rank $rank:literal) => { Some($rank) };
}

applications! {
    "command-line", app_command_line, Terminal: Entry::CommandLine, ALL + Preferences [Terminal];
    "editor", app_editor, Document => Editor, ALL + Preferences [Document, Script];
    "script-editor", app_script_editor, Document: Entry::ScriptEditor, LINUX [Document, Script];
    "explorer", app_explorer, Files => Explorer, ALL, 0 + Preferences [Directory];
    "settings", app_settings, Settings => Settings, ALL, 13 [SystemSettings, Diagnostics];
    "system-status", app_system_status, Dashboard => SystemStatus, ALL, 14 [Diagnostics];
    "music", app_music, Player => Music, DESKTOP [Playback];
    "browser", app_browser, Web: Entry::Browser, ALL + Preferences [Web];
    "clock", app_clock, Clock => Clock, ALL [Clock];
    "users", app_users, Table: Entry::Management(ManagementKind::Users), LINUX, 8;
    "logs", app_logs, Logs => Logs, ALL, 11 [Diagnostics];
    "services", app_services, Table: Entry::Management(ManagementKind::Services), LINUX, 2;
    "processes", app_processes, Table: Entry::Management(ManagementKind::Processes), LINUX, 3;
    "packages", app_packages, List => Packages, DESKTOP, 1 [Packages, LauncherCommands];
    "network", app_network, Table: Entry::Management(ManagementKind::Network), LINUX, 4;
    "disks", app_disks, Table: Entry::Management(ManagementKind::Disks), LINUX, 5;
    "firewall", app_firewall, Table: Entry::Management(ManagementKind::Firewall), LINUX, 6;
    "ssh", app_ssh, Table: Entry::Management(ManagementKind::Ssh), LINUX, 7;
    "backups", app_backups, Table: Entry::Management(ManagementKind::Backups), LINUX, 12;
    "scheduled-tasks", app_scheduled_tasks, Table: Entry::Management(ManagementKind::ScheduledTasks), LINUX, 9;
    "tasks", app_tasks, Table: Entry::Management(ManagementKind::Tasks), DESKTOP, 10;
    "setup", app_setup, Wizard: Entry::Setup, ALL;
    "home", app_home, Grid: Entry::Home, ALL;
    "launcher", app_launcher, Grid: Entry::Launcher, ALL [LaunchCatalog];
}

pub(crate) fn available(
    platform: PlatformKind,
    can_execute_command_line: bool,
) -> impl Iterator<Item = &'static Application> {
    APPLICATIONS.iter().filter(move |app| {
        !app.entry.is_layer() && app.available_on(platform, can_execute_command_line)
    })
}

pub(crate) fn preferences() -> impl Iterator<Item = tundra_sdk::settings::Preferences> {
    APPLICATIONS.iter().filter_map(|app| app.preferences)
}

pub(crate) fn launch_management(
    kind: ManagementKind,
) -> Option<(
    tundra_sdk::management::Application,
    Vec<tundra_sdk::management::Effect>,
)> {
    if kind == ManagementKind::Packages {
        return Some(Instance::launch(
            app_packages::configuration,
            Launch::default(),
        ));
    }
    Some(
        Entry::Management(kind)
            .registration()?
            .launch(Launch::default()),
    )
}

pub(crate) fn management(kind: ManagementKind) -> Option<tundra_sdk::management::Application> {
    launch_management(kind).map(|(app, _)| app)
}

pub(crate) fn find(id: &str) -> Option<&'static Application> {
    let key = canonical_key(id.strip_prefix("builtin.").unwrap_or(id));
    APPLICATIONS
        .iter()
        .find(|app| app.descriptor.id.strip_prefix("builtin.") == Some(key))
}

pub(crate) fn canonical_key(key: &str) -> &str {
    match key {
        "music-next" => "music",
        "packages-next" => "packages",
        "system_status" => "system-status",
        _ => key,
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
#[path = "../../tests/unit/application_catalog.rs"]
mod tests;
