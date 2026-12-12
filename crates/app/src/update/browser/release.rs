use super::{Client, File, Path, UpdateCancellation, UpdateError, Version};
use crate::update::Response;
use pgp::composed::{Deserializable, DetachedSignature, SignedPublicKey};
use pgp::crypto::hash::HashAlgorithm;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, Write};
use std::time::Duration;

const ROOT: &str = "https://github.com/brave/brave-browser/releases";
const RELEASE_KEY: &[u8] = include_bytes!("brave-release.asc");
const MAX_DOWNLOAD: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Release {
    pub version: String,
    pub size: u64,
}

fn unavailable() -> UpdateError {
    UpdateError::new(i18n::tr!("browser-engine-unavailable"))
}

pub(super) fn version(value: &str) -> Result<Version, UpdateError> {
    let version = Version::parse(value).map_err(|_| unavailable())?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(unavailable());
    }
    Ok(version)
}

pub(super) fn executable() -> Result<&'static str, UpdateError> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("brave"),
        ("windows", "x86_64") => Ok("brave.exe"),
        ("macos", "aarch64") => Ok("Brave Browser.app/Contents/MacOS/Brave Browser"),
        _ => Err(UpdateError::new(i18n::tr!("browser-engine-unsupported"))),
    }
}

fn asset(version: &str) -> Result<String, UpdateError> {
    Ok(match executable()? {
        "brave" => format!("brave-browser-{version}-linux-amd64.zip"),
        "brave.exe" => format!("brave-v{version}-win32-x64.zip"),
        _ => format!("brave-v{version}-darwin-arm64.zip"),
    })
}

fn response(request: Result<Response, UpdateError>) -> Result<Response, UpdateError> {
    match request {
        Ok(r) if r.status().is_success() && r.url().scheme() == "https" => Ok(r),
        Err(e) if e.is_cancelled() => Err(e),
        _ => Err(unavailable()),
    }
}

pub fn check(cancel: &UpdateCancellation) -> Result<Release, UpdateError> {
    cancel.check()?;
    executable()?;
    let client = Client::new(Duration::from_secs(30), cancel)?;
    // The stable release redirect works without using the shared GitHub API quota.
    let latest = response(client.head(format!("{ROOT}/latest")).send())?;
    let tag = latest
        .url()
        .as_str()
        .strip_prefix(&format!("{ROOT}/tag/v"))
        .ok_or_else(unavailable)?;
    let version = version(tag)?.to_string();
    let name = asset(&version)?;
    let archive = response(
        client
            .head(format!("{ROOT}/download/v{version}/{name}"))
            .send(),
    )?;
    let size = archive
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
        .filter(|size| (1..=MAX_DOWNLOAD).contains(size))
        .ok_or_else(unavailable)?;
    Ok(Release { version, size })
}

fn signature_error() -> UpdateError {
    UpdateError::new(i18n::tr!("browser-engine-signature"))
}

pub(super) fn authenticated_digest(
    checksum: &[u8],
    signature: &[u8],
    name: &str,
) -> Result<String, UpdateError> {
    let (key, _) =
        SignedPublicKey::from_armor_single(RELEASE_KEY).map_err(|_| signature_error())?;
    let (signature, _) =
        DetachedSignature::from_armor_single(signature).map_err(|_| signature_error())?;
    if !matches!(
        signature.signature.hash_alg(),
        Some(HashAlgorithm::Sha256 | HashAlgorithm::Sha384 | HashAlgorithm::Sha512)
    ) {
        return Err(signature_error());
    }
    signature
        .verify(&key, checksum)
        .map_err(|_| signature_error())?;
    let mut fields = std::str::from_utf8(checksum)
        .map_err(|_| signature_error())?
        .split_ascii_whitespace();
    let digest = fields.next().ok_or_else(signature_error)?;
    if digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
        || fields.next().map(|s| s.trim_start_matches('*')) != Some(name)
        || fields.next().is_some()
    {
        return Err(signature_error());
    }
    Ok(digest.to_ascii_lowercase())
}

fn metadata(client: &Client, url: String) -> Result<Vec<u8>, UpdateError> {
    let mut bytes = Vec::new();
    response(client.get(url).send())?
        .take(16 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 {
        return Err(signature_error());
    }
    Ok(bytes)
}

pub(super) fn check_space(available: u64, required: u64) -> Result<(), UpdateError> {
    if available < required {
        return Err(UpdateError::new(i18n::tr!("browser-engine-no-space")));
    }
    Ok(())
}

impl Release {
    pub(super) fn download(
        &self,
        client: &Client,
        directory: &Path,
        cancel: &UpdateCancellation,
        progress: &mut dyn FnMut(u64),
    ) -> Result<File, UpdateError> {
        if !(1..=MAX_DOWNLOAD).contains(&self.size) {
            return Err(unavailable());
        }
        check_space(fs2::available_space(directory)?, self.size)?;
        let name = asset(&self.version)?;
        let url = format!("{ROOT}/download/v{}/{name}", self.version);
        let checksum = metadata(client, format!("{url}.sha256"))?;
        let signature = metadata(client, format!("{url}.sha256.asc"))?;
        let digest = authenticated_digest(&checksum, &signature, &name)?;
        cancel.check()?;
        let source = response(client.get(url).send())?;
        let mut file = tempfile::tempfile_in(directory)?;
        self.verify_download(source, &mut file, &digest, cancel, progress)?;
        file.rewind()?;
        Ok(file)
    }

    pub(super) fn verify_download(
        &self,
        mut source: impl Read,
        file: &mut impl Write,
        digest: &str,
        cancel: &UpdateCancellation,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), UpdateError> {
        let mut received = 0;
        let mut hash = Sha256::new();
        let mut buffer = [0; 65536];
        let mut next_progress = 0;
        loop {
            cancel.check()?;
            let n = source.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > self.size {
                return Err(UpdateError::new(i18n::tr!("browser-engine-damaged")));
            }
            file.write_all(&buffer[..n])?;
            hash.update(&buffer[..n]);
            if received >= next_progress || received == self.size {
                progress(received);
                next_progress = received + 256 * 1024;
            }
        }
        if received != self.size || format!("{:x}", hash.finalize()) != digest {
            return Err(UpdateError::new(i18n::tr!("browser-engine-damaged")));
        }
        Ok(())
    }
}
