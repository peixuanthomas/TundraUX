use super::*;
use crate::process_host::{WindowConnection, event_loop};
use watchdog::ComponentId;
use workspace_protocol::SessionId;

const VIEW_GROUP: &str = "views";

pub(in crate::session) fn is_view_path(path: &str) -> bool {
    path.strip_prefix("shell/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(group, _)| group == VIEW_GROUP)
}

impl WindowLaunch {
    pub(in crate::session) fn runs_in_shell(&self) -> bool {
        use WindowApplication::*;
        // Documents, full directory sessions and web engines keep a process failure boundary.
        matches!(
            self.application(),
            Home | Launcher | Setup | Settings | Clock
        )
    }
}

pub(super) struct SharedResources {
    pub(super) ascii_assets: ui::RuntimeAsciiAssets,
    pub(super) language: PreparedLanguage,
}

pub(in crate::session) fn start_component(
    id: SessionId,
    init: WindowInit,
    shell: &ShellSession,
) -> io::Result<WindowConnection> {
    let process = ProcessWatchdog::current().ok_or(io::ErrorKind::NotConnected)?;
    let views = AppWatchdog::current()
        .ok_or(io::ErrorKind::NotConnected)?
        .child_component(ComponentId::from_static(VIEW_GROUP));
    views.reap_finished_groups();
    let watchdog = views.child_component(
        ComponentId::new(format!("{}-{id}", init.launch.id())).map_err(io::Error::other)?,
    );
    let services = SessionServicesClient::current()
        .ok_or(io::ErrorKind::NotConnected)?
        .for_component(id)?;
    let resources = SharedResources {
        ascii_assets: shell.ascii_assets.clone(),
        language: PreparedLanguage {
            snapshot: shell.language.clone(),
            catalog: shell.language_catalog.clone(),
            diagnostics: Vec::new(),
        },
    };
    let (workspace, view) = WindowConnection::local_pair();
    let mut launch = Some((init, view, resources));
    watchdog
        .task_group("view")
        .spawn_thread_with_cancellation(
            TaskSpec::one_shot(TaskId::from_static("render")),
            move |stop| {
                stop.on_cancel(event_loop::wake);
                let (init, view, resources) = launch.take().expect("one-shot view");
                services.with_current(|| {
                    let session_started = Instant::now();
                    let mut timings = AppStartupTimings::default();
                    let host = lifecycle::start(
                        init,
                        process.clone(),
                        watchdog.clone(),
                        services.clone(),
                        &mut timings,
                        Some(resources),
                    );
                    serve_window(
                        Owner::Component(stop),
                        view,
                        host,
                        Vec::new(),
                        timings,
                        session_started,
                    )
                })
            },
        )
        .map_err(io::Error::other)?;
    Ok(workspace)
}
