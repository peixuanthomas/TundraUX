use super::*;

#[test]
fn management_and_task_images_are_distinct_embedded_and_recoverable() {
    let root = TempDir::new("management-png-recovery");
    restore_default_theme(root.path()).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for key in [
        "services",
        "processes",
        "packages",
        "network",
        "disks",
        "tasks",
    ] {
        let relative = format!("app_icons/{key}.png");
        let file = embedded_default_theme_file(&relative).expect("embedded management PNG");
        assert!(
            seen.insert(file.contents.to_vec()),
            "each app needs its own image"
        );
        let path = root.path().join("themes/default").join(&relative);
        fs::remove_file(&path).unwrap();
        let repaired = restore_default_theme_file(root.path(), &relative).unwrap();
        assert!(repaired.changed);
        assert_eq!(fs::read(path).unwrap(), file.contents);
    }
    let store = AsciiAssetStore::load_with_root(root.path(), DEFAULT_THEME_ID).unwrap();
    for key in [
        "services",
        "processes",
        "packages",
        "network",
        "disks",
        "tasks",
    ] {
        let id = format!("builtin.{key}");
        assert_eq!(
            store.app_icon(&id).unwrap().image_path(),
            Some(format!("app_icons/{key}.png").as_str())
        );
        assert!(store.app_icon_image_bytes(&id).is_some());
    }
}
use crate::{AssetCheckStatus, check_default_theme, check_required_assets};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn restores_missing_and_invalid_assets_from_embedded_contents() {
    let root = TempDir::new("restore-default");

    let restored = restore_default_theme_file(root.path(), "weathr/animation/cloud_0")
        .expect("missing asset should be restored");
    assert!(restored.changed);
    assert!(restored.path.is_file());

    let check = check_required_assets(root.path(), DEFAULT_THEME_ID)
        .checks
        .into_iter()
        .find(|check| check.key == "weathr/animation/cloud_0")
        .expect("restored asset check");
    assert_eq!(check.status, AssetCheckStatus::Pass);

    fs::write(&restored.path, b"not the default cloud")
        .expect("invalid asset fixture should be writable");
    let repaired = restore_default_theme_file(root.path(), "weathr/animation/cloud_0")
        .expect("invalid asset should be restored");
    assert!(repaired.changed);

    let unchanged = restore_default_theme_file(root.path(), "weathr/animation/cloud_0")
        .expect("healthy default asset should be accepted");
    assert!(!unchanged.changed);
}

#[test]
fn restores_the_complete_default_theme_including_images() {
    let root = TempDir::new("restore-all-defaults");

    let restored = restore_default_theme(root.path()).expect("default theme should be restored");

    assert_eq!(restored.len(), crate::default_theme_files().len());
    assert!(check_default_theme(root.path()).is_ok());
    assert!(
        root.path()
            .join("themes/default/app_icons/explorer.png")
            .is_file()
    );
    assert!(
        root.path()
            .join("themes/default/app_icons/system_status.png")
            .is_file()
    );
    assert!(
        root.path()
            .join("themes/default/app_icons/command_line.png")
            .is_file()
    );
    assert!(
        root.path()
            .join("themes/default/app_icons/editor.png")
            .is_file()
    );
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(case: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tundra-ascii-assets-restore-{}-{nanos}-{case}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary asset root");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn automatic_recovery_creates_a_missing_root_and_is_idempotent() {
    let parent = TempDir::new("automatic-missing-root");
    let root = parent.path().join("missing/assets");
    let (store, report) = AsciiAssetStore::load_default_with_root_and_recovery(&root).unwrap();
    assert_eq!(store.root(), root);
    assert_eq!(report.root, root);
    assert_eq!(report.repaired.len(), crate::default_theme_files().len());
    assert!(report.fallback.is_empty());
    assert!(
        report
            .repaired
            .iter()
            .all(|file| !file.issue.is_empty() && file.repair_error.is_none())
    );
    assert!(check_default_theme(&root).is_ok());
    let (_, second) = AsciiAssetStore::load_default_with_root_and_recovery(&root).unwrap();
    assert!(second.repaired.is_empty());
    assert!(second.fallback.is_empty());
}

#[test]
fn automatic_recovery_repairs_corrupt_defaults_and_preserves_custom_content() {
    let root = TempDir::new("automatic-custom-content");
    restore_default_theme(root.path()).unwrap();
    let theme = root.path().join("themes/default");
    let catalog = theme.join("app_icons.toml");
    let custom_catalog = fs::read_to_string(&catalog)
        .unwrap()
        .replace("label = \"Explorer\"", "label = \"My Explorer\"")
        .replace("app_icons/explorer.png", "app_icons/custom.png");
    fs::write(&catalog, &custom_catalog).unwrap();
    let custom_image = fs::read(theme.join("app_icons/settings.png")).unwrap();
    fs::write(theme.join("app_icons/custom.png"), &custom_image).unwrap();
    let custom_banner = "schema_version = 1\n[items.tundraux]\nlines = [\"CUSTOM\"]\n";
    fs::write(theme.join("banner.toml"), custom_banner).unwrap();
    fs::write(theme.join("weathr/world/house.txt"), "CUSTOM HOUSE\n").unwrap();

    let corrupt = [
        ("explorer_icons", "explorer_icons.toml"),
        ("weathr/render/clock_font", "weathr/render/clock_font.toml"),
        ("weathr/animation/cloud_0", "weathr/animation/cloud_0.txt"),
        ("app_icons/logs.png", "app_icons/logs.png"),
    ];
    for (_, relative_path) in corrupt {
        fs::write(theme.join(relative_path), b"\xff\x00broken").unwrap();
    }
    let (store, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert_eq!(report.repaired.len(), corrupt.len());
    assert!(report.fallback.is_empty());
    for (key, _) in corrupt {
        assert!(report.repaired.iter().any(|file| file.key == key));
    }
    assert_eq!(fs::read_to_string(catalog).unwrap(), custom_catalog);
    assert_eq!(
        fs::read_to_string(theme.join("banner.toml")).unwrap(),
        custom_banner
    );
    assert_eq!(store.banner_lines("tundraux").unwrap(), &["CUSTOM"]);
    assert_eq!(
        store.text_art("weathr/world/house").unwrap().lines(),
        &["CUSTOM HOUSE"]
    );
    assert_eq!(
        store.app_icon_image_bytes("explorer"),
        Some(custom_image.as_slice())
    );
    assert_eq!(
        store.app_icon_catalog().icon("explorer").unwrap().label(),
        Some("My Explorer")
    );
}

#[test]
fn automatic_recovery_uses_memory_when_root_is_a_file_without_creating_asset_directories() {
    let parent = TempDir::new("automatic-blocked-root");
    let root = parent.path().join("assets");
    fs::write(&root, b"keep root obstruction").unwrap();
    let (mut store, report) = AsciiAssetStore::load_default_with_root_and_recovery(&root).unwrap();
    assert!(report.repaired.is_empty());
    assert_eq!(report.fallback.len(), crate::default_theme_files().len());
    assert!(
        report
            .fallback
            .iter()
            .all(|file| !file.issue.is_empty() && file.repair_error.is_some())
    );
    assert_eq!(store.root(), root);
    assert_eq!(store.theme_id(), DEFAULT_THEME_ID);
    assert_eq!(fs::read(&root).unwrap(), b"keep root obstruction");
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);

    let expected =
        AsciiAssetStore::load_with_root(crate::CANONICAL_ASSETS_DIR, DEFAULT_THEME_ID).unwrap();
    assert_eq!(
        store.banner_lines("tundraux").unwrap(),
        expected.banner_lines("tundraux").unwrap()
    );
    assert_eq!(store.app_icon_catalog(), expected.app_icon_catalog());
    assert_eq!(store.clock_font(), expected.clock_font());
    assert_eq!(
        store.max_asset_dimensions(),
        expected.max_asset_dimensions()
    );
    for (key, _) in crate::asset_manifest::REQUIRED_TEXT_ARTS {
        assert_eq!(
            store.text_art(key).unwrap(),
            expected.text_art(key).unwrap()
        );
    }
    for icon in expected.explorer_icons() {
        assert_eq!(store.explorer_icon(icon.key()).unwrap(), icon);
    }
    for icon in expected.app_icon_catalog().icons() {
        assert_eq!(
            store.app_icon_image_bytes(icon.key()),
            expected.app_icon_image_bytes(icon.key())
        );
        assert_eq!(
            store.app_icon_image_path(icon.key()),
            icon.image_path()
                .map(|path| root.join("themes/default").join(path))
        );
    }
    store
        .reload()
        .expect("reload retains embedded fallback bytes");
    assert_eq!(store.clock_font(), expected.clock_font());
}

#[test]
fn automatic_recovery_continues_after_individual_failures_and_cleans_staging_files() {
    let root = TempDir::new("automatic-mixed-recovery");
    restore_default_theme(root.path()).unwrap();
    let theme = root.path().join("themes/default");
    for relative in ["banner.toml", "app_icons/explorer.png"] {
        let path = theme.join(relative);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), b"leave obstruction intact").unwrap();
    }
    fs::remove_file(theme.join("weathr/world/tree.txt")).unwrap();
    let (store, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert_eq!(report.fallback.len(), 2);
    assert_eq!(report.repaired.len(), 1);
    assert_eq!(report.repaired[0].key, "weathr/world/tree");
    assert_eq!(
        store.app_icon_image_bytes("explorer"),
        Some(
            embedded_default_theme_file("app_icons/explorer.png")
                .unwrap()
                .contents
        )
    );
    assert!(store.banner_lines("tundraux").is_ok());
    for directory in [&theme, &theme.join("app_icons")] {
        for entry in fs::read_dir(directory).unwrap() {
            assert!(
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".ascii-assets-restore-")
            );
        }
    }
    for relative in ["banner.toml", "app_icons/explorer.png"] {
        assert_eq!(
            fs::read(theme.join(relative).join("keep")).unwrap(),
            b"leave obstruction intact"
        );
    }
}

#[test]
fn automatic_recovery_validates_required_application_icons() {
    let root = TempDir::new("automatic-invalid-app-icons");
    restore_default_theme(root.path()).unwrap();
    fs::write(
        root.path().join("themes/default/app_icons.toml"),
        "schema_version = 1\n[items]\n",
    )
    .unwrap();
    let (store, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert_eq!(report.repaired.len(), 1);
    assert_eq!(report.repaired[0].key, "app_icons");
    assert!(
        report.repaired[0]
            .issue
            .contains("missing required built-in application icon")
    );
    assert!(store.app_icon("builtin.editor").is_some());
}

#[test]
fn v22_catalog_keeps_custom_icons_and_loads_new_apps_without_repair() {
    let root = TempDir::new("v22-app-icons");
    restore_default_theme(root.path()).unwrap();
    let theme = root.path().join("themes/default");
    let path = theme.join("app_icons.toml");
    let current = fs::read_to_string(&path).unwrap();
    let (older, _) = current.split_once("[items.\"builtin.music\"]").unwrap();
    let older = older.replace("label = \"Explorer\"", "label = \"My Explorer\"");
    fs::write(&path, &older).unwrap();
    for name in ["music", "video", "browser"] {
        fs::remove_file(theme.join(format!("app_icons/{name}.png"))).unwrap();
    }

    let (store, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert!(report.repaired.is_empty() && report.fallback.is_empty());
    assert!(check_default_theme(root.path()).is_ok());
    assert_eq!(fs::read_to_string(&path).unwrap(), older);
    assert_eq!(
        store.app_icon("explorer").unwrap().label(),
        Some("My Explorer")
    );
    assert_eq!(store.app_icon("music-next"), store.app_icon("music"));
    assert_eq!(
        store.app_icon_image_bytes("builtin.music-next"),
        store.app_icon_image_bytes("builtin.music")
    );
    for name in ["music", "video", "browser"] {
        let png = format!("app_icons/{name}.png");
        assert!(!theme.join(&png).exists());
        assert_eq!(
            store.app_icon_image_bytes(&format!("builtin.{name}")),
            Some(embedded_default_theme_file(&png).unwrap().contents)
        );
    }

    fs::write(path, current).unwrap();
    let (_, report) = AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert_eq!(report.repaired.len(), 3);
}

#[test]
fn legacy_icon_catalogs_share_application_ids_and_keep_overrides() {
    let root = TempDir::new("legacy-app-icons");
    restore_default_theme(root.path()).unwrap();
    let theme = root.path().join("themes/default");
    fs::remove_file(theme.join("app_icons.toml")).unwrap();
    let home = "schema_version = 1\n[items.explorer]\nlines = ['FILES']\n\
        [items.settings]\nlines = ['HOME']\n";
    let launcher = "schema_version = 1\n[items.'builtin.settings']\nlines = ['APP']\n";
    fs::write(theme.join("home_icons.toml"), home).unwrap();
    fs::write(theme.join("launcher_icons.toml"), launcher).unwrap();
    let clock_path = "app_icons/clock.png";
    fs::remove_file(theme.join(clock_path)).unwrap();

    let store = AsciiAssetStore::load_with_root(root.path(), DEFAULT_THEME_ID).unwrap();
    assert_eq!(
        store.app_icon("builtin.explorer").unwrap().lines(),
        ["FILES"]
    );
    assert_eq!(store.app_icon("settings").unwrap().lines(), ["APP"]);
    assert_eq!(
        store.app_icon_image_bytes("builtin.clock"),
        Some(embedded_default_theme_file(clock_path).unwrap().contents)
    );

    let (recovered, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert_eq!(report.repaired.len(), 1);
    assert_eq!(report.repaired[0].key, clock_path);
    assert_eq!(recovered.app_icon_catalog(), store.app_icon_catalog());
    assert_eq!(
        fs::read_to_string(theme.join("home_icons.toml")).unwrap(),
        home
    );
    assert_eq!(
        fs::read_to_string(theme.join("launcher_icons.toml")).unwrap(),
        launcher
    );
}

#[test]
fn restore_atomically_replaces_the_destination_instead_of_truncating_it() {
    let root = TempDir::new("atomic-replacement");
    let theme = root.path().join("themes/default");
    fs::create_dir_all(&theme).unwrap();
    let path = theme.join("banner.toml");
    fs::write(&path, b"corrupt original").unwrap();
    let original = root.path().join("original-hard-link");
    fs::hard_link(&path, &original).unwrap();

    restore_default_theme_file(root.path(), "banner").unwrap();

    assert_eq!(fs::read(&original).unwrap(), b"corrupt original");
    assert_eq!(
        fs::read(&path).unwrap(),
        embedded_default_theme_file("banner").unwrap().contents
    );
    assert_eq!(fs::read_dir(&theme).unwrap().count(), 1);
}

#[test]
fn automatic_recovery_completes_custom_image_dependencies_without_overwriting_the_catalog() {
    let root = TempDir::new("custom-image-dependencies");
    restore_default_theme(root.path()).unwrap();
    let theme = root.path().join("themes/default");
    let catalog = theme.join("app_icons.toml");
    let custom_catalog = fs::read_to_string(&catalog)
        .unwrap()
        .replace("app_icons/explorer.png", "custom/missing.png")
        .replace("app_icons/editor.png", "custom/unreadable.png");
    fs::write(&catalog, &custom_catalog).unwrap();
    // A directory is a deterministic unreadable image on every supported platform.
    let unreadable = theme.join("custom/unreadable.png");
    fs::create_dir_all(&unreadable).unwrap();
    fs::write(unreadable.join("keep"), b"custom data").unwrap();
    let custom_banner = "schema_version = 1\n[items.tundraux]\nlines = [\"MY BANNER\"]\n";
    fs::write(theme.join("banner.toml"), custom_banner).unwrap();
    // Combine a missing custom image dependency with an unwritable default image.
    let blocked_default = theme.join("app_icons/explorer.png");
    fs::remove_file(&blocked_default).unwrap();
    fs::create_dir(&blocked_default).unwrap();

    let (mut store, report) =
        AsciiAssetStore::load_default_with_root_and_recovery(root.path()).unwrap();
    assert!(report.repaired.is_empty());
    assert_eq!(report.fallback.len(), 2);
    for key in ["app_icons", "app_icons/explorer.png"] {
        assert!(
            report
                .fallback
                .iter()
                .any(|file| file.key == key && file.repair_error.is_some())
        );
    }
    assert_eq!(fs::read_to_string(catalog).unwrap(), custom_catalog);
    assert!(!theme.join("custom/missing.png").exists());
    assert_eq!(fs::read(unreadable.join("keep")).unwrap(), b"custom data");
    assert_eq!(store.root(), root.path());
    assert_eq!(store.banner_lines("tundraux").unwrap(), &["MY BANNER"]);
    assert_eq!(store.app_icon_image_path("explorer"), Some(blocked_default));
    assert_eq!(
        store.app_icon_image_bytes("explorer"),
        Some(
            embedded_default_theme_file("app_icons/explorer.png")
                .unwrap()
                .contents
        )
    );
    assert_eq!(
        store.app_icon_image_bytes("builtin.editor"),
        Some(
            embedded_default_theme_file("app_icons/editor.png")
                .unwrap()
                .contents
        )
    );
    store
        .reload()
        .expect("reloading retains the complete fallback dependency graph");
    assert!(store.app_icon_image_bytes("explorer").is_some());
}

#[test]
fn recovers_the_full_color_catalog_and_uses_embedded_colors_if_blocked() {
    let temp = TempDir::new("recover-color-schemes");
    let root = temp.path();
    let (_, report) = AsciiAssetStore::load_default_with_root_and_recovery(root).unwrap();
    assert!(
        report
            .repaired
            .iter()
            .any(|file| file.key == "color_schemes")
    );
    let path = root.join("themes/default/color_schemes.toml");
    let healthy = fs::read_to_string(&path).unwrap();
    assert_eq!(crate::color_schemes().len(), 22);
    let night = crate::color_scheme("night").unwrap();
    assert_eq!(
        (night.canvas, night.text, night.accent),
        (0x000000, 0xD6D6D6, 0xF2E3A9)
    );
    for damaged in [
        healthy.replacen("0x071116", "0x000000", 1),
        healthy.replacen("0xF2E3A9", "0xFFFFFF", 1),
        "[[scheme]]".into(),
    ] {
        assert_ne!(damaged, healthy);
        fs::write(&path, damaged).unwrap();
        let (_, report) = AsciiAssetStore::load_default_with_root_and_recovery(root).unwrap();
        assert_eq!(report.repaired.len(), 1);
        assert_eq!(report.repaired[0].key, "color_schemes");
        assert_eq!(fs::read_to_string(&path).unwrap(), healthy);
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let (_, report) = AsciiAssetStore::load_default_with_root_and_recovery(root).unwrap();
    assert_eq!(report.fallback.len(), 1);
    assert_eq!(report.fallback[0].key, "color_schemes");
}
