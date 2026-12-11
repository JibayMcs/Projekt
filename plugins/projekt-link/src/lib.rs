//! Core of Projekt Link (see docs/projekt-link.md at the repository root).
//!
//! No external dependency. The audio thread only uses `Emitter`: it pushes `Event`s
//! (`Copy` type) into a lock-free, allocation-free SPSC queue. The sending thread encodes them as
//! OSC and sends them over UDP.

pub mod control;
pub mod emitter;
pub mod launch;
pub mod master;
pub mod osc;
pub mod queue;
pub mod sender;
pub mod status;

pub use control::{start_control, ControlPlayer, ControlThread};
pub use emitter::{Emitter, Frame, MasterState, TransportSnapshot};
pub use launch::{default_path, launch_projekt, LaunchOutcome};
pub use queue::{channel, Consumer, Producer};
pub use master::{start_master, MasterApi};
pub use sender::{Kind, SenderHandle};
pub use status::{StatusShared, StatusSnapshot};
/// The shared analysis, so that the plugin crate uses the same version as this core.
pub use projekt_dsp;

pub const DEFAULT_PORT: u16 = 47810;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Size of the queue between the audio thread and the sending thread (power of 2).
pub const QUEUE_CAPACITY: usize = 4096;

/// Frames per audio block sent to Projekt (contract: 256 to 1024).
pub const AUDIO_BLOCK_FRAMES: usize = 512;
pub const AUDIO_BLOCK_MAX_FRAMES: usize = 1024;
/// Audio blocks preallocated in the queue (~2.7 s at 48 kHz with blocks of 512 frames).
pub const AUDIO_QUEUE_BLOCKS: usize = 256;

/// Number of values of a `/projekt/analysis` message.
pub const ANALYSIS_VALUES: usize = projekt_dsp::VALUE_COUNT;

/// `/projekt/control` command (see the contract, version 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Scene(i32),
    Black(f32),
    Fullscreen(bool),
    Capture(bool),
    Export { width: i32, height: i32, fps: i32 },
    ExportCancel,
}

/// Message from Projekt to the Projekt Link Control plugin (contract version 5). MIDI channels
/// are 0 to 15 here (1 to 16 on the wire), data values 0 to 127 (bend: 0 to 16383, 8192 = center).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlMessage {
    /// `/projekt/control/ack`: reply to a hello, keeps the plugin connected when nothing changes.
    Ack,
    Cc { channel: u8, controller: u8, value: u8 },
    /// Velocity 0 = note off.
    Note { channel: u8, note: u8, velocity: u8 },
    Bend { channel: u8, value: u16 },
    Pressure { channel: u8, value: u8 },
    Program { channel: u8, program: u8 },
    /// `/projekt/control/panic`: release every note the plugin holds.
    Panic,
}

/// Stereo audio block (interleaved int16) to send. `Copy` and fixed-size: no allocation.
#[derive(Clone, Copy)]
pub struct AudioBlock {
    /// block position in samples since time 0 of the song
    pub sample_pos: i64,
    /// block position in beats
    pub beats: f64,
    pub sample_rate: i32,
    /// number of frames (2 int16 values per frame in `pcm`)
    pub frames: u16,
    pub pcm: [i16; AUDIO_BLOCK_MAX_FRAMES * 2],
}

impl AudioBlock {
    pub const fn empty() -> Self {
        Self { sample_pos: 0, beats: 0.0, sample_rate: 44100, frames: 0, pcm: [0; AUDIO_BLOCK_MAX_FRAMES * 2] }
    }
}

/// An event to send. `Copy`: pushing it allocates nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Note { slot: u8, note: u8, velocity: f32, channel: u8 },
    Macro { slot: u8, index: u8, value: f32 },
    Level { slot: u8, rms: f32, peak: f32 },
    /// `/projekt/analysis` (contract version 4): the shared analysis of the track sound, in the
    /// order of `projekt_dsp::CHANNEL_NAMES` (bass, mids, treble, level, then the three attacks).
    Analysis { slot: u8, values: [f32; ANALYSIS_VALUES] },
    Transport { playing: bool, bpm: f32, beats: f32, num: i32, den: i32 },
    Control(Control),
}

/// Sets the interface language of the plugin to the system language (no saved preference
/// here). To call before building any translated text; only the first call has an effect.
pub fn apply_system_language() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        projekt_i18n::set_language(projekt_i18n::system_language());
    });
}

/// Port: `PROJEKT_LINK_PORT` if valid, otherwise 47810.
pub fn parse_port(value: Option<&str>) -> u16 {
    value
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p != 0)
        .unwrap_or(DEFAULT_PORT)
}

pub fn port_from_env() -> u16 {
    parse_port(std::env::var("PROJEKT_LINK_PORT").ok().as_deref())
}

/// Starts the sending thread towards 127.0.0.1:port and returns the emitter (audio side) and the thread handle.
pub fn start(kind: Kind, initial_slot: u8) -> std::io::Result<(Emitter, SenderHandle)> {
    let (producer, consumer) = channel(QUEUE_CAPACITY);
    let slot = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(initial_slot));
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port_from_env()));
    let handle = sender::spawn(addr, kind, slot.clone(), consumer, None)?;
    Ok((Emitter::new(producer, slot, kind == Kind::Fx), handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_and_override() {
        assert_eq!(parse_port(None), 47810);
        assert_eq!(parse_port(Some("50000")), 50000);
        assert_eq!(parse_port(Some(" 50001 ")), 50001);
        assert_eq!(parse_port(Some("abc")), 47810);
        assert_eq!(parse_port(Some("0")), 47810);
        assert_eq!(parse_port(Some("70000")), 47810);
    }
}
