//! Document access, log reloads and save feedback shared by both editor workspaces.
use std::path::Path;
use tundra_sdk::{Text, document::files::*, files::FileTypes, msg};

pub(super) const RULES: Rules = Rules {
    file,
    diagnostics,
    check_replacement,
    reason,
    save_error,
    saved,
    opened,
    reloaded,
};

fn file(path: &Path, types: FileTypes, system_config: bool) -> Target {
    let preview = (types.read_only)(path);
    if system_config && !preview {
        return Target::Configuration;
    }
    let log = (types.log)(path);
    Target::Document(Open {
        access: if preview || log {
            Access::ReadOnly
        } else {
            Access::Editable
        },
        reload: log.then(|| Reload::Log {
            path: path.to_owned(),
        }),
        diagnostics: false,
    })
}

fn diagnostics(reload: Reload) -> Open {
    Open {
        access: Access::ReadOnly,
        reload: Some(reload),
        diagnostics: true,
    }
}

fn check_replacement(request: &Open, dirty: bool, loading: bool, saving: bool) -> Result<(), Text> {
    if request.diagnostics && dirty {
        return Err(msg!("app-editor-diagnostics-unsaved").into());
    }
    if loading {
        return Err(msg!("app-editor-already-loading").into());
    }
    if saving {
        return Err(msg!("app-editor-still-saving").into());
    }
    Ok(())
}

fn reason(error: &SaveError) -> Text {
    match error {
        SaveError::ExternalModification => msg!("app-editor-changed-externally").into(),
        SaveError::Write(reason) => reason.clone().into(),
    }
}

fn save_error(error: &SaveError, path: &Path, detached: bool) -> Text {
    if !detached && matches!(error, SaveError::ExternalModification) {
        return reason(error);
    }
    msg!(
        "app-editor-save-failed",
        path = path.display().to_string(),
        error = reason(error)
    )
    .into()
}

fn saved(path: &Path) -> Text {
    msg!("app-editor-saved", path = path.display().to_string()).into()
}

fn opened(path: &Path, read_only: bool) -> Text {
    let path = path.display().to_string();
    if read_only {
        msg!("app-editor-opened-read-only", path = path).into()
    } else {
        msg!("app-editor-opened", path = path).into()
    }
}

fn reloaded(path: &Path) -> Text {
    msg!("app-editor-reloaded", path = path.display().to_string()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPES: FileTypes = FileTypes {
        audio: |_| false,
        pdf: |_| false,
        log: |path| path == Path::new("app.log"),
        read_only: |path| path == Path::new("picture.png"),
        named_document: |_| false,
    };

    #[test]
    fn only_ordinary_files_open_editable_and_logs_remember_their_path() {
        for (path, system, access, log) in [
            ("notes", false, Access::Editable, false),
            ("picture.png", true, Access::ReadOnly, false),
            ("app.log", false, Access::ReadOnly, true),
        ] {
            let path = Path::new(path);
            let Target::Document(open) = file(path, TYPES, system) else {
                panic!()
            };
            assert_eq!(open.access, access);
            assert_eq!(open.reload.as_ref().map(Reload::path), log.then_some(path));
            assert!(check_replacement(&open, true, false, false).is_ok());
            assert!(check_replacement(&open, false, true, false).is_err());
            assert!(check_replacement(&open, false, false, true).is_err());
        }
        assert!(matches!(
            file(Path::new("config"), TYPES, true),
            Target::Configuration
        ));
        let report = diagnostics(Reload::DiagnosticsReport {
            path: "report".into(),
        });
        assert_eq!(report.access, Access::ReadOnly);
        assert!(check_replacement(&report, true, false, false).is_err());
    }

    #[test]
    fn detached_save_failures_always_identify_the_document() {
        for lang in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(lang, || {
                    let error = SaveError::ExternalModification;
                    let path = Path::new("draft.txt");
                    let reason = reason(&error).render_current();
                    let message = save_error(&error, path, true).render_current();
                    assert!(message.contains("draft.txt"));
                    assert!(message.contains(&reason));
                    assert_eq!(save_error(&error, path, false).render_current(), reason);
                    assert!(
                        save_error(&SaveError::Write("failure".into()), path, false)
                            .render_current()
                            .contains("failure")
                    );
                })
                .unwrap();
        }
    }
}
