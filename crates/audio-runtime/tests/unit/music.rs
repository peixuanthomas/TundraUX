use crate::*;
use crate::{
    decode::Source,
    output::{Outputs, Stream},
};
use maudio::{backend::Backend, context::ContextBuilder};
use std::fs;
use tempfile::TempDir;

fn wav(dir: &TempDir, rate: u32, channels: u32) -> PathBuf {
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

#[test]
fn wav_duration_seek_and_probe_use_content_not_filename() {
    let dir = tempfile::tempdir().unwrap();
    let path = wav(&dir, 8_000, 1);
    assert!(is_audio_path(&path));
    assert!(!is_audio_path(Path::new("music.mp3.txt")));
    let renamed = dir.path().join("example.mp3");
    fs::rename(path, &renamed).unwrap();
    let mut snapshot = Snapshot::default();
    let mut source = Source::open(&renamed, &mut snapshot).unwrap();
    assert_eq!(snapshot.duration, Some(Duration::from_secs(1)));
    assert_eq!((source.rate, source.channels), (8_000, 1));
    source.seek(Duration::from_millis(500)).unwrap();
    let mut remaining = 0;
    loop {
        let count = source.read().unwrap().len();
        if count == 0 {
            break;
        }
        remaining += count;
        source.consume(count);
    }
    assert_eq!(remaining, 4_000);
    fs::write(&renamed, b"not music").unwrap();
    assert!(matches!(
        Source::open(&renamed, &mut snapshot),
        Err(AudioError::Decode)
    ));
}

fn virtual_outputs() -> Outputs {
    Outputs {
        context: Some(
            ContextBuilder::new()
                .preferred_backends([Backend::Null])
                .build()
                .unwrap(),
        ),
        ..Default::default()
    }
}

#[test]
fn rejected_device_initialization_allows_seeking_and_retrying_the_same_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = wav(&dir, 44_100, 2);
    let mut snapshot = Snapshot::default();
    let mut outputs = virtual_outputs();
    let mut stream = Stream::new(Source::open(&path, &mut snapshot).unwrap()).unwrap();
    stream.fill().unwrap();
    // An unsupported channel count makes miniaudio reject device initialization on every host.
    stream.source.channels = 255;
    assert_eq!(
        stream.play(&mut outputs, &snapshot),
        Err(AudioError::NoDevice)
    );
    stream.source.channels = 2;
    stream.seek(Duration::from_millis(500)).unwrap();
    stream.play(&mut outputs, &snapshot).unwrap();
    stream.pause();
}

#[test]
fn refresh_tracks_device_identity_and_reports_a_missing_selection() {
    let mut snapshot = Snapshot::default();
    let mut outputs = virtual_outputs();
    outputs.refresh(&mut snapshot).unwrap();
    snapshot.device = Some(0);
    snapshot.devices[0] = "Old device name".into();
    outputs.refresh(&mut snapshot).unwrap();
    assert_eq!(snapshot.device, Some(0));
    outputs.ids.clear();
    assert_eq!(outputs.refresh(&mut snapshot), Err(AudioError::DeviceLost));
    assert_eq!(snapshot.device, None);
    assert_eq!(snapshot.devices.len(), 1);
}

#[test]
fn output_pause_resume_volume_and_seek_use_no_real_device() {
    let dir = tempfile::tempdir().unwrap();
    let path = wav(&dir, 44_100, 2);
    let mut snapshot = Snapshot::default();
    let mut outputs = virtual_outputs();
    outputs.refresh(&mut snapshot).unwrap();
    assert!(!snapshot.devices.is_empty());
    snapshot.device = Some(0);
    let mut stream = Stream::new(Source::open(&path, &mut snapshot).unwrap()).unwrap();
    stream.play(&mut outputs, &snapshot).unwrap();
    snapshot.muted = true;
    stream.set_volume(&snapshot).unwrap();
    stream.pause();
    stream.seek(Duration::from_millis(800)).unwrap();
    stream.play(&mut outputs, &snapshot).unwrap();
    let timeout = std::time::Instant::now() + Duration::from_secs(3);
    while !stream.pump(&mut snapshot).unwrap() {
        assert!(std::time::Instant::now() < timeout);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(snapshot.position, Duration::from_secs(1));
}

#[test]
#[ignore = "requires ffmpeg"]
fn generated_audio_decodes_in_every_supported_format() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, codec) in [
        ("mp3", "libmp3lame"),
        ("wav", "pcm_s16le"),
        ("flac", "flac"),
        ("ogg", "vorbis"),
        ("m4a", "aac"),
        ("aac", "aac"),
    ] {
        let path = dir.path().join(format!("test.{ext}"));
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2",
                "-ac",
                "2",
                "-c:a",
                codec,
                "-strict",
                "experimental",
                "-metadata",
                "title=北海",
                "-metadata",
                "artist=Artist",
                "-metadata",
                "album=Album",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "{ext}");
        let mut state = Snapshot::default();
        let mut source = Source::open(&path, &mut state).unwrap_or_else(|e| panic!("{ext} {e:?}"));
        assert_eq!((source.rate, source.channels), (44_100, 2), "{ext}");
        if ext != "aac" {
            assert_eq!(state.title, "北海", "{ext}");
            assert_eq!(state.artist, "Artist", "{ext}");
            assert_eq!(state.album, "Album", "{ext}");
        }
        assert!(
            state
                .duration
                .is_some_and(|duration| (1.75..2.25).contains(&duration.as_secs_f64())),
            "{ext} {:?}",
            state.duration
        );
        source
            .seek(Duration::from_secs(1))
            .unwrap_or_else(|e| panic!("{ext} {e:?}"));
        let mut count = 0;
        let mut signal = false;
        loop {
            let samples = source.read().unwrap_or_else(|e| panic!("{ext} {e:?}"));
            if samples.is_empty() {
                break;
            }
            signal |= samples.iter().any(|sample| sample.abs() > 0.001);
            let size = samples.len();
            count += size;
            source.consume(size);
        }
        assert!(signal && (78_000..98_000).contains(&count), "{ext} {count}");
    }
}

#[test]
#[ignore = "requires a real output device"]
fn native_silent_playback_switches_output_and_closes_worker() {
    use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

    let dir = tempfile::tempdir().unwrap();
    let path = wav(&dir, 44_100, 2);
    let (runtime, process) = WatchdogRuntime::start(WatchdogConfig::new(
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
    let mut player = Player::start(&app).unwrap();
    let mut send = |command, done: fn(&Snapshot) -> bool| {
        player.send(command).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(state) = player.poll() {
                assert_eq!(state.error, None, "{state:?}");
                if done(&state) {
                    return state;
                }
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let devices = send(Command::RefreshDevices, |s| !s.devices.is_empty());
    send(Command::Volume(0), |s| s.volume == 0);
    fs::write(dir.path().join("ignore.txt"), b"not audio").unwrap();
    let folder = send(Command::AddFolder(dir.path().to_path_buf()), |s| {
        s.status == Status::Playing && !s.position.is_zero()
    });
    assert_eq!(folder.queue.as_slice(), std::slice::from_ref(&path));
    let paused = send(Command::Toggle, |s| s.status == Status::Paused);
    send(Command::Seek(Duration::from_secs(1)), |s| {
        s.status == Status::Paused && s.position == Duration::from_millis(999)
    });
    send(Command::Seek(paused.position), |s| {
        s.status == Status::Paused && s.position < Duration::from_millis(999)
    });
    send(Command::SetDevice(Some(0)), |s| s.device == Some(0));
    let resumed = send(Command::Toggle, |s| s.status == Status::Playing);
    assert!(resumed.position >= paused.position);
    send(Command::SetDevice(None), |s| {
        s.device.is_none() && s.status == Status::Playing
    });
    send(Command::Open(vec![path]), |s| {
        s.queue.len() == 2 && s.current == Some(1)
    });
    send(Command::Previous, |s| s.current == Some(0));
    send(Command::Stop, |s| {
        s.status == Status::Stopped && s.position.is_zero()
    });
    send(Command::Clear, |s| s.queue.is_empty());
    assert!(!devices.devices.is_empty());
    drop(player);
    runtime.shutdown().unwrap();
}
