//! Capture of the audio the computer plays.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    Device, FromSample, I24, Sample, SampleFormat, SizedSample, SupportedStreamConfig, U24,
};

/// An open capture stream. Samples wait in a bounded buffer until [`Capture::drain`].
pub struct Capture {
    _stream: cpal::Stream,
    buffer: Arc<Mutex<Bounded>>,
    source: String,
    channels: u8,
    sample_rate: u32,
    failed: Arc<AtomicBool>,
    /// For a loopback, the name of the default output device it captures.
    default_output: Option<String>,
}

impl Capture {
    /// Opens the best source: on Windows a loopback of the default output device, on
    /// Linux a monitor of the default output (PipeWire or PulseAudio through ALSA), and
    /// otherwise, or when those fail, the default input device.
    pub fn open() -> Result<Capture, String> {
        let host = cpal::default_host();
        #[cfg(target_os = "windows")]
        let first = open_loopback(&host);
        #[cfg(target_os = "linux")]
        let first = open_monitor(&host);
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            first.or_else(|e| open_default_input(&host).map_err(|e2| format!("{e}; {e2}")))
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            open_default_input(&host)
        }
    }

    /// A short description of the source for the status line, for example
    /// `loopback: Speakers` or `input: Microphone`.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Interleaved channels per frame, from 1 to 255.
    pub fn channels(&self) -> u8 {
        self.channels
    }

    /// Frames per second.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// True when the stream failed, or when the default output changed after a loopback
    /// of it opened; the caller then opens a new capture.
    pub fn is_stale(&self) -> bool {
        let now = self.default_output.as_ref().map(|_| {
            cpal::default_host()
                .default_output_device()
                .map(|d| device_name(&d))
        });
        stale(
            self.failed.load(Ordering::Relaxed),
            self.default_output.as_deref(),
            now.as_ref().map(|n| n.as_deref()),
        )
    }

    /// Replaces the contents of `out` with the interleaved samples in `[-1, 1]` captured
    /// since the last call.
    pub fn drain(&self, out: &mut Vec<f32>) {
        out.clear();
        if let Ok(mut buffer) = self.buffer.lock() {
            buffer.drain_into(out);
        }
    }
}

#[cfg(target_os = "windows")]
fn open_loopback(host: &cpal::Host) -> Result<Capture, String> {
    let device = host.default_output_device().ok_or("no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let name = device_name(&device);
    let mut capture = start(&device, config, format!("loopback: {name}"))?;
    capture.default_output = Some(name);
    Ok(capture)
}

#[cfg(target_os = "linux")]
fn open_monitor(host: &cpal::Host) -> Result<Capture, String> {
    if host.id() == cpal::HostId::PipeWire {
        return open_default_sink(host);
    }
    let mut devices: Vec<Device> = host.input_devices().map_err(|e| e.to_string())?.collect();
    let labels: Vec<String> = devices.iter().map(device_label).collect();
    let index = best_monitor(&labels).ok_or("no monitor device")?;
    let device = devices.swap_remove(index);
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let source = format!("monitor: {}", device_name(&device));
    start(&device, config, source)
}

/// PipeWire's `default_sink` device: an input stream on it captures what plays on the
/// default output, as cava and spotatui do.
#[cfg(target_os = "linux")]
fn open_default_sink(host: &cpal::Host) -> Result<Capture, String> {
    let device = host
        .input_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.description().is_ok_and(|d| d.name() == "default_sink"))
        .ok_or("no default sink")?;
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    start(&device, config, "monitor: default output".to_string())
}

fn open_default_input(host: &cpal::Host) -> Result<Capture, String> {
    let device = host.default_input_device().ok_or("no input device")?;
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let source = format!("input: {}", device_name(&device));
    start(&device, config, source)
}

fn device_name(device: &Device) -> String {
    device
        .description()
        .map_or_else(|_| "unknown device".to_string(), |d| d.name().to_string())
}

/// The name and the ALSA PCM id, so that a monitor shows in either one.
#[cfg(target_os = "linux")]
fn device_label(device: &Device) -> String {
    match device.description() {
        Ok(d) => format!("{} {}", d.name(), d.driver().unwrap_or_default()),
        Err(_) => String::new(),
    }
}

/// The index of the monitor or loopback device to capture: Bluetooth first, then the
/// speakers, then others, and HDMI last. `None` means the default input instead.
#[cfg(any(target_os = "linux", test))]
fn best_monitor(labels: &[String]) -> Option<usize> {
    labels
        .iter()
        .enumerate()
        .filter_map(|(i, label)| {
            let label = label.to_lowercase();
            if !label.contains("monitor") && !label.contains("loopback") {
                return None;
            }
            let rank = if label.contains("bluez") || label.contains("bluetooth") {
                0
            } else if label.contains("speaker") || label.contains("analog") {
                1
            } else if label.contains("hdmi") {
                3
            } else {
                2
            };
            Some((rank, i))
        })
        .min()
        .map(|(_, i)| i)
}

fn start(
    device: &Device,
    config: SupportedStreamConfig,
    source: String,
) -> Result<Capture, String> {
    let channels = u8::try_from(config.channels())
        .ok()
        .filter(|&c| c > 0)
        .ok_or_else(|| format!("{} channels, mavi takes 1 to 255", config.channels()))?;
    let sample_rate = config.sample_rate();
    let buffer = Arc::new(Mutex::new(Bounded::new(
        sample_rate as usize * usize::from(channels),
    )));
    let failed = Arc::new(AtomicBool::new(false));
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(device, &config, &buffer, &failed),
        SampleFormat::F64 => build::<f64>(device, &config, &buffer, &failed),
        SampleFormat::I8 => build::<i8>(device, &config, &buffer, &failed),
        SampleFormat::I16 => build::<i16>(device, &config, &buffer, &failed),
        SampleFormat::I24 => build::<I24>(device, &config, &buffer, &failed),
        SampleFormat::I32 => build::<i32>(device, &config, &buffer, &failed),
        SampleFormat::I64 => build::<i64>(device, &config, &buffer, &failed),
        SampleFormat::U8 => build::<u8>(device, &config, &buffer, &failed),
        SampleFormat::U16 => build::<u16>(device, &config, &buffer, &failed),
        SampleFormat::U24 => build::<U24>(device, &config, &buffer, &failed),
        SampleFormat::U32 => build::<u32>(device, &config, &buffer, &failed),
        SampleFormat::U64 => build::<u64>(device, &config, &buffer, &failed),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Capture {
        _stream: stream,
        buffer,
        source,
        channels,
        sample_rate,
        failed,
        default_output: None,
    })
}

fn build<T>(
    device: &Device,
    config: &SupportedStreamConfig,
    buffer: &Arc<Mutex<Bounded>>,
    failed: &Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let buffer = Arc::clone(buffer);
    let failed = Arc::clone(failed);
    device
        .build_input_stream(
            config.config(),
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                if let Ok(mut buffer) = buffer.try_lock() {
                    buffer.push(data.iter().map(|&s| to_f32(s)));
                }
            },
            move |_| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Whether a capture must open again: its stream failed, or it captures the default
/// output `opened` and the default output is `now` another device (`Some(None)`: none).
fn stale(failed: bool, opened: Option<&str>, now: Option<Option<&str>>) -> bool {
    failed || matches!((opened, now), (Some(opened), Some(now)) if now != Some(opened))
}

fn to_f32<T: Sample>(sample: T) -> f32
where
    f32: FromSample<T>,
{
    let value = sample.to_sample::<f32>();
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Samples up to a capacity; a push past it drops the oldest ones.
struct Bounded {
    samples: VecDeque<f32>,
    capacity: usize,
}

impl Bounded {
    fn new(capacity: usize) -> Self {
        Bounded {
            samples: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    fn push(&mut self, samples: impl ExactSizeIterator<Item = f32>) {
        let skip = samples.len().saturating_sub(self.capacity);
        let overflow = (self.samples.len() + samples.len() - skip).saturating_sub(self.capacity);
        self.samples.drain(..overflow);
        self.samples.extend(samples.skip(skip));
    }

    fn drain_into(&mut self, out: &mut Vec<f32>) {
        out.extend(self.samples.drain(..));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_pass_through_and_are_clamped_to_one() {
        assert_eq!(to_f32(0.25f32), 0.25);
        assert_eq!(to_f32(1.5f32), 1.0);
        assert_eq!(to_f32(-2.0f64), -1.0);
    }

    #[test]
    fn non_finite_samples_become_silence() {
        assert_eq!(to_f32(f32::NAN), 0.0);
        assert_eq!(to_f32(f64::INFINITY), 0.0);
    }

    #[test]
    fn signed_integers_map_their_full_range_to_minus_one_to_one() {
        assert_eq!(to_f32(i8::MIN), -1.0);
        assert_eq!(to_f32(i16::MIN), -1.0);
        assert_eq!(to_f32(0i16), 0.0);
        assert!((to_f32(i16::MAX) - 1.0).abs() < 1e-4);
        assert_eq!(to_f32(i32::MIN), -1.0);
        assert!((to_f32(i32::MAX) - 1.0).abs() < 1e-6);
        assert_eq!(to_f32(I24::new(-(1 << 23)).unwrap()), -1.0);
        assert_eq!(to_f32(i64::MIN), -1.0);
    }

    #[test]
    fn unsigned_integers_center_on_their_midpoint() {
        assert_eq!(to_f32(128u8), 0.0);
        assert_eq!(to_f32(0u8), -1.0);
        assert!((to_f32(u8::MAX) - 1.0).abs() < 1e-2);
        assert_eq!(to_f32(32768u16), 0.0);
        assert_eq!(to_f32(0u16), -1.0);
        assert_eq!(to_f32(1u32 << 31), 0.0);
        assert_eq!(to_f32(U24::new(1 << 23).unwrap()), 0.0);
        assert_eq!(to_f32(0u64), -1.0);
    }

    #[test]
    fn a_full_buffer_drops_the_oldest_samples() {
        let mut buffer = Bounded::new(4);
        buffer.push([1.0, 2.0, 3.0].into_iter());
        buffer.push([4.0, 5.0].into_iter());
        let mut out = Vec::new();
        buffer.drain_into(&mut out);
        assert_eq!(out, [2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn a_push_larger_than_the_buffer_keeps_its_newest_samples() {
        let mut buffer = Bounded::new(2);
        buffer.push([9.0].into_iter());
        buffer.push([1.0, 2.0, 3.0].into_iter());
        let mut out = Vec::new();
        buffer.drain_into(&mut out);
        assert_eq!(out, [2.0, 3.0]);
    }

    #[test]
    fn a_failed_stream_is_stale() {
        assert!(stale(true, None, None));
        assert!(!stale(false, None, None));
    }

    #[test]
    fn a_loopback_is_stale_when_the_default_output_changes_or_goes() {
        assert!(!stale(false, Some("Speakers"), Some(Some("Speakers"))));
        assert!(stale(false, Some("Speakers"), Some(Some("Headphones"))));
        assert!(stale(false, Some("Speakers"), Some(None)));
    }

    #[test]
    fn drain_empties_the_buffer() {
        let mut buffer = Bounded::new(8);
        buffer.push([0.5, -0.5].into_iter());
        let mut out = vec![7.0];
        buffer.drain_into(&mut out);
        assert_eq!(out, [7.0, 0.5, -0.5]);
        out.clear();
        buffer.drain_into(&mut out);
        assert!(out.is_empty());
    }

    fn labels(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_monitor_is_preferred_over_other_inputs() {
        let names = labels(&["Built-in Microphone", "Monitor of Built-in Audio", "pulse"]);
        assert_eq!(best_monitor(&names), Some(1));
    }

    #[test]
    fn a_loopback_device_counts_as_a_monitor() {
        let names = labels(&["default", "Loopback PCM hw:Loopback,1"]);
        assert_eq!(best_monitor(&names), Some(1));
    }

    #[test]
    fn bluetooth_and_speaker_monitors_come_before_hdmi() {
        let names = labels(&[
            "Monitor of HDMI Output",
            "Monitor of Analog Stereo",
            "Monitor of bluez_output.headset",
        ]);
        assert_eq!(best_monitor(&names), Some(2));
        assert_eq!(best_monitor(&names[..2]), Some(1));
    }

    #[test]
    fn without_a_monitor_the_default_input_is_used() {
        assert_eq!(
            best_monitor(&labels(&["pulse", "default", "Microphone"])),
            None
        );
        assert_eq!(best_monitor(&[]), None);
    }

    #[test]
    #[ignore = "needs an audio device"]
    fn the_default_source_delivers_at_most_one_second_per_second() {
        let capture = Capture::open().expect("open");
        std::thread::sleep(std::time::Duration::from_secs(1));
        let mut samples = Vec::new();
        capture.drain(&mut samples);
        println!(
            "source {:?}, {} channels, {} Hz, {} samples in one second, peak {:.3}",
            capture.source(),
            capture.channels(),
            capture.sample_rate(),
            samples.len(),
            samples.iter().fold(0.0f32, |m, s| m.max(s.abs())),
        );
        assert!(samples.len() <= capture.sample_rate() as usize * usize::from(capture.channels()));
        assert_eq!(samples.len() % usize::from(capture.channels()), 0);
    }
}
