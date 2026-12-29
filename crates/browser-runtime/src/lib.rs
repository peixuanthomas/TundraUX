//! Supervises an independent, pipe-only Chromium instance for a browser window.
mod downloads;
mod page;
mod pipe;
mod session;
mod types;

pub use pipe::{probe, probe_with_cancellation};
pub use types::*;

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use watchdog::{AppWatchdog, ManagedThreadHandle, TaskId, TaskSpec, ThreadCancellation};

pub struct Browser {
    worker: Option<ManagedThreadHandle<()>>,
    commands: mpsc::SyncSender<(u64, Command)>,
    document: AtomicU64,
    events: Events,
}

enum Source {
    Browser {
        profile: PathBuf,
        downloads: PathBuf,
    },
    Html(PathBuf),
}

pub fn is_html_path(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        tundra_sdk::associations::HTML_EXTENSIONS
            .iter()
            .any(|suffix| ext.eq_ignore_ascii_case(suffix))
    })
}

impl Browser {
    /// Both directories are private to this UX user. The profile survives normal shutdown.
    pub fn start(
        watchdog: &AppWatchdog,
        executable: PathBuf,
        profile: PathBuf,
        downloads: PathBuf,
        region: Region,
    ) -> io::Result<Self> {
        Self::spawn(
            watchdog,
            executable,
            Source::Browser { profile, downloads },
            region,
        )
    }

    /// Open one local document in a disposable Chromium profile.
    pub fn open_html(
        watchdog: &AppWatchdog,
        executable: PathBuf,
        path: PathBuf,
        region: Region,
    ) -> io::Result<Self> {
        if !path.is_absolute() || !is_html_path(&path) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Self::spawn(watchdog, executable, Source::Html(path), region)
    }

    fn spawn(
        watchdog: &AppWatchdog,
        executable: PathBuf,
        source: Source,
        mut region: Region,
    ) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let (commands, receiver) = mpsc::sync_channel(128);
        let events = Events::default();
        let output = events.clone();
        let group = watchdog.task_group("browser");
        group.reap_finished();
        let id = TaskId::new(format!("engine-{}", NEXT.fetch_add(1, Ordering::Relaxed)))
            .map_err(io::Error::other)?;
        let worker = group
            .spawn_thread_with_cancellation(TaskSpec::one_shot(id), move |cancel| {
                let result = run(
                    &executable,
                    &source,
                    &mut region,
                    &receiver,
                    &output,
                    &cancel,
                );
                if let Err(error) = result
                    && !cancel.is_cancelled()
                {
                    output.push(Event::Error(format!("CHROMIUM_{:?}", error.kind())));
                }
                output.push(Event::Closed);
            })
            .map_err(io::Error::other)?;
        Ok(Self {
            worker: Some(worker),
            commands,
            document: AtomicU64::new(0),
            events,
        })
    }

    pub fn send(&self, command: Command) -> io::Result<()> {
        let document = self.document.load(Ordering::Acquire);
        self.commands
            .try_send((document, command))
            .map_err(|error| match error {
                mpsc::TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
                mpsc::TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
            })
    }

    pub fn try_recv(&self) -> Option<Event> {
        let (document, event) = self
            .events
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()?;
        if document != 0 {
            self.document.store(document, Ordering::Release);
        }
        Some(event)
    }

    /// Wait for Chromium to release its executable and user data before an install change.
    pub fn shutdown(mut self) {
        if let Some(worker) = self.worker.take() {
            worker.cancel();
            let _ = worker.join();
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
    }
}

fn run(
    executable: &Path,
    source: &Source,
    region: &mut Region,
    commands: &mpsc::Receiver<(u64, Command)>,
    events: &Events,
    cancel: &ThreadCancellation,
) -> io::Result<()> {
    let mut serial = 0;
    let (profile, downloads) = match source {
        Source::Browser { profile, downloads } => (profile, downloads),
        Source::Html(path) => {
            if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
                events.push(Event::Error("FILE_MISSING".into()));
                return Ok(());
            }
            let url = url::Url::from_file_path(path).map_err(|_| io::ErrorKind::InvalidInput)?;
            let profile = private_dir(&std::env::temp_dir())?;
            let pipe =
                pipe::Pipe::open(executable, profile.path(), region, || cancel.is_cancelled())?;
            let mut session = session::Session::new(
                pipe,
                profile.path(),
                events,
                &mut serial,
                region,
                Some(url.as_str()),
            )?;
            session.run(commands, cancel)?;
            return Ok(());
        }
    };
    let user_data = profile.join("chromium");
    let mut directory = fs::DirBuilder::new();
    directory.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        directory.mode(0o700);
    }
    for root in [profile, downloads] {
        platform::validate_no_follow_path(root, false).map_err(io::Error::other)?;
        directory.create(root)?;
        platform::validate_no_follow_path(root, true).map_err(io::Error::other)?;
    }
    loop {
        directory.create(&user_data)?;
        platform::validate_no_follow_path(&user_data, true).map_err(io::Error::other)?;
        clear_engine_session(&user_data)?;
        let temporary = private_dir(downloads)?;
        let pipe = pipe::Pipe::open(executable, &user_data, region, || cancel.is_cancelled())?;
        let mut session =
            session::Session::new(pipe, temporary.path(), events, &mut serial, region, None)?;
        if !session.run(commands, cancel)? {
            return Ok(());
        }
        drop(session);
        clear_site_data(profile)?;
        events.push(Event::SiteDataCleared);
    }
}

fn clear_engine_session(user_data: &Path) -> io::Result<()> {
    // Brave otherwise restores its own windows alongside our explicit startup page.
    let sessions = user_data.join("Default/Sessions");
    platform::validate_no_follow_path(&sessions, false).map_err(io::Error::other)?;
    if !sessions.try_exists()? {
        return Ok(());
    }
    for entry in fs::read_dir(sessions)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(id) = name.to_str().and_then(|s| s.strip_prefix("Session_"))
            && id.parse::<u64>().is_ok()
            && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Clear the private site directory only after Chromium has stopped using the profile.
pub fn clear_site_data(profile: &Path) -> io::Result<()> {
    let user_data = profile.join("chromium");
    platform::validate_no_follow_path(&user_data, false).map_err(io::Error::other)?;
    if !user_data.try_exists()? {
        return Ok(());
    }
    if !user_data.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let old = private_dir(profile)?;
    fs::rename(&user_data, old.path().join("old"))?;
    old.close()
}

fn private_dir(parent: &Path) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("tundra-browser-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(parent)
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<VecDeque<(u64, Event)>>>);

impl Events {
    fn push(&self, value: Event) {
        self.publish(0, value)
    }

    fn publish(&self, document: u64, value: Event) {
        let mut queue = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // A stalled terminal needs the latest page, pixels and progress, never a frame backlog.
        queue.retain(|(generation, previous)| match (previous, &value) {
            (Event::Frame(_), Event::Page(_)) if *generation != document => false,
            (Event::Frame(_), Event::Frame(_))
            | (Event::Page(_), Event::Page(_))
            | (Event::Tabs { .. }, Event::Tabs { .. })
            | (Event::Error(_), Event::Error(_)) => false,
            (Event::Download(a), Event::Download(b)) => a.id != b.id,
            _ => true,
        });
        if queue.len() >= 128 {
            queue.pop_front();
        }
        // A static site may send just one image. Its page must arrive before that image.
        if matches!(value, Event::Page(_))
            && let Some(index) = queue.iter().position(|(_, e)| matches!(e, Event::Frame(_)))
        {
            queue.insert(index, (document, value));
        } else {
            queue.push_back((document, value));
        }
        drop(queue);
        platform::task_events::notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_only_removes_private_window_records() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().canonicalize().unwrap();
        clear_engine_session(&profile).unwrap();
        let sessions = profile.join("Default/Sessions");
        fs::create_dir_all(&sessions).unwrap();
        let cookies = profile.join("Default/Cookies");
        fs::write(&cookies, b"site").unwrap();
        for name in ["Session_123", "Session_456", "Session_notes", "Tabs_123"] {
            fs::write(sessions.join(name), b"data").unwrap();
        }
        clear_engine_session(&profile).unwrap();
        assert!(!sessions.join("Session_123").exists());
        assert!(!sessions.join("Session_456").exists());
        assert!(sessions.join("Session_notes").exists());
        assert!(sessions.join("Tabs_123").exists());
        assert_eq!(fs::read(cookies).unwrap(), b"site");
        #[cfg(unix)]
        {
            let other = profile.join("other");
            fs::create_dir(&other).unwrap();
            std::os::unix::fs::symlink(profile.join("Default"), other.join("Default")).unwrap();
            assert!(clear_engine_session(&other).is_err());
        }
    }

    #[test]
    fn clearing_sites_preserves_downloads_and_refuses_unexpected_files() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().canonicalize().unwrap();
        let data = profile.join("chromium");
        let downloads = profile.join("downloads");
        fs::create_dir(&downloads).unwrap();
        fs::create_dir(&data).unwrap();
        fs::write(data.join("cookies"), b"private").unwrap();
        clear_site_data(&profile).unwrap();
        assert!(!data.exists());
        assert!(downloads.exists());
        clear_site_data(&profile).unwrap();
        fs::write(&data, b"unexpected").unwrap();
        assert!(clear_site_data(&profile).is_err());
        assert_eq!(fs::read(data).unwrap(), b"unexpected");
    }

    #[test]
    fn proportionally_larger_terminals_share_a_capped_viewport() {
        for size in [(2240, 1120), (2560, 1280), (1920, 960)] {
            assert_eq!(viewport_size(size.0, size.1), (1920, 960));
        }
        assert_eq!(viewport_size(800, 2400), (400, 1200));
        assert_eq!(viewport_size(640, 480), (640, 480));
        assert_eq!(viewport_size(0, 480), (0, 0));
    }

    #[test]
    fn coalesced_page_precedes_pixels_and_new_document_drops_old_frame() {
        let events = Events::default();
        for id in 1..5 {
            events.publish(
                1,
                Event::Frame(Frame {
                    id,
                    tab: 1,
                    width: 1,
                    height: 1,
                    rgba: Arc::from(*b"test"),
                    jpeg: None,
                }),
            );
            events.publish(
                1,
                Event::Page(Page {
                    tab: 1,
                    ..Page::default()
                }),
            );
        }
        {
            let queue = events.0.lock().unwrap();
            assert_eq!(queue.len(), 2);
            assert!(matches!(&queue[0].1, Event::Page(p) if p.tab == 1));
            assert!(matches!(&queue[1].1, Event::Frame(v) if v.id == 4));
        }
        events.publish(
            2,
            Event::Page(Page {
                tab: 2,
                ..Page::default()
            }),
        );
        let queue = events.0.lock().unwrap();
        assert_eq!(queue.len(), 1);
        assert!(matches!(&queue[0].1, Event::Page(p) if p.tab == 2));
    }

    #[test]
    fn command_and_frame_debug_do_not_expose_input_or_pixels() {
        let command = Command::SetValue {
            id: 2,
            value: "secret".into(),
        };
        assert!(!format!("{command:?}").contains("secret"));
        let frame = Frame {
            id: 1,
            tab: 1,
            width: 1,
            height: 1,
            rgba: Arc::from([215; 4]),
            jpeg: None,
        };
        assert!(!format!("{frame:?}").contains("215"));
    }
}
