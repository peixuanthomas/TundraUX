//! Archive formats and paths shared by the file service and file browser.
use super::ExplorerConflictAction;
use crate::Text;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveInputs {
    Create(Vec<PathBuf>),
    Extract(PathBuf),
}

impl ArchiveInputs {
    pub fn paths(&self) -> &[PathBuf] {
        match self {
            Self::Create(paths) => paths,
            Self::Extract(path) => std::slice::from_ref(path),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    SevenZip,
    Rar,
    Tar,
    TarGz,
}

impl ArchiveFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        archive_suffix(path).and_then(|(format, _)| format)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZip => "7z",
            Self::Rar => "rar",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
        }
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZip | Self::Rar)
    }
}

pub fn is_recognized_archive(path: &Path) -> bool {
    archive_suffix(path).is_some()
}

pub fn default_extract_name(path: &Path) -> Option<OsString> {
    let (format, suffix) = archive_suffix(path)?;
    format?;
    if path.file_name()?.len() == suffix.len() {
        return None;
    }
    let mut stem = path.file_stem()?;
    if suffix == ".tar.gz" {
        stem = Path::new(stem).file_stem()?;
    }
    (!stem.is_empty() && stem != "." && stem != "..").then(|| stem.to_os_string())
}

fn archive_suffix(path: &Path) -> Option<(Option<ArchiveFormat>, &'static str)> {
    let name = path.file_name()?.as_encoded_bytes();
    for (format, suffix) in [
        (ArchiveFormat::TarGz, ".tar.gz"),
        (ArchiveFormat::TarGz, ".tgz"),
        (ArchiveFormat::Zip, ".zip"),
        (ArchiveFormat::SevenZip, ".7z"),
        (ArchiveFormat::Rar, ".rar"),
        (ArchiveFormat::Tar, ".tar"),
    ] {
        if name.len() >= suffix.len()
            && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
        {
            return Some((Some(format), suffix));
        }
    }
    let extension = path.extension()?.to_str()?;
    [
        "7zip", "ace", "ar", "bz", "bz2", "bzip2", "cab", "cpio", "gz", "gzip", "iso", "lha",
        "lzh", "lz", "lz4", "lzma", "tbz", "tbz2", "tlz", "txz", "tzst", "xz", "z", "zipx", "zst",
    ]
    .into_iter()
    .find(|suffix| extension.eq_ignore_ascii_case(suffix))
    .map(|suffix| (None, suffix))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub inputs: ArchiveInputs,
    pub format: ArchiveFormat,
    pub original_target: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submission {
    Cancel,
    Invalid,
    Ready {
        target: PathBuf,
        confirm: bool,
        collision: ExplorerConflictAction,
    },
}

pub struct FormLabels {
    pub title: Text,
    pub destination: Text,
    pub submit: Text,
}

pub struct ArchiveRules {
    pub form_labels: fn(&ArchiveInputs) -> FormLabels,
    pub format_label: fn() -> Text,
    pub password_label: fn() -> Text,
    pub formats: &'static [(ArchiveFormat, &'static str)],
    pub create: fn(Vec<PathBuf>, &Path) -> Option<Draft>,
    pub extract: fn(PathBuf, Option<PathBuf>) -> Result<Draft, Text>,
    pub submit: fn(&Draft, &str, Option<ExplorerConflictAction>, bool) -> Submission,
    pub update_format: fn(&mut Draft, &str, &mut String) -> bool,
}
