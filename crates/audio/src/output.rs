use super::{CHANNELS, RATE};

#[cfg(not(windows))]
pub(super) fn open(mut render: impl FnMut(&mut [f32]) + Send + 'static) -> Option<miniaudio::Device> {
    use miniaudio::{Device, DeviceConfig, DeviceType, Format};

    let mut config = DeviceConfig::new(DeviceType::Playback);
    config.playback_mut().set_format(Format::F32);
    config.playback_mut().set_channels(CHANNELS as u32);
    config.set_sample_rate(RATE);
    let mut device = Device::new(None, &config).ok()?;
    device.set_data_callback(move |_, frames, _| render(frames.as_samples_mut()));
    Some(device)
}

#[cfg(windows)]
pub(super) use wasapi::open;

#[cfg(windows)]
mod wasapi {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{BufferSize, Error, Stream, StreamConfig};

    use super::{CHANNELS, RATE};

    pub(crate) struct Output {
        stream: Stream,
        failed: Arc<AtomicBool>,
    }

    pub(crate) fn open(mut render: impl FnMut(&mut [f32]) + Send + 'static) -> Option<Output> {
        let device = cpal::default_host().default_output_device()?;
        let config = StreamConfig {
            channels: CHANNELS as u16,
            sample_rate: RATE,
            buffer_size: BufferSize::Default,
        };
        let failed = Arc::new(AtomicBool::new(false));
        let on_error = failed.clone();
        let stream = device
            .build_output_stream(
                config,
                move |out, _| render(out),
                move |_| on_error.store(true, Ordering::Relaxed),
                None,
            )
            .ok()?;
        Some(Output { stream, failed })
    }

    impl Output {
        pub(crate) fn start(&self) -> Result<(), Error> {
            self.stream.play()
        }

        pub(crate) fn stop(&self) -> Result<(), Error> {
            self.stream.pause()
        }

        // The worker checks this only between a successful start and the next stop.
        pub(crate) fn is_started(&self) -> bool {
            !self.failed.load(Ordering::Relaxed)
        }
    }
}
