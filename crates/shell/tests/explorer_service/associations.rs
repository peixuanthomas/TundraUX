use document_engine::is_log_document_path;
use file_service::{ExplorerController, ExplorerOpenTarget};
use std::path::{Path, PathBuf};
use tundra_sdk::files::{ExplorerEntryKind, FileRow, OpenDecision, OpenFile, OpenPolicy};

fn is_editor_document_path(path: &Path) -> bool {
    shell::explorer_rules().editor_document(path, ExplorerController::default().associations())
}

fn is_editor_document_path_with_extensions(path: &Path, extensions: &[&str]) -> bool {
    let controller = ExplorerController::default()
        .with_editor_extensions(extensions.iter().map(|s| (*s).to_owned()).collect());
    shell::explorer_rules().editor_document(path, controller.associations())
}

fn route(controller: &ExplorerController, path: &Path) -> ExplorerOpenTarget {
    let decision = shell::explorer_rules().route(OpenFile {
        row: FileRow {
            path,
            name: path.to_str().unwrap(),
            kind: ExplorerEntryKind::File,
            size: 0,
            modified: None,
            type_label: "",
            hidden: false,
            system: false,
            policy: OpenPolicy::System,
        },
        associations: controller.associations(),
        archive: false,
        editor_requested: false,
        trash: false,
    });
    let OpenDecision::Open(target) = decision else {
        panic!("expected an open request for {path:?}")
    };
    target
}

#[test]
fn default_editor_routes_common_text_files() {
    for name in [
        "data.json",
        "events.jsonl",
        "Cargo.toml",
        "config.yaml",
        "config.yml",
        "config.ini",
        "app.cfg",
        "app.conf",
        "data.xml",
        "data.csv",
        "data.tsv",
        "main.c",
        "API.H",
        "image.png",
    ] {
        assert!(
            is_editor_document_path(std::path::Path::new(name)),
            "{name}"
        );
    }
    for name in ["image.psd", "archive.zip", "app.exe", "document.pdf"] {
        assert!(
            !is_editor_document_path(std::path::Path::new(name)),
            "{name}"
        );
    }
}

#[test]
fn video_associations_open_read_only_and_leave_audio_and_typescript_alone() {
    for name in [
        "短片.MP4",
        "demo.webm",
        "reel.MOV",
        "test.mkv",
        "clip.avi",
        "demo.m2ts",
    ] {
        let path = std::path::Path::new(name);
        assert!(is_editor_document_path(path));
        assert!(document_engine::is_read_only_preview_path(path));
        assert!(!is_editor_document_path_with_extensions(path, &["txt"]));
    }
    for name in ["module.ts", "song.m4a", "audio.ogg", "clip.mp4.txt"] {
        assert!(!document_engine::is_video_path(std::path::Path::new(name)));
    }
}

#[test]
fn explorer_editor_resolver_routes_supported_text_extensions() {
    let resolver = ExplorerController::default();
    for name in [
        "README.MD",
        "note.markdown",
        "draft.mdown",
        "x.mkd",
        "plain.txt",
        "app.log",
        "APP.LOG",
        "app.log.1",
        "report.DOC",
        "slides.PPSX",
        "workbook.XLSB",
        "photo.PNG",
        "scan.TiF",
    ] {
        assert_eq!(
            route(&resolver, Path::new(name)),
            ExplorerOpenTarget::Editor
        );
    }
    for name in ["app.log.old", "app.log.gz", "catalog", "photo.png"] {
        assert!(!is_log_document_path(PathBuf::from(name).as_path()));
    }
    for name in ["app.log", "APP.LOG", "app.LoG.1", "app.log.001"] {
        assert!(is_log_document_path(PathBuf::from(name).as_path()));
    }
    for name in ["drawing.psd", "app.log.old", "app.log.gz", "catalog"] {
        assert_eq!(
            route(&resolver, Path::new(name)),
            ExplorerOpenTarget::SystemDefault
        );
    }
    for extension in storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS {
        let path = PathBuf::from(format!("document.{}", extension.to_ascii_uppercase()));
        assert_eq!(
            route(&resolver, &path),
            ExplorerOpenTarget::Editor,
            "{extension}"
        );
    }
}

#[test]
fn explorer_editor_resolver_uses_normalized_custom_compound_extensions() {
    let resolver = ExplorerController::default().with_editor_extensions(vec![
        ".D.TS".to_string(),
        "d.ts".to_string(),
        "rs".to_string(),
    ]);

    for name in ["types.d.ts", "types.D.TS", "main.rs"] {
        assert_eq!(
            route(&resolver, Path::new(name)),
            ExplorerOpenTarget::Editor
        );
    }
    for name in [
        "README.md",
        "types.ts",
        "app.log.1",
        "main.c",
        "data.json",
        "Cargo.toml",
    ] {
        assert_eq!(
            route(&resolver, Path::new(name)),
            ExplorerOpenTarget::SystemDefault
        );
    }
}

#[test]
fn custom_editor_suffixes_replace_the_default_name_associations() {
    for name in ["Cargo.lock", "Gemfile", ".git/config", "main.rs"] {
        let path = Path::new(name);
        assert!(
            !is_editor_document_path_with_extensions(path, &[] as &[&str]),
            "{name}"
        );
    }
    let custom = ["rs", "lock"];
    for name in ["Gemfile", "Cargo.toml"] {
        assert!(
            !is_editor_document_path_with_extensions(Path::new(name), &custom),
            "{name}"
        );
    }
    for name in ["main.rs", "Cargo.lock"] {
        assert!(
            is_editor_document_path_with_extensions(Path::new(name), &custom),
            "{name}"
        );
    }
    let reordered = storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS
        .iter()
        .rev()
        .copied()
        .collect::<Vec<_>>();
    assert!(!is_editor_document_path_with_extensions(
        Path::new("Gemfile"),
        &reordered
    ));
}
