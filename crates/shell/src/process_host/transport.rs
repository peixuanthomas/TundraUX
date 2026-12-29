use super::event_loop;
use crate::session::{AppToShell, ShellToApp};
use platform::shell_control::AsyncLocalConnection;
use serde::{Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;
use workspace_protocol::transport::{encode_message, read_payload};
use workspace_protocol::{CellFrameCache, SupervisorToWorker, WindowFrame, WorkerToSupervisor};

pub(crate) const MAX_MESSAGES: usize = 256;
pub(crate) const MAX_CONTROL_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const RESERVED_MESSAGES: usize = 8;
pub(crate) const RESERVED_BYTES: usize = 64 * 1024;

#[derive(Default)]
struct RecentPreviewImages {
    entries: VecDeque<(u64, Arc<[u8]>)>,
    bytes: usize,
}

impl RecentPreviewImages {
    fn get(&self, id: u64) -> Option<&Arc<[u8]>> {
        self.entries
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, rgba)| rgba)
    }

    fn remember(&mut self, id: u64, rgba: &Arc<[u8]>) {
        const BYTE_LIMIT: usize = 32 * 1024 * 1024;
        if let Some(index) = self.entries.iter().position(|(key, _)| *key == id) {
            let existing = self.entries.remove(index).unwrap();
            self.entries.push_back(existing);
            return;
        }
        if rgba.is_empty() || rgba.len() > BYTE_LIMIT {
            return;
        }
        while self.bytes + rgba.len() > BYTE_LIMIT || self.entries.len() >= 128 {
            self.bytes -= self.entries.pop_front().unwrap().1.len();
        }
        self.bytes += rgba.len();
        self.entries.push_back((id, rgba.clone()));
    }
}

pub trait Message: Serialize + DeserializeOwned + Clone + Send + 'static {
    const DISCARD_ON_LOCAL_DISCONNECT: bool = false;

    fn frame(&self) -> Option<&WindowFrame> {
        None
    }
    fn frame_mut(&mut self) -> Option<&mut WindowFrame> {
        None
    }
    fn resident_bytes(&self) -> usize {
        size_of_val(self)
    }
    fn reserved(&self) -> bool {
        false
    }
}

// Count the encoded payload and dynamic collection storage against the queue budget.
fn payload_bytes(value: &impl Serialize) -> usize {
    serde_json::to_value(value).map_or(MAX_CONTROL_BYTES, |value| value_bytes(&value))
}

fn value_bytes(value: &serde_json::Value) -> usize {
    size_of_val(value)
        + match value {
            serde_json::Value::String(text) => text.capacity(),
            serde_json::Value::Array(values) => values.iter().map(value_bytes).sum(),
            serde_json::Value::Object(values) => values
                .iter()
                .map(|(key, value)| {
                    key.capacity()
                        + size_of::<String>()
                        + 3 * size_of::<usize>()
                        + value_bytes(value)
                })
                .sum(),
            _ => 0,
        }
}

fn browser_status_bytes(status: &tundra_sdk::web::Status) -> usize {
    [
        &status.engine.installed,
        &status.engine.available,
        &status.error,
    ]
    .into_iter()
    .flatten()
    .map(String::capacity)
    .sum()
}

impl Message for ShellToApp {
    // Forced close invalidates queued input. The other direction still carries final replies.
    const DISCARD_ON_LOCAL_DISCONNECT: bool = true;

    fn reserved(&self) -> bool {
        matches!(
            self,
            Self::RequestClose | Self::CancelPointer { .. } | Self::InputFence { .. }
        )
    }
    fn resident_bytes(&self) -> usize {
        size_of_val(self)
            + match self {
                Self::Input { event, .. } => value_bytes(event),
                Self::Init(init) => {
                    payload_bytes(&init.launch)
                        + init.profile.as_ref().map_or(0, value_bytes)
                        + init
                            .language
                            .as_ref()
                            .map_or(0, |language| value_bytes(language))
                }
                Self::TaskAction { id, .. } => id.capacity(),
                Self::OpenUrl(url) => url.capacity(),
                Self::BrowserStatus(Some(status)) => browser_status_bytes(status),
                Self::OpenMusic(paths) | Self::OpenVideo(paths) => paths
                    .iter()
                    .map(|p| size_of_val(p) + p.0.as_os_str().len())
                    .sum(),
                Self::DismissNotificationReports { ids } => ids.capacity() * size_of::<u64>(),
                Self::TaskCatalog { ids } => ids
                    .iter()
                    .map(|id| size_of::<String>() + id.capacity())
                    .sum(),
                _ => 0,
            }
    }
}
impl Message for WorkerToSupervisor {
    fn reserved(&self) -> bool {
        matches!(
            self,
            Self::ForceKill { .. } | Self::Finished(_) | Self::Exiting { .. } | Self::AppClosing
        )
    }
    fn resident_bytes(&self) -> usize {
        use workspace_protocol::{DesktopOperation, ShellCompletion};
        size_of_val(self)
            + match self {
                Self::SpawnApp { application, .. } => application.capacity(),
                Self::LaunchDesktop { operation, .. } => match operation {
                    DesktopOperation::OpenPath { path } => path.0.as_os_str().len(),
                    DesktopOperation::OpenWith { path, application } => {
                        path.0.as_os_str().len() + application.0.as_os_str().len()
                    }
                    DesktopOperation::OpenUri { uri } => uri.capacity(),
                },
                Self::Finished(ShellCompletion::UpdatePrepared(path)) => path.as_os_str().len(),
                _ => 0,
            }
    }
}
impl Message for SupervisorToWorker {
    fn reserved(&self) -> bool {
        matches!(self, Self::Close | Self::Exit | Self::Ping { .. })
    }
    fn resident_bytes(&self) -> usize {
        size_of_val(self)
            + match self {
                Self::AppStarted { endpoint, .. } | Self::ServicesStarted { endpoint, .. } => {
                    endpoint.capacity()
                }
                Self::CleanupError { error, .. } => error.capacity(),
                Self::DesktopLaunched { error, .. } => error.as_ref().map_or(0, String::capacity),
                _ => 0,
            }
    }
}
impl Message for AppToShell {
    fn resident_bytes(&self) -> usize {
        if self.frame().is_some() {
            return 0;
        }
        size_of_val(self)
            + match self {
                Self::TaskAction { id, .. } | Self::LaunchFailed(id) => id.capacity(),
                Self::OpenApp(request) => payload_bytes(request),
                Self::NotificationReport(report) => payload_bytes(report),
                Self::MusicPlayback(Some(music)) => music.title.capacity(),
                Self::BrowserStatus(status) => browser_status_bytes(status),
                Self::Status(status) => status
                    .task_ids
                    .iter()
                    .map(|id| size_of::<String>() + id.capacity())
                    .sum(),
                Self::ShellAction(workspace_protocol::ShellAction::LanguageReloaded { code }) => {
                    code.capacity()
                }
                Self::ShellAction(workspace_protocol::ShellAction::UpdatePrepared(path)) => {
                    path.as_os_str().len()
                }
                Self::ShellAction(workspace_protocol::ShellAction::AutomationChanged(commit)) => {
                    commit
                        .authorization_session
                        .as_ref()
                        .map_or(0, String::capacity)
                }
                _ => 0,
            }
    }
    fn frame(&self) -> Option<&WindowFrame> {
        if let Self::Frame(frame) = self {
            Some(frame)
        } else {
            None
        }
    }
    fn frame_mut(&mut self) -> Option<&mut WindowFrame> {
        if let Self::Frame(frame) = self {
            Some(frame)
        } else {
            None
        }
    }
}

struct State<M> {
    messages: VecDeque<M>,
    in_flight: bool,
    error: Option<(io::ErrorKind, String)>,
    bytes: usize,
}

struct Queue<M> {
    state: Mutex<State<M>>,
    available: Notify,
    space: Notify,
    budget: usize,
}

impl<M: Message> Queue<M> {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                messages: VecDeque::new(),
                in_flight: false,
                error: None,
                bytes: 0,
            }),
            available: Notify::new(),
            space: Notify::new(),
            budget: limit.min(MAX_CONTROL_BYTES),
        })
    }

    fn push(&self, mut message: M) -> Result<(), (io::Error, M)> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some((kind, error)) = &state.error {
            return Err((io::Error::new(*kind, error.clone()), message));
        }
        let bytes = message.resident_bytes();
        let budget = if message.reserved() {
            self.budget
        } else {
            self.budget
                .saturating_sub(RESERVED_BYTES.min(self.budget / 8))
        };
        if bytes > budget {
            return Err((io::ErrorKind::InvalidInput.into(), message));
        }
        if bytes > budget.saturating_sub(state.bytes) {
            return Err((io::ErrorKind::WouldBlock.into(), message));
        }
        if let Some(frame) = message.frame_mut() {
            if let Some(index) = state
                .messages
                .iter()
                .position(|message| message.frame().is_some())
            {
                let mut previous = state.messages.remove(index).expect("pending frame");
                if let Some(previous) = previous.frame_mut() {
                    if frame.startup_timings.is_none() {
                        frame.startup_timings = previous.startup_timings.take();
                    }
                }
            }
        } else if state
            .messages
            .iter()
            .filter(|message| message.frame().is_none())
            .count()
            >= if message.reserved() {
                MAX_MESSAGES
            } else {
                MAX_MESSAGES - RESERVED_MESSAGES
            }
        {
            return Err((io::ErrorKind::WouldBlock.into(), message));
        }
        state.messages.push_back(message);
        state.bytes += bytes;
        drop(state);
        self.available.notify_one();
        Ok(())
    }

    fn fail(&self, error: &io::Error) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .error = Some((error.kind(), error.to_string()));
        self.available.notify_one();
        self.space.notify_one();
        event_loop::wake();
    }

    async fn next(&self) -> io::Result<M> {
        loop {
            let available = self.available.notified();
            {
                let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
                if let Some(message) = state.messages.pop_front() {
                    state.bytes -= message.resident_bytes();
                    state.in_flight = true;
                    self.space.notify_one();
                    return Ok(message);
                }
                if let Some((kind, error)) = &state.error {
                    return Err(io::Error::new(*kind, error.clone()));
                }
            }
            available.await;
        }
    }

    fn complete(&self) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .in_flight = false;
        event_loop::wake();
    }
}

/// Each direction has a bounded reliable control queue and one replaceable complete frame.
pub struct Connection<Send: Message, Receive: Message> {
    outgoing: Arc<Queue<Send>>,
    incoming: Arc<Queue<Receive>>,
    socket_tasks: Option<[watchdog::OwnedTask<()>; 2]>,
}

impl<Send: Message, Receive: Message> Connection<Send, Receive> {
    /// Local views pass owned messages through the same bounded queues, without codecs or sockets.
    pub(crate) fn local_pair() -> (Self, Connection<Receive, Send>) {
        let incoming = Queue::new(MAX_CONTROL_BYTES);
        let outgoing = Queue::new(MAX_CONTROL_BYTES);
        let local = Self {
            incoming: incoming.clone(),
            outgoing: outgoing.clone(),
            socket_tasks: None,
        };
        let peer = Connection {
            incoming: outgoing,
            outgoing: incoming,
            socket_tasks: None,
        };
        (local, peer)
    }

    pub fn new(stream: AsyncLocalConnection, limit: usize) -> Self {
        let outgoing = Queue::<Send>::new(limit);
        let incoming = Queue::<Receive>::new(limit);
        let (mut reader, mut writer) = stream.split();
        let send = outgoing.clone();
        let receive = incoming.clone();
        let write_task =
            watchdog::OwnedTask::spawn_on(event_loop::runtime().handle(), async move {
                let result = async {
                    let mut images = HashSet::new();
                    let mut recent = RecentPreviewImages::default();
                    let mut cells = CellFrameCache::default();
                    loop {
                        let message = send.next().await?;
                        let bytes;
                        (bytes, images, recent, cells) = event_loop::codec(move || {
                            let mut message = message;
                            let next_images = message.frame_mut().map(|frame| {
                                cells.prepare(frame);
                                let mut next = HashSet::new();
                                for image in &mut frame.images {
                                    let first = next.insert(image.image_id);
                                    let known = !first
                                        || images.contains(&image.image_id)
                                        || (image.rows.is_some()
                                            && recent.get(image.image_id).is_some());
                                    if first && image.rows.is_some() {
                                        recent.remember(image.image_id, &image.rgba);
                                    }
                                    if known {
                                        image.rgba = Arc::default();
                                    }
                                }
                                next
                            });
                            let bytes = encode_message(&message, limit)?;
                            Ok((bytes, next_images.unwrap_or(images), recent, cells))
                        })
                        .await?;
                        writer.write_all(&bytes).await?;
                        send.complete();
                    }
                    #[allow(unreachable_code)]
                    Ok::<(), io::Error>(())
                }
                .await;
                if let Err(error) = result {
                    send.fail(&error);
                    receive.fail(&error);
                }
            });
        let send = outgoing.clone();
        let receive = incoming.clone();
        let read_task = watchdog::OwnedTask::spawn_on(event_loop::runtime().handle(), async move {
            let result = async {
                let mut assets = BTreeMap::<u64, Arc<[u8]>>::new();
                let mut recent = RecentPreviewImages::default();
                let mut cells = CellFrameCache::default();
                let mut sequence = 0;
                loop {
                    let payload = read_payload(&mut reader, limit).await?;
                    let mut message;
                    (message, assets, recent, cells) = event_loop::codec(move || {
                        let mut message: Receive = serde_json::from_slice(&payload)
                            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                        if let Some(frame) = message.frame_mut() {
                            cells.restore(frame)?;
                            let mut next = BTreeMap::new();
                            let mut bytes = 0;
                            for image in &mut frame.images {
                                if image.rgba.is_empty() {
                                    image.rgba = next
                                        .get(&image.image_id)
                                        .or_else(|| assets.get(&image.image_id))
                                        .or_else(|| recent.get(image.image_id))
                                        .cloned()
                                        .ok_or_else(|| {
                                            io::Error::new(
                                                io::ErrorKind::InvalidData,
                                                "missing frame image",
                                            )
                                        })?;
                                }
                                if image.rgba.len() as u64
                                    != u64::from(image.width) * u64::from(image.height) * 4
                                {
                                    return Err(io::ErrorKind::InvalidData.into());
                                }
                                if !next.contains_key(&image.image_id) {
                                    bytes += image.rgba.len();
                                    if bytes > workspace_protocol::MAX_IMAGE_BYTES {
                                        return Err(io::ErrorKind::InvalidData.into());
                                    }
                                    next.insert(image.image_id, image.rgba.clone());
                                    if image.rows.is_some() {
                                        recent.remember(image.image_id, &image.rgba);
                                    }
                                }
                            }
                            assets = next;
                        }
                        Ok((message, assets, recent, cells))
                    })
                    .await?;
                    if let Some(frame) = message.frame() {
                        if frame.sequence <= sequence {
                            continue;
                        }
                        sequence = frame.sequence;
                    }
                    loop {
                        let space = receive.space.notified();
                        match receive.push(message) {
                            Ok(()) => break,
                            Err((error, returned)) if error.kind() == io::ErrorKind::WouldBlock => {
                                message = returned;
                                space.await;
                            }
                            Err((error, _)) => return Err(error),
                        }
                    }
                    event_loop::wake();
                }
                #[allow(unreachable_code)]
                Ok::<(), io::Error>(())
            }
            .await;
            if let Err(error) = result {
                send.fail(&error);
                receive.fail(&error);
            }
        });
        Self {
            outgoing,
            incoming,
            socket_tasks: Some([write_task, read_task]),
        }
    }

    pub fn queue(&mut self, message: &Send) -> io::Result<()> {
        self.queue_owned(message.clone())
    }

    pub fn queue_owned(&mut self, message: Send) -> io::Result<()> {
        self.try_queue_owned(message).map_err(|(error, _)| error)
    }

    pub fn try_queue_owned(&mut self, message: Send) -> Result<(), (io::Error, Send)> {
        self.outgoing.push(message)?;
        if self.socket_tasks.is_none() {
            event_loop::wake();
        }
        Ok(())
    }

    pub fn pending_write(&self) -> bool {
        let state = self
            .outgoing
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.in_flight || !state.messages.is_empty()
    }

    pub(crate) fn write_backpressured(&self) -> bool {
        let state = self
            .outgoing
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.bytes >= self.outgoing.budget / 2 || state.messages.len() >= MAX_MESSAGES / 2
    }

    pub(crate) fn local_input_closed(&self) -> bool {
        Receive::DISCARD_ON_LOCAL_DISCONNECT
            && self.socket_tasks.is_none()
            && self
                .incoming
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .error
                .is_some()
    }

    pub fn poll(&mut self) -> io::Result<Vec<Receive>> {
        let mut state = self
            .incoming
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some((kind, error)) = &state.error
            && (state.messages.is_empty()
                || (self.socket_tasks.is_none() && Receive::DISCARD_ON_LOCAL_DISCONNECT))
        {
            return Err(io::Error::new(*kind, error.clone()));
        }
        let messages: Vec<_> = state.messages.drain(..).collect();
        state.bytes = 0;
        drop(state);
        self.incoming.space.notify_one();
        if self.socket_tasks.is_none() && !messages.is_empty() {
            event_loop::wake();
        }
        Ok(messages)
    }
}

impl<Send: Message, Receive: Message> Drop for Connection<Send, Receive> {
    fn drop(&mut self) {
        if let Some(tasks) = &self.socket_tasks {
            for task in tasks {
                task.abort();
            }
        } else {
            let error = io::ErrorKind::BrokenPipe.into();
            self.outgoing.fail(&error);
            self.incoming.fail(&error);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/process_host/transport_tests.rs"]
mod tests;
