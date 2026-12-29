use std::{fs, path::Path};
use storage::{StorageConfig, StorageError, validate_config_edit};
use tundra_sdk::associations::FileHandler;

fn validate(text: &str) -> Result<StorageConfig, StorageError> {
    validate_config_edit(Path::new("draft-config.toml"), text)
}

#[test]
fn complete_sparse_and_legacy_documents_are_accepted() {
    let defaults = StorageConfig::default();
    assert_eq!(
        validate(&toml::to_string_pretty(&defaults).unwrap()).unwrap(),
        defaults
    );
    let legacy = validate(include_str!("fixtures/pre-office-editor.toml")).unwrap();
    assert_eq!(
        legacy.editor.explorer_open_extensions,
        defaults.editor.explorer_open_extensions
    );
    let draft = validate(
        r#"
        schema_version = 3
        language = "zh-Hans"
        [top_bar]
        show_tasks = false
        [shortcuts]
        "editor.save" = "Ctrl+S"
        [file_associations]
        ".MP3" = { command = "mpv --no-video {file}" }
        "d.ts" = "editor"
        [editor]
        explorer_open_extensions = [" .MD ", "html"]
    "#,
    )
    .unwrap();
    assert_eq!(draft.language, "zh-CN");
    assert_eq!(draft.editor.explorer_open_extensions, ["md", "html"]);
    assert_eq!(draft.shortcuts["editor.save"], "Ctrl+S");
    assert_eq!(draft.file_associations["d.ts"], FileHandler::Editor);
    assert_eq!(
        draft.file_associations["mp3"],
        FileHandler::Command("mpv --no-video {file}".into())
    );
}

#[test]
fn syntax_types_and_schema_errors_identify_the_problem() {
    for invalid in [
        "[editor",
        "editor.vim_mode_enabled = 'wrong'",
        "file_associations.mp3 = 'unknown'",
    ] {
        let error = validate(&format!("schema_version = 3\n{invalid}\n"))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 2") && error.contains("column"),
            "{error}"
        );
    }
    assert!(
        validate("")
            .unwrap_err()
            .to_string()
            .contains("schema_version")
    );
    assert!(matches!(
        validate("schema_version = 1"),
        Err(StorageError::InvalidSchemaVersion { .. })
    ));
    assert!(matches!(
        validate("schema_version = 999"),
        Err(StorageError::UnsupportedSchema { .. })
    ));
}

#[test]
fn toml_errors_show_localized_positions_even_after_multibyte_text() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let language = i18n::LanguageSnapshot::load(&assets, "zh-CN", 1)
        .unwrap()
        .snapshot;
    let _language = i18n::enter_snapshot(std::sync::Arc::new(language));
    let error = validate("schema_version = 3\n[shortcuts]\n'保存' = 3").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("第 3 行第 8 列"), "{message}");
}

#[test]
fn invalid_fields_are_identified_before_automatic_normalization() {
    for (input, field) in [
        ("[apearance]\ncolor_mode = 'full'", "apearance"),
        ("[editor]\nvim_mod_enabled = true", "editor.vim_mod_enabled"),
        (
            "[[launcher.entries]]\nnmae = 'tool'",
            "launcher.entries[0].nmae",
        ),
        ("runtime_logs.segment_mib = 0", "runtime_logs.segment_mib"),
        (
            "appearance.animation_speed_percent = 120",
            "appearance.animation_speed_percent",
        ),
        (
            "appearance.animation_speed_percent = 500",
            "appearance.animation_speed_percent",
        ),
        (
            "appearance.animation_timings.page = [40, 0, 40]",
            "appearance.animation_timings.page[1]",
        ),
        (
            "system_status.low_percentage = 101",
            "system_status.low_percentage",
        ),
        ("language = 'bad locale!'", "language"),
        (
            "editor.explorer_open_extensions = ['bad..ext']",
            "editor.explorer_open_extensions",
        ),
        (
            "file_associations.'a..b' = 'editor'",
            "file_associations.a..b",
        ),
        ("file_associations.txt = 'music'", "file_associations.txt"),
        (
            "file_associations.mp3.command = 'mpv --play={file}'",
            "file_associations.mp3.command",
        ),
        (
            "file_associations = { mp3 = 'music', '.MP3' = 'editor' }",
            "file_associations",
        ),
    ] {
        let error = validate(&format!("schema_version = 3\n{input}"))
            .unwrap_err()
            .to_string();
        assert!(error.contains(field), "{input}: {error}");
    }
}

#[test]
fn unchanged_extensions_survive_and_validation_never_writes() {
    let base = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("tundra-edit-draft-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let path = base.join("config.toml");
    let saved = "schema_version = 3\n[editor]\nlegacy_key = 'old'\n";
    fs::write(&path, saved).unwrap();
    let draft = format!("{saved}vim_mode_enabled = true\n");
    assert!(
        validate_config_edit(&path, &draft)
            .unwrap()
            .editor
            .vim_mode_enabled
    );
    let error = validate_config_edit(&path, &draft.replace("old", "new")).unwrap_err();
    assert!(error.to_string().contains("editor.legacy_key"));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    let thresholds =
        "schema_version = 3\n[system_status]\nlow_percentage = 10\ncritical_percentage = 5\n";
    fs::write(&path, thresholds).unwrap();
    let error = validate_config_edit(&path, &thresholds.replace("10", "3")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("system_status.critical_percentage")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), thresholds);
    platform::cleanup_temp_path(&base).unwrap();
}
