use platform::{AppPaths, LaunchOptions};
use storage::{StorageConfig, StorageManager, fields, parse_file_command};
use tundra_sdk::associations::FileHandler;

#[test]
fn command_templates_preserve_arguments_and_place_files_in_one_slot() {
    assert_eq!(
        parse_file_command(r#""/opt/My Player/mpv" --title 'Two words' "{file}" --quiet"#).unwrap(),
        [
            "/opt/My Player/mpv",
            "--title",
            "Two words",
            "{file}",
            "--quiet"
        ]
    );
    assert_eq!(
        parse_file_command("mpv --no-video $HOME *.mp3").unwrap(),
        ["mpv", "--no-video", "$HOME", "*.mp3", "{file}"]
    );
    for invalid in [
        "",
        "  ",
        "'' --quiet",
        "' '",
        "{file}",
        "mpv{file}",
        "mpv '",
        "mpv --play={file}",
        "mpv {file} {file}",
        "mpv \n",
        "mpv\t--play",
        "mpv \0",
    ] {
        assert!(parse_file_command(invalid).is_none(), "{invalid:?}");
    }
}

#[test]
fn associations_round_trip_as_one_setting_and_reset_to_no_overrides() {
    let mut config = StorageConfig::default();
    let input = r#"{ ".MP3" = { command = "  mpv --no-video  " }, "d.ts" = "editor", html = "html", ogg = "music", "tar.gz" = "archive", zip = "system_default" }"#;
    assert!(fields::supported("file_associations"));
    assert!(fields::options("file_associations").contains("command"));
    fields::set(&mut config, "file_associations", Some(input)).unwrap();
    assert_eq!(
        config.file_associations["mp3"],
        FileHandler::Command("  mpv --no-video  ".into())
    );
    assert_eq!(config.file_associations["tar.gz"], FileHandler::Archive);
    assert_eq!(config.file_associations["zip"], FileHandler::SystemDefault);
    let tree = fields::values(&config);
    assert_eq!(
        fields::at(&tree, "file_associations").unwrap()["d.ts"],
        "editor"
    );
    let saved = toml::to_string_pretty(&config).unwrap();
    let loaded: StorageConfig = toml::from_str(&saved).unwrap();
    assert_eq!(loaded, config);
    for invalid in [
        r#"{ txt = "bogus" }"#,
        r#"{ "a..b" = "editor" }"#,
        r#"{ mp3 = "editor", ".MP3" = "music" }"#,
        r#"{ mp3 = { command = "mpv {file} {file}" } }"#,
        r#"{ mp3 = "music", txt = "archive" }"#,
    ] {
        assert!(
            fields::set(&mut config, "file_associations", Some(invalid)).is_err(),
            "{invalid}"
        );
        assert_eq!(config, loaded);
    }
    fields::set(&mut config, "file_associations", None).unwrap();
    assert_eq!(config, StorageConfig::default());
    assert!(
        !toml::to_string(&config)
            .unwrap()
            .contains("file_associations")
    );
}

#[test]
fn normalization_keeps_valid_rules_and_legacy_editor_preferences() {
    let mut config: StorageConfig = toml::from_str(
        r#"
        schema_version = 3
        [editor]
        explorer_open_extensions = ["private"]
        [file_associations]
        ".MP3" = { command = "mpv {file}" }
        "tar.gz" = "system_default"
        "a..b" = "editor"
        bad = { command = "{file}" }
        txt = "music"
    "#,
    )
    .unwrap();
    assert!(config.normalize());
    assert!(!config.normalize());
    assert_eq!(config.editor.explorer_open_extensions, ["private"]);
    assert_eq!(config.file_associations.len(), 2);
    assert_eq!(
        config.file_associations["mp3"],
        FileHandler::Command("mpv {file}".into())
    );
    assert_eq!(
        config.file_associations["tar.gz"],
        FileHandler::SystemDefault
    );
}

#[test]
fn temporary_associations_are_locked_and_never_persisted() {
    let base = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("tundra-associations-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let paths = AppPaths::from_binary_dir(&base).unwrap();
    let store = StorageManager::open(paths).unwrap().manager;
    let mut config = store.load_config().unwrap();
    config
        .file_associations
        .insert("mp3".into(), FileHandler::SystemDefault);
    store.save_config(&config).unwrap();
    LaunchOptions {
        settings: vec![(
            "file_associations".into(),
            r#"{ mp3 = { command = "mpv" } }"#.into(),
        )],
        ..Default::default()
    }
    .install(platform::native_platform().as_ref())
    .unwrap();
    assert!(fields::locked("file_associations"));
    let mut config = store.load_config().unwrap();
    assert_eq!(
        config.file_associations["mp3"],
        FileHandler::Command("mpv".into())
    );
    config.editor.vim_mode_enabled = true;
    store.save_config(&config).unwrap();
    let mut saved: StorageConfig =
        toml::from_str(&std::fs::read_to_string(&store.layout().config_path).unwrap()).unwrap();
    assert!(saved.editor.vim_mode_enabled);
    assert_eq!(saved.file_associations["mp3"], FileHandler::SystemDefault);
    let path = &store.layout().config_path;
    saved.editor.vim_mode_enabled = false;
    let preview = storage::validate_config_edit(path, &toml::to_string(&saved).unwrap()).unwrap();
    assert_eq!(preview.file_associations, config.file_associations);
    saved.file_associations.clear();
    let error = storage::validate_config_edit(path, &toml::to_string(&saved).unwrap()).unwrap_err();
    assert!(error.to_string().contains("file_associations"));
    assert!(error.to_string().contains("--set"));
    platform::cleanup_temp_path(&base).unwrap();
}
