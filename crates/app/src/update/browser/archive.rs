use super::{File, Path, UpdateCancellation, UpdateError, fs, release};
use crate::update::cancellation::copy_stream;
use std::io::{Read, Seek};
use std::path::Component;

fn invalid_archive() -> UpdateError {
    UpdateError::new(i18n::tr!("browser-engine-archive"))
}

pub(super) fn extract(
    archive: impl Read + Seek,
    destination: &Path,
    cancel: &UpdateCancellation,
) -> Result<(), UpdateError> {
    cancel.check()?;
    let mut zip = zip::ZipArchive::new(archive).map_err(|_| invalid_archive())?;
    const UNPACK_LIMIT: u64 = 3 * 1024 * 1024 * 1024;
    if let Some(required) = zip.decompressed_size() {
        if required > u128::from(UNPACK_LIMIT) {
            return Err(invalid_archive());
        }
        release::check_space(fs2::available_space(destination)?, required as u64)?;
    }
    let mut remaining = UNPACK_LIMIT;
    #[cfg(target_os = "macos")]
    let mut links = Vec::new();
    for i in 0..zip.len() {
        cancel.check()?;
        let mut entry = zip.by_index(i).map_err(|_| invalid_archive())?;
        let relative = entry
            .enclosed_name()
            .filter(|path| {
                path.components()
                    .all(|part| matches!(part, Component::Normal(_)))
            })
            .ok_or_else(invalid_archive)?;
        let path = destination.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(path)?;
            continue;
        }
        remaining = remaining
            .checked_sub(entry.size())
            .ok_or_else(invalid_archive)?;
        fs::create_dir_all(path.parent().unwrap())?;
        if entry.is_symlink() {
            #[cfg(target_os = "macos")]
            {
                let mut target = String::new();
                entry.take(4097).read_to_string(&mut target)?;
                if target.len() > 4096 || !safe_link(&relative, Path::new(&target)) {
                    return Err(invalid_archive());
                }
                links.push((path, target));
                continue;
            }
            #[cfg(not(target_os = "macos"))]
            return Err(invalid_archive());
        }
        let mut file = File::create_new(&path)?;
        let len = entry.size();
        if copy_stream(&mut entry.by_ref().take(len + 1), &mut file, cancel)? != len {
            return Err(invalid_archive());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = entry.unix_mode().unwrap_or(0o644) & 0o755;
            file.set_permissions(fs::Permissions::from_mode(mode))?;
        }
    }
    // Framework aliases are required by macOS. Never write archive contents through them.
    #[cfg(target_os = "macos")]
    for (path, target) in links {
        cancel.check()?;
        super::safe_path(&path)?;
        std::os::unix::fs::symlink(target, path)?;
    }
    cancel.check()
}

#[cfg(target_os = "macos")]
fn safe_link(relative: &Path, target: &Path) -> bool {
    let mut depth = relative.components().count().saturating_sub(1);
    let mut normal = false;
    for part in target.components() {
        match part {
            Component::ParentDir if !normal && depth > 0 => depth -= 1,
            Component::Normal(_) => normal = true,
            _ => return false,
        }
    }
    normal
}
