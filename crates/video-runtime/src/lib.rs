//! Read-only, cancellable playback of local video files.
mod audio;
mod mjpeg;
mod probe;
mod tools;

use platform::{ManagedChild, ManagedCommand};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};
use std::time::{Duration, Instant};

const IO_WAIT: Duration = Duration::from_millis(5);
const STALL_LIMIT: Duration = Duration::from_secs(10);
const INPUT_OPTIONS: [&str; 6] = [
    "-v",
    "error",
    "-protocol_whitelist",
    "file",
    "-format_whitelist",
    "mov,matroska,webm,avi,mpeg,mpegts,asf,flv,ogg",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    MissingTools,
    Read,
    Unsupported,
    Decode,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    path: PathBuf,
    ffmpeg: PathBuf,
    pub duration: Duration,
    pub size: [u32; 2],
    pub audio: bool,
    frame_rate: [u32; 2],
    mpeg_stream: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub position: Duration,
    pub bounds: [u32; 2],
    pub speed_percent: u16,
    pub playing: bool,
    /// A live resolution limit for terminals that accept inline JPEG.
    pub jpeg_height: Option<&'a AtomicU16>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    pub size: [u32; 2],
    pub rgba: Arc<[u8]>,
    pub jpeg: Option<Arc<[u8]>>,
    pub position: Duration,
    pub audio_unavailable: bool,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("size", &self.size)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

fn spawn(command: &mut Command) -> Result<ManagedChild, Error> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_managed()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::MissingTools
            } else {
                Error::Read
            }
        })
}

impl Source {
    pub fn fitted_size(&self, [width, height]: [u32; 2]) -> [u32; 2] {
        let scale = (f64::from(width.min(1920)) / f64::from(self.size[0]))
            .min(f64::from(height.min(1200)) / f64::from(self.size[1]))
            .min(1.0);
        self.size
            .map(|side| (f64::from(side) * scale).round().max(1.) as u32)
    }

    fn decoder(&self, position: Duration) -> Command {
        let mut decoder = Command::new(&self.ffmpeg);
        decoder
            .args(["-nostdin", "-threads", "2", "-filter_threads", "2"])
            .args(INPUT_OPTIONS)
            .arg("-ss")
            .arg(format!("{:.6}", position.as_secs_f64()));
        decoder
    }

    fn video_decoder(
        &self,
        position: Duration,
        [width, height]: [u32; 2],
        fps: f64,
        playing: bool,
        jpeg: bool,
    ) -> Result<ManagedChild, Error> {
        // MPEG program and transport streams can seek past the last keyframe.
        // Decode a bounded lead-in and let the fps filter discard it before scaling.
        let lead = if self.mpeg_stream {
            position.min(Duration::from_secs(10))
        } else {
            Duration::ZERO
        };
        let mut video = self.decoder(position - lead);
        // Let fps keep the frame covering the seek point, even when an audio
        // encoder delay puts the last video timestamp just before that point.
        video
            .args(["-noaccurate_seek", "-i"])
            .arg(&self.path)
            .args(["-map", "0:V:0", "-an", "-sn", "-dn"]);
        let filter = format!(
            "fps={fps:.6}:start_time={:.6}:eof_action=pass,scale={width}:{height}:flags=bilinear,setsar=1",
            lead.as_secs_f64()
        );
        if !playing {
            video.args(["-frames:v", "1"]);
        }
        video.arg("-vf").arg(filter).args(["-threads", "1"]);
        if jpeg {
            spawn(video.args(["-c:v", "mjpeg", "-q:v", "4", "-f", "mpjpeg", "pipe:1"]))
        } else {
            spawn(video.args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"]))
        }
    }

    pub fn play(
        &self,
        request: Request<'_>,
        volume: &AtomicU8,
        cancelled: &AtomicBool,
        mut present: impl FnMut(Frame),
    ) -> Result<(), Error> {
        if cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        probe::check_file(&self.path)?;
        let speed = f64::from(request.speed_percent.clamp(50, 200)) / 100.;
        let fps =
            (f64::from(self.frame_rate[0]) / f64::from(self.frame_rate[1])).clamp(1., 30. / speed);
        // Seeking exactly to EOF yields no frame. Keep the last frame visible at End.
        let position = request.position.min(
            self.duration
                .saturating_sub(Duration::from_secs_f64(1. / fps)),
        );
        let limit = request.jpeg_height.filter(|_| request.playing);
        let jpeg = limit.is_some();
        let frame_size = || {
            let [w, mut h] = request.bounds;
            if let Some(limit) = limit {
                h = h.min(u32::from(limit.load(Ordering::Relaxed)));
            }
            self.fitted_size([w, h])
        };
        let mut size = frame_size();
        let mut child = self.video_decoder(position, size, fps, request.playing, jpeg)?;
        let mut pixels = if jpeg {
            Vec::new()
        } else {
            vec![0; (size[0] * size[1] * 4) as usize]
        };
        let mut stream = mjpeg::Stream::default();
        let mut clock = audio::Clock::new();
        let mut index = 0_u64;
        let interval = Duration::from_secs_f64(1. / (fps * speed));
        loop {
            let due = interval.mul_f64(index as f64);
            let target = position + due.mul_f64(speed);
            let mut encoded = None;
            let next_size = frame_size();
            if jpeg && target < self.duration && size != next_size {
                // Reopen only the video stream. Audio keeps playing on its original clock.
                size = next_size;
                child = self.video_decoder(target, size, fps, true, true)?;
                stream = mjpeg::Stream::default();
            }
            let mut offset = 0;
            let mut progress = Instant::now();
            loop {
                if jpeg {
                    if let Some(frame) = stream.next()? {
                        encoded = Some(frame);
                        break;
                    }
                } else if offset == pixels.len() {
                    break;
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err(Error::Cancelled);
                }
                let buffer = if jpeg {
                    stream.buffer()
                } else {
                    &mut pixels[offset..]
                };
                match child
                    .read_stdout_timeout(buffer, IO_WAIT)
                    .map_err(|_| Error::Decode)?
                {
                    Some(0) => {
                        // Some system builds only have the raw video encoder.
                        if index == 0 && jpeg {
                            drop(child);
                            return self.play(
                                Request {
                                    jpeg_height: None,
                                    ..request
                                },
                                volume,
                                cancelled,
                                present,
                            );
                        }
                        if index == 0
                            || offset != 0
                            || (jpeg && !stream.finished())
                            || !child.wait().is_ok_and(|exit| exit.success())
                        {
                            return Err(Error::Decode);
                        }
                        let end = (self.duration - position).div_f64(speed);
                        clock.wait_until(
                            end.min(interval.mul_f64(index as f64)),
                            volume,
                            cancelled,
                        )?;
                        return Ok(());
                    }
                    Some(n) => {
                        if jpeg {
                            stream.advance(n);
                        } else {
                            offset += n;
                        }
                        progress = Instant::now();
                    }
                    None if progress.elapsed() >= STALL_LIMIT => return Err(Error::Decode),
                    None => {
                        clock.tick(volume);
                    }
                }
            }
            if index == 0 {
                clock.start(self, position, speed, request.playing, volume);
            }
            let elapsed = clock.wait_until(due, volume, cancelled)?;
            if index == 0 || elapsed < due + interval {
                present(Frame {
                    position: if request.playing {
                        target.min(self.duration)
                    } else {
                        request.position.min(self.duration)
                    },
                    size,
                    rgba: Arc::from(pixels.as_slice()),
                    jpeg: encoded,
                    audio_unavailable: clock.unavailable,
                });
            }
            if !request.playing {
                return Ok(());
            }
            index += 1;
        }
    }
}
