use super::{AudioError, Snapshot, decode::Source};
use maudio::{
    audio::sample_rate::SampleRate,
    backend::Backend,
    context::{Context, ContextBuilder, ContextOps},
    device::{
        Device, DeviceOps,
        device_builder::{DeviceBuilder, DeviceBuilderOps},
        device_id::DeviceId,
    },
};
use ringbuf::{
    HeapCons, HeapProd, HeapRb,
    traits::{Consumer, Observer, Producer},
    wrap::Wrap,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Outputs {
    context: Option<(Backend, Context)>,
    ids: Vec<DeviceId>,
}

impl Outputs {
    fn context(&mut self) -> Result<&(Backend, Context), AudioError> {
        if self.context.is_none() {
            // The Null backend would make playback appear successful on a silent machine.
            self.context = Backend::all_supported_on_this_platform()
                .filter(|backend| !matches!(backend, Backend::Null | Backend::Custom))
                .find_map(|backend| {
                    let context = ContextBuilder::new()
                        .preferred_backends(&[backend])
                        .build()
                        .ok()?;
                    Some((backend, context))
                });
        }
        self.context.as_ref().ok_or(AudioError::NoDevice)
    }

    pub fn refresh(&mut self, state: &mut Snapshot) -> Result<(), AudioError> {
        let (_, context) = self.context()?;
        let Some(outputs) = context
            .get_devices()
            .ok()
            .filter(|outputs| !outputs.playback.is_empty())
        else {
            // Let a retry reconnect if the host audio service has restarted.
            *self = Self::default();
            state.device = None;
            state.devices.clear();
            return Err(AudioError::NoDevice);
        };
        let (ids, devices): (Vec<_>, Vec<String>) = outputs
            .playback
            .iter()
            .map(|output| {
                let name = output
                    .device_name()
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                (output.device_id(), name)
            })
            .unzip();
        let selected = state.device;
        state.device = selected
            .and_then(|index| self.ids.get(index))
            .and_then(|id| ids.iter().position(|entry| entry == id));
        state.devices = devices;
        self.ids = ids;
        if selected.is_some() && state.device.is_none() {
            return Err(AudioError::DeviceLost);
        }
        Ok(())
    }
}

/// A bounded queue of interleaved f32 samples shared by Music and video playback.
pub struct PcmOutput {
    output: Option<Device<f32>>,
    sender: HeapProd<f32>,
    written: u64,
}

impl PcmOutput {
    fn new(rate: u32, channels: usize) -> Result<Self, AudioError> {
        // Buffer a quarter second so normal scheduler delays do not starve the callback.
        let size = (rate as usize / 4).max(1) * channels;
        let buffer = HeapRb::try_new(size).map_err(|_| AudioError::NoDevice)?;
        Ok(Self {
            output: None,
            sender: HeapProd::new(Arc::new(buffer)),
            written: 0,
        })
    }

    /// Opens the default output device for a stereo decoder.
    pub fn stereo(rate: u32, volume: u8) -> Result<Self, AudioError> {
        let mut pcm = Self::new(rate, 2)?;
        pcm.play(rate, 2, &mut Outputs::default(), None, volume)?;
        Ok(pcm)
    }

    fn play(
        &mut self,
        rate: u32,
        channels: usize,
        outputs: &mut Outputs,
        selected: Option<usize>,
        volume: u8,
    ) -> Result<(), AudioError> {
        // Device IDs are valid only for the backend that enumerated them.
        let backends = [outputs.context()?.0];
        let mut builder = DeviceBuilder::playback().f32();
        builder
            .backends(&backends)
            .sample_rate(SampleRate::try_from(rate).map_err(|_| AudioError::Decode)?)
            .playback_channels(channels as u32);
        if let Some(index) = selected {
            builder.playback_device_id(outputs.ids.get(index).ok_or(AudioError::NoDevice)?);
        }
        // maudio can retain an unused callback after initialization fails. Only a running
        // device may take the queue's sole reader, so seeking and retrying remain possible.
        let buffer = Arc::downgrade(self.sender.rb_ref());
        let mut receiver = None;
        let mut device = builder
            .with_callback(move |_, samples| {
                if receiver.is_none() {
                    receiver = buffer.upgrade().map(HeapCons::new);
                }
                let filled = receiver
                    .as_mut()
                    .map_or(0, |reader| reader.pop_slice(samples));
                samples[filled..].fill(0.0);
            })
            .map_err(|_| AudioError::NoDevice)?;
        device
            .set_master_volume(f32::from(volume.min(100)) / 100.0)
            .map_err(|_| AudioError::DeviceLost)?;
        device.device_start().map_err(|_| AudioError::NoDevice)?;
        self.output = Some(device);
        Ok(())
    }

    pub fn set_volume(&self, volume: u8) -> Result<(), AudioError> {
        if let Some(device) = &self.output {
            device
                .set_master_volume(f32::from(volume.min(100)) / 100.0)
                .map_err(|_| AudioError::DeviceLost)?;
        }
        Ok(())
    }

    pub fn available(&self) -> usize {
        self.sender.vacant_len()
    }

    pub fn write(&mut self, samples: &[f32]) -> usize {
        let count = self.sender.push_slice(samples);
        self.written += count as u64;
        count
    }

    /// Clock playback from samples actually consumed, excluding underrun silence.
    pub fn played(&self) -> Result<u64, AudioError> {
        if !self
            .output
            .as_ref()
            .is_some_and(|device| device.is_started())
        {
            return Err(AudioError::DeviceLost);
        }
        Ok(self.written - self.sender.occupied_len() as u64)
    }
}

pub(super) struct Stream {
    source: Source,
    pcm: PcmOutput,
    start: Duration,
    advanced: Instant,
}

impl Stream {
    pub fn new(source: Source) -> Result<Self, AudioError> {
        Ok(Self {
            pcm: PcmOutput::new(source.rate, source.channels)?,
            source,
            start: Duration::ZERO,
            advanced: Instant::now(),
        })
    }

    pub fn play(&mut self, outputs: &mut Outputs, state: &Snapshot) -> Result<(), AudioError> {
        self.pause();
        self.fill()?;
        self.pcm.play(
            self.source.rate,
            self.source.channels,
            outputs,
            state.device,
            if state.muted { 0 } else { state.volume },
        )?;
        self.advanced = Instant::now();
        Ok(())
    }

    pub fn set_volume(&self, state: &Snapshot) -> Result<(), AudioError> {
        self.pcm
            .set_volume(if state.muted { 0 } else { state.volume })
    }

    pub fn pause(&mut self) {
        self.pcm.output = None;
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        self.pause();
        self.source.seek(position)?;
        HeapCons::new(self.pcm.sender.rb_ref().clone()).clear();
        self.pcm.written = 0;
        self.start = position;
        Ok(())
    }

    fn fill(&mut self) -> Result<(), AudioError> {
        let mut free = self.pcm.available();
        while free > 0 {
            let samples = self.source.read()?;
            let count = self.pcm.write(&samples[..samples.len().min(free)]);
            if count == 0 {
                break;
            }
            self.source.consume(count);
            free -= count;
        }
        Ok(())
    }

    pub fn pump(&mut self, state: &mut Snapshot) -> Result<bool, AudioError> {
        self.fill()?;
        let consumed = self.pcm.played()?;
        let played = consumed / self.source.channels as u64;
        let position =
            self.start + Duration::from_secs_f64(played as f64 / f64::from(self.source.rate));
        if position != state.position {
            self.advanced = Instant::now();
            state.position = position;
        } else if self.advanced.elapsed() > Duration::from_secs(2) {
            return Err(AudioError::DeviceLost);
        }
        Ok(consumed == self.pcm.written && self.source.read()?.is_empty())
    }
}

#[cfg(test)]
#[path = "../tests/unit/music.rs"]
mod tests;
