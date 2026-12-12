//! A Shell-owned authorization session. No password, token file or public socket
//! is retained. Only the inherited private socket can issue fixed requests.
use crate::ManagedCommand;
use crate::management::{AutoAdminPolicy, HelperReady, ManagementCommand, ManagementError, helper};
use crate::service::ServiceError;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use zeroize::{Zeroize, Zeroizing};

const MAX_REQUEST: usize = 2 * 1024 * 1024;

fn system_setting(path: &str) -> Option<String> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.is_file()
        || metadata.uid() != 0
        || metadata.mode() & 0o022 != 0
        || metadata.len() > 4096
    {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

pub(crate) fn system_policy(actor: u32) -> Option<AutoAdminPolicy> {
    let owner = system_setting("/etc/tundraux/owner")?;
    if actor == 0 || owner.trim().parse::<u32>() != Ok(actor) {
        return None;
    }
    let policy = system_setting("/etc/tundraux/aa-policy").unwrap_or_default();
    Some(parse_policy(&policy))
}

fn parse_policy(policy: &str) -> AutoAdminPolicy {
    match policy.lines().next() {
        Some("# automatic") => AutoAdminPolicy::Automatic,
        Some("# manual") => AutoAdminPolicy::Manual,
        _ => AutoAdminPolicy::Deny,
    }
}

fn set_policy(actor: u32, policy: AutoAdminPolicy) -> Result<(), ServiceError> {
    if system_policy(actor).is_none() {
        return Err(ServiceError::PermissionDenied);
    }
    let mode = match policy {
        AutoAdminPolicy::Automatic => "automatic",
        AutoAdminPolicy::Manual => "manual",
        AutoAdminPolicy::Deny => "deny",
    };
    let status = Command::new("/usr/local/libexec/tundraux-aa")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .current_dir("/")
        .arg(actor.to_string())
        .arg(mode)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status_managed()
        .map_err(|_| ServiceError::ServiceUnavailable)?;
    if !status.success() || system_policy(actor) != Some(policy) {
        return Err(ServiceError::Unknown);
    }
    Ok(())
}

// The private socket must come from the same installed Shell, not a caller-supplied executable.
fn check_automatic_caller(actor: u32, pid: u32) -> Result<(), ManagementError> {
    let directory = Path::new(crate::installation::UBUNTU_DIRECTORY);
    super::installation::require_ubuntu_directory(directory).map_err(failure)?;
    let installed = std::fs::metadata(directory.join("tundra-shell")).map_err(failure)?;
    let peer = std::fs::metadata(format!("/proc/{pid}/exe")).map_err(failure)?;
    let broker = std::fs::metadata("/proc/self/exe").map_err(failure)?;
    if system_policy(actor) != Some(AutoAdminPolicy::Automatic)
        || [peer, broker]
            .iter()
            .any(|m| m.dev() != installed.dev() || m.ino() != installed.ino())
    {
        return Err(ManagementError::PermissionDenied(i18n::tr!("aa-blocked")));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
pub enum AccountOperation {
    Rename {
        username: String,
        display_name: String,
    },
    Password {
        username: String,
        password: String,
    },
    Locked {
        username: String,
        locked: bool,
    },
    Admin {
        username: String,
        admin: bool,
    },
    Delete {
        username: String,
    },
    Create {
        username: String,
        display_name: String,
        admin: bool,
        password: String,
    },
}
impl Drop for AccountOperation {
    fn drop(&mut self) {
        match self {
            Self::Password { password, .. } | Self::Create { password, .. } => password.zeroize(),
            _ => {}
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Request {
    Start(ManagementCommand),
    Attach(PathBuf),
    Account(AccountOperation),
    Power { reboot: bool },
    SetAutoAdmin(AutoAdminPolicy),
}

#[derive(Serialize, Deserialize)]
enum Response {
    Connected,
    RegisterOperation { process: u32 },
    Done,
    Failed(String),
    ServiceFailed(ServiceError),
}

fn failure(error: impl std::fmt::Display) -> ManagementError {
    ManagementError::Failed(error.to_string())
}

fn write_packet<T: Serialize>(stream: &mut UnixStream, value: &T) -> Result<(), ManagementError> {
    let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(failure)?);
    if bytes.len() > MAX_REQUEST {
        return Err(ManagementError::InvalidInput(
            "Oversized session request".into(),
        ));
    }
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .map_err(failure)?;
    stream.write_all(&bytes).map_err(failure)
}

fn read_packet<T: serde::de::DeserializeOwned>(
    stream: &mut UnixStream,
) -> Result<T, ManagementError> {
    let mut size = [0; 4];
    stream.read_exact(&mut size).map_err(failure)?;
    let size = u32::from_be_bytes(size) as usize;
    if size == 0 || size > MAX_REQUEST {
        return Err(ManagementError::InvalidInput(
            "Oversized session request".into(),
        ));
    }
    let mut bytes = Zeroizing::new(vec![0; size]);
    stream.read_exact(&mut bytes).map_err(failure)?;
    // Do not echo malformed input: it may contain a new account password.
    serde_json::from_slice(&bytes)
        .map_err(|_| ManagementError::InvalidInput("Invalid session request".into()))
}

// SCM_RIGHTS transfers a connected descriptor, not a pathname another process
// can open. The receiver marks it close-on-exec before making it available.
fn send_connection(channel: &UnixStream, stream: &UnixStream) -> Result<(), ManagementError> {
    let mut byte = b'F';
    let mut iov = libc::iovec {
        iov_base: (&mut byte as *mut u8).cast(),
        iov_len: 1,
    };
    let mut control = [0usize; 8];
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = unsafe { libc::CMSG_SPACE(std::mem::size_of::<i32>() as u32) } as usize;
    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<i32>() as u32) as usize;
        std::ptr::write_unaligned(libc::CMSG_DATA(cmsg).cast::<i32>(), stream.as_raw_fd());
        if libc::sendmsg(channel.as_raw_fd(), &msg, libc::MSG_NOSIGNAL) != 1 {
            return Err(failure(std::io::Error::last_os_error()));
        }
    }
    Ok(())
}

fn receive_connection(channel: &UnixStream) -> Result<UnixStream, ManagementError> {
    let mut byte = 0u8;
    let mut iov = libc::iovec {
        iov_base: (&mut byte as *mut u8).cast(),
        iov_len: 1,
    };
    let mut control = [0usize; 8];
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = std::mem::size_of_val(&control);
    let count = unsafe { libc::recvmsg(channel.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC) };
    let mut descriptors = Vec::new();
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                let length = (*cmsg).cmsg_len.saturating_sub(libc::CMSG_LEN(0) as usize);
                for i in 0..length / std::mem::size_of::<i32>() {
                    let fd = std::ptr::read_unaligned(libc::CMSG_DATA(cmsg).cast::<i32>().add(i));
                    descriptors.push(OwnedFd::from_raw_fd(fd));
                }
            }
            cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
        }
    }
    if count != 1 || byte != b'F' || msg.msg_flags & libc::MSG_CTRUNC != 0 || descriptors.len() != 1
    {
        return Err(failure("Invalid session connection"));
    }
    Ok(UnixStream::from(descriptors.pop().unwrap()))
}

pub struct Client {
    channel: UnixStream,
}
impl Client {
    /// Called only after the sudo-started broker sends its ready response.
    pub fn new(mut channel: UnixStream) -> Result<Self, ManagementError> {
        channel
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(failure)?;
        channel
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(failure)?;
        if !matches!(read_packet::<Response>(&mut channel)?, Response::Done) {
            return Err(failure("Authorization session did not start"));
        }
        Ok(Self { channel })
    }
    pub fn revoke_handle(&self) -> Result<UnixStream, ManagementError> {
        self.channel.try_clone().map_err(failure)
    }
    pub fn connect(&mut self, request: Request) -> Result<UnixStream, ManagementError> {
        if !matches!(request, Request::Start(_) | Request::Attach(_)) {
            return Err(failure("Not a connection request"));
        }
        write_packet(&mut self.channel, &request)?;
        let response = match read_packet::<Response>(&mut self.channel)? {
            Response::RegisterOperation { process } if matches!(request, Request::Start(_)) => {
                let registration = watchdog::register_delegated_session(process);
                let accepted = registration.as_ref().is_ok_and(Option::is_some);
                write_packet(&mut self.channel, &accepted)?;
                read_packet(&mut self.channel)?
            }
            response => response,
        };
        match response {
            Response::Connected => receive_connection(&self.channel),
            // A missing/expired task is an ordinary operation failure, not a
            // broken authorization channel. Keep the session usable.
            Response::Failed(error) => Err(ManagementError::Conflict(error)),
            _ => Err(failure("Invalid connection response")),
        }
    }
    pub fn execute(
        &mut self,
        request: Request,
    ) -> Result<Result<(), ServiceError>, ManagementError> {
        write_packet(&mut self.channel, &request)?;
        match read_packet::<Response>(&mut self.channel)? {
            Response::Done => Ok(Ok(())),
            Response::ServiceFailed(error) => Ok(Err(error)),
            _ => Err(failure("Invalid operation response")),
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.channel.shutdown(std::net::Shutdown::Both);
    }
}

fn start_operation(
    command: &ManagementCommand,
    actor: u32,
    caller_pid: u32,
    caller_start_ticks: u64,
    stop_on_owner_exit: bool,
    channel: &mut UnixStream,
) -> Result<UnixStream, ManagementError> {
    // The portable installation directory is user-writable. Re-execute the
    // already authorized running image, never a replaceable filesystem path.
    let mut launch = Command::new("/proc/self/exe");
    launch.args([
        "__system-helper-bound",
        &actor.to_string(),
        &caller_pid.to_string(),
        &caller_start_ticks.to_string(),
    ]);
    if stop_on_owner_exit {
        launch.env("TUNDRA_WATCHDOG_OWNER", "1");
    }
    let mut child = launch
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_supervised_helper()
        .map_err(failure)?;
    let mut request = Zeroizing::new(serde_json::to_vec(command).map_err(failure)?);
    request.push(b'\n');
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| failure("Missing helper input"))?;
    input.write_all(&request).map_err(failure)?;
    let ready: HelperReady = if stop_on_owner_exit {
        let output = child
            .stdout
            .take()
            .ok_or_else(|| failure("Missing helper identity"))?;
        let mut reader = BufReader::new(output).take(16 * 1024);
        let mut identity = Vec::new();
        reader.read_until(b'\n', &mut identity).map_err(failure)?;
        let ready: HelperReady = serde_json::from_slice(&identity).map_err(failure)?;
        helper::check_attach_path(&ready.socket, actor)?;
        write_packet(
            channel,
            &Response::RegisterOperation {
                process: ready.process_id,
            },
        )?;
        channel
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(failure)?;
        let accepted = read_packet::<bool>(channel);
        channel.set_read_timeout(None).map_err(failure)?;
        if !accepted? {
            return Err(ManagementError::Cancelled);
        }
        input.write_all(&[1]).map_err(failure)?;
        drop(input);
        if !child.wait().map_err(failure)?.success() {
            return Err(failure("Operation helper failed to start"));
        }
        ready
    } else {
        drop(input);
        let output = child.wait_with_output().map_err(failure)?;
        if !output.status.success() {
            return Err(failure("Operation helper failed to start"));
        }
        serde_json::from_slice(&output.stdout).map_err(failure)?
    };
    helper::check_attach_path(&ready.socket, actor)?;
    helper::connect(&ready.socket, 0)
}

fn account_operation(actor: u32, operation: &AccountOperation) -> Result<(), ServiceError> {
    let accounts = super::accounts::Accounts::authorized_actor(actor)?;
    match operation {
        AccountOperation::Rename {
            username,
            display_name,
        } => accounts.rename(username, display_name),
        AccountOperation::Password { username, password } => accounts.password(username, password),
        AccountOperation::Locked { username, locked } => accounts.set_locked(username, *locked),
        AccountOperation::Admin { username, admin } => accounts.set_admin(username, *admin),
        AccountOperation::Delete { username } => accounts.delete(username),
        AccountOperation::Create {
            username,
            display_name,
            admin,
            password,
        } => accounts
            .create(username, display_name, *admin, password)
            .map(|_| ()),
    }
}

/// Internal CLI entry: the caller must have obtained system root authorization.
pub fn entry(actor: u32) -> Result<(), ManagementError> {
    serve(actor, false, false)
}

pub fn supervised_entry(actor: u32, automatic: bool) -> Result<(), ManagementError> {
    serve(actor, true, automatic)
}

fn serve(actor: u32, stop_on_owner_exit: bool, automatic: bool) -> Result<(), ManagementError> {
    helper::check_actor(actor)?;
    if unsafe { libc::geteuid() } != 0 {
        return Err(failure("Session requires root"));
    }
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        return Err(failure("Cannot protect authorization session"));
    }
    // stdout is a private full-duplex socket; stdin belongs only to sudo's
    // one password attempt and is closed immediately after writing it.
    let fd = unsafe { libc::fcntl(1, libc::F_DUPFD_CLOEXEC, 3) };
    if fd < 0 {
        return Err(failure(std::io::Error::last_os_error()));
    }
    let mut channel = unsafe { UnixStream::from_raw_fd(fd) };
    if helper::peer_uid(&channel).map_err(failure)? != actor {
        return Err(failure("Session channel does not belong to the actor"));
    }
    let caller_pid = helper::peer_credentials(&channel).map_err(failure)?.pid as u32;
    let caller_start_ticks = helper::process_start_ticks(caller_pid)?;
    if automatic {
        check_automatic_caller(actor, caller_pid)?;
    }
    // This broker is an early CLI entry and has no ordinary application runtime.
    // Give it its own watchdog and monitor disconnection even during an account
    // command. An unprivileged UI cannot force-kill an already elevated helper.
    let logs = tempfile::Builder::new()
        .prefix("tundra-authorization-")
        .tempdir()
        .map_err(failure)?;
    let config = watchdog::WatchdogConfig::new(
        logs.path().join("reports"),
        logs.path().join("fallback"),
        logs.path().join("state"),
        "authorization",
        env!("CARGO_PKG_VERSION"),
    );
    let (_runtime, process) = watchdog::WatchdogRuntime::start(config).map_err(failure)?;
    let process = process.install_global().map_err(failure)?;
    let app = process
        .register_app(watchdog::AppDescriptor::new(
            watchdog::AppId::from_static("authorization"),
            "Authorization",
            env!("CARGO_PKG_VERSION"),
            watchdog::AppCriticality::ProcessCritical,
        ))
        .map_err(failure)?;
    let monitor = channel.try_clone().map_err(failure)?;
    let _monitor_task = app
        .task_group("authorization-connection")
        .spawn_thread_with_cancellation(
            watchdog::TaskSpec::one_shot(watchdog::TaskId::from_static("disconnect")),
            move |cancel| {
                while !cancel.is_cancelled() {
                    let mut descriptor = libc::pollfd {
                        fd: monitor.as_raw_fd(),
                        events: libc::POLLRDHUP | libc::POLLHUP,
                        revents: 0,
                    };
                    let ready = unsafe { libc::poll(&mut descriptor, 1, 100) };
                    if ready > 0
                        && descriptor.revents & (libc::POLLRDHUP | libc::POLLHUP | libc::POLLERR)
                            != 0
                    {
                        let _ = process.cancel_owned_work();
                        break;
                    }
                }
            },
        )
        .map_err(failure)?;
    write_packet(&mut channel, &Response::Done)?;
    loop {
        let request: Request = match read_packet(&mut channel) {
            Ok(request) => request,
            // EOF or a malformed frame permanently ends authorization.
            Err(_) => return Ok(()),
        };
        if automatic {
            check_automatic_caller(actor, caller_pid)?;
            if matches!(request, Request::SetAutoAdmin(_)) {
                return Err(ManagementError::PermissionDenied(i18n::tr!("aa-blocked")));
            }
        }
        match request {
            Request::Start(ref command) => {
                match start_operation(
                    command,
                    actor,
                    caller_pid,
                    caller_start_ticks,
                    stop_on_owner_exit,
                    &mut channel,
                ) {
                    Ok(stream) => {
                        write_packet(&mut channel, &Response::Connected)?;
                        send_connection(&channel, &stream)?;
                    }
                    Err(error) => write_packet(&mut channel, &Response::Failed(error.to_string()))?,
                }
            }
            Request::Attach(ref path) => {
                match helper::check_attach_path(path, actor).and_then(|()| helper::connect(path, 0))
                {
                    Ok(stream) => {
                        write_packet(&mut channel, &Response::Connected)?;
                        send_connection(&channel, &stream)?;
                    }
                    Err(error) => write_packet(&mut channel, &Response::Failed(error.to_string()))?,
                }
            }
            Request::Account(ref operation) => {
                let result = account_operation(actor, operation);
                write_packet(
                    &mut channel,
                    &result
                        .map(|()| Response::Done)
                        .unwrap_or_else(Response::ServiceFailed),
                )?;
            }
            Request::Power { reboot } => {
                let result = super::power::execute(if reboot {
                    super::power::PowerAction::Reboot
                } else {
                    super::power::PowerAction::PowerOff
                });
                write_packet(
                    &mut channel,
                    &result
                        .map(|()| Response::Done)
                        .unwrap_or_else(Response::ServiceFailed),
                )?;
            }
            Request::SetAutoAdmin(policy) => {
                let result = set_policy(actor, policy);
                write_packet(
                    &mut channel,
                    &result
                        .map(|()| Response::Done)
                        .unwrap_or_else(Response::ServiceFailed),
                )?;
            }
        }
        if automatic {
            return Ok(());
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/linux/privilege_session.rs"]
mod tests;
