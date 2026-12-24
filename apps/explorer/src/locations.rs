use std::path::{Path, PathBuf};
use tundra_sdk::files::{
    ExplorerQuickLocation as Location, ExplorerQuickLocationKind as Kind, Folders, LocationRules,
    PickMode,
};
use tundra_sdk::{Text, msg, settings::ExplorerConfig};

pub fn document_hint(save: bool) -> Text {
    if save {
        msg!("app-explorer-save-hint").into()
    } else {
        msg!("app-explorer-open-hint").into()
    }
}

pub fn save_filename(value: &str) -> Result<&str, Text> {
    let name = value.trim();
    tundra_sdk::files::valid_child_name(name)
        .then_some(name)
        .ok_or_else(|| msg!("app-explorer-invalid-filename").into())
}

pub fn reopen(
    browsing: bool,
    config: &ExplorerConfig,
    load: impl FnOnce() -> Option<PathBuf>,
    readable: impl FnOnce(&Path) -> bool,
) -> Option<PathBuf> {
    if !browsing || !config.reopen_last_directory {
        return None;
    }
    load().filter(|path| path.is_absolute() && readable(path))
}

fn start(
    folders: Folders<'_>,
    working: Option<&Path>,
    readable: impl Fn(&Path) -> bool,
) -> (PathBuf, bool) {
    let path = [
        folders.documents,
        folders.desktop,
        folders.downloads,
        folders.pictures,
        folders.videos,
        folders.music,
    ]
    .into_iter()
    .chain(working)
    .find(|path| readable(path))
    .unwrap_or_else(|| working.unwrap_or(folders.documents));
    (path.to_owned(), path != folders.documents)
}

fn picker<'a>(folders: Folders<'a>, mode: &PickMode) -> Option<&'a Path> {
    match mode {
        PickMode::Download(_) => Some(folders.downloads),
        PickMode::Folder => Some(folders.music),
        _ => None,
    }
}

pub fn shortcuts(
    folders: Option<Folders<'_>>,
    volumes: Option<impl Iterator<Item = (PathBuf, Option<String>)>>,
    previous: &[Location],
    available: impl Fn(&Path) -> bool,
) -> Vec<Location> {
    let mut locations = vec![];
    if let Some(dirs) = folders {
        for (id, label, path) in [
            ("desktop", msg!("app-explorer-desktop"), dirs.desktop),
            ("documents", msg!("app-explorer-documents"), dirs.documents),
            ("downloads", msg!("app-explorer-downloads"), dirs.downloads),
            ("pictures", msg!("app-explorer-pictures"), dirs.pictures),
            ("music", msg!("app-explorer-music"), dirs.music),
            ("videos", msg!("app-explorer-videos"), dirs.videos),
        ] {
            locations.push(Location::new(id, label, path, id));
        }
    }
    if let Some(volumes) = volumes {
        for (index, (root, label)) in volumes.enumerate() {
            let path = root.display().to_string();
            let label = label
                .filter(|name| !name.trim().is_empty())
                .map(|name| format!("{name} ({path})"))
                .unwrap_or_else(|| path.clone());
            locations.push(Location::volume(
                format!("volume-{index}-{path}"),
                label,
                root,
            ));
        }
    } else {
        locations.extend(
            previous
                .iter()
                .filter(|item| item.kind == Kind::Volume)
                .cloned(),
        );
    }
    let mut seen = std::collections::HashSet::new();
    locations.retain_mut(|item| {
        if !seen.insert(item.path.clone()) {
            return false;
        }
        item.enabled = available(&item.path);
        true
    });
    locations.push(Location::trash());
    locations
}

pub const RULES: LocationRules = LocationRules {
    document_hint,
    save_unavailable: || msg!("app-explorer-save-unavailable").into(),
    save_filename,
    reopen: |browsing, config, load, readable| reopen(browsing, config, load, readable),
    start: |folders, working, readable| start(folders, working, readable),
    picker,
    shortcuts: |folders, volumes, previous, available| {
        shortcuts(folders, volumes.map(Vec::into_iter), previous, available)
    },
};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_picker_accepts_only_one_name_inside_the_selected_folder() {
        assert_eq!(save_filename("  笔记 1.md ").unwrap(), "笔记 1.md");
        for invalid in [" ", ".", "..", "/tmp", "a/b", "a\\b", "a/", "a/."] {
            assert!(save_filename(invalid).is_err(), "{invalid}");
        }
        let unavailable = (RULES.save_unavailable)();
        for (language, expected) in [
            ("en-US", "Save As destination is unavailable"),
            ("zh-CN", "另存为目标不可用"),
        ] {
            crate::RESOURCES
                .with_language(language, || {
                    assert_eq!(unavailable.render_current(), expected);
                })
                .unwrap();
        }
    }

    fn folders() -> Folders<'static> {
        Folders {
            desktop: Path::new("Desktop"),
            documents: Path::new("Documents"),
            downloads: Path::new("Downloads"),
            pictures: Path::new("Pictures"),
            music: Path::new("Music"),
            videos: Path::new("Videos"),
        }
    }

    #[test]
    fn browser_and_pickers_keep_separate_start_locations() {
        let dirs = folders();
        let working = Some(Path::new("working"));
        assert_eq!(
            start(dirs, working, |_| true),
            (dirs.documents.into(), false)
        );
        assert_eq!(
            start(dirs, working, |path| path == dirs.downloads
                || path == dirs.music),
            (dirs.downloads.into(), true)
        );
        assert_eq!(
            start(dirs, working, |_| false),
            (PathBuf::from("working"), true)
        );
        assert_eq!(picker(dirs, &PickMode::Folder), Some(dirs.music));
        assert_eq!(
            picker(dirs, &PickMode::Download("name".into())),
            Some(dirs.downloads)
        );
        let config = ExplorerConfig {
            reopen_last_directory: true,
            ..Default::default()
        };
        assert!(reopen(false, &config, || panic!(), |_| panic!()).is_none());
        assert!(reopen(true, &config, || Some("relative".into()), |_| panic!()).is_none());
    }

    #[test]
    fn shortcuts_keep_the_first_duplicate_and_retain_volumes_only_on_failure() {
        let dirs = Folders {
            pictures: Path::new("Desktop"),
            ..folders()
        };
        let volumes = [
            (PathBuf::from("Desktop"), None),
            (PathBuf::from("Drive"), Some("Local".into())),
        ];
        let previous = shortcuts(Some(dirs), Some(volumes.into_iter()), &[], |path| {
            path != Path::new("Music")
        });
        let ids: Vec<_> = previous.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "desktop",
                "documents",
                "downloads",
                "music",
                "videos",
                "volume-1-Drive",
                "trash"
            ]
        );
        assert!(!previous[3].enabled);
        assert_eq!(previous[5].label.render_current(), "Local (Drive)");
        let failed = shortcuts(None, None::<std::iter::Empty<_>>, &previous, |_| false);
        assert_eq!(failed.len(), 2);
        assert_eq!(failed[0].id, previous[5].id);
        assert!(!failed[0].enabled);
        assert!(failed[1].is_trash() && failed[1].enabled);
        let empty = shortcuts(None, Some(std::iter::empty()), &previous, |_| true);
        assert_eq!(empty.len(), 1);
        assert!(empty[0].is_trash());
    }
}
