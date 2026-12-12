use super::*;

#[test]
fn system_installation_rejects_portable_markers_writable_paths_and_links() {
    use crate::installation::{PORTABLE_MARKER_CONTENT, UBUNTU_MARKER_CONTENT};
    use std::os::unix::fs::symlink;
    let base = tempfile::tempdir().unwrap();
    let owner = std::fs::metadata(base.path()).unwrap().uid();
    let root = base.path().join("tundraux");
    std::fs::create_dir(&root).unwrap();
    let shell = root.join("tundra-shell");
    let marker = root.join(PORTABLE_MARKER);
    std::fs::write(&shell, b"fixture").unwrap();
    std::fs::write(&marker, PORTABLE_MARKER_CONTENT).unwrap();
    for (path, mode) in [(&root, 0o755), (&shell, 0o755), (&marker, 0o644)] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    assert!(validate_system_directory(&root, owner).is_err());
    std::fs::write(&marker, UBUNTU_MARKER_CONTENT).unwrap();
    validate_system_directory(&root, owner).unwrap();
    assert!(validate_system_directory(&root, owner.wrapping_add(1)).is_err());
    assert!(validate_portable_directory(&root, owner).is_err());
    for path in [base.path(), &root, &marker, &shell] {
        let old = std::fs::metadata(path).unwrap().permissions();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o775)).unwrap();
        assert!(validate_system_directory(&root, owner).is_err(), "{path:?}");
        std::fs::set_permissions(path, old).unwrap();
    }
    std::fs::remove_file(&shell).unwrap();
    symlink(&marker, &shell).unwrap();
    assert!(validate_system_directory(&root, owner).is_err());
}

#[test]
fn writable_directory_without_marker_is_not_a_portable_installation() {
    use std::os::unix::fs::symlink;
    let uid = super::super::identity::LinuxUserContext::current()
        .unwrap()
        .process
        .uid;
    let temp_root =
        std::env::temp_dir().join(format!("tundra-installation-test-{}", std::process::id()));
    let root = crate::create_temp_dir(&temp_root, "installation").unwrap();
    std::fs::write(root.join("tundra-shell"), b"fixture").unwrap();
    assert!(validate_portable_directory(&root, uid).is_err());
    std::fs::write(
        root.join(PORTABLE_MARKER),
        crate::installation::PORTABLE_MARKER_CONTENT,
    )
    .unwrap();
    assert!(validate_portable_directory(&root, uid).is_ok());
    std::fs::remove_file(root.join("tundra-shell")).unwrap();
    symlink(PORTABLE_MARKER, root.join("tundra-shell")).unwrap();
    assert!(validate_portable_directory(&root, uid).is_err());
    std::fs::remove_dir_all(temp_root).unwrap();
}
