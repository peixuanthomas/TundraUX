use super::*;
use std::collections::BTreeMap;
use tundra_sdk::associations::{
    AUDIO_EXTENSIONS, FileHandler, HTML_EXTENSIONS, VIDEO_EXTENSIONS, is_video_path,
    match_extension,
};

pub(crate) fn association_suffixes() -> impl Iterator<Item = &'static str> {
    storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS
        .iter()
        .copied()
        .chain(["pdf"])
        .chain(HTML_EXTENSIONS.iter().copied())
        .chain(AUDIO_EXTENSIONS.iter().copied())
        .chain(VIDEO_EXTENSIONS.iter().copied())
        .chain(archive::archive_extensions())
}

pub(crate) fn default_handler(suffix: &str, editor_extensions: &[String]) -> FileHandler {
    suffix_handler(suffix, editor_extensions, &BTreeMap::new())
}

pub(crate) fn effective_handler(suffix: &str, config: &storage::StorageConfig) -> FileHandler {
    suffix_handler(
        suffix,
        &config.editor.explorer_open_extensions,
        &config.file_associations,
    )
}

fn suffix_handler(
    suffix: &str,
    extensions: &[String],
    overrides: &BTreeMap<String, FileHandler>,
) -> FileHandler {
    let path = PathBuf::from(format!("file.{suffix}"));
    rules(super::super::FILE_TYPES).handler(
        &path,
        Associations {
            extensions,
            defaults: storage::uses_default_editor_explorer_extensions(extensions),
            overrides,
        },
        archive::is_recognized_archive(&path),
    )
}

impl Rules {
    fn configured<'a>(
        &self,
        path: &Path,
        associations: Associations<'a>,
    ) -> Option<&'a FileHandler> {
        match_extension(path, associations.overrides).or_else(|| {
            let handler = associations.overrides.get("log")?;
            (self.types.log)(path).then_some(handler)
        })
    }

    fn handler(&self, path: &Path, associations: Associations<'_>, archive: bool) -> FileHandler {
        if let Some(handler) = self.configured(path, associations)
            && match handler {
                FileHandler::Music => (self.types.audio)(path),
                FileHandler::Video => is_video_path(path),
                FileHandler::Html => (self.types.html)(path),
                FileHandler::Archive => archive,
                _ => true,
            }
        {
            return handler.clone();
        }
        if archive {
            FileHandler::Archive
        } else if (self.types.pdf)(path) || self.legacy_editor(path, associations) {
            FileHandler::Editor
        } else if (self.types.html)(path) {
            FileHandler::Html
        } else if is_video_path(path) {
            FileHandler::Video
        } else if (self.types.audio)(path) {
            FileHandler::Music
        } else {
            FileHandler::SystemDefault
        }
    }

    pub(super) fn matches_editor(&self, path: &Path, associations: Associations<'_>) -> bool {
        match self.configured(path, associations) {
            Some(handler) => handler == &FileHandler::Editor,
            None => self.legacy_editor(path, associations),
        }
    }

    fn legacy_editor(&self, path: &Path, associations: Associations<'_>) -> bool {
        let Some(name) = path.file_name().map(|name| name.as_encoded_bytes()) else {
            return false;
        };
        associations.extensions.iter().any(|extension| {
            let extension = extension.as_bytes();
            let (stem, suffix) = name.split_at(name.len().saturating_sub(extension.len()));
            (stem.ends_with(b".") && suffix.eq_ignore_ascii_case(extension))
                || (extension.eq_ignore_ascii_case(b"log") && (self.types.log)(path))
        }) || (associations.defaults && (self.types.named_document)(path))
    }

    pub(super) fn open(&self, file: OpenFile<'_>) -> OpenDecision {
        use ExplorerOpenTarget::*;
        if file.trash {
            return OpenDecision::RestoreFirst;
        }
        let row = file.row;
        if row.policy == OpenPolicy::Blocked {
            return OpenDecision::Blocked;
        }
        let regular = row.kind == ExplorerEntryKind::File;
        if file.intent == OpenIntent::Extract && (!regular || !file.archive) {
            return OpenDecision::Blocked;
        }
        let pdf = regular && (self.types.pdf)(row.path);
        let target = if regular {
            match file.intent {
                OpenIntent::Default => self
                    .handler(row.path, file.associations, file.archive)
                    .into(),
                OpenIntent::Editor if file.archive => Archive,
                OpenIntent::Editor => Editor,
                OpenIntent::Extract => Archive,
            }
        } else {
            SystemDefault
        };
        if row.policy != OpenPolicy::System {
            let script = row.policy == OpenPolicy::Script
                && (file.intent == OpenIntent::Editor
                    || row
                        .path
                        .extension()
                        .and_then(|value| value.to_str())
                        .is_some_and(|suffix| {
                            ["sh", "bash", "zsh", "ksh"]
                                .iter()
                                .any(|shell| suffix.eq_ignore_ascii_case(shell))
                        }));
            let preview = target == Editor
                && (pdf
                    || script
                    || (self.types.read_only)(row.path)
                    || (self.types.log)(row.path));
            if target != Archive && !preview {
                return OpenDecision::Open(Launcher);
            }
        }
        if row.kind == ExplorerEntryKind::Directory {
            OpenDecision::Navigate
        } else {
            OpenDecision::Open(target)
        }
    }

    pub(super) fn batch(
        &self,
        state: &BrowserState,
        entries: Directory<'_>,
        associations: Associations<'_>,
    ) -> Option<ExplorerOpenTarget> {
        let selected = selection::selected(state);
        if selected.count() < 2 || state.current_location.is_trash() {
            return None;
        }
        let mut count = 0;
        let mut target = None;
        for row in (0..entries.len)
            .map(entries.get)
            .filter(|row| selected.contains(row.path))
        {
            let decision = self.open(OpenFile {
                row,
                associations,
                intent: OpenIntent::Default,
                archive: archive::is_recognized_archive(row.path),
                trash: false,
            });
            use ExplorerOpenTarget::{Command, Music, Video};
            let OpenDecision::Open(next @ (Music | Video | Command(_))) = decision else {
                return None;
            };
            match (&target, &next) {
                (None, _) => target = Some(next),
                (Some(first), _) if first == &next => {}
                (Some(Command(first)), Command(other))
                    if storage::parse_file_command(first)?
                        == storage::parse_file_command(other)? => {}
                _ => return None,
            }
            count += 1;
        }
        target.filter(|_| count == selected.count())
    }
}
