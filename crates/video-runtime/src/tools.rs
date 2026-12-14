use super::Error;
use lzma_rust2::XzReader;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

pub(super) const FFMPEG: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};
pub(super) const FFPROBE: &str = if cfg!(windows) {
    "ffprobe.exe"
} else {
    "ffprobe"
};

macro_rules! bundle {
    ($target:literal) => {
        (
            include_bytes!(concat!("../../../third_party/ffmpeg/", $target, ".tar.xz")),
            include_str!(concat!("../../../third_party/ffmpeg/", $target, ".sha256")),
        )
    };
}

const BUNDLE: (&[u8], &str) = if cfg!(all(windows, target_arch = "x86_64")) {
    bundle!("windows-x86_64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    bundle!("linux-x86_64")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    bundle!("macos-aarch64")
} else {
    (&[], "")
};

pub(super) fn directory() -> Result<PathBuf, Error> {
    // A complete local installation may support additional codecs such as AV1.
    if let Some(dir) = installed(&std::env::var_os("PATH").unwrap_or_default()) {
        return Ok(dir);
    }
    if BUNDLE.0.is_empty() {
        // Other source-build targets still use system tools.
        return Ok(PathBuf::new());
    }
    let paths = platform::AppPaths::from_environment().map_err(|_| Error::MissingTools)?;
    prepare(paths.cache_path()).map_err(|_| Error::MissingTools)
}

fn installed(path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).find(|dir| {
        dir.is_absolute()
            && platform::is_executable_file(&dir.join(FFMPEG))
            && platform::is_executable_file(&dir.join(FFPROBE))
    })
}

fn matches(path: &Path, expected: &str) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o100 == 0 {
            return Ok(false);
        }
    }
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()) == expected)
}

fn prepare(cache: &Path) -> io::Result<PathBuf> {
    let (archive, sums) = BUNDLE;
    let directory = cache.join(format!("ffmpeg-{}", &sums[..16]));
    platform::shell_control::create_private_directory(&directory)?;
    // Concurrent Editor windows may open their first movie at the same time.
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(directory.join(".lock"))?;
    lock.lock()?;
    let mut repairs = Vec::new();
    for line in sums.lines() {
        let (digest, name) = line.split_once("  ").unwrap();
        if !matches(&directory.join(name), digest).unwrap_or(false) {
            repairs.push((name, digest));
        }
    }
    if repairs.is_empty() {
        return Ok(directory);
    }
    let temp = tempfile::tempdir_in(&directory)?;
    tar::Archive::new(XzReader::new(archive, false)).unpack(temp.path())?;
    for (name, digest) in repairs {
        let file = temp.path().join(name);
        if !matches(&file, digest)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::rename(file, directory.join(name))?;
    }
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_use_installed_tools_as_a_pair() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        for name in [FFMPEG, FFPROBE] {
            assert_eq!(installed(dir.as_os_str()), None);
            let file = dir.join(name);
            fs::write(&file, b"test").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        assert_eq!(installed(dir.as_os_str()).as_deref(), Some(dir));
    }

    #[test]
    fn missing_and_modified_tools_are_restored_before_use() {
        if BUNDLE.0.is_empty() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().canonicalize().unwrap();
        let dir = prepare(&cache).unwrap();
        fs::remove_file(dir.join(FFPROBE)).unwrap();
        fs::write(dir.join(FFMPEG), b"broken").unwrap();
        assert_eq!(prepare(&cache).unwrap(), dir);
        for line in BUNDLE.1.lines() {
            let (digest, name) = line.split_once("  ").unwrap();
            assert!(matches(&dir.join(name), digest).unwrap());
        }
    }
}
