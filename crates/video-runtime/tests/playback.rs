use platform::ManagedCommand;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};
use video_runtime::{Error, Request, Source};

fn clip(extension: &str, audio: bool, size: &str) -> (tempfile::TempDir, Source) {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .canonicalize()
        .unwrap()
        .join(format!("短片 test.{extension}"));
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-nostdin",
        "-f",
        "lavfi",
        "-i",
        &format!("testsrc2=s={size}:r=24:d=2"),
    ]);
    if audio {
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=300:duration=2.015",
            "-c:a",
            "aac",
        ]);
    }
    let codec = match extension {
        "webm" => "libvpx-vp9",
        "m2ts" => {
            // A transport stream can have no keyframe between the seek point and EOF.
            cmd.args(["-f", "mpegts", "-g", "72"]);
            "mpeg2video"
        }
        _ => "mpeg4",
    };
    let output = cmd
        .args(["-threads", "1", "-c:v", codec])
        .arg(&path)
        .output_managed()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source = Source::open(&path, || false).unwrap();
    assert_eq!(source.audio, audio);
    (root, source)
}

fn request<'a>() -> Request<'a> {
    Request {
        bounds: [96, 60],
        speed_percent: 100,
        playing: false,
        jpeg_height: None,
        position: Duration::ZERO,
    }
}

#[test]
#[cfg(any(
    all(target_arch = "x86_64", any(windows, target_os = "linux")),
    all(target_arch = "aarch64", target_os = "macos")
))]
fn bundled_tools_play_and_seek_without_path() {
    // Isolate PATH from the other tests, which use the system encoder to make clips.
    if std::env::var_os("PATH").is_some_and(|path| !path.is_empty()) {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bundled_tools_play_and_seek_without_path"])
            .env("PATH", "")
            .status_managed()
            .unwrap();
        assert!(status.success());
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap().join("短片 test.mp4");
    std::fs::write(&path, include_bytes!("fixtures/clip.mp4")).unwrap();
    let source = Source::open(&path, || false).unwrap();
    assert_eq!(source.duration, Duration::from_secs(20));
    assert!(source.audio);
    let mut frames = Vec::new();
    for seconds in [0, 5] {
        let r = Request {
            position: Duration::from_secs(seconds),
            bounds: [32, 18],
            ..request()
        };
        source
            .play(r, &AtomicU8::new(0), &AtomicBool::new(false), |frame| {
                frames.push(frame)
            })
            .unwrap();
    }
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].rgba.len(), 32 * 18 * 4);
    assert_ne!(frames[0].rgba, frames[1].rgba);
    let height = std::sync::atomic::AtomicU16::new(1200);
    let mut sizes = Vec::new();
    source
        .play(
            Request {
                playing: true,
                jpeg_height: Some(&height),
                position: Duration::from_millis(19_000),
                ..request()
            },
            &AtomicU8::new(0),
            &AtomicBool::new(false),
            |frame| {
                assert!(frame.rgba.is_empty());
                let bytes = frame.jpeg.unwrap();
                assert!(bytes.starts_with(&[0xff, 0xd8, 0xff]) && bytes.ends_with(&[0xff, 0xd9]));
                sizes.push(frame.size);
                height.store(10, Ordering::Relaxed);
            },
        )
        .unwrap();
    assert!(sizes.len() >= 2);
    assert!(sizes[0][1] > 10);
    assert_eq!(sizes.last().unwrap()[1], 10);
}

#[test]
#[ignore = "requires FFmpeg with VP9, MPEG-2 and MPEG-4 encoders"]
fn common_containers_seek_to_distinct_stills_and_release_the_input() {
    for ext in ["mp4", "webm", "mkv", "avi", "mov", "m2ts"] {
        // Matroska includes the AAC encoder delay in the container duration.
        let (root, source) = clip(ext, ext == "mkv", "160x90");
        let mut frames = Vec::new();
        let mut r = request();
        for pos in [Duration::ZERO, Duration::from_secs(1), source.duration] {
            r.position = pos;
            source
                .play(r, &AtomicU8::new(0), &AtomicBool::new(false), |frame| {
                    frames.push(frame)
                })
                .unwrap_or_else(|error| panic!("{ext} at {pos:?}: {error:?}"));
        }
        assert_eq!(frames.len(), 3);
        assert!(
            frames
                .iter()
                .all(|f| f.size == [96, 54] && f.rgba.len() == 96 * 54 * 4)
        );
        assert_ne!(frames[0].rgba, frames[1].rgba);
        assert_ne!(frames[1].rgba, frames[2].rgba);
        assert_eq!(frames[2].position, source.duration);
        root.close().unwrap();
    }
}

#[test]
#[ignore = "requires FFmpeg with MPEG-4 and AAC encoders"]
fn full_size_playback_keeps_delivering_frames_from_start_and_after_seek() {
    let (_root, source) = clip("mp4", true, "1920x1200");
    for position in [Duration::ZERO, Duration::from_secs(1)] {
        let r = Request {
            position,
            bounds: [1920, 1200],
            playing: true,
            ..request()
        };
        let mut positions = Vec::new();
        source
            .play(r, &AtomicU8::new(0), &AtomicBool::new(false), |frame| {
                assert_eq!(frame.size, r.bounds);
                positions.push(frame.position);
            })
            .unwrap();
        assert_eq!(positions.first(), Some(&position));
        assert!(positions.len() > 4, "{positions:?}");
        assert!(
            positions.last().unwrap() > &Duration::from_millis(1700),
            "{positions:?}"
        );
    }
}

#[test]
#[ignore = "requires FFmpeg"]
fn double_speed_uses_media_time_and_cancels_without_playing_to_the_end() {
    let (_root, source) = clip("mp4", true, "160x90");
    let mut r = request();
    r.playing = true;
    r.speed_percent = 200;
    let volume = AtomicU8::new(0);
    let stop = AtomicBool::new(false);
    let mut positions = Vec::new();
    let start = Instant::now();
    source
        .play(r, &volume, &stop, |frame| positions.push(frame.position))
        .unwrap();
    assert!(start.elapsed() >= Duration::from_millis(900));
    assert!(positions.len() > 4);
    assert!(positions.windows(2).all(|pair| pair[1] > pair[0]));
    assert!(positions.last().unwrap() > &Duration::from_millis(1700));
    let result = source.play(r, &volume, &stop, |_| stop.store(true, Ordering::Release));
    assert_eq!(result, Err(Error::Cancelled));
}

#[test]
fn a_renamed_playlist_is_never_treated_as_a_local_movie() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap().join("playlist.mp4");
    std::fs::write(&path, "ffconcat version 1.0\nfile 'track.mkv'\n").unwrap();
    assert_eq!(Source::open(&path, || false), Err(Error::Unsupported));
}
