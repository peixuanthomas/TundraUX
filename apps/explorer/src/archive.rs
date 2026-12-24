use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tundra_sdk::files::ExplorerConflictAction;
use tundra_sdk::files::archive::{
    ArchiveFormat, ArchiveInputs, ArchiveRules, Draft, FormLabels, Submission, default_extract_name,
};
use tundra_sdk::{Text, msg};

pub const FORMATS: [(ArchiveFormat, &str); 5] = [
    (ArchiveFormat::Zip, "ZIP"),
    (ArchiveFormat::SevenZip, "7z"),
    (ArchiveFormat::Rar, "RAR"),
    (ArchiveFormat::Tar, "TAR"),
    (ArchiveFormat::TarGz, "TAR.GZ"),
];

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

pub fn create(paths: Vec<PathBuf>, directory: &Path) -> Option<Draft> {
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
    Some(Draft {
        inputs: ArchiveInputs::Create(paths),
        format,
        original_target: target,
    })
}

pub fn extract(source: PathBuf, destination: Option<PathBuf>) -> Result<Draft, Text> {
    let format = ArchiveFormat::from_path(&source).ok_or_else(|| {
        msg!(
            "app-explorer-archive-unsupported",
            path = source.display().to_string()
        )
    })?;
    let original_target = destination.unwrap_or_else(|| {
        source.with_file_name(default_extract_name(&source).unwrap_or_else(default_name))
    });
    Ok(Draft {
        inputs: ArchiveInputs::Extract(source),
        format,
        original_target,
    })
}

fn destination(draft: &Draft, value: &str) -> Option<PathBuf> {
    if value.is_empty() {
        return None;
    }
    let target = if value == draft.original_target.to_string_lossy() {
        draft.original_target.clone()
    } else {
        draft.original_target.parent()?.join(value)
    };
    target.file_name()?;
    match draft.inputs {
        ArchiveInputs::Create(_) => archive_output_path(target, draft.format),
        ArchiveInputs::Extract(_) => Some(target),
    }
}

pub fn submit(
    draft: &Draft,
    value: &str,
    decision: Option<ExplorerConflictAction>,
    confirm: bool,
) -> Submission {
    use ExplorerConflictAction::*;
    if matches!(decision, Some(Cancel | Skip)) {
        return Submission::Cancel;
    }
    let Some(target) = destination(draft, value) else {
        return Submission::Invalid;
    };
    Submission::Ready {
        target,
        confirm: decision.is_none() && confirm,
        collision: decision.unwrap_or(KeepBoth),
    }
}

pub fn update_format(draft: &mut Draft, label: &str, value: &mut String) -> bool {
    if !matches!(draft.inputs, ArchiveInputs::Create(_)) {
        return false;
    }
    let Some(&(format, _)) = FORMATS.iter().find(|(_, name)| *name == label) else {
        return false;
    };
    if format == draft.format {
        return false;
    }
    let unchanged = *value == draft.original_target.to_string_lossy();
    let target = if unchanged {
        draft.original_target.clone()
    } else {
        PathBuf::from(&*value)
    };
    if let Some(target) = archive_output_path(target, format) {
        *value = target.to_string_lossy().into_owned();
        if unchanged {
            draft.original_target = target;
        }
    }
    draft.format = format;
    true
}

fn form_labels(inputs: &ArchiveInputs) -> FormLabels {
    match inputs {
        ArchiveInputs::Create(_) => FormLabels {
            title: msg!("app-explorer-compress").into(),
            destination: msg!("app-explorer-archive-save-as").into(),
            submit: msg!("app-explorer-archive-create").into(),
        },
        ArchiveInputs::Extract(_) => FormLabels {
            title: msg!("app-explorer-extract").into(),
            destination: msg!("app-explorer-archive-extract-to").into(),
            submit: msg!("app-explorer-archive-extract").into(),
        },
    }
}

pub const RULES: ArchiveRules = ArchiveRules {
    form_labels,
    format_label: || msg!("app-explorer-archive-format").into(),
    password_label: || msg!("app-explorer-archive-password").into(),
    formats: &FORMATS,
    create,
    extract,
    submit,
    update_format,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplied_form_labels_distinguish_creating_and_extracting_in_both_languages() {
        let create = (RULES.form_labels)(&ArchiveInputs::Create(vec!["file.txt".into()]));
        let extract = (RULES.form_labels)(&ArchiveInputs::Extract("file.zip".into()));
        for (language, create_path, extract_path, format, password) in [
            (
                "en-US",
                "Save archive as",
                "Extract to folder",
                "Format",
                "Password (optional)",
            ),
            (
                "zh-CN",
                "保存路径（含文件名）",
                "解压到文件夹",
                "格式",
                "密码（可选）",
            ),
        ] {
            crate::RESOURCES
                .with_language(language, || {
                    assert_eq!(create.destination.render_current(), create_path);
                    assert_eq!(extract.destination.render_current(), extract_path);
                    assert_ne!(
                        create.title.render_current(),
                        extract.title.render_current()
                    );
                    assert_ne!(
                        create.submit.render_current(),
                        extract.submit.render_current()
                    );
                    assert_eq!((RULES.format_label)().render_current(), format);
                    assert_eq!((RULES.password_label)().render_current(), password);
                })
                .unwrap();
        }
    }

    #[test]
    fn switching_formats_keeps_the_user_stem_and_destination_directory() {
        let directory = Path::new("工作区");
        assert!(create(Vec::new(), directory).is_none());
        let mut draft = create(vec![directory.join("源.txt")], directory).unwrap();
        assert_eq!(draft.original_target, directory.join("源.txt.zip"));
        let mut value = String::from("另存.TAR.GZ");
        assert!(update_format(&mut draft, "7z", &mut value));
        assert_eq!(destination(&draft, &value), Some(directory.join("另存.7z")));
        assert!(draft.format.supports_password());
        assert!(update_format(&mut draft, "TAR.GZ", &mut value));
        assert!(!draft.format.supports_password());
        assert_eq!(value, "另存.tar.gz");
        assert!(!update_format(&mut draft, "TAR.GZ", &mut value));
        let files = create(vec![directory.join("a"), directory.join("b")], directory).unwrap();
        assert_eq!(files.original_target, directory.join("工作区.zip"));
    }

    #[test]
    fn extraction_recognizes_compound_suffixes_and_retains_the_retry_target() {
        let source = PathBuf::from("folder").join("archive.TAR.GZ");
        let mut draft = extract(source.clone(), None).unwrap();
        assert_eq!(draft.original_target, Path::new("folder").join("archive"));
        assert!(!update_format(&mut draft, "ZIP", &mut String::new()));
        assert_eq!(draft.format, ArchiveFormat::TarGz);
        let retry = Path::new("folder").join("elsewhere");
        let draft = extract(source, Some(retry.clone())).unwrap();
        assert_eq!(
            destination(&draft, &retry.to_string_lossy()),
            Some(retry.clone())
        );
        assert!(extract("other.xz".into(), None).is_err());
    }

    #[test]
    fn only_an_explicit_replace_decision_can_overwrite_a_target() {
        use ExplorerConflictAction::*;
        let draft = extract("a.zip".into(), None).unwrap();
        assert_eq!(submit(&draft, "", None, true), Submission::Invalid);
        for ask in [true, false] {
            assert_eq!(
                submit(&draft, "output", None, ask),
                Submission::Ready {
                    target: "output".into(),
                    confirm: ask,
                    collision: KeepBoth
                }
            );
        }
        for action in [Cancel, Skip] {
            assert_eq!(
                submit(&draft, "output", Some(action), true),
                Submission::Cancel
            );
        }
        assert_eq!(
            submit(&draft, "output", Some(Replace), true),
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
        let mut draft = create(vec![file.into()], Path::new("dir")).unwrap();
        let mut text = draft.original_target.to_string_lossy().into_owned();
        assert!(update_format(&mut draft, "7z", &mut text));
        let expected = Path::new("dir").join(OsString::from_vec(b"file-\xff.7z".to_vec()));
        assert_eq!(destination(&draft, &text), Some(expected));
    }
}
