//! The VM downloads into /opt through AA. Only the pre-login service switches versions.
use super::*;
use platform::installation::{UBUNTU_DIRECTORY, UpdateBackend};
use platform::linux::installation::require_ubuntu_directory;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::process::Command;

const NEXT: &str = "/opt/.tundraux-next";
const STAGING: &str = "/opt/.tundraux-staging";
const PREVIOUS: &str = "/opt/.tundraux-previous";
const TARGET: &str = ".ubuntu-update";

pub fn installed() -> bool {
    platform::installation::current_installation().backend == UpdateBackend::UbuntuSystem
}

pub fn pending() -> bool {
    Path::new(NEXT).join(TARGET).is_file()
}

fn lock_system_update() -> Result<File, UpdateError> {
    let process = platform::linux::identity::ProcessIdentity::current().validate()?;
    if process.uid != 0 || !installed() {
        return Err(UpdateError::new(i18n::tr!(
            "settings-update-admin-required"
        )));
    }
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open("/opt/.tundraux-update.lock")?;
    lock.try_lock()
        .map_err(|_| UpdateError::new(i18n::tr!("settings-update-running")))?;
    Ok(lock)
}

pub fn stage(expected_sha: &str) -> Result<(), UpdateError> {
    let _lock = lock_system_update()?;
    if pending() {
        return Err(UpdateError::new(i18n::tr!("settings-ubuntu-pending")));
    }
    // The caller identifies a release. No user-supplied paths, URLs or checksums cross into root.
    let cancel = UpdateCancellation::default();
    let check = release::check_ubuntu(&current_build_identity(), &cancel)?;
    if !git::is_commit_sha(expected_sha)
        || check.head_sha != expected_sha
        || matches!(
            check.relation,
            UpdateRelation::Identical | UpdateRelation::Ahead { .. }
        )
    {
        return Err(UpdateError::new(i18n::tr!("settings-update-check-expired")));
    }
    let staging = Path::new(STAGING);
    if staging.try_exists()? {
        fs::remove_dir_all(staging)?;
    }
    fs::DirBuilder::new().mode(0o700).create(staging)?;
    let mut guard = WorkDirectory::new(staging.to_owned());
    let mut last = 0;
    let mut progress = |event: UpdateProgress| {
        if let UpdateProgressDetail::Download {
            received,
            total: Some(total),
            ..
        } = event.detail
        {
            let percent = (received * 100 / total.max(1)).min(100);
            if percent >= last + 5 {
                println!("{percent}");
                last = percent;
            }
        }
    };
    let archive = release::download_verified(&check, staging, &mut progress, &cancel)?;
    release::extract_payload(archive, staging, &cancel, true)?;
    fs::write(staging.join(TARGET), expected_sha)?;
    fs::set_permissions(staging, fs::Permissions::from_mode(0o755))?;
    probe(staging)?;
    rustix::fs::syncfs(File::open(staging)?).map_err(io::Error::from)?;
    fs::rename(staging, NEXT)?;
    guard.retain();
    File::open("/opt")?.sync_all()?;
    Ok(())
}

fn probe(directory: &Path) -> Result<(), UpdateError> {
    require_ubuntu_directory(directory).map_err(|e| UpdateError::new(e.to_string()))?;
    let sha = fs::read_to_string(directory.join(TARGET))?;
    if !git::is_commit_sha(&sha) {
        return Err(UpdateError::new(i18n::tr!("settings-ubuntu-incompatible")));
    }
    // A newly downloaded Shell must never run as root for its compatibility check.
    let output = Command::new("/usr/bin/timeout")
        .env_clear()
        .current_dir("/")
        .args([
            "-k",
            "2",
            "10",
            "/usr/bin/setpriv",
            "--reuid=nobody",
            "--regid=nogroup",
            "--clear-groups",
            "--no-new-privs",
        ])
        .arg(directory.join(SHELL_FILE))
        .arg("__update-probe")
        .output_managed()?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success()
        || !text.lines().any(|line| line == "ubuntu-system=1")
        || !text
            .lines()
            .any(|line| line == format!("protocol={UPDATE_PROTOCOL_VERSION}"))
        || !text.lines().any(|line| line == format!("commit={sha}"))
    {
        return Err(UpdateError::new(i18n::tr!("settings-ubuntu-incompatible")));
    }
    Ok(())
}

pub fn activate() -> Result<(), UpdateError> {
    if !Path::new(NEXT).try_exists()? {
        return Ok(());
    }
    let _lock = lock_system_update()?;
    let current = Path::new(UBUNTU_DIRECTORY);
    let next = Path::new(NEXT);
    let previous = Path::new(PREVIOUS);
    let exchange = || {
        renameat_with(CWD, current, CWD, next, RenameFlags::EXCHANGE).map_err(io::Error::from)?;
        File::open("/opt")?.sync_all()
    };
    // The pending marker moves with the directory. A power cut cannot swap versions twice.
    if next.join(TARGET).is_file() {
        if let Err(error) = probe(next) {
            fs::remove_dir_all(next)?;
            return Err(error);
        }
        exchange()?;
    } else if !current.join(TARGET).is_file() {
        return Err(UpdateError::new(i18n::tr!("settings-ubuntu-incompatible")));
    }
    if let Err(error) = probe(current) {
        exchange()?;
        fs::remove_dir_all(next)?;
        return Err(error);
    }
    if previous.try_exists()? {
        fs::remove_dir_all(previous)?;
    }
    fs::rename(next, previous)?;
    fs::remove_file(current.join(TARGET))?;
    File::open("/opt")?.sync_all()?;
    Ok(())
}
