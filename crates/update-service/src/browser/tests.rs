use super::*;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const CHECKSUM: &[u8] = include_bytes!("fixtures/release.sha256");
const SIGNATURE: &[u8] = include_bytes!("fixtures/release.sha256.asc");
const NAME: &str = "brave-v1.101.63-darwin-arm64.zip";

#[test]
fn authenticates_published_checksum_and_binds_it_to_the_named_package() {
    assert_eq!(
        release::authenticated_digest(CHECKSUM, SIGNATURE, NAME).unwrap(),
        "44ac91aa8a19482614a6385229a5aa8814b7774670ebedf5400b87229be53cf0"
    );
    assert!(release::authenticated_digest(CHECKSUM, SIGNATURE, "other.zip").is_err());
    let mut corrupted = CHECKSUM.to_vec();
    corrupted[0] = b'5';
    assert!(release::authenticated_digest(&corrupted, SIGNATURE, NAME).is_err());
    assert!(release::authenticated_digest(CHECKSUM, &SIGNATURE[..500], NAME).is_err());
}

#[test]
fn signed_download_must_be_complete_match_the_digest_and_not_be_cancelled() {
    let data = vec![42u8; 128 * 1024];
    let release = Release {
        version: "1.0.0".into(),
        size: data.len() as u64,
    };
    let digest = format!("{:x}", Sha256::digest(&data));
    let cancel = UpdateCancellation::default();
    let download = |input: &[u8]| {
        let mut output = Vec::new();
        release::verify_download(&release, input, &mut output, &digest, &cancel, &mut |_| {})?;
        Ok::<_, UpdateError>(output)
    };
    assert_eq!(download(&data).unwrap(), data);
    assert!(download(&data[..data.len() - 1]).is_err());
    assert!(download(&vec![1; data.len()]).is_err());
    assert!(download(&vec![1; data.len() + 1]).is_err());
    let cancelled = release::verify_download(
        &release,
        data.as_slice(),
        &mut Vec::new(),
        &digest,
        &cancel,
        &mut |_| cancel.cancel(),
    );
    assert!(cancelled.unwrap_err().is_cancelled());
    assert!(check(temp().path(), &cancel).unwrap_err().is_cancelled());
}

fn temp() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}

fn staged(root: &Path, version: &str) -> tempfile::TempDir {
    let slot = tempfile::Builder::new()
        .prefix(&format!("brave-{version}-"))
        .rand_bytes(12)
        .tempdir_in(root)
        .unwrap();
    let file = slot.path().join(release::executable().unwrap());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "test engine").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    slot
}

fn publish(root: &Path, version: &str) -> Engine {
    activate(
        root,
        staged(root, version),
        read_versions(root).unwrap(),
        &UpdateCancellation::default(),
        |_| Ok(()),
    )
    .unwrap()
}

#[test]
fn rollback_requires_a_distinct_backup_with_an_executable() {
    let temp = temp();
    let root = temp.path();
    assert_eq!(recovery(root), Recovery::default());
    let first = publish(root, "1.0.0");
    assert!(recovery(root).can_reinstall);
    assert!(!recovery(root).can_rollback);
    let mut invalid = read_versions(root).unwrap().unwrap();
    invalid.previous = Some(invalid.active.clone());
    invalid.publish(root).unwrap();
    assert!(!recovery(root).can_rollback);
    assert!(rollback(root, &UpdateCancellation::default(), |_| panic!()).is_err());
    let second = publish(root, "1.1.0");
    assert!(recovery(root).can_rollback);
    fs::remove_file(second.executable).unwrap();
    assert!(recovery(root).can_rollback);
    fs::remove_file(first.executable).unwrap();
    assert!(!recovery(root).can_rollback);
    assert!(recovery(root).can_reinstall);
}

#[test]
fn failed_or_cancelled_probes_preserve_current_and_backup() {
    let temp = temp();
    let root = temp.path();
    let first = publish(root, "1.0.0");
    let second = publish(root, "1.1.0");
    for cancelled in [false, true] {
        let cancel = UpdateCancellation::default();
        let slot = staged(root, "1.2.0");
        let candidate = slot.path().to_owned();
        let result = activate(root, slot, read_versions(root).unwrap(), &cancel, |_| {
            if cancelled {
                cancel.cancel();
                Ok(())
            } else {
                Err(io::Error::other("sandbox unavailable"))
            }
        });
        assert_eq!(result.unwrap_err().is_cancelled(), cancelled);
        assert!(!candidate.exists());
        assert_eq!(installed(root).unwrap().as_ref(), Some(&second));
    }
    let cancel = UpdateCancellation::default();
    assert_eq!(rollback(root, &cancel, |_| Ok(())).unwrap(), first);
    assert!(!recovery(root).can_rollback);
    assert!(!second.executable.exists());
    assert!(rollback(root, &cancel, |_| panic!()).is_err());
}

#[test]
fn rollback_tests_the_backup_under_lock_and_preserves_both_slots_on_failure() {
    let temp = temp();
    let root = temp.path();
    let backup = publish(root, "1.0.0");
    let current = publish(root, "1.1.0");
    let pointer = fs::read(root.join(POINTER)).unwrap();
    for cancelled in [false, true] {
        let cancel = UpdateCancellation::default();
        let result = rollback(root, &cancel, |path| {
            assert_eq!(path, backup.executable);
            assert_eq!(installed(root).unwrap().as_ref(), Some(&current));
            assert!(uninstall(root).is_err());
            if cancelled {
                cancel.cancel();
                Ok(())
            } else {
                Err(io::Error::other("unable to launch renderer"))
            }
        });
        assert_eq!(result.unwrap_err().is_cancelled(), cancelled);
        assert_eq!(fs::read(root.join(POINTER)).unwrap(), pointer);
        assert!(current.executable.is_file());
        assert!(backup.executable.is_file());
    }
    assert_eq!(
        rollback(root, &UpdateCancellation::default(), |_| Ok(())).unwrap(),
        backup
    );
}

#[test]
fn update_checks_and_installations_reject_a_downgrade_before_download() {
    let temp = temp();
    let root = temp.path();
    let active = publish(root, "1.10.0");
    let slots = read_versions(root).unwrap();
    let mut release = Release {
        version: "1.9.9".into(),
        size: 1,
    };
    assert!(candidate_version(&release, slots.as_ref()).is_err());
    assert!(
        install(
            root,
            &release,
            &mut |_| panic!(),
            &UpdateCancellation::default(),
            |_| panic!()
        )
        .is_err()
    );
    assert_eq!(installed(root).unwrap(), Some(active));
    for version in ["1.10.0", "1.11.0"] {
        release.version = version.into();
        assert!(candidate_version(&release, slots.as_ref()).is_ok());
    }
}

#[test]
fn install_retry_reclaims_interrupted_extraction_before_checking_space() {
    let temp = temp();
    let root = temp.path();
    let backup = publish(root, "1.0.0");
    let current = publish(root, "1.1.0");
    let interrupted = staged(root, "1.2.0").keep();
    let unrelated = root.join("brave-1.2.0-0123456789ab");
    fs::write(&unrelated, b"keep").unwrap();
    let cancel = UpdateCancellation::default();
    let release = Release {
        version: "1.2.0".into(),
        size: 1,
    };
    let result = install(
        root,
        &release,
        &mut |_| cancel.cancel(),
        &cancel,
        |_| panic!(),
    );
    assert!(result.unwrap_err().is_cancelled());
    assert!(!interrupted.exists());
    assert!(current.executable.is_file());
    assert!(backup.executable.is_file());
    assert_eq!(fs::read(&unrelated).unwrap(), b"keep");
}

#[test]
fn repairing_a_missing_executable_preserves_the_working_backup() {
    let temp = temp();
    let root = temp.path();
    let backup = publish(root, "1.0.0");
    let broken = publish(root, "1.1.0");
    fs::remove_file(&broken.executable).unwrap();
    assert!(installed(root).is_err());
    assert!(recovery(root).can_reinstall);
    assert!(recovery(root).can_rollback);
    let repaired = publish(root, "1.1.0");
    assert_eq!(installed(root).unwrap(), Some(repaired));
    assert_eq!(
        rollback(root, &UpdateCancellation::default(), |_| Ok(())).unwrap(),
        backup
    );
}

#[test]
fn repair_does_not_replace_a_working_backup_with_an_unlaunchable_executable() {
    let temp = temp();
    let root = temp.path();
    let backup = publish(root, "1.0.0");
    let broken = publish(root, "1.1.0");
    let cancel = UpdateCancellation::default();
    let repaired = activate(
        root,
        staged(root, "1.1.0"),
        read_versions(root).unwrap(),
        &cancel,
        |path| {
            if path == broken.executable {
                Err(io::Error::other("missing browser dependencies"))
            } else {
                Ok(())
            }
        },
    )
    .unwrap();
    assert!(!broken.executable.exists());
    assert_eq!(installed(root).unwrap(), Some(repaired));
    assert_eq!(rollback(root, &cancel, |_| Ok(())).unwrap(), backup);
}

#[test]
fn engine_lock_excludes_concurrent_writers_and_releases_with_a_duplicate_open() {
    let temp = temp();
    let root = temp.path();
    let owner = acquire(root).unwrap();
    // A duplicate keeps the same open file description alive across the fork-to-exec window.
    let duplicate = owner.0.try_clone().unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                assert_eq!(
                    uninstall(root).unwrap_err().to_string(),
                    i18n::tr!("browser-engine-busy")
                );
            });
        }
    });
    drop(owner);
    let next = acquire(root).unwrap();
    drop(duplicate);
    assert!(uninstall(root).is_err());
    drop(next);
    uninstall(root).unwrap();
}

#[test]
fn reinstall_keeps_only_one_backup_and_uninstall_preserves_unrelated_files() {
    let temp = temp();
    let root = temp.path();
    let data = root.join("bookmarks");
    fs::write(&data, "private").unwrap();
    assert_eq!(installed(root).unwrap(), None);
    let old = publish(root, "1.0.0");
    let current = publish(root, "1.1.0");
    let new = publish(root, "1.1.0");
    assert_ne!(current, new);
    assert!(!old.executable.exists());
    assert!(current.executable.exists());
    assert_eq!(installed(root).unwrap(), Some(new.clone()));
    let lock = acquire(root).unwrap();
    assert!(uninstall(root).is_err());
    drop(lock);
    uninstall(root).unwrap();
    assert_eq!(installed(root).unwrap(), None);
    assert_eq!(recovery(root), Recovery::default());
    assert!(!current.executable.exists());
    assert!(!new.executable.exists());
    assert_eq!(fs::read_to_string(data).unwrap(), "private");
}

#[test]
fn rejects_unsafe_state_downgrades_and_insufficient_space_before_downloading() {
    for value in ["1.2.3-beta.2", "../../foo", "1.0.0+dev", "0", "v1.0.0"] {
        assert!(release::version(value).is_err());
    }
    assert!(release::check_space(100, 101).is_err());
    assert!(release::check_space(100, 100).is_ok());
    let temp = temp();
    let root = temp.path();
    fs::write(
        root.join(POINTER),
        r#"{"active":"../brave-1.0.0-123456789012"}"#,
    )
    .unwrap();
    assert!(installed(root).is_err());
    assert_eq!(recovery(root), Recovery::default());
    uninstall(root).unwrap();
    let current = publish(root, "2.0.0");
    let target = Release {
        version: "1.0.0".into(),
        size: 1,
    };
    assert!(
        install(
            root,
            &target,
            &mut |_| panic!(),
            &UpdateCancellation::default(),
            |_| panic!()
        )
        .is_err()
    );
    assert_eq!(installed(root).unwrap(), Some(current));
}

#[test]
fn rejects_parent_paths_and_unsafe_links_in_packages() {
    let temp = temp();
    let folder = temp.path().join("staged");
    fs::create_dir(&folder).unwrap();
    for (name, target) in [
        ("../escape", None),
        ("folder/link", Some("../../escape")),
        ("absolute", Some("/tmp/not-an-engine")),
    ] {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        if let Some(target) = target {
            writer
                .add_symlink(name, target, SimpleFileOptions::default())
                .unwrap();
        } else {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"invalid").unwrap();
        }
        let archive = writer.finish().unwrap();
        assert!(archive::extract(archive, &folder, &UpdateCancellation::default()).is_err());
        assert!(!temp.path().join("escape").exists());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_framework_can_use_confined_relative_aliases() {
    let temp = temp();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .add_symlink(
            "Framework/Versions/Current",
            "A",
            SimpleFileOptions::default(),
        )
        .unwrap();
    writer
        .add_symlink(
            "Framework/MacOS/helper",
            "../Versions/Current/helper",
            SimpleFileOptions::default(),
        )
        .unwrap();
    writer
        .start_file("Framework/Versions/A/helper", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"payload").unwrap();
    archive::extract(
        writer.finish().unwrap(),
        temp.path(),
        &UpdateCancellation::default(),
    )
    .unwrap();
    assert_eq!(
        fs::read(temp.path().join("Framework/MacOS/helper")).unwrap(),
        b"payload"
    );
}

#[test]
#[ignore = "downloads the official stable browser package and launches a sandboxed Chromium process"]
fn live_stable_install_probe_and_uninstall() {
    let temp = temp();
    let root = temp.path().join("browser-engine");
    let cancel = UpdateCancellation::default();
    let release = check(&root, &cancel).unwrap();
    let mut phases = Vec::new();
    let engine = install(
        &root,
        &release,
        &mut |status| {
            if phases.last() != Some(&status.phase) {
                eprintln!("{} {status:?}", release.version);
                phases.push(status.phase);
            }
        },
        &cancel,
        browser_runtime::probe,
    )
    .unwrap();
    assert_eq!(
        phases,
        [
            Phase::Checking,
            Phase::Downloading,
            Phase::Extracting,
            Phase::Verifying
        ]
    );
    assert_eq!(installed(&root).unwrap().as_ref(), Some(&engine));
    // Simulate a later installation whose executable has disappeared.
    let broken = publish(&root, &release.version);
    fs::remove_file(broken.executable).unwrap();
    let restored = rollback(&root, &cancel, browser_runtime::probe).unwrap();
    assert_eq!(restored, engine);
    assert_eq!(installed(&root).unwrap().as_ref(), Some(&engine));
    uninstall(&root).unwrap();
    assert_eq!(installed(&root).unwrap(), None);
    assert!(!engine.executable.exists());
}
