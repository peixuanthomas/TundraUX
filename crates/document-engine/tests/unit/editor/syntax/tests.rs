use super::*;
use std::path::Path;

#[test]
fn syntax_definitions_have_a_default_reader() {
    for (pattern, _) in definitions::FILE_ASSOCIATIONS {
        let Some(extension) = pattern.strip_prefix("**/*.") else {
            continue;
        };
        if extension == "html" {
            assert!(!highlight_text("page.html", "<h1>Title</h1>").is_empty());
            continue;
        }
        assert!(
            storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS
                .iter()
                .any(|suffix| extension.eq_ignore_ascii_case(suffix)),
            "{pattern}"
        );
    }
}

#[test]
fn default_editor_associations_cover_lsh_names_and_paths() {
    for (pattern, _) in definitions::FILE_ASSOCIATIONS {
        if pattern.starts_with("**/*.") {
            continue;
        }
        let name = pattern.strip_prefix("**/").unwrap();
        let path = Path::new(name);
        assert!(has_named_file_association(path), "{pattern}");
        assert!(
            has_named_file_association(&Path::new("workspace").join(path)),
            "{pattern} under a workspace directory"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"workspace\xff/.git/config"));
        assert!(has_named_file_association(path));
    }
}

#[test]
fn editor_name_associations_require_the_matching_path_components() {
    for name in [
        "other.lock",
        "OldCargo.lock",
        "Gemfile.backup",
        "config",
        "project/not.git/config",
        "project/.git/subdirectory/config",
        "project/.config/other/config",
        "project/not-rebase-merge/done",
    ] {
        assert!(!has_named_file_association(Path::new(name)), "{name}");
    }
    #[cfg(unix)]
    assert!(!has_named_file_association(Path::new(
        r"project\.git\config"
    )));
}
