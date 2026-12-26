use super::*;
use crate::cli::open;
use platform::shell_control::{LocalConnection, LocalListener};
use platform::task_history::{HistoryStore, TaskStatus, TaskSummary};
use std::sync::mpsc;
use watchdog::{TaskId, TaskSpec};
use workspace_protocol::transport::Framed;

const MAX_PENDING_INPUT_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct EmbeddedPrompt {
    pub(super) lifecycle_file: tempfile::TempPath,
    listener: LocalListener,
    peer: Option<Framed<LocalConnection>>,
}

impl std::fmt::Debug for EmbeddedPrompt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbeddedPrompt").finish_non_exhaustive()
    }
}

impl EmbeddedPrompt {
    fn new(lifecycle_file: tempfile::TempPath, config: &mut PtyConfig) -> io::Result<Self> {
        #[cfg(unix)]
        let endpoint = lifecycle_file.with_extension("sock");
        #[cfg(windows)]
        let endpoint = Path::new(lifecycle_file.file_name().unwrap());
        let endpoint = endpoint.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let listener = LocalListener::bind(endpoint)?;
        let address = serde_json::to_string(&(std::process::id(), endpoint))?;
        config.env.push((open::ENDPOINT_ENV.into(), address.into()));
        Ok(Self {
            lifecycle_file,
            listener,
            peer: None,
        })
    }

    pub(super) fn poll_open(
        &mut self,
        pty: &PtyProcess,
        open: impl FnOnce(&str) -> Result<(), String>,
    ) {
        let peer = if let Some(peer) = &mut self.peer {
            peer
        } else {
            let Ok(connection) = self.listener.accept() else {
                return;
            };
            // Programs run by the prompt inherit its environment but cannot open windows.
            let Ok(pid) = connection.peer_pid() else {
                return;
            };
            if pty.process_id().ok().flatten() != Some(pid) {
                return;
            }
            self.peer.insert(Framed::new(connection, open::MAX_BYTES))
        };
        match peer.poll::<String>() {
            Ok(names) if names.is_empty() => {}
            Ok(names) if names.len() == 1 => {
                if peer.queue(&open(&names[0])).is_err() {
                    self.peer = None;
                }
            }
            _ => self.peer = None,
        }
    }
}

type StartResult = (
    Option<TaskRecorder>,
    io::Result<(PtyProcess, Option<EmbeddedPrompt>)>,
);

#[derive(Debug)]
pub(super) struct PendingStart {
    result: mpsc::Receiver<StartResult>,
    cancelled: Arc<AtomicBool>,
    pub(super) input: Vec<ChildInput>,
    input_bytes: usize,
}

impl PendingStart {
    pub(super) fn spawn(
        tasks: &ManagedTaskGroup,
        history: Option<HistoryStore>,
        launch: Option<&ExternalTerminalLaunch>,
        config: impl FnOnce() -> io::Result<(PtyConfig, Option<EmbeddedPrompt>)> + Send + 'static,
    ) -> io::Result<Self> {
        let record = history.map(|store| {
            let (source, name) = match launch {
                Some(launch) => (
                    "terminal",
                    i18n::tr!("shell-terminal-task-title", program = launch.title()),
                ),
                None => ("command-line", i18n::tr!("task-source-command-line")),
            };
            (store, name, source)
        });
        // The worker keeps the child until the window accepts it and cleans it up if the window closes.
        let (tx, result) = mpsc::sync_channel(0);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancelled);
        let readers = tasks.clone();
        let language = i18n::current_snapshot();
        let mut job = Some((config, record));
        let task = TaskId::new(format!("start-{}", PageInstanceId::new().get()))
            .map_err(io::Error::other)?;
        tasks.reap_finished();
        tasks
            .spawn_thread(TaskSpec::one_shot(task), move || {
                let _language = i18n::enter_snapshot(Arc::clone(&language));
                let (config, record) = job.take().expect("one-shot terminal startup");
                if stop.load(Ordering::Acquire) {
                    return;
                }
                let history = record.and_then(|(store, name, source)| {
                    TaskRecorder::new(
                        store,
                        TaskSummary::new(name, source.into(), "command-line".into()),
                    )
                    .ok()
                });
                let process = config().and_then(|(config, prompt)| {
                    if stop.load(Ordering::Acquire) {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    PtyProcess::spawn_recorded(config, &readers, history.clone())
                        .map(|process| (process, prompt))
                });
                platform::task_events::notify();
                if let Err(mpsc::SendError((history, process))) = tx.send((history, process)) {
                    drop(process);
                    if let Some(history) = history {
                        history.finish(TaskStatus::Cancelled, i18n::tr!("task-status-cancelled"));
                    }
                }
            })
            .map_err(io::Error::other)?;
        Ok(Self {
            result,
            cancelled,
            input: Vec::new(),
            input_bytes: 0,
        })
    }

    pub(super) fn try_result(&self) -> Option<StartResult> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some((None, Err(io::ErrorKind::BrokenPipe.into())))
            }
        }
    }

    pub(super) fn queue_input(&mut self, input: ChildInput) -> io::Result<()> {
        let bytes = std::mem::size_of::<ChildInput>()
            + match &input {
                ChildInput::Paste(text) => text.len(),
                _ => 0,
            };
        if bytes > MAX_PENDING_INPUT_BYTES - self.input_bytes {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.input.push(input);
        self.input_bytes += bytes;
        Ok(())
    }
}

impl Drop for PendingStart {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

pub(super) fn pty_config(
    platform: &dyn Platform,
    username: &str,
    accent: ratatui::style::Color,
    shell: SystemCommandShell,
    directory: Option<&Path>,
    external: Option<&ExternalTerminalLaunch>,
    size: (u16, u16),
) -> io::Result<(PtyConfig, Option<EmbeddedPrompt>)> {
    let program = match external {
        Some(launch) => launch.program.clone(),
        None => std::env::current_exe()?,
    };
    let mut config = PtyConfig::new(program);
    config.columns = size.0;
    config.rows = size.1;
    let prompt = if let Some(external) = external {
        config.args = external.args.iter().map(Into::into).collect();
        None
    } else {
        config.args = vec!["repl".into(), "--embedded".into()];
        config.env = vec![
            ("TUNDRA_COMMAND_LINE_USERNAME".into(), username.into()),
            (
                "TUNDRA_COMMAND_LINE_SHELL".into(),
                shell.program().unwrap_or_default().into(),
            ),
            (
                "TUNDRA_COMMAND_LINE_ACCENT".into(),
                terminal_runtime::ansi_foreground(accent).into(),
            ),
            (
                "TUNDRA_COMMAND_LINE_STARTUP_HINT".into(),
                ui::terminal_safe_text(&i18n::tr!("shell-command-line-startup-hint"))
                    .into_owned()
                    .into(),
            ),
            (
                crate::cli::COMMAND_LINE_LANGUAGE_ENV.into(),
                i18n::current_snapshot().code().into(),
            ),
        ];
        if let Some((key, value)) = platform::LaunchOptions::current().child_environment() {
            config.env.push((key.into(), value.into()));
        }
        #[cfg(target_os = "linux")]
        if let Some(worker) = crate::process_host::WorkerConnection::current()
            && matches!(worker.worker().role, workspace_protocol::WorkerRole::App(_))
        {
            config.env.push(worker.embedded_cli_resource_environment()?);
        }
        let mut builder = tempfile::Builder::new();
        builder.prefix("tundra-command-line-");
        #[cfg(unix)]
        let file = if let Some(directory) = crate::process_host::WorkerConnection::current()
            .and_then(|worker| worker.private_directory())
        {
            builder.tempfile_in(directory)?
        } else {
            builder.tempfile()?
        };
        #[cfg(not(unix))]
        let file = builder.tempfile()?;
        config.env.push((
            crate::cli::lifecycle::REQUEST_ENV.into(),
            file.path().as_os_str().to_owned(),
        ));
        Some(EmbeddedPrompt::new(file.into_temp_path(), &mut config)?)
    };
    if let Some(directory) = directory {
        config.cwd = Some(directory.to_path_buf());
    } else {
        let directories = if platform::LaunchOptions::current().user.is_some() {
            platform.user_dirs()
        } else {
            platform.user_dirs_for_user(username)
        }
        .map_err(io::Error::other)?;
        let documents = directories.documents();
        if documents.is_dir() {
            config.cwd = Some(documents.to_path_buf());
        }
    }
    Ok((config, prompt))
}
