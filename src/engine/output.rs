//! The device the stream plays on.
use cpal::traits::{DeviceTrait, HostTrait};

/// The default output device and the format it runs at.
pub struct Output {
    pub(super) device: cpal::Device,
    pub(super) config: cpal::StreamConfig,
}

impl Output {
    pub fn open_default() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no audio output device")?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("cannot query the audio device: {e}"))?;
        if supported.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!(
                "audio device format {:?} is not supported (need f32)",
                supported.sample_format()
            ));
        }
        Ok(Self {
            device,
            config: supported.config(),
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate.0
    }
}
