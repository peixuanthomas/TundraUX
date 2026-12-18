use super::window_launch::WindowOwner;
use super::workspace::Workspace;
use super::*;
use crate::input::terminal_batch::{StandaloneTerminalEvents, TerminalEvents};
use crate::process_host::WorkerConnection;
use crate::session_services::SessionServicesClient;
use std::panic::AssertUnwindSafe;
use watchdog::{
    AppCriticality, AppDescriptor, AppId, AppWatchdog, BoundaryKind, BoundarySpec, CaughtPanic,
    ComponentId, IncidentKind, IncidentReceipt, ManagedThreadHandle, PanicAction, ProcessWatchdog,
    RecoveryOutcome, ReplaySafety, RestartPolicy, RuntimeSnapshot, TaskId, TaskKind, TaskSpec,
};

const COMMAND_LINE_REFRESH_INTERVAL: Duration = Duration::from_millis(16);
const BACKGROUND_POLL_INTERVAL: Duration = Duration::from_millis(250);

pub fn run_without_animation(output: &mut impl Write) -> io::Result<()> {
    run_not_fullscreen_without_animation(output)
}

pub fn run_not_fullscreen_without_animation(output: &mut impl Write) -> io::Result<()> {
    run_not_fullscreen_without_animation_with_loader(output, load_validated_runtime_ascii_assets)
}

pub(super) fn run_not_fullscreen_without_animation_with_loader(
    output: &mut impl Write,
    load_assets: impl FnOnce() -> io::Result<ui::RuntimeAsciiAssets>,
) -> io::Result<()> {
    let ascii_assets = load_assets()?;
    render_static_banner_with_assets(output, &ascii_assets)?;
    write_smoke_loop_message(output)
}

pub fn run_with_banner_animation(output: &mut impl Write) -> io::Result<()> {
    run_not_fullscreen(output)
}

pub fn run_not_fullscreen(output: &mut impl Write) -> io::Result<()> {
    run_not_fullscreen_with_loader(output, load_validated_runtime_ascii_assets)
}

pub(super) fn run_not_fullscreen_with_loader(
    output: &mut impl Write,
    load_assets: impl FnOnce() -> io::Result<ui::RuntimeAsciiAssets>,
) -> io::Result<()> {
    let ascii_assets = load_assets()?;
    run_not_fullscreen_with_assets(output, &ascii_assets)
}

pub(super) fn run_not_fullscreen_with_assets(
    output: &mut impl Write,
    ascii_assets: &ui::RuntimeAsciiAssets,
) -> io::Result<()> {
    display_startup_banner_with_assets(output, ascii_assets)?;
    write_smoke_loop_message(output)
}

pub fn run_shell_blocking(output: &mut impl Write) -> io::Result<()> {
    let process = ProcessWatchdog::global().ok_or_else(|| {
        io::Error::other("the process watchdog must be installed before starting tundra-shell")
    })?;
    run_shell_blocking_managed(output, process)
}

pub fn run_shell_blocking_managed(
    output: &mut impl Write,
    process: ProcessWatchdog,
) -> io::Result<()> {
    match run_shell_blocking_managed_with_outcome(output, process)? {
        ShellRunOutcome::Exit => Ok(()),
        ShellRunOutcome::RestartRequested | ShellRunOutcome::RestartWithArguments(_) => {
            Err(restart_requires_binary_entrypoint())
        }
        ShellRunOutcome::ResetRequested(_) => Err(reset_requires_binary_entrypoint()),
        ShellRunOutcome::UpdatePrepared(_) => Err(update_requires_binary_entrypoint()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellRunOutcome {
    Exit,
    RestartRequested,
    RestartWithArguments(Vec<String>),
    ResetRequested(workspace_protocol::ResetTarget),
    UpdatePrepared(std::path::PathBuf),
}

pub fn run_shell_blocking_managed_with_outcome(
    output: &mut impl Write,
    process: ProcessWatchdog,
) -> io::Result<ShellRunOutcome> {
    run_fullscreen_blocking_managed_with_outcome(output, process)
}

pub fn run_fullscreen_once_without_animation(output: &mut impl Write) -> io::Result<()> {
    run_fullscreen_once_without_animation_with_loader(output, load_validated_runtime_ascii_assets)
}

pub(super) fn run_fullscreen_once_without_animation_with_loader(
    output: &mut impl Write,
    load_assets: impl FnOnce() -> io::Result<ui::RuntimeAsciiAssets>,
) -> io::Result<()> {
    let ascii_assets = load_assets()?;
    with_fullscreen(output, |output| {
        render_static_banner_with_assets(output, &ascii_assets)?;
        write_smoke_loop_message(output)
    })
}

pub fn run_fullscreen_blocking(output: &mut impl Write) -> io::Result<()> {
    let process = ProcessWatchdog::global().ok_or_else(|| {
        io::Error::other("the process watchdog must be installed before starting tundra-shell")
    })?;
    run_fullscreen_blocking_managed(output, process)
}

pub fn run_frost_animation_preview(output: &mut impl Write) -> io::Result<()> {
    run_frost_animation_preview_with_color(output, storage::BorderColor::White)
}

pub fn run_frost_animation_preview_with_color(
    output: &mut impl Write,
    color: storage::BorderColor,
) -> io::Result<()> {
    let ascii_assets = load_validated_runtime_ascii_assets()?;
    with_fullscreen(output, |output| {
        display_startup_banner_with_assets_colored(output, &ascii_assets, ui_theme_color(color))
    })
}

pub fn run_matrix_animation_preview(output: &mut impl Write) -> io::Result<()> {
    run_matrix_animation_preview_with_color(output, storage::BorderColor::White)
}

pub fn run_matrix_animation_preview_with_color(
    output: &mut impl Write,
    color: storage::BorderColor,
) -> io::Result<()> {
    let ascii_assets = load_validated_runtime_ascii_assets()?;
    with_fullscreen(output, |output| {
        display_first_run_banner_with_assets_colored(output, &ascii_assets, ui_theme_color(color))
    })
}

pub fn run_fullscreen_blocking_managed(
    output: &mut impl Write,
    process: ProcessWatchdog,
) -> io::Result<()> {
    match run_fullscreen_blocking_managed_with_outcome(output, process)? {
        ShellRunOutcome::Exit => Ok(()),
        ShellRunOutcome::RestartRequested | ShellRunOutcome::RestartWithArguments(_) => {
            Err(restart_requires_binary_entrypoint())
        }
        ShellRunOutcome::ResetRequested(_) => Err(reset_requires_binary_entrypoint()),
        ShellRunOutcome::UpdatePrepared(_) => Err(update_requires_binary_entrypoint()),
    }
}

fn restart_requires_binary_entrypoint() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "the binary entry point must restart Shell",
    )
}

fn reset_requires_binary_entrypoint() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        i18n::tr!("shell-entry-reset-required"),
    )
}

fn update_requires_binary_entrypoint() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "the binary entry point must launch the prepared update helper",
    )
}

pub fn run_fullscreen_blocking_managed_with_outcome(
    output: &mut impl Write,
    process: ProcessWatchdog,
) -> io::Result<ShellRunOutcome> {
    let config = ShellLaunchConfig::default();
    let platform: std::sync::Arc<dyn Platform> = std::sync::Arc::from(platform::native_platform());
    let (ascii_assets, recovery_report) = load_startup_runtime_ascii_assets()?;
    let terminal_size_requirement = ShellTerminalSizeRequirement::from_assets(&ascii_assets);
    checked_current_terminal_size(terminal_size_requirement)?;
    let terminal_control = TerminalControlHandler::install();
    let shell_watchdog = process
        .register_app(shell_watchdog_descriptor())
        .map_err(io::Error::other)?;
    let diagnostics_watchdog = process
        .register_app(diagnostic_service::diagnostics_watchdog_descriptor())
        .map_err(io::Error::other)?;
    let workspace_services = WorkerConnection::current()
        .map(SessionServicesClient::connect)
        .transpose()?;
    if let Some(services) = &workspace_services {
        services.install();
    }
    let startup = prepare_shell_startup(platform.as_ref()).map_err(io::Error::other)?;
    let control_directory = platform
        .app_paths()
        .map(|paths| platform::shell_control::directory(&paths))
        .unwrap_or_default();
    let mut control = super::automation::ControlRuntime::new(control_directory);
    let configured_language = startup
        .storage_manager
        .as_ref()
        .and_then(|storage| storage.load_config().ok())
        .map(|config| config.language)
        .unwrap_or_else(|| "en-US".into());
    let language_root = ascii_assets.store().root().to_path_buf();
    let language_worker = shell_watchdog
        .task_group("startup-language")
        .spawn_thread(TaskSpec::one_shot(TaskId::from_static("load")), move || {
            PreparedLanguage::load(&language_root, &configured_language)
        })
        .map_err(io::Error::other)?;
    let (system_services, _system_snapshots) = system_services::SystemServicesRuntime::start(
        system_services_config_for_startup(&startup),
        shell_watchdog.clone(),
    );
    let (time_sync_sender, time_sync_receiver) = platform::task_events::channel();
    let time_sync_watchdog = shell_watchdog.child_component(ComponentId::from_static("time-sync"));
    let time_sync_worker = spawn_time_sync_worker(
        time_sync_sender,
        &time_sync_watchdog,
        system_services.clone(),
    )
    .map_err(io::Error::other)?;
    let mut guard = TerminalGuard::enter(&mut *output)?;
    let (terminal_graphics_sender, terminal_graphics_receiver) = mpsc::sync_channel(1);
    let _terminal_graphics_worker =
        spawn_terminal_graphics_probe_worker(terminal_graphics_sender, &shell_watchdog)
            .map_err(io::Error::other)?;
    display_startup_banner_with_assets(guard.terminal_mut().backend_mut(), &ascii_assets)?;
    let mut language_runtime = language_worker
        .join()
        .map_err(io::Error::other)?
        .ok_or(io::ErrorKind::Interrupted)?;
    let _startup_language = i18n::enter_snapshot(language_runtime.snapshot.clone());
    let terminal_graphics_probe = terminal_graphics_receiver.recv().unwrap_or_else(|_| {
        ui::TerminalGraphicsProbe::no_response(
            "terminal graphics detection worker stopped without returning a result",
        )
    });
    let mut cached_time_sync = None;
    let _ = platform.poll_lifecycle_event();

    let _language = i18n::enter_snapshot(language_runtime.snapshot.clone());
    let control_enabled = startup
        .storage_manager
        .as_ref()
        .and_then(|storage| storage.load_config().ok())
        .is_some_and(|config| config.automation.enabled);
    if let Err(error) = control.synchronize(control_enabled) {
        // The UI remains usable if the optional control connection cannot start.
        eprintln!(
            "{}",
            i18n::tr!("ui-control-unavailable", reason = error.to_string())
        );
    }
    let explorer_task_runtime = if workspace_services.is_none()
        && let Some(storage) = startup.storage_manager.as_ref()
    {
        let explorer_watchdog = process
            .register_app(file_service::tasks::explorer_watchdog_descriptor())
            .map_err(io::Error::other)?;
        Some(ShellExplorerTaskRuntime::new_managed(
            storage.clone(),
            explorer_watchdog,
        ))
    } else {
        None
    };
    let diagnostics_task_runtime = startup.storage_manager.as_ref().map(|storage| {
        ShellDiagnosticsTaskRuntime::new_managed(
            storage.clone(),
            process.clone(),
            diagnostics_watchdog,
        )
    });
    let session_result = shell_watchdog.run_boundary(
        BoundarySpec::new("shell.fullscreen-session", BoundaryKind::UiSession).terminal_owner(),
        AssertUnwindSafe(|| {
            run_fullscreen_shell_session(FullscreenShellSessionInput {
                guard,
                config,
                startup,
                control: &mut control,
                ascii_assets,
                platform: std::sync::Arc::clone(&platform),
                time_sync_receiver: &time_sync_receiver,
                cached_time_sync: &mut cached_time_sync,
                time_sync_worker: &time_sync_worker,
                system_services: &system_services,
                workspace_services: workspace_services.as_deref(),
                terminal_control: &terminal_control,
                shell_watchdog: &shell_watchdog,
                process_watchdog: &process,
                explorer_task_runtime,
                diagnostics_task_runtime,
                terminal_graphics_probe: &terminal_graphics_probe,
                language_runtime: &mut language_runtime,
                startup_resource_report: Some(recovery_report),
                show_terminal_graphics_notice: true,
            })
        }),
    );
    match session_result {
        Ok(Ok(FullscreenShellSessionOutcome::Exit)) => Ok(ShellRunOutcome::Exit),
        Ok(Ok(FullscreenShellSessionOutcome::RestartRequested)) => {
            Ok(ShellRunOutcome::RestartRequested)
        }
        Ok(Ok(FullscreenShellSessionOutcome::RestartWithArguments(args))) => {
            Ok(ShellRunOutcome::RestartWithArguments(args))
        }
        Ok(Ok(FullscreenShellSessionOutcome::ResetRequested(target))) => {
            Ok(ShellRunOutcome::ResetRequested(target))
        }
        Ok(Ok(FullscreenShellSessionOutcome::UpdatePrepared(manifest))) => {
            Ok(ShellRunOutcome::UpdatePrepared(manifest))
        }
        Ok(Ok(FullscreenShellSessionOutcome::Panic(message))) => {
            let _language = i18n::enter_snapshot(language_runtime.snapshot.clone());
            run_panic_screen(output, &message, &terminal_control, platform.as_ref())
        }
        Ok(Err(error)) => Err(error),
        Err(caught) => {
            let _language = i18n::enter_snapshot(language_runtime.snapshot.clone());
            let message = finalize_session_panic(caught, "Shell UI");
            run_panic_screen(output, &message, &terminal_control, platform.as_ref())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FullscreenShellSessionOutcome {
    Exit,
    RestartRequested,
    RestartWithArguments(Vec<String>),
    ResetRequested(workspace_protocol::ResetTarget),
    UpdatePrepared(std::path::PathBuf),
    Panic(String),
}

#[derive(Debug, Clone)]
pub(super) enum CachedTimeSyncResult {
    Success {
        utc: DateTime<Utc>,
        received_at: Instant,
    },
    Failure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LauncherIconSource {
    Native(PathBuf),
    Ico(PathBuf),
}

#[derive(Debug)]
struct LauncherIconRequest {
    id: String,
    source: LauncherIconSource,
}

struct ExternalIcon {
    source: LauncherIconSource,
    pixels: Option<PlatformIcon>,
    prepared: Option<CachedLauncherIcon>,
}

pub(super) struct CachedLauncherIcon {
    pub(super) area: Rect,
    pub(super) image: ui::PreparedEditorImage,
}

impl CachedLauncherIcon {
    pub(super) fn prepare(
        picker: &ui::EditorImagePicker,
        bytes: &[u8],
        area: Rect,
    ) -> Option<Self> {
        let image = picker.prepare_bytes(bytes, area).ok()?;
        Some(Self { area, image })
    }

    pub(super) fn render(&self, frame: &mut ratatui::Frame<'_>, area: Rect) -> bool {
        if self.area != area {
            return false;
        }
        self.image.render_centered(frame, area);
        true
    }
}

pub(super) struct LauncherIconRuntime {
    pub(super) picker: ui::EditorImagePicker,
    requests: mpsc::Sender<LauncherIconRequest>,
    results: mpsc::Receiver<(LauncherIconRequest, Option<PlatformIcon>)>,
    pub(super) pending: HashSet<String>,
    pub(super) unavailable: HashSet<String>,
    external: HashMap<String, ExternalIcon>,
    pub(super) prepared: HashMap<String, CachedLauncherIcon>,
    pub(super) home_unavailable: HashSet<String>,
    pub(super) home_prepared: HashMap<String, CachedLauncherIcon>,
    pub(super) _worker: ManagedThreadHandle<()>,
}

impl LauncherIconRuntime {
    pub(super) fn spawn(
        platform: std::sync::Arc<dyn Platform>,
        picker: ui::EditorImagePicker,
        watchdog: &AppWatchdog,
    ) -> Result<Self, String> {
        let (request_sender, request_receiver) = mpsc::channel::<LauncherIconRequest>();
        let (result_sender, result_receiver) = platform::task_events::channel();
        let group = watchdog
            .child_component(ComponentId::from_static("launcher-icons"))
            .task_group("native-icons");
        let worker = group
            .spawn_thread(
                TaskSpec {
                    id: TaskId::from_static("loader"),
                    kind: TaskKind::LongRunning,
                    panic_action: PanicAction::ReportOnly,
                    replay_safety: ReplaySafety::Never,
                    restart_policy: RestartPolicy::never(),
                },
                move || {
                    while let Ok(request) = request_receiver.recv() {
                        let icon = match &request.source {
                            LauncherIconSource::Native(path) => {
                                platform.file_icon(path, 128).ok().flatten()
                            }
                            LauncherIconSource::Ico(path) => {
                                launch_service::load_launcher_ico(path).ok()
                            }
                        };
                        if result_sender.send((request, icon)).is_err() {
                            break;
                        }
                    }
                },
            )
            .map_err(|error| error.to_string())?;
        Ok(Self {
            picker,
            requests: request_sender,
            results: result_receiver,
            pending: HashSet::new(),
            unavailable: HashSet::new(),
            external: HashMap::new(),
            prepared: HashMap::new(),
            home_unavailable: HashSet::new(),
            home_prepared: HashMap::new(),
            _worker: worker,
        })
    }

    pub(super) fn poll_results(&mut self) -> bool {
        let mut changed = false;
        while let Ok((request, pixels)) = self.results.try_recv() {
            // The entry can switch files while its previous icon is still loading.
            let Some(icon) = self
                .external
                .get_mut(&request.id)
                .filter(|icon| icon.source == request.source)
            else {
                continue;
            };
            changed = true;
            self.pending.remove(&request.id);
            icon.pixels = pixels;
        }
        changed
    }

    fn sync_external(&mut self, id: &str, source: LauncherIconSource, area: Rect) {
        if let Some(icon) = self
            .external
            .get_mut(id)
            .filter(|icon| icon.source == source)
        {
            if icon
                .prepared
                .as_ref()
                .is_none_or(|cached| cached.area != area)
                && let Some(pixels) = &icon.pixels
            {
                icon.prepared = self
                    .picker
                    .prepare_launcher_icon(
                        pixels.width(),
                        pixels.height(),
                        pixels.rgba().to_vec(),
                        area,
                    )
                    .ok()
                    .map(|image| CachedLauncherIcon { area, image });
            }
            return;
        }
        self.external.insert(
            id.into(),
            ExternalIcon {
                source: source.clone(),
                pixels: None,
                prepared: None,
            },
        );
        if self
            .requests
            .send(LauncherIconRequest {
                id: id.into(),
                source,
            })
            .is_ok()
        {
            self.pending.insert(id.into());
        }
    }

    pub(super) fn sync(&mut self, model: &ui::LauncherViewModel, layout: &ui::LauncherLayout) {
        self.poll_results();
        let ids = model
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<HashSet<_>>();
        self.pending.retain(|id| ids.contains(id.as_str()));
        self.unavailable.retain(|id| ids.contains(id.as_str()));
        self.external.retain(|id, _| ids.contains(id.as_str()));
        self.prepared.retain(|id, _| ids.contains(id.as_str()));

        for item_layout in &layout.items {
            // A small window may temporarily leave no room for an image.
            // Retry after resize instead of marking a valid asset unavailable.
            if item_layout.icon_area.is_empty() {
                continue;
            }
            let Some(item) = model.items.get(item_layout.index) else {
                continue;
            };
            if let Some(path) = &item.ico_path {
                self.sync_external(
                    &item.id,
                    LauncherIconSource::Ico(path.clone()),
                    item_layout.icon_area,
                );
                continue;
            }
            let needs_prepare = self
                .prepared
                .get(&item.id)
                .is_none_or(|cached| cached.area != item_layout.icon_area);
            if item.is_builtin() {
                if needs_prepare && !self.unavailable.contains(&item.id) {
                    self.prepared.remove(&item.id);
                    let prepared = model
                        .item_graphic_bytes(item)
                        .ok_or_else(|| "Launcher icon asset is not cached".to_string())
                        .and_then(|bytes| {
                            self.picker
                                .prepare_bytes(bytes, item_layout.icon_area)
                                .map_err(|error| error.to_string())
                        });
                    match prepared {
                        Ok(image) => {
                            self.prepared.insert(
                                item.id.clone(),
                                CachedLauncherIcon {
                                    area: item_layout.icon_area,
                                    image,
                                },
                            );
                        }
                        Err(_) => {
                            self.unavailable.insert(item.id.clone());
                        }
                    }
                }
                continue;
            }
            if item.custom_icon.is_none() {
                self.sync_external(
                    &item.id,
                    LauncherIconSource::Native(item.path.clone().into()),
                    item_layout.icon_area,
                );
            }
        }
    }

    pub(super) fn sync_home(&mut self, model: &ui::HomeViewModel, layout: &ui::HomeLayout) {
        self.poll_results();
        let labels = model
            .entries()
            .iter()
            .map(|entry| entry.icon_identity())
            .collect::<HashSet<_>>();
        self.home_unavailable
            .retain(|label| labels.contains(label.as_str()));
        self.home_prepared
            .retain(|label, _| labels.contains(label.as_str()));

        for item in &layout.items {
            let Some(entry) = model.entries().get(item.index) else {
                continue;
            };
            let icon_area = item.icon_area;
            if icon_area.width == 0 || icon_area.height == 0 {
                continue;
            }
            if let Some(id) = entry.icon_identity().strip_prefix("launcher.") {
                if let Some(path) = &entry.ico_path {
                    self.sync_external(id, LauncherIconSource::Ico(path.clone()), icon_area);
                    continue;
                }
                if self
                    .external
                    .get(id)
                    .is_some_and(|icon| matches!(icon.source, LauncherIconSource::Ico(_)))
                {
                    self.external.remove(id);
                    self.pending.remove(id);
                }
            }
            let needs_prepare = self
                .home_prepared
                .get(entry.icon_identity())
                .is_none_or(|cached| cached.area != icon_area);
            if !needs_prepare || self.home_unavailable.contains(entry.icon_identity()) {
                continue;
            }

            self.home_prepared.remove(entry.icon_identity());
            let prepared = model
                .home_icon_image_bytes_for_label(entry.icon_identity())
                .and_then(|bytes| CachedLauncherIcon::prepare(&self.picker, bytes, icon_area));
            match prepared {
                Some(icon) => {
                    self.home_prepared
                        .insert(entry.icon_identity().to_string(), icon);
                }
                None => {
                    self.home_unavailable
                        .insert(entry.icon_identity().to_string());
                }
            }
        }
    }
}

impl ui::LauncherIconRenderer for LauncherIconRuntime {
    fn render_icon(&self, item_id: &str, frame: &mut ratatui::Frame<'_>, area: Rect) -> bool {
        let Some(icon) = self
            .prepared
            .get(item_id)
            .or_else(|| self.external.get(item_id)?.prepared.as_ref())
        else {
            return false;
        };
        // A resize can land between preparation and Terminal::draw. A fixed-size
        // image protocol must never paint an obsolete allocation; use the page's
        // text fallback until the next preparation pass catches up.
        icon.render(frame, area)
    }
}

impl ui::HomeIconRenderer for LauncherIconRuntime {
    fn render_icon(&self, entry_label: &str, frame: &mut ratatui::Frame<'_>, area: Rect) -> bool {
        if let Some(id) = entry_label.strip_prefix("launcher.")
            && let Some(icon) = self.external.get(id)
            && matches!(icon.source, LauncherIconSource::Ico(_))
        {
            return icon
                .prepared
                .as_ref()
                .is_some_and(|icon| icon.render(frame, area));
        }
        let Some(icon) = self.home_prepared.get(entry_label) else {
            return false;
        };
        // A resize can land between preparation and Terminal::draw. A fixed-size
        // image protocol must never paint an obsolete allocation; use the page's
        // text fallback until the next preparation pass catches up.
        icon.render(frame, area)
    }
}

#[derive(Debug)]
pub(super) struct TimedTimeSyncResult {
    pub(super) result: TimeSyncResult,
    pub(super) received_at: Instant,
}

pub(super) struct TimeSyncWorker {
    pub(super) control_sender: tokio::sync::mpsc::UnboundedSender<TimeSyncControl>,
    pub(super) handle: Option<ManagedThreadHandle<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TimeSyncControl {
    Refresh,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeSyncWakeup {
    Control(TimeSyncControl),
    SnapshotChanged,
    Closed,
}

pub(super) const THEME_RELOAD_INTERVAL: Duration = Duration::from_millis(250);
pub(super) const THEME_RELOAD_NOTIFICATION_KEY: &str = "shell.theme-reload";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ThemeFileSignature {
    pub(super) modified: Option<SystemTime>,
    pub(super) byte_len: u64,
}

pub(super) struct UserThemeReloader {
    pub(super) storage: Option<StorageManager>,
    pub(super) last_observed: Option<Result<ThemeFileSignature, String>>,
    pub(super) active_username: Option<String>,
    pub(super) next_check: Instant,
}

impl UserThemeReloader {
    pub(super) fn new(storage: Option<StorageManager>, now: Instant) -> Self {
        let last_observed = storage.as_ref().map(profiles_file_signature);
        Self {
            storage,
            last_observed,
            active_username: None,
            next_check: now.checked_add(THEME_RELOAD_INTERVAL).unwrap_or(now),
        }
    }

    pub(super) fn poll_at(
        &mut self,
        now: Instant,
        theme: &mut ui::TundraTheme,
        state: &mut ShellSession,
    ) -> bool {
        // Setup has an authenticated worker before its first profile exists.
        if state.pending_personalization_session.is_some() {
            return false;
        }
        let active_username = state.auth_session().map(|session| session.username.clone());
        let user_changed = self.active_username != active_username;
        if !user_changed && now < self.next_check {
            return false;
        }
        self.next_check = now.checked_add(THEME_RELOAD_INTERVAL).unwrap_or(now);

        let Some(storage) = self.storage.as_ref() else {
            return false;
        };

        if active_username.is_none() {
            if !user_changed {
                return false;
            }
            *theme = ui::TundraTheme::default_dark();
            state.app.dispatch_at(
                crate::host_state::SessionCommand::SetActiveAppearance(None),
                now,
            );
            self.active_username = None;
            state.notification_dismiss_modal_by_key(THEME_RELOAD_NOTIFICATION_KEY);
            state.finish_modal_focus_transition();
            return true;
        }

        let observed = profiles_file_signature(storage);
        if !user_changed && self.last_observed.as_ref() == Some(&observed) {
            return false;
        }
        self.last_observed = Some(observed.clone());

        let result = observed.and_then(|_| {
            let username = active_username.as_deref().unwrap_or_default();
            storage
                .load_profile(username)
                .map_err(|error| error.to_string())?
                .map(|profile| profile.appearance)
                .ok_or_else(|| format!("active profile for {username:?} is missing"))
        });
        self.active_username = active_username;
        match result {
            Ok(appearance) => {
                *theme = crate::startup::appearance_theme(&appearance);
                state.app.dispatch_at(
                    crate::host_state::SessionCommand::SetActiveAppearance(Some(appearance)),
                    now,
                );
                state.notification_dismiss_modal_by_key(THEME_RELOAD_NOTIFICATION_KEY);
                state.finish_modal_focus_transition();
            }
            Err(error) => {
                let notification = ShellNotification::modal(
                    i18n::msg!("startup-theme-reload-title"),
                    i18n::msg!("startup-theme-reload-failed", reason = error.to_string()),
                    ui::NotificationTone::Error,
                    vec![
                        ShellNotificationAction::new("ok", i18n::msg!("resources-recovery-ok"))
                            .with_shortcut(InputKey::Escape)
                            .cancel(),
                    ],
                )
                .reporting_problem()
                .with_key(THEME_RELOAD_NOTIFICATION_KEY);
                state.notify_modal_with_options(notification);
            }
        }
        true
    }
}

pub(super) fn profiles_file_signature(
    storage: &StorageManager,
) -> Result<ThemeFileSignature, String> {
    let path = &storage.layout().profiles_path;
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
    Ok(ThemeFileSignature {
        modified: metadata.modified().ok(),
        byte_len: metadata.len(),
    })
}

impl TimeSyncWorker {
    fn request_refresh(&self) {
        let _ = self.control_sender.send(TimeSyncControl::Refresh);
    }

    fn stop_and_join(&mut self) {
        let _ = self.control_sender.send(TimeSyncControl::Stop);
        if let Some(handle) = self.handle.take() {
            handle.cancel();
            let _ = handle.join();
        }
    }
}

impl Drop for TimeSyncWorker {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

impl CachedTimeSyncResult {
    pub(super) fn apply_to_state_at(&self, state: &mut ShellSession, now: Instant) {
        match self {
            Self::Success { utc, received_at } => {
                let elapsed = now.saturating_duration_since(*received_at);
                state.apply_time_sync_utc(*utc + elapsed);
            }
            Self::Failure => {
                state.apply_time_sync_failure_message(i18n::msg!("time-sync-network-failed"));
            }
        }
    }
}

pub(super) struct FullscreenShellSessionInput<'a, W: Write> {
    guard: TerminalGuard<W>,
    config: ShellLaunchConfig,
    startup: ShellStartupState,
    control: &'a mut super::automation::ControlRuntime,
    ascii_assets: ui::RuntimeAsciiAssets,
    platform: std::sync::Arc<dyn Platform>,
    time_sync_receiver: &'a mpsc::Receiver<TimedTimeSyncResult>,
    cached_time_sync: &'a mut Option<CachedTimeSyncResult>,
    time_sync_worker: &'a TimeSyncWorker,
    system_services: &'a system_services::SystemServicesHandle,
    workspace_services: Option<&'a SessionServicesClient>,
    terminal_control: &'a TerminalControlHandler,
    shell_watchdog: &'a AppWatchdog,
    process_watchdog: &'a ProcessWatchdog,
    explorer_task_runtime: Option<ShellExplorerTaskRuntime>,
    diagnostics_task_runtime: Option<ShellDiagnosticsTaskRuntime>,
    terminal_graphics_probe: &'a ui::TerminalGraphicsProbe,
    show_terminal_graphics_notice: bool,
    startup_resource_report: Option<ascii_assets::DefaultThemeRecoveryReport>,
    language_runtime: &'a mut PreparedLanguage,
}

pub(super) fn run_fullscreen_shell_session<W: Write>(
    input: FullscreenShellSessionInput<'_, W>,
) -> io::Result<FullscreenShellSessionOutcome> {
    platform::task_events::install_notifier(crate::process_host::event_loop::wake);
    let FullscreenShellSessionInput {
        mut guard,
        config,
        startup,
        control,
        ascii_assets,
        platform,
        time_sync_receiver,
        cached_time_sync,
        time_sync_worker,
        system_services,
        workspace_services,
        terminal_control,
        shell_watchdog,
        process_watchdog,
        explorer_task_runtime,
        diagnostics_task_runtime,
        terminal_graphics_probe,
        show_terminal_graphics_notice,
        startup_resource_report,
        language_runtime,
    } = input;
    let terminal_size_requirement = ShellTerminalSizeRequirement::from_assets(&ascii_assets);
    let initial_size = checked_current_terminal_size(terminal_size_requirement)?;
    let mut workspace = WorkerConnection::current().map(|_| {
        let image_cell_size = terminal_graphics_probe.picker().map(|picker| {
            let (width, height) = picker.cell_size();
            [width, height]
        });
        let mut workspace = Workspace::new(
            image_cell_size,
            terminal_graphics_probe.text_sizing_protocol(),
        );
        workspace.inline_jpeg = terminal_graphics_probe
            .picker()
            .is_some_and(ui::EditorImagePicker::supports_inline_jpeg);
        workspace.image_workers =
            image_cell_size.map(|_| shell_watchdog.task_group("workspace-images"));
        workspace
    });
    guard.enable_keyboard_reporting()?;
    if let Some(diagnostics) = diagnostics_task_runtime.as_ref() {
        diagnostics.set_terminal_graphics_probe(terminal_graphics_probe.status().clone());
    }
    let mut launcher_icons = terminal_graphics_probe
        .picker()
        .filter(|_| workspace.is_none())
        .cloned()
        .and_then(|picker| {
            LauncherIconRuntime::spawn(std::sync::Arc::clone(&platform), picker, shell_watchdog)
                .ok()
        });
    let storage = startup.storage_manager.clone();
    let mut theme = ui::TundraTheme::default_dark();
    let settings_services_config = system_services_config_for_startup(&startup);
    let mut state = ShellSession::new_with_runtime_services(
        config,
        initial_size,
        startup,
        ascii_assets,
        ShellRuntimeServices {
            language: Some(language_runtime.clone()),
            terminal_capabilities: shell_render_capabilities(terminal_graphics_probe),
            explorer: explorer_task_runtime,
            diagnostics: diagnostics_task_runtime,
            editor: ShellEditorTaskRuntime::new_managed(shell_watchdog.clone()),
            settings: ShellSettingsTaskRuntime::new_managed_with_system_services(
                shell_watchdog.clone(),
                Some(system_services.clone()),
                settings_services_config,
                Some(std::sync::Arc::clone(&platform)),
            ),
            window_owner: if workspace.is_some() {
                WindowOwner::Shell
            } else {
                WindowOwner::Local
            },
            inherited_auth: None,
            session_snapshot: None,
        },
        None,
    );
    if let Some(previous) = process_watchdog.take_previous_session_exit() {
        state.previous_session_report(previous.crashed, previous.report_path);
    }
    if let Some(report) = startup_resource_report {
        state.report_graphical_resource_recovery(&report);
    } else {
        state.app.dispatch_at(
            crate::host_state::SessionCommand::Notification(
                session_core::NotificationCommand::DismissModalByKey(
                    "shell.resource-recovery".into(),
                ),
            ),
            Instant::now(),
        );
        state.repaired_resource_paths.clear();
        state.fallback_resource_paths.clear();
    }
    let mut system_status_snapshots = system_services.subscribe();
    state.apply_system_status_snapshot(crate::host_state::StatusSnapshot::from(
        &*system_status_snapshots.borrow_and_update(),
    ));
    state.set_terminal_text_sizing_support(terminal_graphics_probe.text_sizing_protocol());
    state.set_setup_graphics_support(terminal_graphics_probe.status());
    if show_terminal_graphics_notice {
        state.apply_terminal_graphics_startup_policy(terminal_graphics_probe.status());
    }
    state.warn_if_full_color_unavailable();
    state.launcher_task_runtime = Some(ShellLauncherTaskRuntime::new_managed(
        std::sync::Arc::clone(&platform),
        shell_watchdog.clone(),
    ));
    let mut command_line_hosts = CommandLineHosts::new(shell_watchdog.clone());
    let terminal_cell_size = terminal_graphics_probe
        .picker()
        .map_or((8, 16), ui::EditorImagePicker::cell_size);
    state.terminal_image_cell_size = [terminal_cell_size.0, terminal_cell_size.1];
    state.set_editor_media_theme(&theme);
    command_line_hosts.set_cell_size(terminal_cell_size.0, terminal_cell_size.1);
    let mut script_hosts = super::script_host::ScriptHosts::new(shell_watchdog.clone());
    script_hosts.set_cell_size(terminal_cell_size.0, terminal_cell_size.1);
    let mut editor_vim = super::vim_host::EditorVimHost::new(shell_watchdog.clone());
    editor_vim.set_cell_size(terminal_cell_size.0, terminal_cell_size.1);
    let mut vim_cursor_style = crossterm::cursor::SetCursorStyle::DefaultUserShape;
    if let Some(cached) = cached_time_sync.as_ref() {
        cached.apply_to_state_at(&mut state, Instant::now());
    }
    let runtime_origin = Instant::now();
    let mut last_workspace_sync = runtime_origin;
    let mut theme_reloader = UserThemeReloader::new(storage.clone(), runtime_origin);
    let mut redraw = RedrawScheduler::new(
        runtime_origin,
        RedrawIdentity::from_session(&state),
        reduced_motion_enabled(&state),
    );
    let mut compositor = ScreenCompositor::default();
    let mut previous_image_frame: Option<(
        workspace_protocol::SessionId,
        workspace_protocol::ImageScroll,
        ratatui::buffer::Buffer,
    )> = None;
    compositor.set_terminal_image_picker(terminal_graphics_probe.picker().cloned());
    let mut screen_saver_display = None;
    let mut next_weather_frame = runtime_origin;
    control.invalidate();
    let mut terminal_suspended = false;
    let mut last_background_poll = runtime_origin;
    let mut update_ready_marked = false;
    let mut terminal_input = TerminalEvents::new();

    let execution = std::panic::catch_unwind(AssertUnwindSafe(|| -> io::Result<Option<String>> {
        loop {
            let wake_generation = crate::process_host::event_loop::generation();
            if compositor.workspace_image_ready() {
                redraw.request_redraw();
            }
            let mut background_changed = false;
            if let Some(windows) = &mut workspace {
                let (workspace_changed, app_input_ready) = windows.poll(&mut state)?;
                if app_input_ready {
                    redraw.request_input_redraw();
                } else if workspace_changed {
                    redraw.request_redraw();
                }
                if let Some(target) = windows.take_reset() {
                    state.requested_reset = Some(target);
                    break;
                }
                if let Some(path) = windows.take_update() {
                    state.update_apply_manifest = Some(path);
                    break;
                }
                if windows.shutdown_requested() {
                    state.apply_input_with_platform(InputEvent::Shutdown, platform.as_ref());
                }
                let next_sync = Instant::now();
                if next_sync.duration_since(last_workspace_sync) >= BACKGROUND_POLL_INTERVAL
                    || !state.window_launches.is_empty()
                    || workspace_services.is_some_and(|services| services.has_updates())
                {
                    if let Some(services) = workspace_services {
                        background_changed |= services.sync_session(&mut state);
                    }
                    last_workspace_sync = next_sync;
                }
                if windows.launch_pending(&mut state)? {
                    redraw.request_redraw();
                }
            }
            if state.poll_auto_admin() {
                redraw.request_redraw();
            }
            if state.auto_admin_power_succeeded() {
                break;
            }
            let was_control_enabled = control.enabled();
            if let Err(error) = control.synchronize_session(&mut state) {
                background_changed = true;
                state.notify_alert_with_tone(
                    i18n::msg!("ui-control-unavailable", reason = error.to_string()),
                    ui::NotificationTone::Error,
                );
            }
            compositor.capture_enabled = control.enabled();
            if was_control_enabled != control.enabled() {
                redraw.request_redraw();
            }
            language_runtime.update_from(&state);
            let _language = i18n::enter_snapshot(state.language.clone());
            background_changed |=
                drain_system_status_snapshot(&mut system_status_snapshots, &mut state);
            // logind signals are delivered by a backend worker and drained here so
            // neither D-Bus nor policy authorization can block terminal input.
            for _ in 0..16 {
                let lifecycle_event = match platform.poll_lifecycle_event() {
                    Ok(event) => event,
                    Err(error) => {
                        background_changed = true;
                        state.notify_alert_with_tone(
                            i18n::msg!("startup-lifecycle-failed", reason = error.to_string()),
                            ui::NotificationTone::Error,
                        );
                        break;
                    }
                };
                let Some(lifecycle_event) = lifecycle_event else {
                    break;
                };
                match lifecycle_event {
                    PlatformLifecycleEvent::PrepareForShutdown => {
                        state.apply_input_with_platform(InputEvent::Shutdown, platform.as_ref());
                    }
                    PlatformLifecycleEvent::PrepareForSleep if !terminal_suspended => {
                        terminal_input.suspend();
                        if let Some(windows) = &mut workspace {
                            windows.set_suspend(true);
                        }
                        let _ = state.persist_all_editor_recovery_now(Instant::now());
                        if let Some(routed) = compositor.cancel_for_suspend(&state) {
                            state.apply_routed_event(routed, platform.as_ref(), Instant::now());
                            redraw.request_redraw();
                        }
                        command_line_hosts.observe_window_focus(false);
                        editor_vim.observe_window_focus(&state, false);
                        script_hosts.observe_window_focus(&state, false);
                        compositor.set_terminal_image_picker(None);
                        previous_image_frame = None;
                        write_terminal_image_cleanup(
                            &mut compositor,
                            guard.terminal_mut().backend_mut(),
                        )?;
                        guard.restore()?;
                        terminal_suspended = true;
                    }
                    PlatformLifecycleEvent::Resumed => {
                        background_changed = true;
                        if let Some(windows) = &mut workspace {
                            windows.set_suspend(false);
                        }
                        if terminal_suspended {
                            guard.resume()?;
                            compositor.set_terminal_image_picker(
                                terminal_graphics_probe.picker().cloned(),
                            );
                            command_line_hosts.observe_window_focus(true);
                            editor_vim.observe_window_focus(&state, true);
                            script_hosts.observe_window_focus(&state, true);
                            terminal_suspended = false;
                            terminal_input.resume();
                        }
                        refresh_session_after_resume(
                            &mut state,
                            platform.as_ref(),
                            time_sync_worker,
                        );
                    }
                    PlatformLifecycleEvent::PrepareForSleep => {}
                }
            }

            if terminal_suspended {
                if terminal_control.shutdown_requested() {
                    state.apply_input_with_platform(InputEvent::Shutdown, platform.as_ref());
                }
                if state.shutdown_requested() {
                    break;
                }
                crate::process_host::event_loop::wait_since(
                    wake_generation,
                    Duration::from_millis(50),
                );
                continue;
            }

            if resize_runtime_session(&mut state, crossterm::terminal::size()?, platform.as_ref()) {
                control.invalidate();
                compositor.cancel_for_bounds_change();
                redraw.request_redraw();
            }

            let accent = theme
                .tokens()
                .for_capability(state.render_capabilities().color)
                .accent;
            if state.poll_input_keyboard(Instant::now()) {
                redraw.request_redraw();
            }
            let (terminal_changed, command_line_event) =
                command_line_hosts.poll(&mut state, &platform, accent);
            match command_line_event {
                CommandLineHostEvent::None | CommandLineHostEvent::ExitToCaller => {}
                CommandLineHostEvent::PanicRequested => trigger_command_line_panic(),
                CommandLineHostEvent::ResetRequested => {
                    state.requested_reset = Some(workspace_protocol::ResetTarget::UserData);
                    break;
                }
                CommandLineHostEvent::LifecycleRequested(request) => {
                    state.apply_routed_event(
                        RoutedEvent {
                            input: InputEvent::Tick,
                            target: RoutedTarget::Global,
                            command: request.into(),
                        },
                        platform.as_ref(),
                        Instant::now(),
                    );
                }
            }
            if terminal_changed {
                redraw.request_redraw();
            }
            if editor_vim.poll(&mut state, platform.as_ref()) {
                redraw.request_redraw();
            }
            if script_hosts.poll(&mut state, platform.as_ref()) {
                redraw.request_redraw();
            }

            background_changed |=
                drain_time_sync_results(&mut state, time_sync_receiver, cached_time_sync);
            let (panic_message, incidents_changed) =
                drain_watchdog_incidents(&mut state, process_watchdog);
            background_changed |= incidents_changed;
            if let Some(message) = panic_message {
                return Ok(Some(message));
            }
            shell_watchdog.heartbeat(RuntimeSnapshot {
                screen: Some(format!("{:?}", state.active_screen())),
                terminal_size: Some(state.terminal_size()),
                ..RuntimeSnapshot::default()
            });
            let frame_now = Instant::now();
            background_changed |= state.advance_screen_saver_at(frame_now);
            if !state.screen_saver_active() {
                screen_saver_display = None;
                next_weather_frame = frame_now;
            }
            if launcher_icons
                .as_mut()
                .is_some_and(LauncherIconRuntime::poll_results)
            {
                redraw.request_redraw();
            }
            if theme_reloader.poll_at(frame_now, &mut theme, &mut state) {
                state.set_editor_media_theme(&theme);
                background_changed = true;
            }
            background_changed |= state.advance_clock_background();
            if background_changed {
                redraw.request_redraw();
            }
            redraw.observe(
                frame_now,
                RedrawIdentity::from_session(&state),
                reduced_motion_enabled(&state),
            );
            let desktop_visible = !state.screen_saver_active()
                && ((workspace.is_some() && state.shell_chrome_visible())
                    || terminal_size_requirement
                        .validate(state.terminal_size())
                        .is_ok());
            let clock_page_visible = desktop_visible
                && state.content_screen() == ShellScreen::Clock
                && workspace
                    .as_ref()
                    .is_none_or(|windows| !windows.hides_home());
            redraw.set_state_clock(frame_now, clock_page_visible);
            let (width, height) = state.terminal_size();
            let header_clock_visible = desktop_visible
                && !clock_page_visible
                && state.status_time_button_visible()
                && matches!(
                    ui::compute_shell_layout(Rect::new(0, 0, width, height)),
                    ui::ShellLayout::Full { .. }
                );
            let setup_clock_visible = desktop_visible
                && state.window_owner != WindowOwner::Shell
                && state.content_screen() == ShellScreen::FirstRunSetup
                && state.pages.setup.model().step == ui::SetupStep::LanguageTime;
            redraw.observe_header_clock(
                frame_now,
                header_clock_visible || setup_clock_visible,
                || {
                    if setup_clock_visible {
                        let now = Utc::now();
                        return time::ClockDisplay {
                            date: now.date_naive(),
                            time: now.time(),
                            warning: None,
                        };
                    }
                    state.app.current_clock_display()
                },
            );
            if if state.screen_saver_active() {
                frame_now >= next_weather_frame
            } else {
                redraw.is_due(frame_now)
            } {
                let _language = i18n::enter_snapshot(state.language.clone());
                let motion_frame = redraw.frame(frame_now, animation_speed_percent(&state));
                let motion_transitions = redraw.transitions(frame_now);
                let render_context = ui::RenderContext::from_theme_with_transitions(
                    &theme,
                    motion_frame,
                    motion_transitions,
                    state.render_capabilities(),
                );
                let aspect = if state.content_screen() == ShellScreen::Clock {
                    crossterm::terminal::window_size()
                        .map(|window| {
                            ui::TerminalCellAspectRatio::from_window_size(
                                window.columns,
                                window.rows,
                                window.width,
                                window.height,
                            )
                        })
                        .unwrap_or_default()
                } else {
                    ui::TerminalCellAspectRatio::default()
                };
                let prepared = (!state.screen_saver_active()).then(|| {
                    compositor.prepare(
                        &state,
                        command_line_hosts.visible_host(&state),
                        frame_now,
                        aspect,
                        render_context,
                        launcher_icons.as_mut(),
                    )
                });
                let mut animation_running = false;
                let mut weather_error = None;
                let output_started_at = Instant::now();
                let mut update = guard.begin_frame()?;
                let image_scroll = workspace
                    .as_ref()
                    .filter(|_| {
                        !state.screen_saver_active()
                            && state.shell_chrome_visible()
                            && !state.input_keyboard_open()
                            && state.interactive_overlays().is_empty()
                            && !compositor.toast_visible()
                    })
                    .and_then(Workspace::image_scroll);
                if let (Some((id, scroll)), Some((old_id, old, buffer))) =
                    (image_scroll, previous_image_frame.as_mut())
                    && id == *old_id
                    && old.top == scroll.top
                    && old.height == scroll.height
                    && let Ok(count) = u16::try_from(scroll.first_line.abs_diff(old.first_line))
                    && count > 0
                    && count < scroll.height
                {
                    update.scroll_rows(
                        buffer,
                        scroll.top..scroll.top + scroll.height,
                        scroll.first_line > old.first_line,
                        count,
                    )?;
                }
                let rendered = update.terminal_mut().draw(|frame| {
                    let bounds = frame.area();
                    // The terminal can resize after polling but before drawing.
                    if resize_runtime_session(
                        &mut state,
                        (bounds.width, bounds.height),
                        platform.as_ref(),
                    ) {
                        compositor.cancel_for_bounds_change();
                    }
                    if let Err(error) =
                        terminal_size_requirement.validate((bounds.width, bounds.height))
                        && (workspace.is_none() || !state.shell_chrome_visible())
                    {
                        let context = ui::RenderContext::from_theme(
                            &theme,
                            motion_frame,
                            state.render_capabilities(),
                        );
                        compositor.render_size_notice(frame, error, &context.compatibility_theme());
                    } else if state.screen_saver_active() {
                        if screen_saver_display.is_none() {
                            compositor.cancel_for_bounds_change();
                            let language = state.language.clone();
                            match weathr::EmbeddedDisplay::new_with_color_support(
                                system_services.subscribe(),
                                Arc::new(move |id, args| {
                                    let mut message = i18n::LocalizedMessage::new(id);
                                    for (name, value) in args {
                                        message = message.with_arg(*name, value.clone());
                                    }
                                    language.render(&message)
                                }),
                                (bounds.width, bounds.height),
                                Some(
                                    state.render_capabilities().color
                                        == ui::ColorCapability::TrueColor,
                                ),
                            ) {
                                Ok(display) => screen_saver_display = Some(display),
                                Err(error) => weather_error = Some(io::Error::other(error)),
                            }
                        }
                        if let Some(display) = screen_saver_display.as_mut()
                            && let Err(error) = compositor.render_screen_saver(frame, display)
                        {
                            weather_error = Some(error);
                        }
                    } else {
                        animation_running = compositor.render(
                            frame,
                            &mut state,
                            prepared.as_ref().expect("normal frame was prepared"),
                            launcher_icons.as_ref(),
                            workspace.as_mut(),
                        );
                    }
                })?;
                previous_image_frame =
                    image_scroll.map(|(id, scroll)| (id, scroll, rendered.buffer.clone()));
                if let Some(error) = weather_error {
                    return Err(error);
                }
                write_terminal_image_cleanup(&mut compositor, update.terminal_mut().backend_mut())?;
                next_weather_frame = frame_now + Duration::from_millis(33);
                let cursor_style = if state.shell_chrome_visible()
                    && let Some(windows) = &workspace
                    && let Some(shape) = windows.cursor_shape()
                {
                    workspace_cursor_style(shape)
                } else if state.active_screen() == ShellScreen::CommandLine
                    && state.interactive_overlays().is_empty()
                    && !state.screen_saver_active()
                {
                    vim_terminal_cursor_style(
                        command_line_hosts
                            .visible_host(&state)
                            .view_model()
                            .terminal
                            .cursor_style,
                    )
                } else {
                    vim_terminal_cursor_style(
                        state
                            .editor_vim_terminal
                            .as_ref()
                            .filter(|_| {
                                state.active_screen() == ShellScreen::Editor
                                    && state.interactive_overlays().is_empty()
                                    && !state.screen_saver_active()
                            })
                            .map_or(ui::CommandLineCursorStyle::Default, |terminal| {
                                terminal.cursor_style
                            }),
                    )
                };
                if cursor_style != vim_cursor_style {
                    crossterm::execute!(update.terminal_mut().backend_mut(), cursor_style)?;
                    vim_cursor_style = cursor_style;
                }
                update.present_with_kitty_uploads(compositor.drain_kitty_uploads())?;
                if let Some(windows) = &mut workspace {
                    windows.did_present(&state, output_started_at.elapsed().as_micros() as u64);
                }
                if let Some(mut snapshot) = compositor.snapshot.take() {
                    if let Err(error) = control.synchronize_session(&mut state) {
                        state.notify_alert_with_tone(
                            i18n::msg!("ui-control-unavailable", reason = error.to_string()),
                            ui::NotificationTone::Error,
                        );
                        redraw.request_redraw();
                    }
                    snapshot.background_tasks_running |= command_line_hosts.has_running_processes()
                        || editor_vim.running()
                        || script_hosts.running();
                    let ready = workspace
                        .as_ref()
                        .is_none_or(Workspace::external_snapshot_ready);
                    control.publish_when_ready(snapshot, ready);
                }
                if !update_ready_marked {
                    update_service::mark_update_ready_from_env().map_err(io::Error::other)?;
                    update_ready_marked = true;
                }
                let draw_completed_at = Instant::now();
                redraw.did_draw_finished(frame_now, draw_completed_at);
                if prepared
                    .as_ref()
                    .is_some_and(|frame| frame.rainbow_running())
                {
                    redraw.request_continuous_frame(frame_now);
                }
                if animation_running && let Some(interval) = compositor.next_redraw_in() {
                    redraw.request_animation_frame_in(frame_now, interval);
                }
            }

            if terminal_control.shutdown_requested() {
                state.apply_input_with_platform(InputEvent::Shutdown, platform.as_ref());
            }
            if state.shutdown_requested() {
                break;
            }

            // An exit effect can finish on the frame just drawn. Apply its already-routed
            // action before deriving any blocking poll deadline, then immediately render the
            // resulting natural state on the next loop iteration.
            if let Some(routed) = compositor.take_deferred_close(&state) {
                state.apply_routed_event(routed, platform.as_ref(), Instant::now());
                redraw.request_redraw();
                continue;
            }

            let poll_now = Instant::now();
            // The system-status watch receiver is intentionally polled even while
            // the user is idle, so snapshots reach AppState within the 250 ms
            // background cadence without a busy loop.
            let background_work_outstanding = if system_status_snapshots.has_changed().is_ok() {
                true
            } else {
                session_has_background_work(&state)
                    || launcher_icons
                        .as_ref()
                        .is_some_and(|icons| !icons.pending.is_empty())
            };
            let background_poll_timeout = background_poll_timeout(
                background_work_outstanding,
                poll_now.saturating_duration_since(last_background_poll),
            );
            let background_poll_timeout =
                state.background_timer_timeout(poll_now, background_poll_timeout);
            let background_poll_timeout =
                state.input_keyboard_poll_timeout(poll_now, background_poll_timeout);
            let state_poll_timeout = state.screen_saver_poll_timeout(
                poll_now,
                state.notification_poll_timeout(poll_now, background_poll_timeout),
            );
            let redraw_timeout = if state.screen_saver_active() {
                next_weather_frame.saturating_duration_since(poll_now)
            } else {
                redraw.poll_timeout(poll_now, Duration::MAX)
            };
            let combined_timeout = state_poll_timeout.min(redraw_timeout);
            let (poll_timeout, command_line_timeout_is_state) = command_line_poll_timeout(
                command_line_hosts.has_running_processes()
                    || editor_vim.running()
                    || script_hosts.running()
                    || (state.auto_admin_visible() && state.auto_admin_running()),
                combined_timeout,
            );
            let state_timeout_wakeup =
                command_line_timeout_is_state && state_poll_timeout <= redraw_timeout;
            let poll_timeout = if control.enabled() {
                poll_timeout.min(Duration::from_millis(16))
            } else {
                poll_timeout
            };
            let poll_timeout = control.poll_timeout(Instant::now(), poll_timeout);
            let poll_timeout = workspace.as_ref().map_or(poll_timeout, |windows| {
                poll_timeout.min(windows.poll_timeout())
            });
            let mut action = None;
            let mut terminal_events = Vec::new();
            if terminal_input.poll(wake_generation, poll_timeout)? {
                let first = terminal_input.read()?;
                let native_input = matches!(&first, event::Event::Key(_) | event::Event::Paste(_))
                    && (workspace.as_ref().is_some_and(Workspace::has_native_input)
                        || (!state.input_keyboard_open() && {
                            let input = crossterm_event_to_input(first.clone());
                            editor_vim.captures_input(&state, &input)
                                || (command_line_hosts.visible_host(&state).is_running()
                                    && command_line_captures_input(&state, &input))
                        }));
                let browser = workspace.as_ref().is_some_and(Workspace::browser_focused)
                    || state.active_screen() == ShellScreen::Browser;
                terminal_events.extend(terminal_input.read_batch(first, native_input, browser)?);
            }
            let mut user_operated = false;
            for event in &terminal_events {
                user_operated |= control.observe_user_input(event);
            }
            let has_external_input = if !user_operated {
                let external_events = control.poll_batch(Instant::now(), || {
                    storage.as_ref().is_some_and(|manager| {
                        manager
                            .load_persisted_config()
                            .is_ok_and(|config| config.automation.enabled)
                    })
                });
                let received = !external_events.is_empty();
                terminal_events.extend(external_events);
                received
            } else {
                false
            };
            let terminal_event_received = !terminal_events.is_empty();
            if terminal_event_received {
                for terminal_event in terminal_events {
                    if let event::Event::Resize(width, height) = &terminal_event {
                        redraw.request_input_redraw();
                        control.invalidate();
                        compositor.cancel_for_bounds_change();
                        state.details_motion = None;
                        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
                        resize_runtime_session(&mut state, (*width, *height), platform.as_ref());
                        if let Some(windows) = workspace.as_mut() {
                            windows.invalidate_layout();
                        }
                        redraw.request_redraw();
                        if workspace.is_some() {
                            break;
                        }
                        continue;
                    }
                    if (workspace.is_none() || !state.shell_chrome_visible())
                        && terminal_size_requirement
                            .validate(state.terminal_size())
                            .is_err()
                    {
                        redraw.request_input_redraw();
                        continue;
                    }
                    let received_at = Instant::now();
                    if let event::Event::Key(key) = &terminal_event
                        && state.input_keyboard_open()
                    {
                        state.screen_keyboard.physical.observe(*key, received_at);
                    }
                    let input = crossterm_event_to_input(terminal_event);
                    if !state.screen_saver_active()
                        && let Some(windows) = workspace.as_mut()
                    {
                        let same_pane_hover = windows.is_same_pane_hover(&input);
                        if windows.input(&input, &mut state)? {
                            let (rejected, notice) = windows.take_input_rejection();
                            if rejected && has_external_input {
                                control.reject_busy();
                            }
                            if notice {
                                state.notify_alert_with_tone(
                                    i18n::msg!("workspace-input-busy"),
                                    ui::NotificationTone::Warning,
                                );
                            }
                            state.consume_screen_saver_input(&input, received_at);
                            // Only the AppHost can paint changed content for an in-pane hover.
                            if !same_pane_hover || notice || has_external_input {
                                redraw.request_input_redraw();
                                action = Some(ShellAction::Redraw);
                            }
                            continue;
                        }
                    }
                    redraw.request_input_redraw();
                    let identity_before_input = RedrawIdentity::from_session(&state);
                    if matches!(input, InputEvent::FocusGained | InputEvent::FocusLost) {
                        let focused = matches!(input, InputEvent::FocusGained);
                        command_line_hosts.observe_window_focus(focused);
                        editor_vim.observe_window_focus(&state, focused);
                        script_hosts.observe_window_focus(&state, focused);
                    }
                    let Some(input) =
                        compositor.prepare_input(&mut state, input, platform.as_ref(), received_at)
                    else {
                        action = Some(ShellAction::Redraw);
                        redraw.request_redraw();
                        continue;
                    };
                    let command_line_captures = command_line_captures_input(&state, &input);
                    let cancel = state.escape_cancels_action(&input);
                    if !cancel && script_hosts.handle_input(&mut state, &input) {
                        action = Some(ShellAction::Redraw);
                    } else if !cancel && editor_vim.captures_input(&state, &input) {
                        if let Err(error) = editor_vim.handle_input(&state, &input) {
                            state.report_editor_error(i18n::msg!(
                                "shell-vim-runtime-error",
                                reason = error.to_string()
                            ));
                        }
                        action = Some(ShellAction::Redraw);
                    } else if !cancel && command_line_captures {
                        let terminal_area = state.command_line_input_area();
                        match command_line_hosts.handle_input(&mut state, &input, terminal_area) {
                            CommandLineHostEvent::None => {}
                            CommandLineHostEvent::PanicRequested => trigger_command_line_panic(),
                            CommandLineHostEvent::ExitToCaller => {
                                state.close_page_instance(state.active_page_id());
                            }
                            CommandLineHostEvent::ResetRequested => {
                                state.requested_reset =
                                    Some(workspace_protocol::ResetTarget::UserData);
                                break;
                            }
                            CommandLineHostEvent::LifecycleRequested(request) => {
                                state.apply_routed_event(
                                    RoutedEvent {
                                        input: InputEvent::Tick,
                                        target: RoutedTarget::Global,
                                        command: request.into(),
                                    },
                                    platform.as_ref(),
                                    received_at,
                                );
                            }
                        }
                        action = Some(ShellAction::Redraw);
                    } else {
                        let (input_action, motion_blocked) = compositor.dispatch_input(
                            &mut state,
                            input,
                            platform.as_ref(),
                            received_at,
                        );
                        action = Some(input_action);
                        if motion_blocked {
                            redraw.request_animation_frame(received_at);
                        }
                    }
                    synchronize_motion_hit_map_after_input(
                        &mut state,
                        &mut redraw,
                        identity_before_input,
                        Instant::now(),
                    );
                    let context = ui::RenderContext::from_theme(
                        &theme,
                        redraw.frame(Instant::now(), animation_speed_percent(&state)),
                        state.render_capabilities(),
                    );
                    compositor.synchronize_after_input(&state, &context);
                    if let Some(routed) = compositor.take_deferred_close(&state) {
                        action = Some(state.apply_routed_event(
                            routed,
                            platform.as_ref(),
                            Instant::now(),
                        ));
                        redraw.request_redraw();
                        break;
                    }
                    if action.is_some_and(|action| action != ShellAction::Redraw) {
                        break;
                    }
                }
            } else if state_timeout_wakeup
                && Instant::now().saturating_duration_since(poll_now) >= state_poll_timeout
            {
                let (tick_action, changed) =
                    state.poll_background_at(platform.as_ref(), Instant::now());
                action = Some(tick_action);
                if changed {
                    redraw.request_redraw();
                }
                if background_work_outstanding
                    && poll_now.saturating_duration_since(last_background_poll)
                        >= BACKGROUND_POLL_INTERVAL
                {
                    last_background_poll = Instant::now();
                }
            }

            if state.requested_reset.is_some() {
                break;
            }
            if let Some(windows) = workspace.as_mut() {
                windows.finish_input_batch(has_external_input);
                let (rejected, notice) = windows.take_input_rejection();
                if rejected && has_external_input {
                    control.reject_busy();
                }
                if notice {
                    state.notify_alert_with_tone(
                        i18n::msg!("workspace-input-busy"),
                        ui::NotificationTone::Warning,
                    );
                }
            }

            if control.needs_frame() {
                redraw.request_redraw();
            }
            if terminal_event_received && action == Some(ShellAction::Redraw) {
                redraw.request_redraw();
            }

            if action == Some(ShellAction::Exit) {
                break;
            }
            if matches!(action, Some(ShellAction::PowerOff | ShellAction::Reboot)) {
                state.start_auto_admin_power(action == Some(ShellAction::Reboot), platform.clone());
                redraw.request_redraw();
            }
        }
        Ok(None)
    }));

    drop(terminal_input);
    control.close();
    editor_vim.stop(&mut state);
    script_hosts.stop_all();
    if matches!(&execution, Ok(Ok(None))) {
        state.remember_explorer_directory(state.live_page_ids().into_iter().rev());
    } else {
        let _ = state.persist_all_editor_recovery_now(Instant::now());
    }
    let preserve_prepared_update =
        matches!(&execution, Ok(Ok(None))) && state.update_apply_manifest().is_some();
    let cleanup = stop_fullscreen_session_tasks(
        &mut state,
        &mut command_line_hosts,
        platform.as_ref(),
        shell_watchdog,
        preserve_prepared_update,
    );
    compositor.set_terminal_image_picker(None);
    let image_cleanup =
        write_terminal_image_cleanup(&mut compositor, guard.terminal_mut().backend_mut());
    let cursor_restore = crossterm::execute!(
        guard.terminal_mut().backend_mut(),
        crossterm::cursor::SetCursorStyle::DefaultUserShape
    );
    let restore = guard.restore();
    drop(guard);
    let panic_message = finish_session_execution(
        execution,
        cleanup.and(image_cleanup).and(cursor_restore).and(restore),
    )?;

    if let Some(message) = panic_message {
        return Ok(FullscreenShellSessionOutcome::Panic(message));
    }

    let outcome = if let Some(manifest) = state.update_apply_manifest().map(ToOwned::to_owned) {
        FullscreenShellSessionOutcome::UpdatePrepared(manifest)
    } else if let Some(target) = state.requested_reset.take() {
        FullscreenShellSessionOutcome::ResetRequested(target)
    } else if state.restart_requested {
        match state.restart_arguments.take() {
            Some(args) => FullscreenShellSessionOutcome::RestartWithArguments(args),
            None => FullscreenShellSessionOutcome::RestartRequested,
        }
    } else {
        FullscreenShellSessionOutcome::Exit
    };
    language_runtime.update_from(&state);
    Ok(outcome)
}

fn resize_runtime_session(
    state: &mut ShellSession,
    size: (u16, u16),
    platform: &dyn Platform,
) -> bool {
    if state.terminal_size() == size {
        return false;
    }
    state.apply_input_with_platform(
        InputEvent::Resize {
            width: size.0,
            height: size.1,
        },
        platform,
    );
    true
}

pub(super) fn render_terminal_size_notice(
    frame: &mut ratatui::Frame<'_>,
    error: crate::startup::terminal_size::ShellTerminalSizeError,
    theme: &ui::TundraTheme,
) {
    let message = i18n::tr!(
        "shell-runtime-terminal-too-small",
        width = error.width,
        height = error.height,
        required_width = error.required.width,
        required_height = error.required.height,
    );
    frame.render_widget(
        ratatui::widgets::Paragraph::new(message)
            .style(theme.body_style())
            .wrap(ratatui::widgets::Wrap { trim: false }),
        frame.area(),
    );
}

/// Cleanup has already run when this is called, including for a caught unwind.
/// Keep the original panic payload so the outer watchdog reports that failure.
fn finish_session_execution<T>(
    execution: std::thread::Result<io::Result<T>>,
    cleanup: io::Result<()>,
) -> io::Result<T> {
    match execution {
        Err(panic) => std::panic::resume_unwind(panic),
        Ok(result) => {
            cleanup?;
            result
        }
    }
}

pub(super) fn stop_fullscreen_session_tasks<'a>(
    state: &mut ShellSession,
    command_line_hosts: impl Into<Option<&'a mut CommandLineHosts>>,
    platform: &dyn Platform,
    shell_watchdog: &AppWatchdog,
    preserve_prepared_update: bool,
) -> io::Result<()> {
    if !state.stop_session_tasks(preserve_prepared_update) {
        // An update cancellation error prevents a new session, but the other
        // session workers still need their cancellation and completion drain.
        state.tasks.stop_session(false);
    }
    let mut cleanup_error = state
        .settings_task_runtime
        .update_cancel_error()
        .map(|error| io::Error::other(error.render_current()));
    if let Some(terminal) = command_line_hosts.into()
        && let Err(error) = terminal.terminate_all()
    {
        cleanup_error.get_or_insert(error);
    }
    for id in state.pages.editor.ids() {
        if let Some(page) = state.pages.editor.get_mut(id) {
            page.cancel_document_save();
        }
    }
    loop {
        // Some workers release their busy handle only when their final event is
        // drained. Do this before testing completion, without starting refreshes.
        state.poll_explorer_background_tasks(platform);
        state.poll_launcher_background_tasks();
        state.poll_settings_background_tasks();
        if let Some(error) = state.settings_task_runtime.update_cancel_error() {
            cleanup_error.get_or_insert_with(|| io::Error::other(error.render_current()));
        }
        state.drain_diagnostics_events();
        state.poll_editor_background_tasks(platform);
        state.drain_management_for_shutdown();
        state.drain_logs_for_shutdown();
        state.poll_auto_admin();
        state.tasks.reap();
        if !state.tasks.has_running() {
            break;
        }
        shell_watchdog.heartbeat(RuntimeSnapshot {
            screen: Some("Waiting for session tasks to stop".into()),
            terminal_size: Some(state.terminal_size()),
            ..RuntimeSnapshot::default()
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    // Revoke authorization only after its operations have really stopped.
    state.stop_auto_admin();
    match cleanup_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub(super) fn dispatch_motion_aware_input(
    state: &mut ShellSession,
    motion: &mut ShellMotionEffects,
    input: InputEvent,
    platform: &dyn Platform,
    received_at: Instant,
) -> (ShellAction, bool) {
    motion.finish_before_input(&input);
    if let Some(close) = motion.take_deferred_close(state) {
        state.apply_routed_event(close, platform, received_at);
        if input.is_mouse() || matches!(&input, InputEvent::Key(key) if key.label() == "Esc") {
            return (ShellAction::Redraw, false);
        }
    }
    if !state.power_title_pointer(&input) && state.handle_auto_admin_input_at(&input, received_at) {
        return (ShellAction::Redraw, false);
    }
    let input = state.normalize_shell_navigation_input(input);
    if let Some(action) = state.apply_input_preamble_at(&input, received_at) {
        return (action, false);
    }
    if motion.blocks_before_route(&input) {
        return (ShellAction::Redraw, true);
    }
    // Route once against live state. Deferred replay applies this exact semantic event
    // and deliberately skips the already-run preamble.
    let routed = state.route_input_at(input, received_at);
    match motion.intercept_input(&routed) {
        MotionInputDisposition::Apply => (
            state.apply_routed_event(routed, platform, received_at),
            false,
        ),
        MotionInputDisposition::Defer | MotionInputDisposition::Block => {
            (ShellAction::Redraw, true)
        }
    }
}

pub(in crate::session) fn drain_system_status_snapshot(
    snapshots: &mut tokio::sync::watch::Receiver<system_services::SystemSnapshot>,
    state: &mut ShellSession,
) -> bool {
    if !snapshots.has_changed().unwrap_or(false) {
        return false;
    }
    apply_current_system_status_snapshot(snapshots, state)
}

pub(in crate::session) fn apply_current_system_status_snapshot(
    snapshots: &mut tokio::sync::watch::Receiver<system_services::SystemSnapshot>,
    state: &mut ShellSession,
) -> bool {
    let snapshot = crate::host_state::StatusSnapshot::from(&*snapshots.borrow_and_update());
    state.apply_system_status_snapshot(snapshot)
}

fn command_line_poll_timeout(
    command_line_active: bool,
    state_poll_timeout: Duration,
) -> (Duration, bool) {
    if command_line_active && state_poll_timeout > COMMAND_LINE_REFRESH_INTERVAL {
        (COMMAND_LINE_REFRESH_INTERVAL, false)
    } else {
        (state_poll_timeout, true)
    }
}

pub(super) fn reduced_motion_enabled(state: &ShellSession) -> bool {
    state.app.active_appearance().is_some_and(|appearance| {
        matches!(
            appearance.motion_preference,
            storage::MotionPreference::Reduced
        )
    })
}

pub(super) fn animation_speed_percent(state: &ShellSession) -> u16 {
    state
        .app
        .active_appearance()
        .map(storage::AppearanceConfig::normalized_animation_speed_percent)
        .unwrap_or(storage::DEFAULT_ANIMATION_SPEED_PERCENT)
}

pub(super) fn synchronize_motion_hit_map_after_input(
    state: &mut ShellSession,
    redraw: &mut RedrawScheduler,
    identity_before_input: RedrawIdentity,
    now: Instant,
) {
    let identity_after_input = RedrawIdentity::from_session(state);
    if identity_before_input == identity_after_input {
        return;
    }
    let hit_map_changed = identity_after_input.hit_map_changed(&identity_before_input);
    redraw.observe(now, identity_after_input, reduced_motion_enabled(state));
    if hit_map_changed {
        state.refresh_hit_map_with_motion(redraw.transitions(now));
    }
}

pub(super) fn session_has_background_work(state: &ShellSession) -> bool {
    state.tasks.has_work()
        || state
            .pages
            .explorer
            .iter()
            .any(|(_, page)| page.search_task.busy())
        || state.auto_admin_running()
        || !state.pending_page_closes.is_empty()
        || state
            .pages
            .launcher
            .iter()
            .any(|(_, page)| page.launcher_refresh_request.is_some())
        || state.editor_pdf_has_background_work()
        || state.editor_markdown_reading_needs_preparation()
        || state.editor_read_only_layout_has_background_work()
        || state.pages.editor.iter().any(|(id, page)| {
            page.editor_load_state.is_some()
                || page.editor_save_state.is_some()
                || page.editor_markdown_reading.pending()
                || page.editor_office_graphics.busy()
                || page.editor_preview_request.is_some()
                || page.editor_inline_replace_request.is_some()
                || state
                    .app
                    .editor_state_for_page(id)
                    .is_some_and(document_engine::EditorState::has_background_work)
        })
        || state
            .pages
            .diagnostics
            .iter()
            .any(|(_, page)| page.diagnostics_scanning)
        || state.settings_task_runtime.update_busy()
        || state
            .app
            .explorer_state()
            .is_some_and(|explorer| explorer.operation.is_some())
}

fn background_poll_timeout(outstanding: bool, elapsed: Duration) -> Duration {
    if outstanding {
        BACKGROUND_POLL_INTERVAL.saturating_sub(elapsed)
    } else {
        Duration::MAX
    }
}

fn shell_render_capabilities(
    terminal_graphics_probe: &ui::TerminalGraphicsProbe,
) -> ui::RenderCapabilities {
    let mut capabilities = crate::terminal_session::text_render_capabilities();
    capabilities.image_protocol = matches!(
        terminal_graphics_probe.status(),
        ui::TerminalGraphicsProbeStatus::Verified(_)
    );
    capabilities
}

pub(super) fn command_line_captures_input(state: &ShellSession, input: &InputEvent) -> bool {
    if !state.interactive_overlays().is_empty() || state.active_screen() != ShellScreen::CommandLine
    {
        return false;
    }

    match input {
        InputEvent::Key(_) | InputEvent::Paste(_) => true,
        InputEvent::Mouse(mouse) => {
            let continues_terminal_drag = matches!(
                mouse.kind,
                ui::MouseEventKind::Drag(_) | ui::MouseEventKind::Up(_)
            );
            continues_terminal_drag
                || state.hit_map().layer_at(mouse.coordinates()) != Some(ShellHitLayer::ShellChrome)
        }
        _ => false,
    }
}

fn write_terminal_image_cleanup(
    compositor: &mut ScreenCompositor,
    output: &mut impl Write,
) -> io::Result<()> {
    let cleanup = compositor.take_terminal_image_cleanup();
    if !cleanup.is_empty() {
        output.write_all(&cleanup)?;
        output.flush()?;
    }
    Ok(())
}

fn vim_terminal_cursor_style(
    style: ui::CommandLineCursorStyle,
) -> crossterm::cursor::SetCursorStyle {
    use crossterm::cursor::SetCursorStyle as Native;
    use ui::CommandLineCursorStyle as Shape;
    match style {
        Shape::Default => Native::DefaultUserShape,
        Shape::BlinkingBlock => Native::BlinkingBlock,
        Shape::SteadyBlock => Native::SteadyBlock,
        Shape::BlinkingUnderline => Native::BlinkingUnderScore,
        Shape::SteadyUnderline => Native::SteadyUnderScore,
        Shape::BlinkingBar => Native::BlinkingBar,
        Shape::SteadyBar => Native::SteadyBar,
    }
}

fn workspace_cursor_style(
    shape: workspace_protocol::CursorShape,
) -> crossterm::cursor::SetCursorStyle {
    use crossterm::cursor::SetCursorStyle as Native;
    use workspace_protocol::CursorShape;
    match shape {
        CursorShape::Default => Native::DefaultUserShape,
        CursorShape::BlinkingBlock => Native::BlinkingBlock,
        CursorShape::SteadyBlock => Native::SteadyBlock,
        CursorShape::BlinkingUnderline => Native::BlinkingUnderScore,
        CursorShape::SteadyUnderline => Native::SteadyUnderScore,
        CursorShape::BlinkingBar => Native::BlinkingBar,
        CursorShape::SteadyBar => Native::SteadyBar,
    }
}

fn refresh_session_after_resume(
    state: &mut ShellSession,
    platform: &dyn Platform,
    time_sync_worker: &TimeSyncWorker,
) {
    time_sync_worker.request_refresh();
    if let Ok((width, height)) = crossterm::terminal::size() {
        let _ = state.apply_input_with_platform(InputEvent::Resize { width, height }, platform);
    }
    let _ = state.apply_input_with_platform(InputEvent::FocusGained, platform);
    let _ = state.apply_input_with_platform(InputEvent::Tick, platform);
}

pub(super) fn trigger_command_line_panic() -> ! {
    panic!("Intentional watchdog panic test requested from Command Line");
}

pub(super) fn finalize_session_panic(caught: CaughtPanic, session_name: &str) -> String {
    let reason = caught.payload().to_string();
    // Use the receipt from the writer: it contains the hook's source location
    // and the actual report path, including when the fallback directory is used.
    match caught.finalize_session_crash(RecoveryOutcome::Unrecoverable(format!(
        "the {session_name} stopped; waiting for the user to restart or exit"
    ))) {
        Ok(incident) => panic_incident_message(&incident),
        Err(_) => format!(
            "{}\n{}\n{}",
            i18n::tr!(
                "ui-panic-reason",
                reason = format!("{session_name}: {reason}")
            ),
            i18n::tr!("ui-panic-version", version = env!("CARGO_PKG_VERSION")),
            i18n::tr!("ui-panic-report-unavailable"),
        ),
    }
}

fn panic_incident_message(incident: &IncidentReceipt) -> String {
    let mut lines = vec![
        i18n::tr!("ui-panic-reason", reason = &incident.summary),
        i18n::tr!("ui-panic-version", version = env!("CARGO_PKG_VERSION")),
        i18n::tr!(
            "ui-panic-component",
            component = incident.component.as_deref().unwrap_or(&incident.boundary)
        ),
    ];
    if let Some(task) = &incident.task_id {
        lines.push(i18n::tr!("ui-panic-task", task = task.to_string()));
    }
    if let Some(location) = &incident.source_location {
        lines.push(i18n::tr!("ui-panic-location", location = location));
    }
    lines.push(
        incident
            .text_report_path
            .as_ref()
            .or(incident.json_report_path.as_ref())
            .map(|path| i18n::tr!("ui-panic-report", path = path.display().to_string()))
            .unwrap_or_else(|| i18n::tr!("ui-panic-report-unavailable")),
    );
    lines.join("\n")
}

fn run_panic_screen(
    output: &mut impl Write,
    message: &str,
    terminal_control: &TerminalControlHandler,
    platform: &dyn Platform,
) -> io::Result<ShellRunOutcome> {
    // Use a fresh terminal and a fixed renderer, never the damaged Shell state.
    let mut guard = TerminalGuard::enter(output)?;
    let mut screen = ui::PanicScreen::new(message);
    let mut events = StandaloneTerminalEvents::default();
    let mut redraw = true;
    let outcome = loop {
        if let Some(connection) = WorkerConnection::current() {
            connection.progress()?;
            while let Some(message) = connection.try_recv()? {
                if matches!(
                    message,
                    workspace_protocol::SupervisorToWorker::Close
                        | workspace_protocol::SupervisorToWorker::Exit
                ) {
                    guard.restore()?;
                    return Ok(ShellRunOutcome::Exit);
                }
            }
        }
        let _ = platform.poll_lifecycle_event();
        if terminal_control.shutdown_requested() {
            break ShellRunOutcome::Exit;
        }
        if redraw {
            let mut update = guard.begin_frame()?;
            update.terminal_mut().draw(|frame| screen.render(frame))?;
            update.present()?;
            redraw = false;
        }
        if events.poll(Duration::from_millis(250))? {
            let event = events.read()?;
            if matches!(event, event::Event::Mouse(mouse) if mouse.kind == event::MouseEventKind::Moved)
            {
                continue;
            }
            if let Some(outcome) = apply_panic_screen_event(&mut screen, event) {
                break outcome;
            }
            redraw = true;
        }
    };
    guard.restore()?;
    Ok(outcome)
}

fn apply_panic_screen_event(
    screen: &mut ui::PanicScreen,
    event: event::Event,
) -> Option<ShellRunOutcome> {
    use event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            let control = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Char('c') if control => return Some(ShellRunOutcome::Exit),
                KeyCode::Char('q' | 'Q') | KeyCode::Esc if key.kind == KeyEventKind::Press => {
                    return Some(ShellRunOutcome::Exit);
                }
                KeyCode::Char('r' | 'R') if key.kind == KeyEventKind::Press => {
                    return Some(ShellRunOutcome::RestartRequested);
                }
                KeyCode::Up => screen.scroll_up(false),
                KeyCode::Down => screen.scroll_down(false),
                KeyCode::PageUp => screen.scroll_up(true),
                KeyCode::PageDown => screen.scroll_down(true),
                KeyCode::Home => screen.scroll_to_start(),
                KeyCode::End => screen.scroll_to_end(),
                _ => {}
            }
        }
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollUp => screen.scroll_up(false),
            MouseEventKind::ScrollDown => screen.scroll_down(false),
            _ => {}
        },
        _ => {}
    }
    None
}

pub(super) fn load_validated_runtime_ascii_assets() -> io::Result<ui::RuntimeAsciiAssets> {
    let ascii_assets = ui::RuntimeAsciiAssets::load_default().map_err(asset_io_error)?;
    checked_current_terminal_size(ShellTerminalSizeRequirement::from_assets(&ascii_assets))?;
    Ok(ascii_assets)
}

fn load_startup_runtime_ascii_assets() -> io::Result<(
    ui::RuntimeAsciiAssets,
    ascii_assets::DefaultThemeRecoveryReport,
)> {
    let (store, report) =
        ui::AsciiAssetStore::load_default_with_recovery().map_err(asset_io_error)?;
    Ok((ui::RuntimeAsciiAssets::from_store(store), report))
}

pub(super) fn spawn_time_sync_worker(
    sender: platform::task_events::Sender<TimedTimeSyncResult>,
    watchdog: &AppWatchdog,
    system_services: system_services::SystemServicesHandle,
) -> Result<TimeSyncWorker, watchdog::WatchdogError> {
    let (control_sender, mut control_receiver) = tokio::sync::mpsc::unbounded_channel();
    let group = watchdog.task_group("network-clock");
    let handle = group.spawn_thread(
        TaskSpec {
            id: TaskId::from_static("refresh-loop"),
            kind: TaskKind::LongRunning,
            panic_action: PanicAction::RestartTask,
            replay_safety: ReplaySafety::Idempotent,
            restart_policy: RestartPolicy::limited(
                3,
                Duration::from_secs(5 * 60),
                vec![
                    Duration::from_secs(1),
                    Duration::from_secs(5),
                    Duration::from_secs(30),
                ],
            ),
        },
        move || {
            let sender = sender.clone();
            let mut snapshots = system_services.subscribe();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("time-sync event runtime");
            runtime.block_on(async {
                let mut last_utc = None;
                let mut last_error = None;
                if !forward_time_sync_snapshot(
                    snapshots.borrow_and_update().clone(),
                    &sender,
                    &mut last_utc,
                    &mut last_error,
                ) {
                    return;
                }
                loop {
                    match next_time_sync_wakeup(&mut control_receiver, &mut snapshots).await {
                        TimeSyncWakeup::Control(TimeSyncControl::Stop) | TimeSyncWakeup::Closed => {
                            break;
                        }
                        TimeSyncWakeup::Control(TimeSyncControl::Refresh) => {
                            let _ = system_services.sync_time_now();
                        }
                        TimeSyncWakeup::SnapshotChanged => {
                            if !forward_time_sync_snapshot(
                                snapshots.borrow_and_update().clone(),
                                &sender,
                                &mut last_utc,
                                &mut last_error,
                            ) {
                                break;
                            }
                        }
                    }
                }
            });
        },
    )?;
    Ok(TimeSyncWorker {
        control_sender,
        handle: Some(handle),
    })
}

async fn next_time_sync_wakeup(
    control: &mut tokio::sync::mpsc::UnboundedReceiver<TimeSyncControl>,
    snapshots: &mut tokio::sync::watch::Receiver<system_services::SystemSnapshot>,
) -> TimeSyncWakeup {
    tokio::select! {
        control = control.recv() => control
            .map(TimeSyncWakeup::Control)
            .unwrap_or(TimeSyncWakeup::Closed),
        changed = snapshots.changed() => if changed.is_ok() {
            TimeSyncWakeup::SnapshotChanged
        } else {
            TimeSyncWakeup::Closed
        },
    }
}

fn forward_time_sync_snapshot(
    snapshot: system_services::SystemSnapshot,
    sender: &platform::task_events::Sender<TimedTimeSyncResult>,
    last_utc: &mut Option<DateTime<Utc>>,
    last_error: &mut Option<String>,
) -> bool {
    match snapshot.time {
        system_services::TimeState::Synced { utc, .. } if *last_utc != Some(utc) => {
            *last_utc = Some(utc);
            *last_error = None;
            sender
                .send(TimedTimeSyncResult {
                    result: Ok(utc),
                    received_at: Instant::now(),
                })
                .is_ok()
        }
        system_services::TimeState::Degraded { error, .. }
            if last_error.as_deref() != Some(error.as_str()) =>
        {
            *last_error = Some(error.clone());
            sender
                .send(TimedTimeSyncResult {
                    result: Err(time::TimeSyncError::new(vec![error])),
                    received_at: Instant::now(),
                })
                .is_ok()
        }
        _ => true,
    }
}

#[cfg(test)]
pub(super) async fn synchronize_configured_time(
    config: &storage::TimeSyncConfig,
    platform: &dyn Platform,
) -> TimeSyncResult {
    match config.source {
        storage::TimeSyncSource::NetworkServer => match config.server_url.as_deref() {
            Some(server_url) => time::fetch_time_from_server(server_url).await,
            None => time::fetch_standard_time().await,
        },
        storage::TimeSyncSource::OperatingSystem => platform
            .system_time()
            .map(DateTime::<Utc>::from)
            .map_err(|error| {
                time::TimeSyncError::new(vec![format!(
                    "could not read the operating system time: {error}"
                )])
            }),
    }
}

pub(super) fn system_services_config_for_startup(
    startup: &ShellStartupState,
) -> system_services::SystemServicesConfig {
    let mut services = system_services::SystemServicesConfig::default();
    if startup.platform_kind == PlatformKind::Linux {
        services.time_sync_mode = system_services::TimeSyncMode::OperatingSystem;
    }
    let Some(config) = startup
        .storage_manager
        .as_ref()
        .and_then(|storage| storage.load_config().ok())
    else {
        return services;
    };
    services.weather_location = config.weather_location;
    services.storage_thresholds = system_status_thresholds_from_storage(&config.system_status);
    services.timezone_id = config.timezone.clone();
    if startup.platform_kind != PlatformKind::Linux || storage::selected_at_launch("time_sync") {
        services.time_sync_mode = match config.time_sync.source {
            storage::TimeSyncSource::NetworkServer => system_services::TimeSyncMode::Network,
            storage::TimeSyncSource::OperatingSystem => {
                system_services::TimeSyncMode::OperatingSystem
            }
        };
        services.time_server_url = config.time_sync.server_url;
    }
    services.timezone_location = tundra_sdk::wizard::setup_timezone_options()
        .into_iter()
        .find(|timezone| timezone.id == config.timezone)
        .map(|timezone| system_services::GeoLocation {
            latitude: timezone.latitude,
            longitude: timezone.longitude,
            city: Some(timezone.label),
        });
    services.cache_dir = startup
        .storage_manager
        .as_ref()
        .map(|storage| storage.layout().cache_path.join("system-services"));
    services
}

pub(super) fn spawn_terminal_graphics_probe_worker(
    sender: mpsc::SyncSender<ui::TerminalGraphicsProbe>,
    watchdog: &AppWatchdog,
) -> Result<ManagedThreadHandle<()>, watchdog::WatchdogError> {
    let group = watchdog
        .child_component(ComponentId::from_static("startup-probe"))
        .task_group("terminal-graphics");
    group.spawn_thread(
        TaskSpec::one_shot(TaskId::from_static("capabilities")),
        move || {
            let _ = sender.send(probe_terminal_graphics_protocol());
        },
    )
}

pub(super) fn shell_watchdog_descriptor() -> AppDescriptor {
    AppDescriptor::new(
        AppId::from_static("shell"),
        "Tundra Shell",
        env!("CARGO_PKG_VERSION"),
        AppCriticality::ProcessCritical,
    )
}

pub(super) fn drain_watchdog_incidents(
    state: &mut ShellSession,
    watchdog: &ProcessWatchdog,
) -> (Option<String>, bool) {
    let mut panic_messages = Vec::new();
    let incidents = watchdog.drain_incidents();
    let changed = !incidents.is_empty();
    for incident in incidents {
        if incident.kind == IncidentKind::Panic {
            watchdog.mark_session_crash(&incident.incident_id);
            panic_messages.push(panic_incident_message(&incident));
        } else {
            show_watchdog_incident(state, incident);
        }
    }
    (
        (!panic_messages.is_empty()).then(|| panic_messages.join("\n\n")),
        changed,
    )
}

fn watchdog_incident_summary(incident: &IncidentReceipt) -> String {
    let report = incident
        .text_report_path
        .as_ref()
        .or(incident.json_report_path.as_ref())
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "report path unavailable".to_string());
    format!(
        "{}\n\nRecovery: {:?}\nIncident: {}\nReport: {}",
        incident.summary, incident.recovery, incident.incident_id, report
    )
}

pub(super) fn show_watchdog_incident(state: &mut ShellSession, incident: IncidentReceipt) {
    let full_summary = watchdog_incident_summary(&incident);
    state.latest_watchdog_report = incident.text_report_path.or(incident.json_report_path);
    state.latest_watchdog_summary = Some(full_summary.clone());
    if state.app.diagnostics_snapshot().is_some() && !state.diagnostics_restart_is_required() {
        if state
            .diagnostics_task_runtime
            .as_ref()
            .is_some_and(ShellDiagnosticsTaskRuntime::is_busy)
        {
            state.pages.diagnostics.diagnostics_rescan_pending = true;
        } else {
            state.request_diagnostics_scan();
        }
    }

    // Startup already added the previous desktop exit to the notification panel.
    if incident.kind == IncidentKind::UncleanExit {
        return;
    }

    let can_view_details = state.diagnostics_can_view_details();
    let public_summary = i18n::msg!(
        "startup-critical-public",
        recovery = format!("{:?}", incident.recovery)
    );
    let display_summary = i18n::msg!(
        "startup-critical-detail",
        summary = incident.summary.clone(),
        recovery = format!("{:?}", incident.recovery),
        incident = incident.incident_id.to_string(),
        report = state
            .latest_watchdog_report
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    );
    let mut actions =
        vec![ShellNotificationAction::new("continue", i18n::msg!("startup-continue")).cancel()];
    if can_view_details {
        actions.extend([
            ShellNotificationAction::new("open-report", i18n::msg!("startup-open-report"))
                .with_follow_up(ShellCommand::OpenLatestCrashReport),
            ShellNotificationAction::new("copy-summary", i18n::msg!("startup-copy-summary"))
                .with_follow_up(ShellCommand::CopyLatestCrashSummary),
        ]);
    }
    actions.push(
        ShellNotificationAction::new("exit", i18n::msg!("startup-exit"))
            .with_follow_up(ShellCommand::RequestExit),
    );
    state.notify_critical_modal(
        if incident.recovery.is_recovered() {
            i18n::msg!("startup-critical-recovered")
        } else {
            i18n::msg!("startup-critical-failed")
        },
        if can_view_details {
            display_summary
        } else {
            public_summary
        },
        actions,
    );
}

pub(super) fn drain_time_sync_results(
    state: &mut ShellSession,
    receiver: &mpsc::Receiver<TimedTimeSyncResult>,
    cached: &mut Option<CachedTimeSyncResult>,
) -> bool {
    let mut changed = false;
    loop {
        match receiver.try_recv() {
            Ok(result) => {
                // The hosted desktop shows minutes. Forward each time sample to Clock regardless.
                let header = state.status_time_button_label();
                changed |= state.window_owner != WindowOwner::Shell
                    || !state.time_sync_attempted
                    || state.time_sync_failure_message.is_some()
                    || result.result.is_err();
                apply_timed_time_sync_result_at(state, cached, result, Instant::now());
                changed |= header != state.status_time_button_label();
            }
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => break,
        }
    }
    changed
}

pub(super) fn apply_timed_time_sync_result_at(
    state: &mut ShellSession,
    cached: &mut Option<CachedTimeSyncResult>,
    timed: TimedTimeSyncResult,
    now: Instant,
) {
    match timed.result {
        Ok(utc) => {
            *cached = Some(CachedTimeSyncResult::Success {
                utc,
                received_at: timed.received_at,
            });
            let elapsed = now.saturating_duration_since(timed.received_at);
            state.apply_time_sync_result(Ok(utc + elapsed));
        }
        Err(error) => {
            *cached = Some(CachedTimeSyncResult::Failure);
            state.apply_time_sync_result(Err(error));
        }
    }
}

pub(super) fn with_fullscreen<W, T>(
    output: &mut W,
    body: impl FnOnce(&mut W) -> io::Result<T>,
) -> io::Result<T>
where
    W: Write,
{
    platform::with_terminal_fullscreen(output, body)
}

pub(super) fn write_smoke_loop_message(output: &mut impl Write) -> io::Result<()> {
    for line in startup_lines() {
        writeln!(output, "{line}")?;
    }
    writeln!(output, "Entering smoke loop")
}

#[cfg(test)]
#[path = "../../tests/unit/session/runtime/runtime_preflight_tests.rs"]
mod runtime_preflight_tests;
