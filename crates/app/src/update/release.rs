//! Verified Linux downloads for portable installations and the Ubuntu image.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Seek, Write};
use std::os::unix::fs::PermissionsExt;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    state: String,
}

pub(super) fn check(
    identity: &BuildIdentity,
    api_root: &str,
    cancel: &UpdateCancellation,
) -> Result<UpdateCheckResult, UpdateError> {
    cancel.check()?;
    if std::env::consts::ARCH != "x86_64" {
        return Err(UpdateError::new(
            "No Linux release archive is available for this architecture",
        ));
    }
    let client = Client::new(Duration::from_secs(30), cancel)?;
    let base = format!("{api_root}/repos/{GITHUB_OWNER}/{GITHUB_REPO}");
    let release: Release = get_json(&client, &format!("{base}/releases/latest"))?;
    let payload = select_payload(&release)?;
    resolve_release(identity, &client, &base, release, payload)
}

pub(super) fn check_ubuntu(
    identity: &BuildIdentity,
    cancel: &UpdateCancellation,
) -> Result<UpdateCheckResult, UpdateError> {
    let client = Client::new(Duration::from_secs(30), cancel)?;
    let base = format!("{API_ROOT}/repos/{GITHUB_OWNER}/{GITHUB_REPO}");
    let releases = get_json(&client, &format!("{base}/releases?per_page=100"))?;
    let Some((release, payload)) = ubuntu_release(releases)? else {
        return Ok(UpdateCheckResult {
            default_branch: String::new(),
            head_sha: String::new(),
            relation: UpdateRelation::Unknown,
            commits: Vec::new(),
            release: None,
            git_tree: None,
        });
    };
    resolve_release(identity, &client, &base, release, payload)
}

fn ubuntu_release(releases: Vec<Release>) -> Result<Option<(Release, ReleaseUpdate)>, UpdateError> {
    let latest = releases
        .into_iter()
        .filter_map(|release| {
            if release.draft || release.prerelease {
                return None;
            }
            let version = release
                .tag_name
                .strip_prefix("ubuntu-v")
                .or_else(|| release.tag_name.strip_prefix('v'))?;
            let parsed = Version::parse(version).ok()?;
            if !parsed.pre.is_empty() || !parsed.build.is_empty() {
                return None;
            }
            let name = format!("tundraux-{version}-ubuntu-system-x86_64.tar.gz");
            release
                .assets
                .iter()
                .any(|a| a.name == name && a.state == "uploaded")
                .then_some((parsed, release, name))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((version, release, name)) = latest else {
        return Ok(None);
    };
    let payload = named_payload(&release, &version, &[name])?;
    Ok(Some((release, payload)))
}

fn resolve_release(
    identity: &BuildIdentity,
    client: &Client,
    base: &str,
    release: Release,
    payload: ReleaseUpdate,
) -> Result<UpdateCheckResult, UpdateError> {
    // target_commitish can name a moving branch. Resolve the actual release tag instead.
    let mut url = reqwest::Url::parse(&format!("{base}/commits/"))
        .map_err(|e| UpdateError::new(e.to_string()))?;
    url.path_segments_mut()
        .map_err(|_| UpdateError::new("Invalid GitHub URL"))?
        .pop_if_empty()
        .push(&release.tag_name);
    let commit: ApiCommitRef = get_json(client, url.as_str())?;
    if !git::is_commit_sha(&commit.sha) {
        return Err(UpdateError::new("Release tag did not resolve to a commit"));
    }
    let remote = parse_version(&payload.version).map_err(|e| UpdateError::new(e.to_string()))?;
    let local =
        parse_version(&identity.package_version).map_err(|e| UpdateError::new(e.to_string()))?;
    let relation = release_relation(identity, &local, &remote, &commit.sha);
    Ok(UpdateCheckResult {
        default_branch: release.tag_name,
        head_sha: commit.sha.clone(),
        relation,
        commits: vec![UpdateCommit {
            sha: commit.sha,
            message: release.body.unwrap_or_default(),
        }],
        release: Some(payload),
        git_tree: None,
    })
}

fn release_relation(
    identity: &BuildIdentity,
    local: &Version,
    remote: &Version,
    sha: &str,
) -> UpdateRelation {
    if remote > local {
        UpdateRelation::Behind { remote_ahead: 1 }
    } else if remote < local {
        UpdateRelation::Ahead { local_ahead: 1 }
    } else if identity.commit_sha.as_deref() == Some(sha) && !identity.dirty {
        UpdateRelation::Identical
    } else {
        // A beta build with the same package version can explicitly return to the release.
        UpdateRelation::Unknown
    }
}

fn select_payload(release: &Release) -> Result<ReleaseUpdate, UpdateError> {
    if release.draft || release.prerelease {
        return Err(UpdateError::new(
            "The release channel requires a published stable release",
        ));
    }
    let version = release
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&release.tag_name);
    let parsed = parse_version(version).map_err(|_| UpdateError::new("Invalid release version"))?;
    if !parsed.pre.is_empty() || !parsed.build.is_empty() {
        return Err(UpdateError::new("Invalid stable release version"));
    }
    let names = [
        format!("TundraUX-{}-linux-x86_64-portable.tar.gz", release.tag_name),
        format!("tundraux-{version}-linux-x86_64-portable.tar.gz"),
    ];
    named_payload(release, &parsed, &names)
}

fn named_payload(
    release: &Release,
    parsed: &Version,
    names: &[String],
) -> Result<ReleaseUpdate, UpdateError> {
    let archives: Vec<_> = release
        .assets
        .iter()
        .filter(|a| a.state == "uploaded" && names.contains(&a.name))
        .collect();
    if archives.len() != 1 {
        return Err(UpdateError::new(
            "Release must contain exactly one matching Linux archive",
        ));
    }
    let archive = archives[0];
    let checksum_names = [
        format!("{}.sha256", archive.name),
        archive.name.replace(".tar.gz", ".sha256"),
        "SHA256SUMS".into(),
    ];
    let checksum = checksum_names
        .iter()
        .find_map(|name| {
            release
                .assets
                .iter()
                .find(|a| a.state == "uploaded" && &a.name == name)
        })
        .ok_or_else(|| UpdateError::new("Release has no SHA-256 checksum asset"))?;
    validate_asset_url(&archive.browser_download_url)?;
    validate_asset_url(&checksum.browser_download_url)?;
    let prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{}/",
        release.tag_name
    );
    for asset in [archive, checksum] {
        if asset.browser_download_url != format!("{prefix}{}", asset.name) {
            return Err(UpdateError::new(
                "Release asset does not match its tag and name",
            ));
        }
    }
    Ok(ReleaseUpdate {
        version: parsed.to_string(),
        archive_name: archive.name.clone(),
        archive_url: archive.browser_download_url.clone(),
        checksum_url: checksum.browser_download_url.clone(),
    })
}

fn validate_asset_url(value: &str) -> Result<(), UpdateError> {
    let url = reqwest::Url::parse(value).map_err(|e| UpdateError::new(e.to_string()))?;
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !url
            .path()
            .starts_with(&format!("/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/"))
    {
        return Err(UpdateError::new(
            "Release asset URL is outside the project releases",
        ));
    }
    Ok(())
}

pub(super) fn prepare(
    platform: &dyn Platform,
    check: &UpdateCheckResult,
    progress: &mut dyn FnMut(UpdateProgress),
    cancel: &UpdateCancellation,
) -> Result<PreparedUpdate, UpdateError> {
    cancel.check()?;
    let paths = platform
        .app_paths()
        .map_err(|e| UpdateError::new(e.to_string()))?;
    let work = platform::create_temp_dir(&paths.cache_path().join("updates"), "release")
        .map_err(|e| UpdateError::new(e.to_string()))?;
    let mut owned = WorkDirectory::new(work.clone());
    let result = (|| {
        let archive = download_verified(check, &work, progress, cancel)?;
        extract_executables(archive, &work, cancel)?;
        let prepared = PreparedUpdate {
            work_dir: work.clone(),
            target_sha: check.head_sha.clone(),
            shell_exe: work.join(SHELL_FILE),
        };
        validate_update_probe(&prepared.shell_exe, &check.head_sha, cancel)?;
        Ok(prepared)
    })();
    owned.finish(result)
}

pub(super) fn stage(
    platform: &dyn Platform,
    check: &UpdateCheckResult,
    install_dir: &Path,
    progress: &mut dyn FnMut(UpdateProgress),
    cancel: &UpdateCancellation,
) -> Result<StagedUpdate, UpdateError> {
    let paths = platform
        .app_paths()
        .map_err(|e| UpdateError::new(e.to_string()))?;
    let cache = paths.cache_path();
    fs::create_dir_all(cache)?;
    let archive = download_verified(check, cache, progress, cancel)?;
    stage_verified_archive(archive, install_dir, &check.head_sha, cancel)
}

fn stage_verified_archive(
    archive: impl Read,
    install_dir: &Path,
    target_sha: &str,
    cancel: &UpdateCancellation,
) -> Result<StagedUpdate, UpdateError> {
    stage_transaction(install_dir, target_sha, cancel, |new_dir| {
        extract_executables(archive, new_dir, cancel)?;
        // Persist the complete payload before the recovery journal can advertise it.
        rustix::fs::syncfs(File::open(new_dir)?).map_err(io::Error::from)?;
        Ok(())
    })
}

pub(super) fn download_verified(
    check: &UpdateCheckResult,
    cache: &Path,
    progress: &mut dyn FnMut(UpdateProgress),
    cancel: &UpdateCancellation,
) -> Result<File, UpdateError> {
    cancel.check()?;
    let release = check
        .release
        .as_ref()
        .ok_or_else(|| UpdateError::new("Missing release target"))?;
    validate_asset_url(&release.archive_url)?;
    validate_asset_url(&release.checksum_url)?;
    let client = Client::new(Duration::from_secs(600), cancel)?;
    let mut checksum = String::new();
    checked(client.get(&release.checksum_url).send()?)?
        .take(64 * 1024)
        .read_to_string(&mut checksum)?;
    let expected = checksum_for(&checksum, &release.archive_name)?;
    notify(
        progress,
        UpdatePhase::Downloading,
        "Downloading Linux release archive",
    );
    let response = checked(client.get(&release.archive_url).send()?)?;
    let total = response.content_length();
    let mut archive = tempfile::tempfile_in(cache)?;
    download_archive(response, &mut archive, total, &expected, progress, cancel)?;
    notify(
        progress,
        UpdatePhase::Staging,
        "Verifying release executables and Vim runtime",
    );
    archive.rewind()?;
    Ok(archive)
}

fn checksum_for(text: &str, name: &str) -> Result<String, UpdateError> {
    let mut matches = text.lines().filter_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(hash)
    });
    let hash = matches
        .next()
        .ok_or_else(|| UpdateError::new("Archive is missing from release checksums"))?;
    if matches.next().is_some() || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(UpdateError::new("Invalid or duplicate release checksum"));
    }
    Ok(hash.to_ascii_lowercase())
}

pub(super) fn download_archive(
    mut input: impl Read,
    mut output: impl Write,
    total: Option<u64>,
    expected: &str,
    progress: &mut dyn FnMut(UpdateProgress),
    cancel: &UpdateCancellation,
) -> Result<(), UpdateError> {
    cancel.check()?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut received = 0;
    loop {
        cancel.check()?;
        let size = input.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        received += size as u64;
        if received > 2 * 1024 * 1024 * 1024 {
            return Err(UpdateError::new("Release archive exceeds the size limit"));
        }
        output.write_all(&buffer[..size])?;
        hash.update(&buffer[..size]);
        progress(UpdateProgress {
            phase: UpdatePhase::Downloading,
            message: "Downloading Linux release archive".into(),
            detail: UpdateProgressDetail::Download {
                received,
                total,
                finished: false,
            },
        });
    }
    if total.is_some_and(|value| value != received) || format!("{:x}", hash.finalize()) != expected
    {
        return Err(UpdateError::new(
            "Release archive SHA-256 verification failed",
        ));
    }
    output.flush()?;
    progress(UpdateProgress {
        phase: UpdatePhase::Downloading,
        message: "Release download verified".into(),
        detail: UpdateProgressDetail::Download {
            received,
            total,
            finished: true,
        },
    });
    Ok(())
}

fn extract_executables(
    input: impl Read,
    destination: &Path,
    cancel: &UpdateCancellation,
) -> Result<(), UpdateError> {
    extract_payload(input, destination, cancel, false)
}

pub(super) fn extract_payload(
    input: impl Read,
    destination: &Path,
    cancel: &UpdateCancellation,
    system: bool,
) -> Result<(), UpdateError> {
    cancel.check()?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(
        cancellation::CancellableReader(input, cancel),
    ));
    let mut found = std::collections::BTreeSet::new();
    let mut root = None;
    let mut expanded = 0u64;
    for entry in archive.entries()? {
        cancel.check()?;
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(UpdateError::new("Unsafe release archive path"));
        }
        expanded = expanded.saturating_add(entry.size());
        if expanded > 4 * 1024 * 1024 * 1024 {
            return Err(UpdateError::new(
                "Expanded release archive exceeds the size limit",
            ));
        }
        let components: Vec<_> = path.components().collect();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let executable = name == SHELL_FILE;
        let vim = components
            .get(1)
            .is_some_and(|part| part.as_os_str() == "vim");
        let assets = system
            && components
                .get(1)
                .is_some_and(|part| part.as_os_str() == "assets");
        let metadata = system
            && components.len() == 2
            && matches!(
                name,
                platform::installation::PORTABLE_MARKER
                    | "LICENSE"
                    | "LICENSE.weathr"
                    | "LICENSE.opencode"
            );
        if !executable && !vim && !assets && !metadata {
            copy_stream(&mut entry, &mut io::sink(), cancel)?;
            continue;
        }
        let kind = entry.header().entry_type();
        if executable && (components.len() != 2 || !kind.is_file())
            || metadata && !kind.is_file()
            || (vim || assets) && !(kind.is_file() || kind.is_dir())
            || kind.is_dir() && entry.size() != 0
        {
            return Err(UpdateError::new(
                "Invalid release executable or Vim runtime entry",
            ));
        }
        let archive_root = PathBuf::from(components[0].as_os_str());
        if root.as_ref().is_some_and(|value| value != &archive_root) {
            return Err(UpdateError::new(
                "Release executables and Vim runtime have different archive roots",
            ));
        }
        root = Some(archive_root);
        let relative: PathBuf = components[1..]
            .iter()
            .map(|part| part.as_os_str())
            .collect();
        if !found.insert(relative.clone()) {
            return Err(UpdateError::new(
                "Duplicate release executable or Vim runtime entry",
            ));
        }
        let output = destination.join(&relative);
        let mut parent = destination.to_owned();
        for component in relative.parent().unwrap().components() {
            parent.push(component.as_os_str());
            fs::create_dir_all(&parent)?;
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o755))?;
        }
        if kind.is_dir() {
            fs::create_dir_all(&output)?;
            fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
            continue;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)?;
        copy_stream(&mut entry, &mut file, cancel)?;
        let mode = if executable || relative == Path::new("vim/vim") {
            0o755
        } else {
            0o644
        };
        fs::set_permissions(output, fs::Permissions::from_mode(mode))?;
    }
    if !found.contains(Path::new(SHELL_FILE)) {
        return Err(UpdateError::new("Release is missing Shell"));
    }
    if system {
        use platform::installation::{PORTABLE_MARKER, UBUNTU_MARKER_CONTENT};
        if fs::read(destination.join(PORTABLE_MARKER))? != UBUNTU_MARKER_CONTENT.as_bytes() {
            return Err(UpdateError::new(i18n::tr!("settings-ubuntu-incompatible")));
        }
        for code in ["zh-CN", "en-US"] {
            let manifest = destination.join(format!("assets/locales/{code}/manifest.toml"));
            if !manifest.is_file() || fs::metadata(manifest)?.len() == 0 {
                return Err(UpdateError::new(i18n::tr!("settings-ubuntu-incompatible")));
            }
        }
    }
    super::vim::validate_bundle(&destination.join("vim"))
}

#[cfg(test)]
#[path = "../../tests/unit/update_release.rs"]
mod tests;
