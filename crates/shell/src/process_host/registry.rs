//! The Shell catalog provides labels and commands for all built-ins.
//! Only independent applications have an SDK factory.
use crate::components::{
    browser, clock, editor, explorer, home, launcher, script_editor, settings, setup,
};
use launch_service::BuiltInApplicationDescriptor;
use platform::{PlatformKind, management::ManagementKind};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tundra_sdk::help::{Binding as CommandBinding, Key};

use super::list::ListFactory;
use tundra_sdk::{Instance, Launch, Template};

pub(crate) const COMMAND_LIFECYCLE: tundra_sdk::terminal::LifecycleRules =
    app_command_line::LIFECYCLE;
pub(crate) const LOG_RULES: tundra_sdk::logs::LogRules = app_logs::LOG_RULES;
pub(crate) const PACKAGE_RULES: tundra_sdk::PackageRules = app_packages::SERVICE_RULES;
pub(crate) const STATUS_DIAGNOSTICS: tundra_sdk::dashboard::diagnostics::DiagnosticRules =
    app_system_status::DIAGNOSTIC_RULES;
pub(crate) const STATUS_LAYOUT: tundra_sdk::dashboard::LayoutRules =
    app_system_status::LAYOUT_RULES;
pub(crate) const STATUS_METRICS: tundra_sdk::dashboard::metrics::MetricRules =
    app_system_status::METRIC_RULES;
pub(crate) const STATUS_REPORT: tundra_sdk::dashboard::report::ReportRules =
    app_system_status::REPORT_RULES;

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
    Video => app_video::VideoTemplate;
    Player => tundra_sdk::media::PlayerTemplate;
    Terminal => tundra_sdk::terminal::TerminalTemplate;
    Dashboard => tundra_sdk::dashboard::DashboardTemplate;
    Table => tundra_sdk::management::ManagementTemplate;
    Logs => tundra_sdk::logs::LogTemplate;
}

// Plain launches travel as an ID. The others require a WindowLaunch payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Entry {
    Editor,
    Explorer,
    Settings,
    Clock,
    SystemStatus,
    Music,
    Video,
    Logs,
    Packages,
    Example,
    #[serde(skip)]
    Browser,
    #[serde(skip)]
    CommandLine,
    #[serde(skip)]
    ScriptEditor,
    #[serde(skip)]
    Management(ManagementKind),
    #[serde(skip)]
    Setup,
    #[serde(skip)]
    Home,
    #[serde(skip)]
    Launcher,
}

impl Entry {
    pub fn is_plain_launch(self) -> bool {
        matches!(
            self,
            Self::Editor
                | Self::Explorer
                | Self::Settings
                | Self::Clock
                | Self::SystemStatus
                | Self::Music
                | Self::Video
                | Self::Logs
                | Self::Packages
                | Self::Example
        )
    }

    pub fn enabled(self, launcher: &storage::LauncherConfig) -> bool {
        self != Self::Example || launcher.show_example
    }

    pub fn registration(self) -> Option<&'static Application> {
        if self.is_component() {
            return None;
        }
        APPLICATIONS.iter().find(|app| app.metadata.entry == self)
    }

    pub fn metadata(self) -> Option<&'static Metadata> {
        catalog().find(|item| item.entry == self)
    }

    fn catalog_entry(self) -> &'static Metadata {
        self.metadata().expect("built-in catalog entry")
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
        self.catalog_entry().resources
    }

    pub fn name_key(self) -> &'static str {
        self.catalog_entry().descriptor.name
    }

    pub fn commands(self, key: Key) -> impl Iterator<Item = &'static str> {
        self.metadata()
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
        self.catalog_entry().key()
    }

    pub fn is_layer(self) -> bool {
        matches!(self, Self::Setup | Self::Home | Self::Launcher)
    }

    pub fn needs(self, service: HostService) -> bool {
        self.metadata()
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
pub(crate) struct Metadata {
    preferences: Option<tundra_sdk::settings::Preferences>,
    pub services: &'static [HostService],
    commands: OnceLock<Vec<CommandBinding>>,
    pub descriptor: BuiltInApplicationDescriptor,
    pub entry: Entry,
    resources: tundra_sdk::ApplicationResources,
    pub help: Option<fn() -> tundra_sdk::help::Help>,
    pub split_order: Option<u8>,
}

impl Metadata {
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
        self.descriptor.available_on_platform(platform)
            && (!self.descriptor.admin_only || can_execute_command_line)
    }
}

#[derive(Clone)]
pub(crate) struct Application {
    pub metadata: Metadata,
    pub factory: Factory,
}

impl Application {
    pub fn available_on(&self, platform: PlatformKind, can_execute_command_line: bool) -> bool {
        if !self
            .metadata
            .available_on(platform, can_execute_command_line)
        {
            return false;
        }
        let required = match self.factory {
            Factory::List(_) => return true,
            Factory::Video(_) | Factory::Player(_) => HostService::Playback,
            Factory::Terminal(_) => HostService::Terminal,
            Factory::Dashboard(_) | Factory::Logs(_) => HostService::Diagnostics,
            Factory::Table(_) => {
                return self
                    .metadata
                    .management_scope()
                    .and_then(|kind| Entry::Management(kind).registration())
                    .is_some_and(|owner| {
                        owner.metadata.descriptor.available_on_platform(platform)
                    });
            }
        };
        self.metadata.services.contains(&required)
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

macro_rules! metadata {
    ($key:literal, $module:ident, $entry:expr, $platforms:ident $(, $rank:literal)? $(+ $preferences:ident)? $([$($service:ident $(($scope:ident))?),+])?; $admin:expr, $help:expr) => {
        Metadata {
            entry: $entry,
            descriptor: BuiltInApplicationDescriptor {
                id: concat!("builtin.", $key),
                name: concat!("app-", $key, "-name"),
                description: concat!("app-", $key, "-description"),
                type_label: if $entry.is_component() {
                    "app-catalog-component-type"
                } else {
                    "app-catalog-builtin-type"
                },
                admin_only: $admin,
                platforms: $platforms,
            },
            services: &[$($(HostService::$service $((ManagementKind::$scope))?),+)?],
            resources: $module::RESOURCES,
            commands: OnceLock::new(),
            help: $help,
            preferences: metadata!(@preferences $module $($preferences)?),
            split_order: metadata!(@rank $($rank)?),
        }
    };
    (@preferences $module:ident) => { None };
    (@preferences $module:ident Preferences) => { Some($module::PREFERENCES) };
    (@rank) => { None };
    (@rank $rank:literal) => { Some($rank) };
}

macro_rules! components {
    ($($key:literal, $module:ident, $entry:ident, $platforms:ident $(, $rank:literal)? $(+ $preferences:ident)? $([$($service:ident),+])?;)+) => {
        impl Entry {
            pub const fn is_component(self) -> bool {
                matches!(self, $(Self::$entry)|+)
            }
        }

        static COMPONENTS: [Metadata; [$($key),+].len()] = [$(
            metadata!($key, $module, Entry::$entry, $platforms $(, $rank)? $(+ $preferences)? $([$($service),+])?; false, Some($module::help)),
        )+];
    };
}

components! {
    "editor", editor, Editor, ALL + Preferences [Document, Script];
    "script-editor", script_editor, ScriptEditor, LINUX [Document, Script];
    "explorer", explorer, Explorer, ALL, 0 + Preferences [Directory];
    "settings", settings, Settings, ALL, 13 [SystemSettings, Diagnostics];
    "browser", browser, Browser, ALL + Preferences [Web];
    "clock", clock, Clock, ALL [Clock];
    "setup", setup, Setup, ALL;
    "home", home, Home, ALL;
    "launcher", launcher, Launcher, ALL [LaunchCatalog];
}

macro_rules! applications {
    ($($key:literal, $app:ident, $template:ident $(($service_factory:path))? => $route:expr, $platforms:ident $(, $rank:literal)? $(+ $preferences:ident)? $([$($service:ident $(($scope:ident))?),+])?;)+) => {
        pub(crate) static APPLICATIONS: [Application; [$($key),+].len()] = [$(
            Application {
                metadata: metadata!(
                    $key, $app, $route, $platforms $(, $rank)? $(+ $preferences)? $([$($service $(($scope))?),+])?;
                    matches!(applications!(@factory $app $template $(($service_factory))?), Factory::Terminal(_)),
                    applications!(@help $app $template)
                ),
                factory: applications!(@factory $app $template $(($service_factory))?),
            },
        )+];
    };
    (@factory $app:ident List($service:path)) => {
        Factory::List(ListFactory::Bound(|| super::list::bind($app::create(), $service())))
    };
    (@factory $app:ident List) => { Factory::List(ListFactory::Standard($app::create)) };
    (@factory $app:ident $kind:ident) => { Factory::$kind($app::create) };
    // List and player templates derive help from their active commands.
    (@help $app:ident List) => { None };
    (@help $app:ident Video) => { None };
    (@help $app:ident Player) => { None };
    (@help $app:ident $kind:ident) => { Some($app::help) };
}

#[derive(Default)]
struct ExampleService(Option<(std::time::Instant, tundra_sdk::RequestId, app_example::Run)>);

impl super::list::ListService for ExampleService {
    type Request = app_example::Run;
    type Reply = app_example::Report;

    fn submit(&mut self, id: tundra_sdk::RequestId, request: Self::Request) {
        self.0 = Some((std::time::Instant::now() + request.delay(), id, request));
    }

    fn cancel(&mut self, id: tundra_sdk::RequestId) {
        self.0.take_if(|(_, pending, _)| *pending == id);
    }

    fn poll(&mut self) -> Vec<(tundra_sdk::RequestId, Self::Reply)> {
        self.0
            .take_if(|(ready, _, _)| std::time::Instant::now() >= *ready)
            .map(|(_, id, request)| vec![(id, request.finish())])
            .unwrap_or_default()
    }
}

applications! {
    "command-line", app_command_line, Terminal => Entry::CommandLine, ALL + Preferences [Terminal, LaunchCatalog];
    "system-status", app_system_status, Dashboard => Entry::SystemStatus, ALL, 14 [Diagnostics];
    "video", app_video, Video => Entry::Video, DESKTOP, 15 [Playback];
    "music", app_music, Player => Entry::Music, DESKTOP [Playback];
    "users", app_users, Table => Entry::Management(ManagementKind::Users), LINUX, 8;
    "logs", app_logs, Logs => Entry::Logs, ALL, 11 [Diagnostics];
    "services", app_services, Table => Entry::Management(ManagementKind::Services), LINUX, 2;
    "processes", app_processes, Table => Entry::Management(ManagementKind::Processes), LINUX, 3;
    "packages", app_packages, List => Entry::Packages, DESKTOP, 1 [Packages, LauncherCommands];
    "network", app_network, Table => Entry::Management(ManagementKind::Network), LINUX, 4;
    "disks", app_disks, Table => Entry::Management(ManagementKind::Disks), LINUX, 5;
    "firewall", app_firewall, Table => Entry::Management(ManagementKind::Firewall), LINUX, 6;
    "ssh", app_ssh, Table => Entry::Management(ManagementKind::Ssh), LINUX, 7;
    "backups", app_backups, Table => Entry::Management(ManagementKind::Backups), LINUX, 12;
    "scheduled-tasks", app_scheduled_tasks, Table => Entry::Management(ManagementKind::ScheduledTasks), LINUX, 9;
    "tasks", app_tasks, Table => Entry::Management(ManagementKind::Tasks), DESKTOP, 10;
    "example", app_example, List(ExampleService::default) => Entry::Example, ALL;
}

pub(crate) fn catalog() -> impl Iterator<Item = &'static Metadata> {
    static CATALOG: std::sync::LazyLock<Vec<&Metadata>> = std::sync::LazyLock::new(|| {
        let mut entries = APPLICATIONS
            .iter()
            .map(|app| &app.metadata)
            .chain(&COMPONENTS)
            .collect::<Vec<_>>();
        // Keep the original default Launcher order independent of window ownership.
        entries.sort_by_key(|item| match item.entry {
            Entry::CommandLine => 0,
            Entry::Editor => 1,
            Entry::ScriptEditor => 2,
            Entry::Explorer => 3,
            Entry::Settings => 4,
            Entry::SystemStatus => 5,
            Entry::Music => 6,
            Entry::Video => 7,
            Entry::Browser => 8,
            Entry::Clock => 9,
            _ => 10,
        });
        entries
    });
    CATALOG.iter().copied()
}

pub(crate) fn available(
    platform: PlatformKind,
    can_execute_command_line: bool,
    launcher: &storage::LauncherConfig,
) -> impl Iterator<Item = &'static Metadata> {
    catalog().filter(move |item| {
        !item.entry.is_layer()
            && item.entry.enabled(launcher)
            && match item.entry.registration() {
                Some(app) => app.available_on(platform, can_execute_command_line),
                None => item.available_on(platform, can_execute_command_line),
            }
    })
}

pub(crate) fn preferences() -> impl Iterator<Item = tundra_sdk::settings::Preferences> {
    catalog().filter_map(|item| item.preferences)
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

pub(crate) fn find(id: &str) -> Option<&'static Metadata> {
    let key = canonical_key(id.strip_prefix("builtin.").unwrap_or(id));
    catalog().find(|item| item.key() == key)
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
    for item in catalog() {
        snapshot.add_application(item.resources)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/application_catalog.rs"]
mod tests;
