//! Select Git for a build or a source update without changing the user's PATH.
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use tempfile::TempDir;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const BUNDLE: &[u8] = include_bytes!("../../../third_party/git/windows-x64.tar.gz");
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const BUNDLE: &[u8] = include_bytes!("../../../third_party/git/ubuntu-x64.tar.gz");
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const BUNDLE: &[u8] = include_bytes!("../../../third_party/git/macOS-arm64.tar.gz");
#[cfg(not(any(
    all(any(windows, target_os = "linux"), target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
const BUNDLE: &[u8] = &[];

const NAME: &str = if cfg!(windows) { "git.exe" } else { "git" };

/// Keep the private directory alive until the last Git command finishes.
pub struct GitProgram {
    executable: PathBuf,
    bundle: Option<TempDir>,
}

impl GitProgram {
    pub fn discover() -> io::Result<Self> {
        Self::find_in(&std::env::var_os("PATH").unwrap_or_default())
    }

    fn find_in(path: &OsStr) -> io::Result<Self> {
        for dir in std::env::split_paths(path).filter(|path| path.is_absolute()) {
            let executable = dir.join(NAME);
            if !executable.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if !executable
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
                {
                    continue;
                }
            }
            return Ok(Self {
                executable,
                bundle: None,
            });
        }
        if BUNDLE.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Git not found on PATH",
            ));
        }
        let mut builder = tempfile::Builder::new();
        builder.prefix("tundra-git-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let bundle = builder.tempdir()?;
        tar::Archive::new(GzDecoder::new(BUNDLE)).unpack(bundle.path())?;
        #[cfg(windows)]
        {
            // Match Git for Windows checkouts without enabling credential or LFS helpers.
            let etc = bundle.path().join("etc");
            std::fs::create_dir(&etc)?;
            std::fs::write(etc.join("gitconfig"), b"[core]\n\tautocrlf = true\n")?;
        }
        let bin = if cfg!(windows) { "ucrt64/bin" } else { "bin" };
        Ok(Self {
            executable: bundle.path().join(bin).join(NAME),
            bundle: Some(bundle),
        })
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub fn command(&self) -> std::process::Command {
        let mut cmd = std::process::Command::new(&self.executable);
        if let Some(dir) = self.bundled_exec_path() {
            cmd.env("GIT_EXEC_PATH", dir);
        }
        cmd
    }

    /// The embedded Git must find its own subcommands even with an empty PATH.
    pub fn bundled_exec_path(&self) -> Option<&Path> {
        self.bundle.as_ref().and_then(|_| self.executable.parent())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_git_uses_a_private_copy_and_an_installed_git_wins() {
        if BUNDLE.is_empty() {
            return;
        }
        let git = GitProgram::find_in(OsStr::new("")).unwrap();
        let dir = git.bundled_exec_path().unwrap().to_owned();
        let helper = format!("git-remote-https{}", std::env::consts::EXE_SUFFIX);
        assert!(dir.join(helper).is_file());
        let version = git
            .command()
            .arg("--version")
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(version.status.success());
        assert!(version.stdout.starts_with(b"git version "));
        #[cfg(windows)]
        assert_eq!(
            git.command()
                .args(["config", "--system", "--get", "core.autocrlf"])
                .env("PATH", "")
                .env_remove("GIT_CONFIG_SYSTEM")
                .env_remove("GIT_CONFIG_NOSYSTEM")
                .output()
                .unwrap()
                .stdout,
            b"true\n"
        );
        let installed = GitProgram::find_in(dir.as_os_str()).unwrap();
        assert_eq!(installed.executable(), git.executable());
        assert!(installed.bundled_exec_path().is_none());
        drop(git);
        assert!(!dir.exists());
    }
}
