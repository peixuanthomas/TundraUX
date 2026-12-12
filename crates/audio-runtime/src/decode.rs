use super::{AudioError, Snapshot};
use lofty::{config::ParseOptions, file::TaggedFileExt, probe::Probe, tag::Accessor};
use std::fs::File;
use std::io::{BufReader, Seek};
use std::path::Path;
use std::time::Duration;
use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::common::Limit;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

pub(super) struct Source {
    format: Box<dyn FormatReader>,
    codec: Box<dyn AudioDecoder>,
    id: u32,
    pub rate: u32,
    pub channels: usize,
    samples: Vec<f32>,
    offset: usize,
}

impl Source {
    pub fn open(path: &Path, state: &mut Snapshot) -> Result<Self, AudioError> {
        if !path.is_file() {
            return Err(AudioError::ReadFile);
        }
        let mut file = File::open(path).map_err(|_| AudioError::ReadFile)?;
        // Read tags separately because some decoders discard the RIFF INFO list.
        let options = ParseOptions::new()
            .read_properties(false)
            .read_cover_art(false);
        let probe = Probe::new(BufReader::new(&mut file)).options(options);
        if let Ok(probe) = probe.guess_file_type()
            && let Ok(tags) = probe.read()
            && let Some(tag) = tags.primary_tag().or_else(|| tags.first_tag())
        {
            for (field, value) in [
                (&mut state.title, tag.title()),
                (&mut state.artist, tag.artist()),
                (&mut state.album, tag.album()),
            ] {
                if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
                    *field = value
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(512)
                        .collect();
                }
            }
        }
        file.rewind().map_err(|_| AudioError::ReadFile)?;
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|ext| ext.to_str()) {
            hint.with_extension(extension);
        }
        let input = MediaSourceStream::new(Box::new(file), Default::default());
        let options = MetadataOptions::default().limit_visual_bytes(Limit::Maximum(0));
        let format = symphonia::default::get_probe()
            .probe(&hint, input, Default::default(), options)
            .map_err(|_| AudioError::Decode)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(AudioError::Decode)?;
        let id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|codec| codec.audio())
            .ok_or(AudioError::Decode)?;
        let codec = symphonia::default::get_codecs()
            .make_audio_decoder(params, &Default::default())
            .map_err(|_| AudioError::Decode)?;
        state.duration = track
            .time_base
            .zip(track.duration)
            .and_then(|(base, duration)| base.calc_duration(duration))
            .and_then(|time| Duration::try_from_secs_f64(time.as_secs_f64()).ok())
            .filter(|time| !time.is_zero());
        let mut source = Self {
            format,
            codec,
            id,
            rate: 0,
            channels: 0,
            samples: Vec::new(),
            offset: 0,
        };
        if !source.decode_packet()? {
            return Err(AudioError::Decode);
        }
        Ok(source)
    }

    fn decode_packet(&mut self) -> Result<bool, AudioError> {
        while let Some(packet) = self.format.next_packet().map_err(|_| AudioError::Decode)? {
            if packet.track_id != self.id {
                continue;
            }
            let decoded = self.codec.decode(&packet).map_err(|_| AudioError::Decode)?;
            if decoded.frames() == 0 {
                continue;
            }
            let rate = decoded.spec().rate();
            let channels = decoded.spec().channels().count();
            if !(1..=32).contains(&channels)
                || !(1..=768_000).contains(&rate)
                || (self.rate != 0 && (rate != self.rate || channels != self.channels))
            {
                return Err(AudioError::Decode);
            }
            self.rate = rate;
            self.channels = channels;
            decoded.copy_to_vec_interleaved(&mut self.samples);
            self.offset = 0;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn read(&mut self) -> Result<&[f32], AudioError> {
        if self.offset == self.samples.len() && !self.decode_packet()? {
            return Ok(&[]);
        }
        Ok(&self.samples[self.offset..])
    }

    pub fn consume(&mut self, count: usize) {
        self.offset += count;
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        let time = Time::from_millis_u64(position.as_millis() as u64);
        let target = SeekTo::Time {
            time,
            track_id: Some(self.id),
        };
        let seek = self
            .format
            .seek(SeekMode::Accurate, target)
            .map_err(|_| AudioError::Seek)?;
        self.codec.reset();
        self.samples.clear();
        self.offset = 0;
        // A container can seek to the previous packet boundary. Trim its lead-in.
        if let Some(base) = self
            .format
            .default_track(TrackType::Audio)
            .and_then(|track| track.time_base)
            && seek.required_ts > seek.actual_ts
            && let Some(delta) = base.calc_duration(seek.required_ts.abs_delta(seek.actual_ts))
        {
            let frames = (delta.as_secs_f64() * f64::from(self.rate)).round() as usize;
            let mut remaining = frames.saturating_mul(self.channels);
            while remaining > 0 {
                let count = self.read()?.len().min(remaining);
                if count == 0 {
                    break;
                }
                self.consume(count);
                remaining -= count;
            }
        }
        Ok(())
    }
}
