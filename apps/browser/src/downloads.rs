use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};
use tundra_sdk::web::{DOWNLOAD_LIMIT, Library};

pub(super) fn alternate_name(requested: &Path, collisions: u64) -> Option<OsString> {
    let mut name = requested.file_stem()?.to_os_string();
    name.push(format!(" ({})", collisions.checked_add(1)?));
    if let Some(extension) = requested.extension() {
        name.push(".");
        name.push(extension);
    }
    Some(name)
}

pub(super) fn record(library: &mut Arc<Library>, path: PathBuf) -> bool {
    // JSON cannot round-trip non-Unicode paths. The native download itself stays usable.
    if !path.is_absolute() || path.to_str().is_none() || library.downloads.first() == Some(&path) {
        return false;
    }
    let downloads = &mut Arc::make_mut(library).downloads;
    downloads.retain(|saved| saved != &path);
    downloads.insert(0, path);
    downloads.truncate(DOWNLOAD_LIMIT);
    true
}
