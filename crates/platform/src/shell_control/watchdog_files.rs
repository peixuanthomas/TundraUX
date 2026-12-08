use super::{LocalConnection, valid_watchdog_endpoint, valid_watchdog_run};
use shell_control::SessionInfo;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const PREFIX: &str = ".tux-";
const LEASE_FILE: &str = "guardian.lock";

/// Keeps this run's socket directory owned by the guardian until it exits.
pub struct WatchdogSockets {
    path: PathBuf,
    identity: Metadata,
    _lease: File,
}

impl WatchdogSockets {
    pub fn temporary_root() -> io::Result<PathBuf> {
        let temporary = std::env::temp_dir().canonicalize()?;
        if temporary.as_os_str().as_encoded_bytes().len() <= 35 && temporary.to_str().is_some() {
            Ok(temporary)
        } else {
            Path::new("/tmp").canonicalize()
        }
    }

    pub fn create(temporary: &Path, run: &str) -> io::Result<Self> {
        if !temporary.is_absolute() || !valid_watchdog_run(run) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        crate::validate_no_follow_path(temporary, true).map_err(io::Error::other)?;
        reap_sockets(temporary);
        let path = temporary.join(format!("{PREFIX}{run}"));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        let identity = fs::symlink_metadata(&path)?;
        let lease = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path.join(LEASE_FILE))?;
            file.lock()?;
            file.write_all(run.as_bytes())?;
            Ok(file)
        })();
        match lease {
            Ok(_lease) => Ok(Self {
                path,
                identity,
                _lease,
            }),
            Err(error) => {
                remove_directory(&path, &identity);
                Err(error)
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WatchdogSockets {
    fn drop(&mut self) {
        remove_directory(&self.path, &self.identity);
    }
}

fn reap_sockets(temporary: &Path) {
    if !trusted_temporary(temporary) {
        return;
    }
    let Ok(entries) = fs::read_dir(temporary) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(run) = name.to_str().and_then(|name| name.strip_prefix(PREFIX)) else {
            continue;
        };
        if !valid_watchdog_run(run) {
            continue;
        }
        let path = entry.path();
        let Ok(directory) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !directory.is_dir() || !private(&directory, 0o700) {
            continue;
        }
        let lease_path = path.join(LEASE_FILE);
        let Ok((mut lease, identity)) = open_private_file(&lease_path) else {
            continue;
        };
        let mut bytes = Vec::new();
        // The creator locks before writing the run ID. An incomplete lease is never proof.
        if lease.try_lock().is_ok()
            && (&mut lease).take(33).read_to_end(&mut bytes).is_ok()
            && bytes == run.as_bytes()
            && is_same_file(&lease_path, &identity)
        {
            remove_directory(&path, &directory);
        }
    }
}

fn remove_directory(path: &Path, identity: &Metadata) {
    if is_same_file(path, identity) {
        let _ = fs::remove_dir_all(path);
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Registration {
    #[serde(flatten)]
    info: SessionInfo,
    #[serde(default)]
    guardian_lock: bool,
}

pub(super) fn publish_registration(path: &Path, info: &SessionInfo) -> io::Result<File> {
    let mut file = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o600))
        .tempfile_in(path.parent().unwrap())?;
    file.as_file().lock()?;
    serde_json::to_writer(
        &mut file,
        &Registration {
            info: info.clone(),
            guardian_lock: true,
        },
    )?;
    // Publish only after the underlying file is locked and contains the complete identity.
    Ok(file.persist_noclobber(path)?)
}

pub(super) fn reap_registrations(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json")
            && path
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(valid_watchdog_run)
        {
            reap_registration(&path);
        }
    }
}

pub(super) fn reap_registration(path: &Path) {
    let Ok((mut file, identity)) = open_private_file(path) else {
        return;
    };
    let mut bytes = Vec::new();
    if file.try_lock().is_err() || (&mut file).take(4097).read_to_end(&mut bytes).is_err() {
        return;
    }
    if bytes.len() > 4096 {
        return;
    }
    let Ok(registration) = serde_json::from_slice::<Registration>(&bytes) else {
        return;
    };
    if path.file_stem().and_then(|name| name.to_str()) == Some(registration.info.session.as_str())
        && valid_watchdog_endpoint(&registration.info)
        && is_same_file(path, &identity)
        && (registration.guardian_lock || reap_legacy_sockets(&registration.info))
        && is_same_file(path, &identity)
    {
        let _ = fs::remove_file(path);
    }
}

fn reap_legacy_sockets(info: &SessionInfo) -> bool {
    let Ok(pid) = libc::pid_t::try_from(info.pid) else {
        return false;
    };
    // SAFETY: signal zero only checks whether this positive PID exists.
    if unsafe { libc::kill(pid, 0) } == 0
        || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    {
        return false;
    }
    let Some(directory) = [
        WatchdogSockets::temporary_root(),
        Path::new("/tmp").canonicalize(),
    ]
    .into_iter()
    .filter_map(Result::ok)
    .filter(|temporary| trusted_temporary(temporary))
    .map(|temporary| temporary.join(format!("{PREFIX}{}", info.session)))
    .find(|directory| directory.join("watchdog").to_str() == Some(info.endpoint.as_str())) else {
        return false;
    };
    let identity = match fs::symlink_metadata(&directory) {
        Ok(identity) if identity.is_dir() && private(&identity, 0o700) => identity,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
        _ => return false,
    };
    if !matches!(fs::symlink_metadata(directory.join(LEASE_FILE)), Err(error) if error.kind() == io::ErrorKind::NotFound)
    {
        return false;
    }
    let Ok(socket) = fs::symlink_metadata(&info.endpoint) else {
        return false;
    };
    if !socket.file_type().is_socket() || !private(&socket, 0o600) {
        return false;
    }
    // Even an invisible PID can still have a live socket in a different PID namespace.
    if !matches!(LocalConnection::connect(&info.endpoint, info.pid), Err(error) if error.kind() == io::ErrorKind::ConnectionRefused)
        || !is_same_file(Path::new(&info.endpoint), &socket)
    {
        return false;
    }
    remove_directory(&directory, &identity);
    matches!(fs::symlink_metadata(&directory), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

pub(super) fn remove_registration(path: &Path, file: &File) {
    if file
        .metadata()
        .is_ok_and(|identity| is_same_file(path, &identity))
    {
        let _ = fs::remove_file(path);
    }
}

fn open_private_file(path: &Path) -> io::Result<(File, Metadata)> {
    let identity = fs::symlink_metadata(path)?;
    if !identity.is_file() || !private(&identity, 0o600) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !same_file(&file.metadata()?, &identity) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok((file, identity))
}

fn trusted_temporary(path: &Path) -> bool {
    // A shared temporary directory must prevent other users from replacing our entries.
    fs::symlink_metadata(path).is_ok_and(|parent| {
        parent.is_dir()
            && (parent.mode() & 0o022 == 0 || parent.mode() & 0o1000 != 0)
            // SAFETY: geteuid has no preconditions.
            && (parent.uid() == 0 || parent.uid() == unsafe { libc::geteuid() })
    })
}

fn private(metadata: &Metadata, mode: u32) -> bool {
    // SAFETY: geteuid has no preconditions.
    metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o777 == mode
}

fn is_same_file(path: &Path, identity: &Metadata) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| same_file(&metadata, identity))
}

fn same_file(metadata: &Metadata, identity: &Metadata) -> bool {
    metadata.dev() == identity.dev()
        && metadata.ino() == identity.ino()
        && metadata.uid() == identity.uid()
        && metadata.mode() == identity.mode()
}
