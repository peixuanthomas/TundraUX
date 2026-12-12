use super::*;
use audio_runtime::PcmOutput;

const RATE: u32 = 48_000;

struct Sound {
    child: ManagedChild,
    output: PcmOutput,
    samples: [f32; 2048],
    leftover: usize,
    written: u64,
    eof: bool,
    volume: u8,
}

impl Sound {
    fn open(source: &Source, position: Duration, speed: f64, volume: u8) -> Result<Self, Error> {
        let output = PcmOutput::stereo(RATE, volume).map_err(|_| Error::Decode)?;
        let child = spawn(
            source
                .decoder(position)
                .arg("-i")
                .arg(&source.path)
                .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af"])
                .arg(format!(
                    "aresample={RATE}:async=1:first_pts=0,atempo={speed}"
                ))
                .args([
                    "-ac",
                    "2",
                    "-f",
                    if cfg!(target_endian = "little") {
                        "f32le"
                    } else {
                        "f32be"
                    },
                    "pipe:1",
                ]),
        )?;
        Ok(Self {
            child,
            output,
            samples: [0.; 2048],
            leftover: 0,
            written: 0,
            eof: false,
            volume,
        })
    }

    fn tick(&mut self, volume: u8) -> Result<Option<Duration>, Error> {
        if self.volume != volume {
            self.output.set_volume(volume).map_err(|_| Error::Decode)?;
            self.volume = volume;
        }
        while !self.eof && self.output.available() >= 2 {
            let count = self.samples.len().min(self.output.available()) / 2 * 2;
            let bytes = bytemuck::cast_slice_mut(&mut self.samples[..count]);
            let Some(n) = self
                .child
                .read_stdout_timeout(&mut bytes[self.leftover..], Duration::ZERO)
                .map_err(|_| Error::Decode)?
            else {
                break;
            };
            if n == 0 {
                if self.written == 0 || !self.child.wait().is_ok_and(|exit| exit.success()) {
                    return Err(Error::Decode);
                }
                self.eof = true;
                break;
            }
            // A pipe read can end partway through a stereo pair.
            let length = self.leftover + n;
            let samples = length / 8 * 2;
            self.written += self.output.write(&self.samples[..samples]) as u64;
            self.leftover = length % 8;
            if self.leftover != 0 {
                bytemuck::cast_slice_mut::<_, u8>(&mut self.samples)
                    .copy_within(length - self.leftover..length, 0);
            }
        }
        let played = self.output.played().map_err(|_| Error::Decode)?;
        if self.eof && played == self.written {
            return Ok(None);
        }
        Ok(Some(Duration::from_secs_f64(
            played as f64 / (2. * f64::from(RATE)),
        )))
    }
}

pub(super) struct Clock {
    sound: Option<Sound>,
    elapsed: Duration,
    advanced: Instant,
    pub unavailable: bool,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            sound: None,
            elapsed: Duration::ZERO,
            advanced: Instant::now(),
            unavailable: false,
        }
    }

    pub fn start(
        &mut self,
        source: &Source,
        position: Duration,
        speed: f64,
        playing: bool,
        volume: &AtomicU8,
    ) {
        if source.audio && playing {
            self.sound = Sound::open(source, position, speed, volume.load(Ordering::Relaxed)).ok();
            self.unavailable = self.sound.is_none();
        }
        self.advanced = Instant::now();
    }

    pub fn tick(&mut self, volume: &AtomicU8) -> Duration {
        if let Some(sound) = &mut self.sound {
            match sound.tick(volume.load(Ordering::Relaxed)) {
                Ok(Some(played))
                    if played != self.elapsed
                        || self.advanced.elapsed() < Duration::from_secs(2) =>
                {
                    if played != self.elapsed {
                        self.elapsed = played;
                        self.advanced = Instant::now();
                    }
                    return self.elapsed;
                }
                Ok(None) => {}
                _ => self.unavailable = true,
            }
            // A missing device or a shorter audio track must not stall the video.
            self.sound = None;
            self.advanced = Instant::now();
        }
        self.elapsed + self.advanced.elapsed()
    }

    pub fn wait_until(
        &mut self,
        due: Duration,
        volume: &AtomicU8,
        cancelled: &AtomicBool,
    ) -> Result<Duration, Error> {
        while !cancelled.load(Ordering::Acquire) {
            let elapsed = self.tick(volume);
            if elapsed >= due {
                return Ok(elapsed);
            }
            std::thread::sleep((due - elapsed).min(IO_WAIT));
        }
        Err(Error::Cancelled)
    }
}
