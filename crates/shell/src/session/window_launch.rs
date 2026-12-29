use super::*;
use crate::process_host::registry::{self, Entry, Factory, HostService};
use platform::management::{ManagementKind, ManagementQuery};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum WindowRequest {
    SetupComplete,
    ShowPowerMenu,
    OpenVideo(#[serde(with = "workspace_protocol::native_paths")] Vec<PathBuf>),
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
    View(WindowApplication),
}

impl WindowOwner {
    // Nested pages keep their own registration when they use a different template.
    pub(super) fn template_entry(self, default: Entry) -> Entry {
        if let Self::View(entry) = self
            && entry != default
            && entry.is_plain_launch()
            && !matches!(default, Entry::Management(kind) if !entry.needs(HostService::Management(kind)))
            && let Some(source) = entry.registration()
            && let Some(target) = default.registration()
            && std::mem::discriminant(&source.factory) == std::mem::discriminant(&target.factory)
        {
            return entry;
        }
        default
    }

    pub(super) fn owns_template(self, default: Entry) -> bool {
        self == Self::View(self.template_entry(default))
    }

    pub(super) fn needs(self, service: HostService) -> bool {
        matches!(self, Self::View(entry) if entry.needs(service))
    }

    pub(super) fn is_view(self) -> bool {
        matches!(self, Self::View(_))
    }
}

pub(super) use crate::process_host::registry::Entry as WindowApplication;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackageConfiguration {
    pub action: String,
    pub target: Option<String>,
    pub identity: std::collections::BTreeMap<String, String>,
    pub values: std::collections::BTreeMap<String, String>,
}

impl PackageConfiguration {
    pub(super) fn scope(&self) -> Option<&'static str> {
        use tundra_sdk::App as _;
        registry::management(ManagementKind::Packages)?
            .page()
            .configuration_scope(&self.action, self.target.is_some())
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
    Builtin(Entry),
    Browser {
        url: Option<String>,
    },
    Html(OsString),
    CommandLine {
        directory: Option<OsString>,
        external: Option<ExternalTerminalLaunch>,
        #[serde(default)]
        launcher_id: Option<String>,
    },
    EditorPath(OsString),
    EditorReport {
        path: OsString,
        log: bool,
        source: Option<LogsDocumentSource>,
    },
    ExplorerPath {
        path: OsString,
        diagnostics: bool,
        select: Option<OsString>,
        open: bool,
    },
    ServiceLogs(tundra_sdk::logs::ServiceLink),
    PackageConfig(PackageConfiguration),
    Management(ManagementQuery),
    Script,
    BrowserSettings,
}

impl WindowLaunch {
    pub(super) fn is_player(&self) -> bool {
        self.application().needs(HostService::Playback)
    }

    pub(super) fn single_instance(&self) -> bool {
        !matches!(self, Self::Html(_)) && self.application().single_instance()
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
            Entry::Browser => Self::Browser { url: None },
            Entry::CommandLine => Self::command_line(),
            Entry::ScriptEditor => Self::Script,
            Entry::Management(kind) => Self::Management(ManagementQuery::new(kind)),
            Entry::Setup | Entry::Home | Entry::Launcher => return None,
            entry => Self::Builtin(entry),
        })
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
            Self::BrowserSettings => return matches!(running, Self::BrowserSettings),
            Self::CommandLine {
                directory,
                external,
                ..
            } => directory.is_none() && external.is_none(),
            Self::Html(_)
            | Self::EditorPath(_)
            | Self::EditorReport { .. }
            | Self::ExplorerPath { .. }
            | Self::ServiceLogs(_)
            | Self::PackageConfig(_) => false,
            Self::Management(query) => *query == ManagementQuery::new(query.kind),
            _ => true,
        };
        // Requests for a specific file, directory, or view must deliver their arguments.
        regular_open && self.id() == running.id()
    }

    pub(super) fn for_new_session(&self) -> Self {
        match self {
            Self::Browser { .. } => Self::Browser { url: None },
            Self::CommandLine { external: None, .. } => Self::command_line(),
            Self::EditorPath(_) | Self::EditorReport { .. } => Self::Builtin(Entry::Editor),
            Self::ExplorerPath { .. } => Self::Builtin(Entry::Explorer),
            Self::ServiceLogs(_) => Self::Builtin(Entry::Logs),
            Self::PackageConfig(_) => {
                Self::for_builtin("packages").expect("registered Packages app")
            }
            Self::Management(query) if query.kind != ManagementKind::Tasks => {
                Self::Management(ManagementQuery::new(query.kind))
            }
            launch => launch.clone(),
        }
    }

    pub(super) fn application(&self) -> WindowApplication {
        match self {
            Self::Setup => WindowApplication::Setup,
            Self::Home => WindowApplication::Home,
            Self::Launcher { .. } => WindowApplication::Launcher,
            Self::Builtin(entry) => *entry,
            Self::Browser { .. } | Self::Html(_) => WindowApplication::Browser,
            Self::CommandLine { .. } => WindowApplication::CommandLine,
            Self::EditorPath(_) | Self::EditorReport { .. } => WindowApplication::Editor,
            Self::Script => WindowApplication::ScriptEditor,
            Self::ExplorerPath { .. } => WindowApplication::Explorer,
            Self::ServiceLogs(_) => WindowApplication::Logs,
            Self::PackageConfig(_) => WindowApplication::Management(ManagementKind::Packages),
            Self::Management(query) => WindowApplication::Management(query.kind),
            Self::BrowserSettings => WindowApplication::Settings,
        }
    }

    pub(super) fn id(&self) -> &'static str {
        match self {
            Self::PackageConfig(_) => "package-configuration",
            Self::Html(_) => "html",
            Self::Script => "script",
            Self::CommandLine {
                external: Some(_), ..
            } => "terminal",
            _ => self.application().id(),
        }
    }

    pub(super) fn title(&self) -> String {
        self.localized_title().render_current()
    }

    pub(super) fn localized_title(&self) -> i18n::LocalizedText {
        match self {
            Self::Html(path) => Path::new(path)
                .file_name()
                .unwrap_or(path)
                .to_string_lossy()
                .replace(char::is_control, "")
                .into(),
            Self::CommandLine {
                external: Some(external),
                ..
            } => external.title().into(),
            _ => {
                if let Some(app) = self.application().metadata() {
                    return app.descriptor.localized_name();
                }
                match self.application() {
                    WindowApplication::Management(kind) => management_title_text(kind),
                    _ => unreachable!("missing built-in metadata"),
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
                state.sync_home_viewport();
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
            Self::Builtin(Entry::Clock) => state.open_clock(),
            Self::Builtin(Entry::Editor) => state.open_editor(),
            Self::Builtin(Entry::Explorer) => state.open_explorer(platform),
            Self::Builtin(Entry::Settings) => state.open_settings(),
            Self::Builtin(entry) => match entry.registered().factory {
                Factory::List(_) | Factory::Player(_) | Factory::Video(_) => {
                    if !state.is_strict_guest() && state.auth_session().is_some() {
                        state.route_window_launch(Self::Builtin(entry));
                    }
                }
                Factory::Logs(_) => state.open_logs(),
                Factory::Dashboard(_) => state.open_system_status(),
                Factory::Terminal(_) => state.open_terminal_page(None, None, None, false),
                Factory::Table(_) => {
                    if let Some(kind) = entry.registered().metadata.management_scope() {
                        state.open_management(kind);
                    }
                }
            },
            Self::Browser { url } => state.open_browser(url),
            Self::Html(path) => state.open_html(path.into()),
            Self::CommandLine {
                directory,
                external,
                launcher_id,
            } => {
                state.open_terminal_page(directory.map(PathBuf::from), external, launcher_id, false)
            }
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
            Self::ServiceLogs(link) => state.open_related_logs(link),
            Self::PackageConfig(request) => state.open_package_configuration(request),
            Self::Management(query) => state.open_management_query(query),
            Self::Script => state.open_script_editor(),
            Self::BrowserSettings => state.open_browser_settings(),
        }
    }
}

impl ShellSession {
    pub(in crate::session) fn initialize_editor_vim_mode(&mut self) {
        if self.window_owner.is_view() && self.editor_vim_enabled.is_none() {
            self.editor_vim_enabled = Some(self.app.storage_config().editor.vim_mode_enabled);
        }
    }

    pub(in crate::session) fn select_explorer_path(&mut self, path: &Path) -> bool {
        let selected = self
            .update_explorer_state(|state| state.reveal_and_select(path))
            .unwrap_or(false);
        if selected {
            self.pages.explorer.interaction.focus_selected();
        }
        selected
    }

    pub(in crate::session) fn open_html(&mut self, path: PathBuf) {
        if self.route_window_launch(WindowLaunch::Html(path.as_os_str().to_owned())) {
            return;
        }
        let authorization = PermissionService::new(self.debug_policy).authorize(
            self.auth_session(),
            PermissionAction::ReadFile,
            Some(&path.to_string_lossy()),
        );
        if !authorization.allowed {
            self.notify_page_error(i18n::msg!(
                "shell-permission-denied-reason",
                reason = authorization.reason.unwrap_or_default()
            ));
            return;
        }
        self.enter_new_page(ShellScreen::Browser);
        let page = &mut self.pages.browser;
        page.start();
        page.html_path = Some(path);
        page.view.page_only = true;
        page.view
            .panel_to(ui::browser::Panel::Web, ui::browser::Control::Canvas);
        self.notify_status(i18n::msg!("app-browser-page"));
        self.refresh_hit_map();
    }

    pub(in crate::session) fn open_browser(&mut self, url: Option<String>) {
        let url = url.and_then(|s| tundra_sdk::web::web_url(&s));
        if self.active_screen() != ShellScreen::Browser
            && !(self.pages.browser.selected_id().is_some() && self.pages.browser.picker.is_some())
        {
            if self.route_window_launch(WindowLaunch::Browser { url: url.clone() }) {
                return;
            }
            self.enter_new_page(ShellScreen::Browser);
            let title = self.pages.browser.start();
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
            WindowOwner::View(_) if new_session => true,
            WindowOwner::View(owner) if owner == launch.application() => false,
            WindowOwner::View(_)
                if matches!(
                    launch,
                    WindowLaunch::CommandLine { .. }
                        | WindowLaunch::Browser { .. }
                        | WindowLaunch::Management(_)
                ) && self.window_owner.owns_template(launch.application()) =>
            {
                false
            }
            WindowOwner::View(owner)
                if matches!(launch, WindowLaunch::ExplorerPath { .. })
                    && owner.needs(HostService::Directory) =>
            {
                false
            }
            WindowOwner::View(owner)
                if matches!(launch, WindowLaunch::EditorPath(_))
                    && owner.needs(HostService::Document) =>
            {
                false
            }
            WindowOwner::View(owner)
                if owner.needs(HostService::SystemSettings)
                    && launch.application() == Management(ManagementKind::SystemSettings) =>
            {
                false
            }
            WindowOwner::View(_) => true,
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
