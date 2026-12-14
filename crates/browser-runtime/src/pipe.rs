use crate::Region;
use platform::{ManagedChild, ManagedCommand};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{self, PipeReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_MESSAGE: usize = 12 * 1024 * 1024;
const MAX_PENDING: usize = 2 * 1024 * 1024;
const STARTUP_LIMIT: Duration = Duration::from_secs(15);

// Each engine install gets its own directory. Reuse its probe across browser windows.
static PROBED_AGENT: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// Chromium uses a pair of private pipes with NUL-delimited UTF-8 JSON.
pub(crate) struct Pipe {
    child: ManagedChild,
    input: PipeReader,
    output: PipeWriter,
    incoming: Vec<u8>,
    start: usize,
    search: usize,
    discarding: bool,
    outgoing: Vec<u8>,
    sent: usize,
    next_id: u64,
}

pub fn probe(executable: &Path) -> io::Result<()> {
    probe_with_cancellation(executable, || false)
}

pub fn probe_with_cancellation(executable: &Path, cancelled: impl Fn() -> bool) -> io::Result<()> {
    probe_user_agent(executable, cancelled).map(drop)
}

fn probe_user_agent(executable: &Path, cancelled: impl Fn() -> bool) -> io::Result<String> {
    let profile = crate::private_dir(&std::env::temp_dir())?;
    let (_, version) = Pipe::launch(executable, profile.path(), None, cancelled)?;
    let agent = version["userAgent"]
        .as_str()
        .ok_or(io::ErrorKind::InvalidData)?;
    let agent = agent.replacen("HeadlessChrome/", "Chrome/", 1);
    *PROBED_AGENT.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((executable.to_owned(), agent.clone()));
    Ok(agent)
}

impl Pipe {
    pub(crate) fn open(
        executable: &Path,
        profile: &Path,
        region: &Region,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<Self> {
        // New tabs can request a video page before we have attached to them.
        let cached = PROBED_AGENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let agent = match cached {
            Some((path, agent)) if path == executable => agent,
            _ => probe_user_agent(executable, &cancelled)?,
        };
        Self::launch(executable, profile, Some((&agent, region)), cancelled).map(|(pipe, _)| pipe)
    }

    fn launch(
        executable: &Path,
        profile: &Path,
        interactive: Option<(&str, &Region)>,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<(Self, Value)> {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let (browser_in, output) = io::pipe()?;
        let (input, browser_out) = io::pipe()?;
        let mut user_data = OsString::from("--user-data-dir=");
        user_data.push(profile);
        let mut cmd = Command::new(executable);
        cmd.arg(user_data)
            .args([
                "--headless",
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some((agent, region)) = interactive {
            // Headless renders into the terminal, but the user controls the browser.
            cmd.arg("--disable-blink-features=AutomationControlled")
                .arg(format!("--lang={}", region.language))
                .arg(format!("--accept-lang={}", region.language))
                .env("TZ", &region.timezone)
                .arg(format!("--user-agent={agent}"));
        } else {
            cmd.arg("--disable-background-networking");
        }
        #[cfg(target_os = "linux")]
        // Chromium's Linux environment proxy settings use the lower-case spellings.
        for key in ["http_proxy", "https_proxy", "all_proxy", "no_proxy"] {
            if std::env::var_os(key).is_none()
                && let Some(value) = std::env::var_os(key.to_ascii_uppercase())
            {
                cmd.env(key, value);
            }
        }
        #[cfg(windows)]
        static SPAWN: Mutex<()> = Mutex::new(());
        #[cfg(windows)]
        let launch = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        configure(&mut cmd, &browser_in, &browser_out, &input, &output)?;
        cmd.arg("about:blank");
        let child = cmd.spawn_managed()?;
        drop((cmd, browser_in, browser_out));
        #[cfg(windows)]
        drop(launch);
        let mut pipe = Self {
            child,
            input,
            output,
            incoming: Vec::new(),
            start: 0,
            search: 0,
            discarding: false,
            outgoing: Vec::new(),
            sent: 0,
            next_id: 0,
        };
        let limit = Instant::now() + STARTUP_LIMIT;
        let mut call = |session: &str, method: &str, params| -> io::Result<Value> {
            let id = pipe.send(session, method, params)?;
            while Instant::now() < limit && !cancelled() {
                pipe.flush()?;
                if let Some(mut response) = pipe.read()? {
                    if response["id"] == id {
                        return Ok(response["result"].take());
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            Err(if cancelled() {
                io::ErrorKind::Interrupted
            } else {
                io::ErrorKind::TimedOut
            }
            .into())
        };
        let version = call("", "Browser.getVersion", json!({}))?;
        if !version["protocolVersion"].is_string() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if interactive.is_none() {
            // The browser process can reply even if the sandbox prevents a renderer starting.
            let target = call("", "Target.createTarget", json!({"url":"about:blank"}))?;
            let tab = call(
                "",
                "Target.attachToTarget",
                json!({
                    "targetId":target["targetId"], "flatten":true
                }),
            )?;
            let session = tab["sessionId"]
                .as_str()
                .ok_or(io::ErrorKind::InvalidData)?;
            let result = call(
                session,
                "Runtime.evaluate",
                json!({
                    "expression":"document.location.protocol", "returnByValue":true
                }),
            )?;
            if result["result"]["value"] != "about:" {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        Ok((pipe, version))
    }

    pub(crate) fn send(&mut self, session: &str, method: &str, params: Value) -> io::Result<u64> {
        self.next_id += 1;
        let mut message = json!({"id":self.next_id, "method":method, "params":params});
        if !session.is_empty() {
            message["sessionId"] = Value::from(session);
        }
        let bytes = serde_json::to_vec(&message)?;
        if bytes.len() + self.outgoing.len() > MAX_PENDING {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.outgoing.extend_from_slice(&bytes);
        self.outgoing.push(0);
        self.flush()?;
        Ok(self.next_id)
    }

    pub(crate) fn flush(&mut self) -> io::Result<()> {
        while self.sent < self.outgoing.len() {
            match self.output.write(&self.outgoing[self.sent..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => self.sent += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e),
            }
        }
        self.outgoing.clear();
        self.sent = 0;
        Ok(())
    }

    pub(crate) fn reading_message(&self) -> bool {
        self.start < self.incoming.len() || self.discarding
    }

    pub(crate) fn read(&mut self) -> io::Result<Option<Value>> {
        let mut buffer = [0; 64 * 1024];
        loop {
            if let Some(end) = self.incoming[self.search..].iter().position(|b| *b == 0) {
                let end = self.search + end;
                let value = if self.discarding || end - self.start > MAX_MESSAGE {
                    self.discarding = false;
                    Value::Null
                } else {
                    serde_json::from_slice(&self.incoming[self.start..end])?
                };
                self.start = end + 1;
                self.search = self.start;
                if self.start == self.incoming.len() {
                    self.start = 0;
                    self.search = 0;
                    self.incoming.clear();
                }
                return Ok(Some(value));
            }
            if self.start > 0 {
                self.incoming.drain(..self.start);
                self.start = 0;
            }
            self.search = self.incoming.len();
            if self.discarding || self.search > MAX_MESSAGE {
                // Resynchronize at the next message boundary without retaining a huge tree.
                self.discarding = true;
                self.incoming.clear();
                self.search = 0;
            }
            #[cfg(windows)]
            if !readable(&self.input)? {
                return Ok(None);
            }
            match self.input.read(&mut buffer) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.incoming.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        if self.send("", "Browser.close", json!({})).is_ok() {
            let limit = Instant::now() + Duration::from_millis(850);
            while Instant::now() < limit && matches!(self.child.try_wait(), Ok(None)) {
                let _ = self.flush();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // ManagedChild also stops the group or job when normal shutdown stalls.
    }
}

#[cfg(unix)]
fn configure(
    command: &mut Command,
    browser_in: &PipeReader,
    browser_out: &PipeWriter,
    input: &PipeReader,
    output: &PipeWriter,
) -> io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;

    for fd in [input.as_raw_fd(), output.as_raw_fd()] {
        unsafe {
            if libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) == -1 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    // Keep sources away from both destinations, including when an fd was originally 3 or 4.
    let duplicate = |fd| unsafe {
        let dup = libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 5);
        if dup == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(OwnedFd::from_raw_fd(dup))
        }
    };
    let reader = duplicate(browser_in.as_raw_fd())?;
    let writer = duplicate(browser_out.as_raw_fd())?;
    // Only async-signal-safe operations can run in the forked child.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(reader.as_raw_fd(), 3) < 0 || libc::dup2(writer.as_raw_fd(), 4) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(windows)]
fn configure(
    command: &mut Command,
    browser_in: &PipeReader,
    browser_out: &PipeWriter,
    _input: &PipeReader,
    _output: &PipeWriter,
) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    let read = browser_in.as_raw_handle();
    let write = browser_out.as_raw_handle();
    for handle in [read, write] {
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    command.arg(format!(
        "--remote-debugging-io-pipes={},{}",
        read as u32, write as u32
    ));
    Ok(())
}

#[cfg(windows)]
fn readable(input: &PipeReader) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    let mut bytes = 0;
    if unsafe {
        PeekNamedPipe(
            input.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut bytes,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(bytes != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_probe_does_not_launch() {
        let err = probe_with_cancellation(Path::new("missing"), || true).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    #[ignore = "requires TUNDRA_TEST_CHROMIUM"]
    fn graceful_close_and_engine_failure_release_the_private_profile() {
        let executable = std::env::var_os("TUNDRA_TEST_CHROMIUM").unwrap();
        let profile = tempfile::tempdir().unwrap();
        let open = || {
            Pipe::launch(Path::new(&executable), profile.path(), None, || false)
                .unwrap()
                .0
        };
        for crash in [false, true] {
            let mut pipe = open();
            assert!(!profile.path().join("DevToolsActivePort").exists());
            #[cfg(unix)]
            let child = pipe.child.id();
            if crash {
                pipe.child.kill().unwrap();
                let until = Instant::now() + Duration::from_secs(3);
                while pipe.read().is_ok() {
                    assert!(Instant::now() < until, "child CDP descriptor still open");
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            drop(pipe);
            #[cfg(unix)]
            {
                // Signal zero checks process existence without sending a signal.
                assert_eq!(unsafe { libc::kill(child as i32, 0) }, -1);
                assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
            }
        }
        drop(open());
        profile.close().unwrap();
    }
}
