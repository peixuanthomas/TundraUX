use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tundra_sdk::files::ExplorerConflictAction;
use tundra_sdk::files::archive::{ArchiveFormat, ArchiveInputs, default_extract_name};
use tundra_sdk::{Text, msg};

pub const FORMATS: [(ArchiveFormat, &str); 5] = [
    (ArchiveFormat::Zip, "ZIP"),
    (ArchiveFormat::SevenZip, "7z"),
    (ArchiveFormat::Rar, "RAR"),
    (ArchiveFormat::Tar, "TAR"),
    (ArchiveFormat::TarGz, "TAR.GZ"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub inputs: ArchiveInputs,
    pub format: ArchiveFormat,
    pub original_target: PathBuf,
}

fn default_name() -> OsString {
    msg!("app-explorer-archive-default-name")
        .render_current()
        .into()
}

fn archive_output_path(target: PathBuf, format: ArchiveFormat) -> Option<PathBuf> {
    let name = target.file_name()?;
    if ArchiveFormat::from_path(&target) == Some(format) {
        return Some(target);
    }
    let mut stem = default_extract_name(&target).unwrap_or_else(|| name.to_owned());
    stem.push(".");
    stem.push(format.extension());
    Some(target.with_file_name(stem))
}

impl Draft {
    pub fn create(paths: Vec<PathBuf>, directory: &Path) -> Option<Self> {
        if paths.is_empty() {
            return None;
        }
        let mut name = if paths.len() == 1 {
            paths[0].file_name()
        } else {
            directory.file_name()
        }
        .map(OsString::from)
        .unwrap_or_else(default_name);
        let format = FORMATS[0].0;
        name.push(".");
        name.push(format.extension());
        let target = directory.join(name);
        Some(Self {
            inputs: ArchiveInputs::Create(paths),
            format,
            original_target: target,
        })
    }

    pub fn extract(source: PathBuf, destination: Option<PathBuf>) -> Result<Self, Text> {
        let format = ArchiveFormat::from_path(&source).ok_or_else(|| {
            msg!(
                "app-explorer-archive-unsupported",
                path = source.display().to_string()
            )
        })?;
        let original_target = destination.unwrap_or_else(|| {
            source.with_file_name(default_extract_name(&source).unwrap_or_else(default_name))
        });
        Ok(Self {
            inputs: ArchiveInputs::Extract(source),
            format,
            original_target,
        })
    }

    fn destination(&self, value: &str) -> Option<PathBuf> {
        if value.is_empty() {
            return None;
        }
        let target = if value == self.original_target.to_string_lossy() {
            self.original_target.clone()
        } else {
            self.original_target.parent()?.join(value)
        };
        target.file_name()?;
        match self.inputs {
            ArchiveInputs::Create(_) => archive_output_path(target, self.format),
            ArchiveInputs::Extract(_) => Some(target),
        }
    }

    pub fn submit(
        &self,
        value: &str,
        decision: Option<ExplorerConflictAction>,
        confirm: bool,
    ) -> Submission {
        use ExplorerConflictAction::*;
        if matches!(decision, Some(Cancel | Skip)) {
            return Submission::Cancel;
        }
        let Some(target) = self.destination(value) else {
            return Submission::Invalid;
        };
        Submission::Ready {
            target,
            confirm: decision.is_none() && confirm,
            collision: decision.unwrap_or(KeepBoth),
        }
    }

    pub fn update_format(&mut self, label: &str, value: &mut String) -> bool {
        if !matches!(self.inputs, ArchiveInputs::Create(_)) {
            return false;
        }
        let Some(&(format, _)) = FORMATS.iter().find(|(_, name)| *name == label) else {
            return false;
        };
        if format == self.format {
            return false;
        }
        let unchanged = *value == self.original_target.to_string_lossy();
        let target = if unchanged {
            self.original_target.clone()
        } else {
            PathBuf::from(&*value)
        };
        if let Some(target) = archive_output_path(target, format) {
            *value = target.to_string_lossy().into_owned();
            if unchanged {
                self.original_target = target;
            }
        }
        self.format = format;
        true
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_formats_keeps_the_user_stem_and_destination_directory() {
        let directory = Path::new("工作区");
        assert!(Draft::create(Vec::new(), directory).is_none());
        let mut draft = Draft::create(vec![directory.join("源.txt")], directory).unwrap();
        assert_eq!(draft.original_target, directory.join("源.txt.zip"));
        let mut value = String::from("另存.TAR.GZ");
        assert!(draft.update_format("7z", &mut value));
        assert_eq!(draft.destination(&value), Some(directory.join("另存.7z")));
        assert!(draft.format.supports_password());
        assert!(draft.update_format("TAR.GZ", &mut value));
        assert!(!draft.format.supports_password());
        assert_eq!(value, "另存.tar.gz");
        assert!(!draft.update_format("TAR.GZ", &mut value));
        let files =
            Draft::create(vec![directory.join("a"), directory.join("b")], directory).unwrap();
        assert_eq!(files.original_target, directory.join("工作区.zip"));
    }

    #[test]
    fn extraction_recognizes_compound_suffixes_and_retains_the_retry_target() {
        let source = PathBuf::from("folder").join("archive.TAR.GZ");
        let mut draft = Draft::extract(source.clone(), None).unwrap();
        assert_eq!(draft.original_target, Path::new("folder").join("archive"));
        assert!(!draft.update_format("ZIP", &mut String::new()));
        assert_eq!(draft.format, ArchiveFormat::TarGz);
        let retry = Path::new("folder").join("elsewhere");
        let draft = Draft::extract(source, Some(retry.clone())).unwrap();
        assert_eq!(
            draft.destination(&retry.to_string_lossy()),
            Some(retry.clone())
        );
        assert!(Draft::extract("other.xz".into(), None).is_err());
    }

    #[test]
    fn only_an_explicit_replace_decision_can_overwrite_a_target() {
        use ExplorerConflictAction::*;
        let draft = Draft::extract("a.zip".into(), None).unwrap();
        assert_eq!(draft.submit("", None, true), Submission::Invalid);
        for ask in [true, false] {
            assert_eq!(
                draft.submit("output", None, ask),
                Submission::Ready {
                    target: "output".into(),
                    confirm: ask,
                    collision: KeepBoth
                }
            );
        }
        for action in [Cancel, Skip] {
            assert_eq!(
                draft.submit("output", Some(action), true),
                Submission::Cancel
            );
        }
        assert_eq!(
            draft.submit("output", Some(Replace), true),
            Submission::Ready {
                target: "output".into(),
                confirm: false,
                collision: Replace
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn changing_format_does_not_replace_native_non_unicode_bytes() {
        use std::os::unix::ffi::OsStringExt;
        let file = OsString::from_vec(b"file-\xff".to_vec());
        let mut draft = Draft::create(vec![file.into()], Path::new("dir")).unwrap();
        let mut text = draft.original_target.to_string_lossy().into_owned();
        assert!(draft.update_format("7z", &mut text));
        let expected = Path::new("dir").join(OsString::from_vec(b"file-\xff.7z".to_vec()));
        assert_eq!(draft.destination(&text), Some(expected));
    }
}
