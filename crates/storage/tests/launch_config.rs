use platform::{AppPaths, LaunchOptions};
use std::fs;
use storage::{BorderShape, StorageConfig, StorageManager, fields};

#[test]
fn field_names_cover_scalars_lists_maps_and_omitted_defaults() {
    let defaults = StorageConfig::default();
    let mut config = defaults.clone();
    for key in fields::fields() {
        assert!(!fields::options(key).is_empty(), "{key}");
        fields::set(&mut config, key, None).unwrap();
    }
    assert_eq!(config, defaults);
    for key in [
        "schema_version",
        "editor.explorer_open_extensions_version",
        "top_bar.typographic_error",
    ] {
        assert!(fields::set(&mut config, key, Some("1")).is_err());
    }
    for (key, value) in [
        ("editor.explorer_open_extensions", r#"["rs","md"]"#),
        ("shortcuts", r#"{ "editor.save" = "Ctrl+S" }"#),
        ("appearance.animation_timings.page", "[1,2,3]"),
    ] {
        fields::set(&mut config, key, Some(value)).unwrap();
    }
    assert_eq!(config.shortcuts["editor.save"], "Ctrl+S");
    assert_eq!(config.appearance.animation_timings.page, [1, 2, 3]);
    assert_eq!(config.editor.explorer_open_extensions, ["rs", "md"]);
    fields::set(&mut config, "shortcuts.editor.save", None).unwrap();
    assert!(config.shortcuts.is_empty());
    assert!(fields::set(&mut config, "editor.vim_mode_enabled", Some("maybe")).is_err());
}

#[test]
fn sparse_file_and_temporary_settings_preserve_each_others_values() {
    let base = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("tundra-launch-sparse-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let normal = AppPaths::from_binary_dir(&base).unwrap();
    let owner = StorageManager::open(normal.clone()).unwrap().manager;
    owner
        .update_profile("demo", |p| {
            p.appearance.border_shape = BorderShape::Square;
            p.appearance.color_scheme = Some("night".into());
        })
        .unwrap();
    let parent = base.join("custom directory");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("sparse.toml");
    let original = "schema_version = 3\n[appearance]\ncolor_scheme = 'tundra'\n[shortcuts]\n'editor.save' = 'Ctrl+U'\n";
    fs::write(&path, original).unwrap();
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(&parent).unwrap().permissions().mode()
    };
    LaunchOptions {
        config: Some(path.clone()),
        settings: vec![
            ("language".into(), "zh-CN".into()),
            ("appearance.animation_speed_percent".into(), "150".into()),
            ("shortcuts.editor.save".into(), "Ctrl+S".into()),
        ],
        user: None,
    }
    .install(platform::native_platform().as_ref())
    .unwrap();
    let selected = AppPaths::from_parts(
        &path,
        normal.data_path(),
        normal.cache_path(),
        normal.logs_path(),
        normal.temp_path(),
    )
    .unwrap();
    let store = StorageManager::open(selected.clone()).unwrap().manager;
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let mut config = store.load_config().unwrap();
    assert_eq!(config.language, "zh-CN");
    config.editor.vim_mode_enabled = true;
    fields::set(
        &mut config,
        "file_associations",
        Some(r#"{ "d.ts" = "editor", mp3 = { command = "mpv {file}" } }"#),
    )
    .unwrap();
    store.save_config(&config).unwrap();
    let profile = store
        .update_profile("demo", |p| {
            assert_eq!(p.appearance.color_scheme.as_deref(), Some("tundra"));
            assert_eq!(p.appearance.border_shape, BorderShape::Square);
            assert_eq!(p.appearance.animation_speed_percent, 150);
            p.appearance.animation_speed_percent = 200;
        })
        .unwrap();
    assert_eq!(profile.appearance.animation_speed_percent, 150);
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("vim_mode_enabled"));
    let persisted: StorageConfig = toml::from_str(&raw).unwrap();
    assert_eq!(persisted.file_associations, config.file_associations);
    let preview = storage::validate_config_edit(&path, &raw).unwrap();
    assert_eq!(preview.language, "zh-CN");
    assert_eq!(preview.appearance.animation_speed_percent, 150);
    assert_eq!(preview.shortcuts["editor.save"], "Ctrl+S");
    for (draft, field) in [
        (format!("language = 'en-US'\n{raw}"), "language"),
        (raw.replace("Ctrl+U", "Ctrl+X"), "shortcuts.editor.save"),
    ] {
        let error = storage::validate_config_edit(&path, &draft).unwrap_err();
        assert!(error.to_string().contains(field), "{error}");
    }
    for omitted in ["language", "border_shape", "animation_speed_percent"] {
        assert!(!raw.contains(omitted));
    }
    let profiles = fs::read_to_string(store.layout().profiles_path.clone()).unwrap();
    assert!(profiles.contains("night"));
    assert!(!profiles.contains("tundra"));
    assert!(!profiles.contains("150"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&parent).unwrap().permissions().mode(), mode);
    }
    for invalid in ["schema_version = 999", "not toml"] {
        fs::write(&path, invalid).unwrap();
        assert!(StorageManager::open(selected.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
    }
    fs::remove_file(&path).unwrap();
    assert!(StorageManager::open(selected).is_err());
    assert!(!path.exists());
    platform::cleanup_temp_path(&base).unwrap();
}
