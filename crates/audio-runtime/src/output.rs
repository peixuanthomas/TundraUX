use super::{AudioError, Snapshot, decode::Source};
use maudio::{
    audio::sample_rate::SampleRate,
    backend::Backend,
    context::{Context, ContextBuilder, ContextOps},
    data_source::sources::pcm_ring_buffer::{PcmRbRecv, PcmRbSend, PcmRingBuffer},
    device::{
        Device, DeviceOps,
        device_builder::{DeviceBuilder, DeviceBuilderOps},
        device_id::DeviceId,
    },
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Outputs {
    context: Option<Context>,
    ids: Vec<DeviceId>,
}

impl Outputs {
    fn context(&mut self) -> Result<&Context, AudioError> {
        if self.context.is_none() {
            // The Null backend would make playback appear successful on a silent machine.
            let backends = Backend::all_supported_on_this_platform()
                .filter(|backend| !matches!(backend, Backend::Null | Backend::Custom));
            let context = ContextBuilder::new()
                .preferred_backends(backends)
                .build()
                .map_err(|_| AudioError::NoDevice)?;
            self.context = Some(context);
        }
        self.context.as_ref().ok_or(AudioError::NoDevice)
    }

    pub fn refresh(&mut self, state: &mut Snapshot) -> Result<(), AudioError> {
        let selected = state.device.and_then(|index| state.devices.get(index));
        let outputs = self
            .context()?
            .get_devices()
            .map_err(|_| AudioError::NoDevice)?;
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
        state.device = selected.and_then(|name| devices.iter().position(|entry| entry == name));
        state.devices = devices;
        self.ids = ids;
        Ok(())
    }
}

pub(super) struct Stream {
    source: Source,
    output: Option<Device<f32>>,
    sender: PcmRbSend<f32>,
    receiver: Arc<Mutex<PcmRbRecv<f32>>>,
    written: u64,
    start: Duration,
    advanced: Instant,
}

impl Stream {
    pub fn new(source: Source) -> Result<Self, AudioError> {
        // Buffer a quarter second so normal scheduler delays do not starve the callback.
        let (sender, receiver) =
            PcmRingBuffer::new_f32((source.rate / 4).max(1), source.channels as u32)
                .map_err(|_| AudioError::NoDevice)?;
        Ok(Self {
            source,
            output: None,
            sender,
            receiver: Arc::new(Mutex::new(receiver)),
            written: 0,
            start: Duration::ZERO,
            advanced: Instant::now(),
        })
    }

    pub fn play(&mut self, outputs: &mut Outputs, state: &Snapshot) -> Result<(), AudioError> {
        self.pause();
        self.fill()?;
        let channels = self.source.channels;
        let mut builder = DeviceBuilder::playback().f32();
        builder
            .context(outputs.context()?)
            .sample_rate(SampleRate::try_from(self.source.rate).map_err(|_| AudioError::Decode)?)
            .playback_channels(channels as u32);
        if let Some(index) = state.device {
            builder.playback_device_id(outputs.ids.get(index).ok_or(AudioError::NoDevice)?);
        }
        let receiver = self.receiver.clone();
        let mut device = builder
            .with_callback(move |_, samples| {
                // Switching devices reuses the reader. The callback must never wait for it.
                let mut filled = 0;
                if let Ok(mut reader) = receiver.try_lock() {
                    while filled < samples.len() {
                        let frames = reader.read(&mut samples[filled..]).unwrap_or(0);
                        if frames == 0 {
                            break;
                        }
                        filled += frames * channels;
                    }
                }
                samples[filled..].fill(0.0);
            })
            .map_err(|_| AudioError::NoDevice)?;
        device
            .set_master_volume(gain(state))
            .map_err(|_| AudioError::DeviceLost)?;
        device.device_start().map_err(|_| AudioError::NoDevice)?;
        self.output = Some(device);
        self.advanced = Instant::now();
        Ok(())
    }

    pub fn set_volume(&self, state: &Snapshot) -> Result<(), AudioError> {
        if let Some(device) = &self.output {
            device
                .set_master_volume(gain(state))
                .map_err(|_| AudioError::DeviceLost)?;
        }
        Ok(())
    }

    pub fn pause(&mut self) {
        self.output = None;
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        self.pause();
        self.source.seek(position)?;
        let pending = self.sender.available_read();
        if pending != 0 {
            self.receiver
                .lock()
                .map_err(|_| AudioError::DeviceLost)?
                .seek_read(pending)
                .map_err(|_| AudioError::Seek)?;
        }
        self.written = 0;
        self.start = position;
        Ok(())
    }

    fn fill(&mut self) -> Result<(), AudioError> {
        let mut free = self.sender.available_write() as usize;
        let channels = self.source.channels;
        while free > 0 {
            let samples = self.source.read()?;
            if samples.is_empty() {
                break;
            }
            let frames = self
                .sender
                .write(&samples[..samples.len().min(free * channels)])
                .map_err(|_| AudioError::DeviceLost)?;
            if frames == 0 {
                break;
            }
            self.source.consume(frames * channels);
            self.written += frames as u64;
            free -= frames;
        }
        Ok(())
    }

    pub fn pump(&mut self, state: &mut Snapshot) -> Result<bool, AudioError> {
        if !self
            .output
            .as_ref()
            .is_some_and(|device| device.is_started())
        {
            return Err(AudioError::DeviceLost);
        }
        self.fill()?;
        let pending = self.sender.available_read();
        let played = self.written - u64::from(pending);
        let position =
            self.start + Duration::from_secs_f64(played as f64 / f64::from(self.source.rate));
        if position != state.position {
            self.advanced = Instant::now();
            state.position = position;
        } else if self.advanced.elapsed() > Duration::from_secs(2) {
            return Err(AudioError::DeviceLost);
        }
        Ok(pending == 0 && self.source.read()?.is_empty())
    }
}

fn gain(state: &Snapshot) -> f32 {
    if state.muted {
        0.0
    } else {
        f32::from(state.volume) / 100.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/music.rs"]
mod tests;
