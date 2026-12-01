//! Capture of an audio input (cpal: ALSA or PipeWire on Linux, WASAPI on Windows) and analysis
//! outside the render: FFT, three bass / mids / treble bands with a smooth automatic gain, RMS
//! level and attacks per band (spectral flux with an adaptive threshold).
//!
//! - [`Analyzer`]: the analysis alone, on mono samples (no device required, this is what is
//!   tested). It lives in the `projekt-dsp` crate, shared with the Projekt Link plugin.
//! - [`shared`]: the input of a device, started on first use and shared between the nodes that
//!   ask for it; [`AudioInput::snapshot`] is read without blocking.
//! - [`FilePlayer`]: playback of an mp3, wav, flac or ogg file (pure Rust decoding), with or
//!   without audio output, and its analysis.
//! - [`SYSTEM_OUTPUT`]: the sound played by the machine (monitor of the default output on Linux,
//!   WASAPI loopback on Windows), offered first in [`devices`], followed by the specific outputs
//!   "output: <name>" captured in loopback ([`DeviceKind`] tells the categories apart).

mod decoding;
pub mod diagnostic;
mod player;
#[cfg(target_os = "linux")]
mod pulse;
mod service;

pub use projekt_dsp::{Analyzer, CHANNEL_NAMES, Measure, STEP, WINDOW};
pub use decoding::{Track, decode_file};
pub use player::{FilePlayer, outputs, transport};
pub use service::{
    AudioInput, DeviceKind, RawCapture, OUTPUT_PREFIX, SYSTEM_OUTPUT, Snapshot, devices, devices_by_kind, devices_wait, display_name,
    kind_of, shared,
};
