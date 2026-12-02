//! Audio analysis shared by Projekt (`projekt-audio`) and the Projekt Link plugin
//! (`plugins/projekt-link`): three bass / mids / treble bands with a smooth automatic gain, RMS
//! level and attacks per band (spectral flux with an adaptive threshold).
//!
//! No dependency and no allocation after [`Analyzer::new`]: the plugin runs the analysis in its
//! audio thread, on preallocated buffers. Both sides run the very same code, so an analysis made in
//! Ableton gives the values Projekt would compute on the same sound.

mod analysis;
mod fft;

pub use analysis::{ATTACK_DECAY_S, Analyzer, Measure, STEP, Spectrum, WINDOW};
pub use fft::Fft;

/// Names of the channels of an analysis, in the order of [`Measure::values`].
pub const CHANNEL_NAMES: [&str; 7] = [
    "bass",
    "mids",
    "treble",
    "level",
    "bass_attack",
    "mids_attack",
    "treble_attack",
];

/// Number of values of an analysis (see [`CHANNEL_NAMES`]).
pub const VALUE_COUNT: usize = CHANNEL_NAMES.len();

/// Index of the first attack in [`Measure::values`]: the values before it are continuous (bands
/// and level), the ones from it decay on their own.
pub const FIRST_ATTACK: usize = 4;
