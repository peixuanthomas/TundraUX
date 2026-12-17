use i18n::LanguageSnapshot;
use std::fs;

#[test]
fn localized_file_types_do_not_change_type_sort_keys_or_selection() {
    use file_service::{
        ExplorerEntry, ExplorerEntryKind, ExplorerFileType, ExplorerSortField, ExplorerState,
    };
    use std::sync::Arc;
    let fixture = tempfile::tempdir().unwrap();
    let modules = fixture.path().join("locales/zh-CN/modules");
    fs::create_dir_all(&modules).unwrap();
    fs::write(
        modules.parent().unwrap().join("manifest.toml"),
        "format_version = 1\ncode = \"zh-CN\"\nnative_name = \"简体中文\"\n",
    )
    .unwrap();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ascii-assets/assets/locales/zh-CN/modules/file-operation.ftl");
    fs::copy(source, modules.join("file-operation.ftl")).unwrap();
    let english = Arc::new(LanguageSnapshot::embedded(1));
    let chinese = Arc::new(
        LanguageSnapshot::load(fixture.path(), "zh-CN", 2)
            .unwrap()
            .snapshot,
    );
    let mut state = ExplorerState::new(fixture.path(), true, shell::explorer_rules());
    for (name, sort_key) in [
        ("b.txt", "TXT file"),
        ("a.rs", "RS file"),
        ("c.txt", "TXT file"),
    ] {
        let path = fixture.path().join(name);
        fs::write(&path, b"fixture").unwrap();
        let attributes = platform::default_file_attributes(&path).unwrap();
        state.all_entries.push(ExplorerEntry {
            name: name.into(),
            path: path.clone(),
            trash_id: None,
            original_path: None,
            kind: ExplorerEntryKind::File,
            size: attributes.len,
            modified: attributes.modified,
            attributes,
            open_policy: platform::FileOpenPolicy::SystemDefault,
            type_label: sort_key.into(),
            icon_key: "file".into(),
            metadata_warning: None,
        });
    }
    state.sort_field = ExplorerSortField::Type;
    state.selected_paths.insert(fixture.path().join("b.txt"));
    let mut orders = Vec::new();
    for snapshot in [&english, &chinese] {
        i18n::with_snapshot(snapshot, || {
            state.apply_projection();
            orders.push(
                state
                    .entries
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect::<Vec<_>>(),
            );
            let txt = state
                .entries
                .iter()
                .find(|entry| entry.name == "b.txt")
                .unwrap();
            assert_eq!(
                txt.file_type(),
                ExplorerFileType::File {
                    extension: Some("TXT".into())
                }
            );
            assert_eq!(txt.type_label, "TXT file");
            let display = txt.localized_type_label().render_current();
            assert!(display.contains(if snapshot.code() == "zh-CN" {
                "文件"
            } else {
                "file"
            }));
        });
    }
    assert_eq!(orders[0], orders[1]);
    assert_eq!(
        state
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["a.rs", "b.txt", "c.txt"]
    );
    assert!(state.selected_paths.contains(&fixture.path().join("b.txt")));
}
