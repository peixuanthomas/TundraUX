//! Publish a completed browser transfer only after the user chooses its destination.
use crate::tasks::open_copy_source;
use platform::{file_identity, validate_no_follow_path};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

fn check(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// Keep both files on collision. A failed or cancelled copy leaves the staging source intact.
pub fn deliver(
    source: &Path,
    target: &Path,
    cancelled: impl Fn() -> bool,
    alternate_name: impl Fn(&Path, u64) -> Option<OsString>,
) -> io::Result<PathBuf> {
    check(&cancelled)?;
    let directory = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    target.file_name().ok_or(io::ErrorKind::InvalidInput)?;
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
        check(&cancelled)?;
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
    let mut collisions = 0u64;
    loop {
        check(&cancelled)?;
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
                collisions += 1;
                let Some(name) = alternate_name(target, collisions) else {
                    return Err(error.error);
                };
                if Path::new(&name).file_name() != Some(name.as_os_str()) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                let next = directory.join(name);
                if next == candidate || next == target {
                    return Err(error.error);
                }
                validate_no_follow_path(&next, true).map_err(io::Error::other)?;
                candidate = next;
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
        let second = folder.join("also-taken");
        fs::write(&target, b"existing").unwrap();
        fs::write(&second, b"another").unwrap();
        let source = temp.path().join("transfer");
        let content = vec![0x42; 160_317];
        fs::write(&source, &content).unwrap();
        let saved = deliver(
            &source,
            &target,
            || false,
            |requested, collision| {
                assert_eq!(requested, target);
                Some(
                    if collision == 1 {
                        "also-taken"
                    } else {
                        "available"
                    }
                    .into(),
                )
            },
        )
        .unwrap();
        assert_eq!(saved, folder.join("available"));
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
                let path =
                    deliver(&source, &target, || false, |_, _| Some("file-copy".into())).unwrap();
                assert_eq!(fs::read_to_string(path).unwrap(), name);
            };
            scope.spawn(move || save("first"));
            save("second");
        });
        assert!(target.exists());
        assert!(temp.path().join("file-copy").exists());
    }

    #[test]
    fn an_alternate_name_cannot_escape_the_chosen_directory() {
        let temp = temp();
        let dir = temp.path().join("downloads");
        fs::create_dir(&dir).unwrap();
        let source = temp.path().join("transfer");
        let target = dir.join("existing");
        fs::write(&source, b"content").unwrap();
        fs::write(&target, b"existing").unwrap();
        let error =
            deliver(&source, &target, || false, |_, _| Some("../other".into())).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(!temp.path().join("other").exists());
        assert_eq!(fs::read(source).unwrap(), b"content");
        assert_eq!(fs::read(target).unwrap(), b"existing");
    }

    #[test]
    fn cancellation_and_missing_destinations_leave_only_the_original() {
        let temp = temp();
        let source = temp.path().join("transfer");
        let target = temp.path().join("file");
        fs::write(&source, b"content").unwrap();
        assert_eq!(
            deliver(&source, &target, || true, |_, _| None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
        assert!(deliver(&source, &target.join("missing"), || false, |_, _| None).is_err());
        assert!(deliver(&source, &source, || false, |_, _| None).is_err());
        assert!(deliver(temp.path(), &target, || false, |_, _| None).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"content");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
        assert_eq!(
            deliver(&source, &target, || false, |_, _| None).unwrap(),
            target
        );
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
        assert!(deliver(&link, &dest, || false, |_, _| None).is_err());
        assert!(deliver(&source, &link, || false, |_, _| None).is_err());
        assert!(deliver(&source, &parent.join("document"), || false, |_, _| None).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(source).unwrap(), b"content");
    }
}
