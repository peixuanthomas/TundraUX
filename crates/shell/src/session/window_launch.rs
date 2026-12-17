use super::*;
use crate::process_host::registry::{self, Entry, Factory, SdkApp};
use platform::management::{ManagementKind, ManagementQuery};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum WindowRequest {
    SetupComplete,
    ShowPowerMenu,
    OpenAudio(#[serde(with = "workspace_protocol::native_paths")] Vec<PathBuf>),
    ShowPlayer(workspace_protocol::SessionId),
    ControlMusic {
        window: workspace_protocol::SessionId,
        command: workspace_protocol::MusicCommand,
    },
    #[serde(skip)]
    BrowserStatus(BrowserSettings),
    #[serde(skip)]
    BrowserAction(tundra_sdk::web::Request),
    Open {
        launch: WindowLaunch,
        new_session: bool,
    },
    LauncherEntry {
        id: String,
    },
    ShowLauncher {
        select: Option<OsString>,
    },
    AddLauncherCommand {
        name: String,
        command: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum WindowOwner {
    #[default]
    Local,
    Shell,
    App(WindowApplication),
}

impl WindowOwner {
    pub(super) fn is_app(self) -> bool {
        matches!(self, Self::App(_))
    }
}

pub(super) use crate::process_host::registry::Entry as WindowApplication;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PickMode {
    Editor(Option<String>),
    Files { multiple: bool, accept: String },
    Folder,
    Download(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackageConfiguration {
    pub action: String,
    pub target: Option<String>,
    pub identity: std::collections::BTreeMap<String, String>,
    pub values: std::collections::BTreeMap<String, String>,
}

impl PackageConfiguration {
    pub(super) fn scope(&self) -> Option<&'static str> {
        match self.action.as_str() {
            "source_add" if self.target.is_none() => Some("sources"),
            "edit_package_source" | "source_enable" | "source_disable" | "source_remove"
                if self.target.is_some() =>
            {
                Some("sources")
            }
            "compare_package_config" if self.target.is_some() => Some("conflicts"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum WindowLaunch {
    Setup,
    Home,
    Launcher {
        select: Option<OsString>,
        command: Option<(String, String)>,
    },
    Sdk(SdkApp),
    Browser {
        url: Option<String>,
    },
    Clock,
    CommandLine {
        directory: Option<OsString>,
        external: Option<ExternalTerminalLaunch>,
        #[serde(default)]
        launcher_id: Option<String>,
    },
    Editor,
    EditorPath(OsString),
    EditorReport {
        path: OsString,
        log: bool,
        source: Option<LogsDocumentSource>,
    },
    Explorer,
    ExplorerPicker {
        request: u64,
        mode: PickMode,
    },
    ExplorerPath {
        path: OsString,
        diagnostics: bool,
        select: Option<OsString>,
        open: bool,
    },
    Logs,
    ServiceLogs {
        unit: String,
        scope: String,
        boot_id: Option<String>,
        invocation_id: Option<String>,
        since_usec: Option<u64>,
    },
    PackageConfig(PackageConfiguration),
    Management(ManagementQuery),
    Script,
    Settings,
    BrowserSettings,
    SystemStatus,
}

impl PickMode {
    pub(super) fn music(folder: bool) -> Self {
        if folder {
            PickMode::Folder
        } else {
            PickMode::Files {
                multiple: true,
                accept: ".mp3,.wav,.flac,.ogg,.m4a,.aac".into(),
            }
        }
    }
}

impl WindowLaunch {
    pub(super) fn is_player(&self) -> bool {
        matches!(self, Self::Sdk(app) if matches!(app.registration().factory, Factory::Player(_)))
    }

    pub(super) fn single_instance(&self) -> bool {
        self.application().single_instance()
    }

    pub(super) fn command_line() -> Self {
        Self::CommandLine {
            directory: None,
            external: None,
            launcher_id: None,
        }
    }

    pub(super) fn for_builtin(key: &str) -> Option<Self> {
        Some(match registry::find(key)?.entry {
            Entry::Sdk(app) => Self::Sdk(app),
            Entry::Explorer => Self::Explorer,
            Entry::Settings => Self::Settings,
            Entry::SystemStatus => Self::SystemStatus,
            Entry::Logs => Self::Logs,
            Entry::Browser => Self::Browser { url: None },
            Entry::Clock => Self::Clock,
            Entry::CommandLine => Self::command_line(),
            Entry::Editor => Self::Editor,
            Entry::ScriptEditor => Self::Script,
            Entry::Management(kind) => Self::Management(Self::management_query(kind)),
            Entry::Setup | Entry::Home | Entry::Launcher => return None,
        })
    }

    pub(super) fn management_query(kind: ManagementKind) -> ManagementQuery {
        let mut query = ManagementQuery::new(kind);
        if kind == ManagementKind::Backups {
            query.options.insert("page_size".into(), "50".into());
        }
        query
    }

    pub(super) fn launcher_id(&self) -> Option<&str> {
        match self {
            Self::CommandLine { launcher_id, .. } => launcher_id.as_deref(),
            _ => None,
        }
    }

    pub(super) fn can_reuse(&self, running: &Self) -> bool {
        if let Some(id) = self.launcher_id() {
            return running.launcher_id() == Some(id);
        }
        let regular_open = match self {
            Self::Sdk(_) => true,
            Self::BrowserSettings => return matches!(running, Self::BrowserSettings),
            Self::CommandLine {
                directory,
                external,
                ..
            } => directory.is_none() && external.is_none(),
            Self::EditorPath(_)
            | Self::EditorReport { .. }
            | Self::ExplorerPicker { .. }
            | Self::ExplorerPath { .. }
            | Self::ServiceLogs { .. }
            | Self::PackageConfig(_) => false,
            Self::Management(query) => *query == Self::management_query(query.kind),
            _ => true,
        };
        // Requests for a specific file, directory, or view must deliver their arguments.
        regular_open && self.id() == running.id() && !matches!(running, Self::ExplorerPicker { .. })
    }

    pub(super) fn for_new_session(&self) -> Self {
        match self {
            Self::Browser { .. } => Self::Browser { url: None },
            Self::CommandLine { external: None, .. } => Self::command_line(),
            Self::EditorPath(_) | Self::EditorReport { .. } => Self::Editor,
            Self::ExplorerPath { .. } | Self::ExplorerPicker { .. } => Self::Explorer,
            Self::ServiceLogs { .. } => Self::Logs,
            Self::PackageConfig(_) => {
                Self::for_builtin("packages").expect("registered Packages app")
            }
            Self::Management(query) if query.kind != ManagementKind::Tasks => {
                Self::Management(Self::management_query(query.kind))
            }
            launch => launch.clone(),
        }
    }

    pub(super) fn application(&self) -> WindowApplication {
        match self {
            Self::Setup => WindowApplication::Setup,
            Self::Home => WindowApplication::Home,
            Self::Launcher { .. } => WindowApplication::Launcher,
            Self::Sdk(app) => WindowApplication::Sdk(*app),
            Self::Browser { .. } => WindowApplication::Browser,
            Self::Clock => WindowApplication::Clock,
            Self::CommandLine { .. } => WindowApplication::CommandLine,
            Self::Editor | Self::EditorPath(_) | Self::EditorReport { .. } => {
                WindowApplication::Editor
            }
            Self::Script => WindowApplication::ScriptEditor,
            Self::Explorer | Self::ExplorerPath { .. } | Self::ExplorerPicker { .. } => {
                WindowApplication::Explorer
            }
            Self::Logs | Self::ServiceLogs { .. } => WindowApplication::Logs,
            Self::PackageConfig(_) => WindowApplication::Management(ManagementKind::Packages),
            Self::Management(query) => WindowApplication::Management(query.kind),
            Self::Settings | Self::BrowserSettings => WindowApplication::Settings,
            Self::SystemStatus => WindowApplication::SystemStatus,
        }
    }

    pub(super) fn id(&self) -> &'static str {
        match self {
            Self::PackageConfig(_) => "package-configuration",
            Self::Script => "script",
            Self::CommandLine {
                external: Some(_), ..
            } => "terminal",
            _ => self.application().id(),
        }
    }

    pub(super) fn allows_launcher_command(&self) -> bool {
        match self {
            Self::Sdk(app) => app.registration().launcher_commands,
            _ => false,
        }
    }

    pub(super) fn title(&self) -> String {
        self.localized_title().render_current()
    }

    pub(super) fn localized_title(&self) -> i18n::LocalizedText {
        match self {
            Self::PackageConfig(_) => i18n::msg!("app-packages-configuration").into(),
            Self::CommandLine {
                external: Some(external),
                ..
            } => external.title().into(),
            _ => {
                if let Some(app) = self.application().registration() {
                    return app.descriptor.localized_name();
                }
                match self.application() {
                    WindowApplication::Management(kind) => management_title_text(kind),
                    _ => unreachable!("all applications must be registered"),
                }
            }
        }
    }

    pub(super) fn activate(self, state: &mut ShellSession, platform: &dyn Platform) {
        match self {
            Self::Setup => {
                if let Some(auth) = state.auth_session().cloned() {
                    state.attach_system_session(auth);
                }
            }
            Self::Home => {
                state.load_home_order();
                state.sync_home_entry_selection();
                state.refresh_hit_map();
            }
            Self::Launcher { select, command } => {
                if let Some((name, command)) = command {
                    state.open_package_launcher_form(name, command);
                } else if let Some(path) = select {
                    state.open_launcher_for_path(path.into(), platform);
                } else {
                    state.open_launcher(platform);
                }
            }
            Self::Sdk(app) => {
                if !state.is_strict_guest() && state.auth_session().is_some() {
                    state.route_window_launch(Self::Sdk(app));
                }
            }
            Self::Browser { url } => state.open_browser(url),
            Self::Clock => state.open_clock(),
            Self::CommandLine {
                directory,
                external,
                launcher_id,
            } => {
                state.open_terminal_page(directory.map(PathBuf::from), external, launcher_id, false)
            }
            Self::Editor => state.open_editor(),
            Self::EditorPath(path) => {
                state.open_editor_path(path.into());
            }
            Self::EditorReport { path, log, source } => {
                let path = PathBuf::from(path);
                let reload = if log {
                    EditorReloadPolicy::Log { path: path.clone() }
                } else {
                    EditorReloadPolicy::DiagnosticsReport { path: path.clone() }
                };
                match state.open_diagnostics_editor(reload) {
                    Ok(()) => {
                        if let Some(source) = source {
                            state.set_logs_editor_snapshot(path, source);
                        }
                    }
                    Err(error) => state.report_editor_error(error),
                }
            }
            Self::Explorer => state.open_explorer(platform),
            Self::ExplorerPicker { mode, .. } => state.open_file_picker(platform, mode),
            Self::ExplorerPath {
                path,
                diagnostics,
                select,
                open,
            } => {
                let Some(storage) = state.storage_manager.clone() else {
                    return;
                };
                let purpose = if diagnostics {
                    ExplorerPurpose::DiagnosticsLogs
                } else {
                    ExplorerPurpose::Browse
                };
                state.open_explorer_at(platform, &storage, path.into(), purpose);
                // Resolve once against this listing. A later refresh may contain an unrelated file.
                if let Some(select) = select {
                    let found = state.select_explorer_path(Path::new(&select));
                    if open && found {
                        state.open_selected_download(platform);
                    } else if open {
                        state.notify_toast(i18n::msg!("web-file-missing"));
                    }
                }
            }
            Self::Logs => state.open_logs(),
            Self::ServiceLogs {
                unit,
                scope,
                boot_id,
                invocation_id,
                since_usec,
            } => {
                state.open_related_logs(
                    &unit,
                    &scope,
                    boot_id.as_deref(),
                    invocation_id.as_deref(),
                    since_usec,
                );
            }
            Self::PackageConfig(request) => state.open_package_configuration(request),
            Self::Management(query) => state.open_management_query(query),
            Self::Script => state.open_script_editor(),
            Self::Settings => state.open_settings(),
            Self::BrowserSettings => state.open_browser_settings(),
            Self::SystemStatus => state.open_system_status(),
        }
    }
}

impl ShellSession {
    pub(in crate::session) fn initialize_editor_vim_mode(&mut self) {
        if self.window_owner.is_app() && self.editor_vim_enabled.is_none() {
            self.editor_vim_enabled = Some(self.app.storage_config().editor.vim_mode_enabled);
        }
    }

    pub(in crate::session) fn select_explorer_path(&mut self, path: &Path) -> bool {
        self.update_explorer_state(|state| state.reveal_and_select(path))
            .unwrap_or(false)
    }

    pub(in crate::session) fn open_browser(&mut self, url: Option<String>) {
        let url = url.and_then(|s| app::browser::web_url(&s));
        if self.active_screen() != ShellScreen::Browser {
            if self.route_window_launch(WindowLaunch::Browser { url: url.clone() }) {
                return;
            }
            self.enter_new_page(ShellScreen::Browser);
            let page = &mut *self.pages.browser;
            let browser = browser_host::application(&mut page.app);
            let model = tundra_sdk::App::page(browser);
            page.view.labels = model.labels.clone();
            let title = model.title;
            self.notify_status(title);
            self.refresh_hit_map();
        }
        if let Some(url) = url {
            self.pages.browser.links.push_back(url);
        }
    }

    pub(in crate::session) fn route_window_launch(&mut self, launch: WindowLaunch) -> bool {
        self.route_window_request(launch, false)
    }

    pub(in crate::session) fn route_window_request(
        &mut self,
        launch: WindowLaunch,
        new_session: bool,
    ) -> bool {
        use WindowApplication::*;
        let route = match self.window_owner {
            WindowOwner::Local => false,
            WindowOwner::Shell => true,
            WindowOwner::App(_) if new_session => true,
            WindowOwner::App(owner) if owner == launch.application() => false,
            WindowOwner::App(Settings)
                if launch.application() == Management(ManagementKind::SystemSettings) =>
            {
                false
            }
            WindowOwner::App(_) => true,
        };
        if route {
            if !new_session
                && launch.application() == WindowApplication::Management(ManagementKind::Tasks)
            {
                self.window_tasks_requested = true;
            } else {
                self.window_launches.push_back(WindowRequest::Open {
                    launch,
                    new_session,
                });
            }
        }
        route
    }
}
