use crate::process_host::registry::SdkApp;
use std::io;
use storage::StorageManager;
use workspace_protocol::{HomePreferences, HomeUpdate};

pub(crate) fn read(storage: &StorageManager, user: &str) -> io::Result<HomePreferences> {
    let saved = storage.load_state().map_err(io::Error::other)?;
    let get = |name| {
        let entries: Vec<String> =
            serde_json::from_str(saved.values.get(&format!("home.{name}.{user}"))?).ok()?;
        let mut seen = std::collections::HashSet::new();
        Some(
            entries
                .into_iter()
                .map(|id| match id.as_str() {
                    "music-next" | "packages-next" => SdkApp::canonical_key(&id).to_owned(),
                    _ => id,
                })
                .filter(|id| seen.insert(id.clone()))
                .collect(),
        )
    };
    Ok(HomePreferences {
        order: get("order").unwrap_or_default(),
        shortcuts: get("shortcuts"),
    })
}

pub(crate) fn save(storage: &StorageManager, user: &str, update: &HomeUpdate) -> io::Result<()> {
    let (name, entries) = match update {
        HomeUpdate::Order(entries) => ("order", entries),
        HomeUpdate::Shortcuts(entries) => ("shortcuts", entries),
    };
    let mut saved = storage.load_state().map_err(io::Error::other)?;
    saved.values.insert(
        format!("home.{name}.{user}"),
        serde_json::to_string(entries)?,
    );
    storage.save_state(&saved).map_err(io::Error::other)
}
