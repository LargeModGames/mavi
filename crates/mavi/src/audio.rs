//! Capture of the audio the computer plays.

#![allow(dead_code)]

/// An open capture stream. Samples wait in a bounded buffer until [`Capture::drain`].
pub struct Capture {}

impl Capture {
    /// Opens the best source: on Windows a loopback of the default output device, on
    /// Linux a monitor of the default output (PipeWire or PulseAudio through ALSA), and
    /// otherwise, or when those fail, the default input device.
    pub fn open() -> Result<Capture, String> {
        todo!()
    }

    /// A short description of the source for the status line, for example
    /// `loopback: Speakers` or `input: Microphone`.
    pub fn source(&self) -> &str {
        todo!()
    }

    /// Interleaved channels per frame, from 1 to 255.
    pub fn channels(&self) -> u8 {
        todo!()
    }

    /// Frames per second.
    pub fn sample_rate(&self) -> u32 {
        todo!()
    }

    /// Replaces the contents of `out` with the interleaved samples in `[-1, 1]` captured
    /// since the last call.
    pub fn drain(&self, out: &mut Vec<f32>) {
        let _ = out;
        todo!()
    }
}
