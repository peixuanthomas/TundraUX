//! Publish a completed browser transfer only after the user chooses its destination.
use crate::explorer::tasks::open_copy_source;
use crate::update::UpdateCancellation;
use platform::{file_identity, validate_no_follow_path};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

fn check(cancel: &UpdateCancellation) -> io::Result<()> {
    if cancel.is_cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// Keep both files on collision. A failed or cancelled copy leaves the staging source intact.
pub fn deliver(source: &Path, target: &Path, cancel: &UpdateCancellation) -> io::Result<PathBuf> {
    check(cancel)?;
    let directory = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let stem = target.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
    if target == source || !target.is_absolute() || !source.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    validate_no_follow_path(source, true).map_err(io::Error::other)?;
    validate_no_follow_path(target, true).map_err(io::Error::other)?;
    let parent_id = file_identity(directory).map_err(io::Error::other)?;
    let source_id = file_identity(source).map_err(io::Error::other)?;
    let (mut input, metadata) = open_copy_source(source).map_err(io::Error::other)?;
    // Copy beside the destination so the final no-replace rename stays on one volume.
    let mut staged = tempfile::NamedTempFile::new_in(directory)?;
    let mut buffer = [0; 64 * 1024];
    let mut remaining = metadata.len();
    while remaining > 0 {
        check(cancel)?;
        let len = remaining.min(buffer.len() as u64) as usize;
        input.read_exact(&mut buffer[..len])?;
        staged.write_all(&buffer[..len])?;
        remaining -= len as u64;
    }
    staged.as_file().sync_all()?;
    let after = input.metadata()?;
    drop(input);
    validate_no_follow_path(source, true).map_err(io::Error::other)?;
    if after.len() != metadata.len()
        || after.modified().ok() != metadata.modified().ok()
        || file_identity(source).map_err(io::Error::other)? != source_id
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut candidate = target.to_owned();
    let mut suffix = 2u64;
    loop {
        check(cancel)?;
        validate_no_follow_path(directory, true).map_err(io::Error::other)?;
        if file_identity(directory).map_err(io::Error::other)? != parent_id {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match staged.persist_noclobber(&candidate) {
            Ok(_) => {
                if file_identity(source).ok() == Some(source_id) {
                    let _ = fs::remove_file(source);
                }
                return Ok(candidate);
            }
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                staged = error.file;
                let mut name = stem.to_os_string();
                name.push(format!(" ({suffix})"));
                if let Some(extension) = target.extension() {
                    name.push(".");
                    name.push(extension);
                }
                candidate = directory.join(name);
                suffix += 1;
            }
            Err(error) => return Err(error.error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
    }

    #[test]
    fn completed_download_preserves_existing_names_and_file_bytes() {
        let temp = temp();
        let folder = temp.path().join("downloads");
        fs::create_dir(&folder).unwrap();
        let target = folder.join("文档.版本.pdf");
        let second = folder.join("文档.版本 (2).pdf");
        fs::write(&target, b"existing").unwrap();
        fs::write(&second, b"another").unwrap();
        let source = temp.path().join("transfer");
        let content = vec![0x42; 160_317];
        fs::write(&source, &content).unwrap();
        let saved = deliver(&source, &target, &UpdateCancellation::default()).unwrap();
        assert_eq!(saved, folder.join("文档.版本 (3).pdf"));
        assert_eq!(fs::read(saved).unwrap(), content);
        assert_eq!(fs::read(target).unwrap(), b"existing");
        assert_eq!(fs::read(second).unwrap(), b"another");
        assert!(!source.exists());
        assert_eq!(fs::read_dir(folder).unwrap().count(), 3);
    }

    #[test]
    fn simultaneous_transfers_to_the_same_path_preserve_both_downloads() {
        let temp = temp();
        let target = temp.path().join("file");
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let save = |name: &str| {
                let source = temp.path().join(name);
                fs::write(&source, name).unwrap();
                start.wait();
                let path = deliver(&source, &target, &UpdateCancellation::default()).unwrap();
                assert_eq!(fs::read_to_string(path).unwrap(), name);
            };
            scope.spawn(move || save("first"));
            save("second");
        });
        assert!(target.exists());
        assert!(temp.path().join("file (2)").exists());
    }

    #[test]
    fn cancellation_and_missing_destinations_leave_only_the_original() {
        let temp = temp();
        let source = temp.path().join("transfer");
        let target = temp.path().join("file");
        fs::write(&source, b"content").unwrap();
        let cancel = UpdateCancellation::default();
        cancel.cancel();
        assert_eq!(
            deliver(&source, &target, &cancel).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        let cancel = UpdateCancellation::default();
        assert!(deliver(&source, &target.join("missing"), &cancel).is_err());
        assert!(deliver(&source, &source, &cancel).is_err());
        assert!(deliver(temp.path(), &target, &cancel).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"content");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
        assert_eq!(deliver(&source, &target, &cancel).unwrap(), target);
        assert_eq!(fs::read(target).unwrap(), b"content");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_linked_sources_destinations_and_parent_directories() {
        use std::os::unix::fs::symlink;
        let temp = temp();
        let source = temp.path().join("transfer");
        let dest = temp.path().join("document");
        let link = temp.path().join("alias");
        let parent = temp.path().join("parent");
        fs::write(&source, b"content").unwrap();
        symlink(&source, &link).unwrap();
        symlink(temp.path(), &parent).unwrap();
        let cancel = UpdateCancellation::default();
        assert!(deliver(&link, &dest, &cancel).is_err());
        assert!(deliver(&source, &link, &cancel).is_err());
        assert!(deliver(&source, &parent.join("document"), &cancel).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(source).unwrap(), b"content");
    }
}
