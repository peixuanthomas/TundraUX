use std::{fs, path::PathBuf};
use tempfile::TempDir;
use watchdog::{
    AppCriticality, AppDescriptor, AppId, AppWatchdog, WatchdogConfig, WatchdogRuntime,
};

pub(crate) fn wav(dir: &TempDir, rate: u32, channels: u32) -> PathBuf {
    let path = dir.path().join("Music 你好.WaV");
    let mut bytes = b"RIFF".to_vec();
    let size = rate * channels * 2;
    bytes.extend((size + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    for value in [
        16u32,
        1 | channels << 16,
        rate,
        size,
        0x00100000 | (channels * 2),
    ] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    bytes.resize(size as usize + 44, 0);
    fs::write(&path, bytes).unwrap();
    path
}

pub(crate) fn test_runtime(dir: &TempDir) -> (WatchdogRuntime, AppWatchdog) {
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        dir.path().join("reports"),
        dir.path().join("fallback"),
        dir.path().join("state"),
        "music-test",
        env!("CARGO_PKG_VERSION"),
    ))
    .unwrap();
    let app = process
        .register_app(AppDescriptor::new(
            AppId::from_static("music"),
            "Music",
            env!("CARGO_PKG_VERSION"),
            AppCriticality::Optional,
        ))
        .unwrap();
    (runtime, app)
}
