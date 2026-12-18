use super::*;
use crate::{AsciiAssetStore, DEFAULT_THEME_ID, check_required_assets, required_assets};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn derives_profile_dir_from_build_out_dir() {
    let out_dir = Path::new("/repo/target/debug/build/tundra-shell-abc/out");

    let profile_dir = cargo_profile_dir_from_out_dir(out_dir).expect("profile dir");

    assert_eq!(profile_dir, PathBuf::from("/repo/target/debug"));
}

#[test]
fn a_shared_target_copies_assets_from_the_current_checkout() {
    let root = TempDir::new("shared-target");
    let out_dir = root.path.join("target/debug/build/shell-fixture/out");
    for checkout in ["first", "second"] {
        let crates = root.path.join(checkout).join("crates");
        let manifest_dir = crates.join("shell");
        let assets = crates.join("ascii-assets/assets");
        fs::create_dir_all(&manifest_dir).unwrap();
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("marker"), checkout).unwrap();

        let staged = stage_workspace_assets(&manifest_dir, &out_dir).unwrap();
        assert_eq!(fs::read_to_string(staged.join("marker")).unwrap(), checkout);
    }
}

#[test]
fn retired_translation_modules_do_not_survive_an_incremental_build() {
    let root = TempDir::new("renamed-modules");
    let out_dir = root.path.join("target/debug/build/shell-fixture/out");
    let modules = root.path.join("target/debug/assets/locales/en-US/modules");
    fs::create_dir_all(&modules).unwrap();
    let retired = [
        "app-explorer.ftl",
        "backup-filters.ftl",
        "style-preview.ftl",
        "ui-style-preview.ftl",
    ];
    for name in retired {
        fs::write(modules.join(name), "old").unwrap();
    }
    fs::write(modules.join("custom.ftl"), "custom").unwrap();
    copy_canonical_assets_to_profile_dir(&out_dir).unwrap();
    assert!(modules.join("file-operation.ftl").exists());
    for name in retired {
        assert!(!modules.join(name).exists(), "{name}");
    }
    assert_eq!(
        fs::read_to_string(modules.join("custom.ftl")).unwrap(),
        "custom"
    );
}

#[test]
fn runtime_asset_copy_includes_valid_icon_assets() {
    let root = TempDir::new("runtime-icon-assets");
    let out_dir = root
        .path
        .join("target/debug/build/tundra-shell-fixture/out");
    fs::create_dir_all(&out_dir).expect("create OUT_DIR fixture");

    let copied_root =
        copy_canonical_assets_to_profile_dir(&out_dir).expect("copy canonical runtime assets");
    assert!(
        copied_root
            .join("themes/default/explorer_icons.toml")
            .is_file()
    );
    assert!(copied_root.join("themes/default/app_icons.toml").is_file());
    for icon in [
        "clock",
        "command_line",
        "editor",
        "explorer",
        "launcher",
        "settings",
        "system_status",
        "logs",
        "users",
        "default",
    ] {
        assert!(
            copied_root
                .join(format!("themes/default/app_icons/{icon}.png"))
                .is_file(),
            "copied runtime assets should include application icon {icon}"
        );
    }
    for locale in ["en-US", "zh-CN"] {
        for relative in [
            "manifest.toml",
            "common/notifications.ftl",
            "modules/shell-messages.ftl",
            "recovery/startup.ftl",
        ] {
            let relative = format!("locales/{locale}/{relative}");
            assert_eq!(
                fs::read(copied_root.join(&relative)).expect("packaged locale resource"),
                fs::read(Path::new(CANONICAL_ASSETS_DIR).join(&relative)).unwrap(),
                "packaged locale must preserve canonical resource {relative}"
            );
        }
    }
    let store = AsciiAssetStore::load_with_root(&copied_root, DEFAULT_THEME_ID)
        .expect("copied runtime assets should be self-contained");
    let report = check_required_assets(&copied_root, DEFAULT_THEME_ID);
    assert_eq!(report.checks.len(), required_assets().len());
    assert!(report.is_ok(), "{:?}", report.warning_messages());
    assert_eq!(
        store.explorer_icon("folder").expect("folder icon").width(),
        3
    );
    assert_eq!(
        store
            .explorer_icon("refresh")
            .expect("refresh icon")
            .width(),
        1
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
            "tundra-ascii-assets-copy-{}-{nanos}-{case}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
