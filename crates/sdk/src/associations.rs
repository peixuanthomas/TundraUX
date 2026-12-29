//! User-selected openers for file name suffixes.
use std::collections::BTreeMap;
use std::path::Path;

pub use crate::settings::normalize_editor_explorer_open_extension as normalize_extension;

pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac"];
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "wmv", "flv", "3gp", "mts", "m2ts",
    "ogv",
];

pub fn is_video_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        VIDEO_EXTENSIONS
            .iter()
            .any(|suffix| extension.eq_ignore_ascii_case(suffix))
    })
}

pub const HTML_EXTENSIONS: &[&str] = &["html", "htm"];

/// A stored preference. The host still checks file type and access before opening.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FileHandler {
    Editor,
    Html,
    Music,
    Video,
    Archive,
    SystemDefault,
    Command(String),
}

impl FileHandler {
    /// Checks which built-in readers accept a normalized suffix, including compound suffixes.
    pub fn supports_extension(&self, extension: &str) -> bool {
        let last = extension
            .rsplit_once('.')
            .map_or(extension, |(_, part)| part);
        match self {
            Self::Html => HTML_EXTENSIONS.contains(&last),
            Self::Music => AUDIO_EXTENSIONS.contains(&last),
            Self::Video => VIDEO_EXTENSIONS.contains(&last),
            Self::Archive => crate::files::archive::archive_extensions()
                .any(|suffix| suffix == extension || suffix == last),
            Self::Editor | Self::SystemDefault | Self::Command(_) => true,
        }
    }
}

/// Looks up the longest matching dot-delimited suffix in a normalized map.
/// Inspect only the suffix so a non-Unicode file name can still match.
pub fn match_extension<'a>(
    path: &Path,
    overrides: &'a BTreeMap<String, FileHandler>,
) -> Option<&'a FileHandler> {
    if overrides.is_empty() {
        return None;
    }
    let name = path.file_name()?.as_encoded_bytes();
    let start = name
        .len()
        .saturating_sub(crate::settings::MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN + 1);
    for (i, &byte) in name.iter().enumerate().skip(start) {
        if byte == b'.'
            && let Ok(suffix) = str::from_utf8(&name[i + 1..])
            && let Some(handler) = overrides.get(&suffix.to_ascii_lowercase())
        {
            return Some(handler);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_suffix_is_case_insensitive_and_starts_at_a_dot() {
        let rules = BTreeMap::from([
            ("gz".into(), FileHandler::SystemDefault),
            (
                normalize_extension(" .Tar.GZ ").unwrap(),
                FileHandler::Archive,
            ),
            ("gitconfig".into(), FileHandler::Editor),
        ]);
        let lookup = |name: &str| match_extension(Path::new(name), &rules);
        assert_eq!(lookup("backup.TAR.gz"), Some(&FileHandler::Archive));
        assert_eq!(lookup("backup.notar.gz"), Some(&FileHandler::SystemDefault));
        assert_eq!(lookup(".gitconfig"), Some(&FileHandler::Editor));
        assert_eq!(lookup("backup.tar.gz/README"), None);
        assert_eq!(lookup("gz"), None);
        assert_eq!(lookup("backup.gz."), None);
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_stems_keep_valid_suffixes() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"name.\xff.MP3"));
        let rules = BTreeMap::from([("mp3".into(), FileHandler::Music)]);
        assert_eq!(match_extension(path, &rules), Some(&FileHandler::Music));
    }

    #[test]
    fn handlers_accept_their_known_extensions_and_compound_suffixes() {
        assert!(FileHandler::Music.supports_extension("live.flac"));
        assert!(FileHandler::Video.supports_extension("movie.mp4"));
        assert!(FileHandler::Html.supports_extension("htm"));
        assert!(FileHandler::Archive.supports_extension("tar.gz"));
        for handler in [
            FileHandler::Music,
            FileHandler::Video,
            FileHandler::Html,
            FileHandler::Archive,
        ] {
            assert!(!handler.supports_extension("txt"));
        }
        assert!(FileHandler::Editor.supports_extension("html"));
        assert!(FileHandler::SystemDefault.supports_extension("mp3"));
        assert!(FileHandler::Command("mpv".into()).supports_extension("custom"));
    }
}
