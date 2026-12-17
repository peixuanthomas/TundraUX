use super::*;
use crate::process_host::registry::{Factory, SdkApp};
use platform::management::{ManagementKind, ManagementQuery};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum WindowRequest {
    ShowPlayer(workspace_protocol::SessionId),
    ControlMusic {
        window: workspace_protocol::SessionId,
        command: workspace_protocol::MusicCommand,
    },
    BrowserStatus(BrowserSettings),
    BrowserAction(ui::browser::Control),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowApplication {
    Sdk(SdkApp),
    Browser,
    Music,
    Clock,
    CommandLine,
    Editor,
    Explorer,
    Logs,
    Management(ManagementKind),
    Settings,
    SystemStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum PickMode {
    Editor(Option<String>),
    Files { multiple: bool, accept: String },
    Folder,
    Download(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum WindowLaunch {
    Sdk(SdkApp),
    Browser {
        url: Option<String>,
    },
    Music {
        #[serde(with = "workspace_protocol::native_paths")]
        paths: Vec<PathBuf>,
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
        matches!(self, Self::Music { .. })
            || matches!(self, Self::Sdk(app) if matches!(app.registration().factory, Factory::Player(_)))
    }

    pub(super) fn single_instance(&self) -> bool {
        self.is_player() || matches!(self, Self::Browser { .. })
    }

    pub(super) fn command_line() -> Self {
        Self::CommandLine {
            directory: None,
            external: None,
            launcher_id: None,
        }
    }

    pub(super) fn for_builtin(key: &str) -> Option<Self> {
        let key = key.strip_prefix("builtin.").unwrap_or(key);
        if let Some(app) = SdkApp::find(key) {
            return Some(Self::Sdk(app));
        }
        Some(match key {
            "explorer" => Self::Explorer,
            "settings" => Self::Settings,
            "system-status" | "system_status" => Self::SystemStatus,
            "logs" => Self::Logs,
            "music" => Self::Music { paths: Vec::new() },
            "browser" => Self::Browser { url: None },
            "clock" => Self::Clock,
            "command-line" => Self::command_line(),
            "editor" => Self::Editor,
            "script-editor" => Self::Script,
            key => Self::Management(Self::management_query(match key {
                "packages" => ManagementKind::Packages,
                "services" => ManagementKind::Services,
                "processes" => ManagementKind::Processes,
                "network" => ManagementKind::Network,
                "disks" => ManagementKind::Disks,
                "firewall" => ManagementKind::Firewall,
                "ssh" => ManagementKind::Ssh,
                "users" => ManagementKind::Users,
                "backups" => ManagementKind::Backups,
                "scheduled-tasks" => ManagementKind::ScheduledTasks,
                "tasks" => ManagementKind::Tasks,
                _ => return None,
            })),
        })
    }

    pub(super) fn management_query(kind: ManagementKind) -> ManagementQuery {
        let mut query = ManagementQuery::new(kind);
        if kind == ManagementKind::Packages {
            query.scope = "installed".into();
        }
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
            Self::Sdk(app) => app.registration().reuse,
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
            | Self::ServiceLogs { .. } => false,
            Self::Management(query) => *query == Self::management_query(query.kind),
            _ => true,
        };
        // Requests for a specific file, directory, or view must deliver their arguments.
        regular_open && self.id() == running.id() && !matches!(running, Self::ExplorerPicker { .. })
    }

    pub(super) fn for_new_session(&self) -> Self {
        match self {
            Self::Browser { .. } => Self::Browser { url: None },
            Self::Music { .. } => Self::Music { paths: Vec::new() },
            Self::CommandLine { external: None, .. } => Self::command_line(),
            Self::EditorPath(_) | Self::EditorReport { .. } => Self::Editor,
            Self::ExplorerPath { .. } | Self::ExplorerPicker { .. } => Self::Explorer,
            Self::ServiceLogs { .. } => Self::Logs,
            Self::Management(query) if query.kind != ManagementKind::Tasks => {
                Self::Management(Self::management_query(query.kind))
            }
            launch => launch.clone(),
        }
    }

    pub(super) fn application(&self) -> WindowApplication {
        match self {
            Self::Sdk(app) => WindowApplication::Sdk(*app),
            Self::Music { .. } => WindowApplication::Music,
            Self::Browser { .. } => WindowApplication::Browser,
            Self::Clock => WindowApplication::Clock,
            Self::CommandLine { .. } => WindowApplication::CommandLine,
            Self::Editor | Self::EditorPath(_) | Self::EditorReport { .. } | Self::Script => {
                WindowApplication::Editor
            }
            Self::Explorer | Self::ExplorerPath { .. } | Self::ExplorerPicker { .. } => {
                WindowApplication::Explorer
            }
            Self::Logs | Self::ServiceLogs { .. } => WindowApplication::Logs,
            Self::Management(query) => WindowApplication::Management(query.kind),
            Self::Settings | Self::BrowserSettings => WindowApplication::Settings,
            Self::SystemStatus => WindowApplication::SystemStatus,
        }
    }

    pub(super) fn id(&self) -> &'static str {
        match self {
            Self::Script => "script",
            Self::CommandLine {
                external: Some(_), ..
            } => "terminal",
            _ => match self.application() {
                WindowApplication::Sdk(app) => app.key(),
                WindowApplication::Music => "music",
                WindowApplication::Browser => "browser",
                WindowApplication::Clock => "clock",
                WindowApplication::CommandLine => "command-line",
                WindowApplication::Editor => "editor",
                WindowApplication::Explorer => "explorer",
                WindowApplication::Logs => "logs",
                WindowApplication::Management(kind) => kind.id(),
                WindowApplication::Settings => "settings",
                WindowApplication::SystemStatus => "system-status",
            },
        }
    }

    pub(super) fn allows_launcher_command(&self) -> bool {
        match self {
            Self::Management(query) => query.kind == ManagementKind::Packages,
            Self::Sdk(app) => app.registration().launcher_commands,
            _ => false,
        }
    }

    pub(super) fn title(&self) -> String {
        self.localized_title().render_current()
    }

    pub(super) fn localized_title(&self) -> i18n::LocalizedText {
        match self {
            Self::Script => app::SCRIPT_EDITOR_APPLICATION.localized_name(),
            Self::CommandLine {
                external: Some(external),
                ..
            } => external.title().into(),
            _ => match self.application() {
                WindowApplication::Sdk(app) => app.registration().descriptor.localized_name(),
                WindowApplication::Music => i18n::msg!("music-title").into(),
                WindowApplication::Browser => i18n::msg!("browser-title").into(),
                WindowApplication::Clock => i18n::msg!("shell-clock").into(),
                WindowApplication::CommandLine => i18n::msg!("shell-command-line").into(),
                WindowApplication::Editor => i18n::msg!("shell-editor").into(),
                WindowApplication::Explorer => i18n::msg!("shell-explorer").into(),
                WindowApplication::Logs => i18n::msg!("shell-logs").into(),
                WindowApplication::Management(kind) => management_title_text(kind),
                WindowApplication::Settings => i18n::msg!("settings-title").into(),
                WindowApplication::SystemStatus => i18n::msg!("shell-system-status").into(),
            },
        }
    }

    pub(super) fn activate(self, state: &mut ShellSession, platform: &dyn Platform) {
        match self {
            Self::Sdk(app) => {
                if !state.is_strict_guest() && state.auth_session().is_some() {
                    state.route_window_launch(Self::Sdk(app));
                }
            }
            Self::Music { paths } => state.open_music(paths),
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
            self.notify_status(i18n::msg!("browser-title"));
            self.refresh_hit_map();
        }
        if let Some(url) = url {
            self.pages.browser.links.push_back(url);
        }
    }

    pub(in crate::session) fn open_music(&mut self, paths: Vec<PathBuf>) {
        if self.route_window_launch(WindowLaunch::Music {
            paths: paths.clone(),
        }) {
            return;
        }
        if self.active_screen() != ShellScreen::Music {
            self.enter_new_page(ShellScreen::Music);
            self.notify_status(i18n::msg!("music-title"));
            self.refresh_hit_map();
        }
        if !paths.is_empty() {
            self.pages
                .music
                .commands
                .push_back(audio_runtime::Command::Open(paths));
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
