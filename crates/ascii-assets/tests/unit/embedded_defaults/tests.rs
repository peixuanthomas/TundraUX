use super::*;
use crate::required_assets;
use std::collections::HashSet;
use std::path::Path;

#[test]
fn embedded_default_theme_covers_required_ascii_assets_and_images() {
    let embedded = EMBEDDED_DEFAULT_THEME_FILES
        .iter()
        .map(|asset| (asset.key, asset.relative_path))
        .collect::<HashSet<_>>();
    let required = required_assets()
        .into_iter()
        .map(|asset| (asset.key, asset.relative_path))
        .collect::<HashSet<_>>();

    assert_eq!(embedded.len(), EMBEDDED_DEFAULT_THEME_FILES.len());
    assert!(required.is_subset(&embedded));
    assert!(embedded.contains(&("app_icons/editor.png", "app_icons/editor.png")));
    for path in [
        "app_icons/services.png",
        "app_icons/processes.png",
        "app_icons/packages.png",
        "app_icons/network.png",
        "app_icons/disks.png",
        "app_icons/tasks.png",
        "app_icons/clock.png",
        "app_icons/video.png",
        "app_icons/music.png",
        "app_icons/browser.png",
    ] {
        assert!(
            embedded.contains(&(path, path)),
            "missing embedded image {path}"
        );
    }
    assert!(!embedded.iter().any(|(key, _)| key.contains("diagnostics")));
    assert!(embedded.contains(&("color_schemes", "color_schemes.toml")));
    assert_eq!(embedded.len(), required.len() + 19 + 1);
    assert_eq!(
        EMBEDDED_DEFAULT_THEME_FILES
            .iter()
            .filter(|asset| Path::new(asset.relative_path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png")))
            .count(),
        19
    );
    assert!(
        EMBEDDED_DEFAULT_THEME_FILES
            .iter()
            .all(|asset| !asset.contents.is_empty())
    );
}
