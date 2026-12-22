//! Document access, log reloads and save feedback shared by both editor workspaces.
use std::path::{Path, PathBuf};
use tundra_sdk::{Text, files::FileTypes, msg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Editable,
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reload {
    Log { path: PathBuf },
    DiagnosticsReport { path: PathBuf },
}

impl Reload {
    pub fn path(&self) -> &Path {
        match self {
            Self::Log { path } | Self::DiagnosticsReport { path } => path,
        }
    }
}

pub enum Target {
    Configuration,
    Document(Open),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Open {
    pub access: Access,
    pub reload: Option<Reload>,
    diagnostics: bool,
}

impl Open {
    pub fn file(path: &Path, types: FileTypes, system_config: bool) -> Target {
        let preview = (types.read_only)(path);
        if system_config && !preview {
            return Target::Configuration;
        }
        let log = (types.log)(path);
        Target::Document(Self {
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

    pub fn diagnostics(reload: Reload) -> Self {
        Self {
            access: Access::ReadOnly,
            reload: Some(reload),
            diagnostics: true,
        }
    }

    pub fn check_replacement(&self, dirty: bool, loading: bool, saving: bool) -> Result<(), Text> {
        if self.diagnostics && dirty {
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogPosition {
    capacity: usize,
    top: usize,
    cursor: Option<usize>,
}

impl LogPosition {
    pub fn capture(lines: usize, capacity: usize, top: usize, cursor: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            top,
            cursor: (top < lines.saturating_sub(capacity)).then_some(cursor),
        }
    }

    /// Follow the end only when it was already visible before the reload.
    pub fn restore(self, lines: usize) -> (usize, Option<usize>) {
        let last = lines.saturating_sub(self.capacity);
        (
            if self.cursor.is_none() {
                last
            } else {
                self.top.min(last)
            },
            self.cursor,
        )
    }
}

#[derive(Debug)]
pub enum SaveError {
    ExternalModification,
    Write(String),
}

impl SaveError {
    pub fn reason(&self) -> Text {
        match self {
            Self::ExternalModification => msg!("app-editor-changed-externally").into(),
            Self::Write(reason) => reason.clone().into(),
        }
    }

    pub fn message(&self, path: &Path, detached: bool) -> Text {
        if !detached && matches!(self, Self::ExternalModification) {
            return self.reason();
        }
        msg!(
            "app-editor-save-failed",
            path = path.display().to_string(),
            error = self.reason()
        )
        .into()
    }
}

pub fn saved(path: &Path) -> Text {
    msg!("app-editor-saved", path = path.display().to_string()).into()
}

pub fn opened(path: &Path, read_only: bool) -> Text {
    let path = path.display().to_string();
    if read_only {
        msg!("app-editor-opened-read-only", path = path).into()
    } else {
        msg!("app-editor-opened", path = path).into()
    }
}

pub fn reloaded(path: &Path) -> Text {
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
            let Target::Document(open) = Open::file(path, TYPES, system) else {
                panic!()
            };
            assert_eq!(open.access, access);
            assert_eq!(open.reload.as_ref().map(Reload::path), log.then_some(path));
            assert!(open.check_replacement(true, false, false).is_ok());
            assert!(open.check_replacement(false, true, false).is_err());
            assert!(open.check_replacement(false, false, true).is_err());
        }
        assert!(matches!(
            Open::file(Path::new("config"), TYPES, true),
            Target::Configuration
        ));
        let report = Open::diagnostics(Reload::DiagnosticsReport {
            path: "report".into(),
        });
        assert_eq!(report.access, Access::ReadOnly);
        assert!(report.check_replacement(true, false, false).is_err());
    }

    #[test]
    fn log_refresh_preserves_the_reader_or_follows_the_end() {
        assert_eq!(LogPosition::capture(20, 8, 12, 3).restore(27), (19, None));
        assert_eq!(
            LogPosition::capture(20, 8, 11, 3).restore(27),
            (11, Some(3))
        );
        assert_eq!(LogPosition::capture(20, 8, 11, 3).restore(4), (0, Some(3)));
        assert_eq!(LogPosition::capture(0, 0, 0, 0).restore(2), (1, None));
    }

    #[test]
    fn detached_save_failures_always_identify_the_document() {
        for lang in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(lang, || {
                    let error = SaveError::ExternalModification;
                    let path = Path::new("draft.txt");
                    let reason = error.reason().render_current();
                    let message = error.message(path, true).render_current();
                    assert!(message.contains("draft.txt"));
                    assert!(message.contains(&reason));
                    assert_eq!(error.message(path, false).render_current(), reason);
                    assert!(
                        SaveError::Write("failure".into())
                            .message(path, false)
                            .render_current()
                            .contains("failure")
                    );
                })
                .unwrap();
        }
    }
}
