//! Independently installed Brave engine. The browser profile lives outside this directory.
use super::{Client, Platform, UpdateCancellation, UpdateError};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

mod archive;
mod release;

pub use release::{Release, check};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Checking,
    Downloading,
    Extracting,
    Verifying,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    pub version: String,
    pub executable: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct Versions {
    active: String,
    previous: Option<String>,
}

const POINTER: &str = "versions.json";

pub fn directory(platform: &dyn Platform) -> Result<PathBuf, UpdateError> {
    Ok(platform
        .app_paths()
        .map_err(|error| UpdateError::new(error.to_string()))?
        .data_path()
        .join("browser-engine"))
}

fn invalid() -> UpdateError {
    UpdateError::new(i18n::tr!("browser-engine-invalid"))
}

fn safe_path(path: &Path) -> Result<(), UpdateError> {
    platform::validate_no_follow_path(path, false).map_err(|_| invalid())
}

struct EngineLock(File);

impl Drop for EngineLock {
    fn drop(&mut self) {
        // A concurrent fork can keep the descriptor open until exec.
        let _ = self.0.unlock();
    }
}

fn acquire(directory: &Path) -> Result<EngineLock, UpdateError> {
    let path = directory.join("install.lock");
    safe_path(&path)?;
    fs::create_dir_all(directory)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(EngineLock(lock)),
        Err(TryLockError::WouldBlock) => Err(UpdateError::new(i18n::tr!("browser-engine-busy"))),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

fn slot_version(slot: &str) -> Option<Version> {
    let (version, suffix) = slot.strip_prefix("brave-")?.split_once('-')?;
    if suffix.len() != 12 || !suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    release::version(version).ok()
}

fn read_versions(directory: &Path) -> Result<Option<Versions>, UpdateError> {
    let path = directory.join(POINTER);
    safe_path(&path)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let state = platform::read_document_bytes_limited(&path, 1024).map_err(|_| invalid())?;
    let versions: Versions = serde_json::from_slice(&state.bytes).map_err(|_| invalid())?;
    if slot_version(&versions.active).is_none()
        || versions
            .previous
            .as_ref()
            .is_some_and(|slot| slot_version(slot).is_none())
    {
        return Err(invalid());
    }
    Ok(Some(versions))
}

impl Versions {
    fn publish(&self, directory: &Path) -> Result<(), UpdateError> {
        let bytes = serde_json::to_vec(self).map_err(|_| invalid())?;
        platform::atomic_write_document(&directory.join(POINTER), &bytes)
            .map_err(|error| UpdateError::new(error.to_string()))?;
        Ok(())
    }
}

fn engine(directory: &Path, slot: &str) -> Result<Engine, UpdateError> {
    let version = slot_version(slot).ok_or_else(invalid)?.to_string();
    let executable = directory.join(slot).join(release::executable()?);
    safe_path(&executable)?;
    let metadata = executable.metadata().map_err(|_| invalid())?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o100 == 0 {
            return Err(invalid());
        }
    }
    Ok(Engine {
        version,
        executable,
    })
}

pub fn installed(directory: &Path) -> Result<Option<Engine>, UpdateError> {
    read_versions(directory)?
        .map(|versions| engine(directory, &versions.active))
        .transpose()
}

pub fn install(
    directory: &Path,
    release: &Release,
    progress: &mut dyn FnMut(Progress),
    cancel: &UpdateCancellation,
    probe: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<Engine, UpdateError> {
    cancel.check()?;
    let _lock = acquire(directory)?;
    let old = read_versions(directory)?;
    let version = release::version(&release.version)?;
    if let Some(current) = &old
        && version < slot_version(&current.active).ok_or_else(invalid)?
    {
        return Err(UpdateError::new(i18n::tr!("browser-engine-older")));
    }
    let mut meter = Progress {
        total: release.size,
        ..Default::default()
    };
    progress(meter);
    let client = Client::new(Duration::from_secs(900), cancel)?;
    let archive = release.download(&client, directory, cancel, &mut |received| {
        meter.phase = Phase::Downloading;
        meter.downloaded = received;
        progress(meter);
    })?;
    meter.phase = Phase::Extracting;
    progress(meter);
    let staged = tempfile::Builder::new()
        .prefix(&format!("brave-{version}-"))
        .rand_bytes(12)
        .tempdir_in(directory)?;
    archive::extract(archive, staged.path(), cancel)?;
    meter.phase = Phase::Verifying;
    progress(meter);
    activate(directory, staged, old, cancel, probe)
}

fn activate(
    directory: &Path,
    staged: tempfile::TempDir,
    old: Option<Versions>,
    cancel: &UpdateCancellation,
    probe: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<Engine, UpdateError> {
    cancel.check()?;
    let slot = staged
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    let candidate = engine(directory, slot)?;
    let result = probe(&candidate.executable);
    cancel.check()?;
    result.map_err(|error| {
        UpdateError::new(i18n::tr!(
            "browser-engine-probe-failed",
            error = error.to_string()
        ))
    })?;
    let versions = Versions {
        active: slot.to_owned(),
        previous: old.and_then(|versions| {
            if engine(directory, &versions.active).is_ok() {
                Some(versions.active)
            } else {
                versions.previous
            }
        }),
    };
    cancel.check()?;
    versions.publish(directory)?;
    let _ = staged.keep();
    // A running old Windows executable may still be locked. Reclaim it on a later install.
    let _ = remove_unused(directory, Some(&versions));
    Ok(candidate)
}

pub fn rollback(directory: &Path) -> Result<Engine, UpdateError> {
    let _lock = acquire(directory)?;
    let active = read_versions(directory)?
        .and_then(|versions| versions.previous)
        .ok_or_else(|| UpdateError::new(i18n::tr!("browser-engine-no-backup")))?;
    let engine = engine(directory, &active)?;
    let versions = Versions {
        active,
        previous: None,
    };
    versions.publish(directory)?;
    let _ = remove_unused(directory, Some(&versions));
    Ok(engine)
}

pub fn uninstall(directory: &Path) -> Result<(), UpdateError> {
    let _lock = acquire(directory)?;
    let path = directory.join(POINTER);
    safe_path(&path)?;
    if path.try_exists()? {
        fs::remove_file(path)?;
    }
    remove_unused(directory, None)
}

fn remove_unused(directory: &Path, keep: Option<&Versions>) -> Result<(), UpdateError> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(slot) = name.to_str() else { continue };
        if slot_version(slot).is_none()
            || keep.is_some_and(|k| k.active == slot || k.previous.as_deref() == Some(slot))
        {
            continue;
        }
        safe_path(&entry.path())?;
        fs::remove_dir_all(entry.path())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
