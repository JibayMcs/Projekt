//! Analysis of a mono audio stream: windowed FFT (Hann), three bands, RMS level and attack
//! detection by spectral flux with an adaptive threshold.
//!
//! A measure is produced every [`STEP`] samples, from a sliding window of [`WINDOW`] samples.
//! The analyzer does no I/O and allocates nothing after [`Analyzer::new`]: it runs as well in an
//! analysis thread of Projekt as in the audio thread of the plugin. It is tested on synthetic
//! signals (see the tests at the bottom of this file).

use crate::fft::Fft;

/// Size of the FFT window, in samples.
pub const WINDOW: usize = 1024;
/// Step between two measures, in samples (about 5 ms at 48 kHz).
pub const STEP: usize = 256;

/// Band edges in Hz: bass, mids, treble (the treble goes up to 16 kHz or Nyquist).
const BANDS_HZ: [(f32, f32); 3] = [(20.0, 250.0), (250.0, 2500.0), (2500.0, 16000.0)];

/// Floor of the automatic gain: below it, a band is not amplified any further.
const GAIN_FLOOR: f32 = 0.02;
/// Time constant of the automatic gain release (seconds). Slow, hence smooth.
const GAIN_RELEASE_S: f32 = 2.0;
/// Time constant of the decay of a displayed attack (seconds). Public: a receiver that holds the
/// last measure between two messages extrapolates the attacks with it.
pub const ATTACK_DECAY_S: f32 = 0.15;
/// Minimum delay between two attacks of the same band (seconds).
const REFRACTORY_S: f32 = 0.08;
/// Weight of the current sample in the adaptive mean and variance of the flux.
const FLUX_ALPHA: f32 = 0.05;
/// Adaptive flux threshold: mean + K standard deviations + [`FLUX_MIN`].
const THRESHOLD_K: f32 = 2.5;
/// Minimum flux that can trigger an attack (avoids attacks on background noise).
const FLUX_MIN: f32 = 0.2;
/// Logarithmic compression of the spectrum before computing the flux: `ln(1 + C * |X|)`. Makes
/// the flux comparable between a weak and a strong signal.
const LOG_COMPRESSION: f32 = 1000.0;

/// One measure of the analyzer. All values are in `0..=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    /// Level per band, normalized by an automatic gain: bass, mids, treble.
    pub bands: [f32; 3],
    /// RMS level of the signal over the last step.
    pub level: f32,
    /// Strength of the last attack per band: 1 at the attack, then exponential decay.
    pub attacks: [f32; 3],
}

impl Measure {
    /// The values in the order of [`crate::CHANNEL_NAMES`].
    pub fn values(&self) -> [f32; crate::VALUE_COUNT] {
        let [bass, mids, treble] = self.bands;
        let [bass_attack, mids_attack, treble_attack] = self.attacks;
        [bass, mids, treble, self.level, bass_attack, mids_attack, treble_attack]
    }

    /// Measure from values in the order of [`crate::CHANNEL_NAMES`].
    pub fn from_values(v: [f32; crate::VALUE_COUNT]) -> Self {
        Self { bands: [v[0], v[1], v[2]], level: v[3], attacks: [v[4], v[5], v[6]] }
    }
}

/// Magnitude spectrum of a windowed block: the analyzer only needs `|X[k]|` for the bins
/// `0..=WINDOW / 2`, unnormalized (see [`Fft`], the implementation used by [`Analyzer::new`]).
pub trait Spectrum {
    /// Writes `|X[k]|` of `input` ([`WINDOW`] samples) into `out` (`WINDOW / 2 + 1` values).
    fn magnitudes(&mut self, input: &[f32], out: &mut [f32]);
}

impl Spectrum for Fft {
    fn magnitudes(&mut self, input: &[f32], out: &mut [f32]) {
        Fft::magnitudes(self, input, out);
    }
}

/// Analyzer of a mono stream. It keeps the state of the bands (gain, flux, attacks) from one step
/// to the next. `S` computes the spectrum: the hand-written [`Fft`] by default.
pub struct Analyzer<S = Fft> {
    fft: S,
    /// Samples waiting for a complete step.
    pending: Vec<f32>,
    /// Last `WINDOW` samples.
    signal: Vec<f32>,
    /// Hann window.
    hann: Vec<f32>,
    /// FFT input (windowed).
    input: Vec<f32>,
    /// Linear magnitudes (scale: amplitude of a sine, see `process_step`) and previous ones.
    mags: Vec<f32>,
    prev_mags: Vec<f32>,
    /// Band edges, as bin indices `[start, end)`.
    bins: [(usize, usize); 3],
    /// Peak tracked per band for the automatic gain.
    peak: [f32; 3],
    /// Adaptive mean and variance of the flux, per band.
    mean: [f32; 3],
    variance: [f32; 3],
    /// Time elapsed since the last attack, per band (seconds).
    since_attack: [f32; 3],
    /// Strength of the displayed attacks.
    attacks: [f32; 3],
    /// Decay factors per step (gain, attacks) and duration of a step (seconds).
    gain_decay: f32,
    attack_decay: f32,
    step_s: f32,
    last: Measure,
}

impl Analyzer {
    /// Analyzer for a stream at `sample_rate` Hz. Allocates its buffers here, never afterwards.
    pub fn new(sample_rate: u32) -> Self {
        Self::with_spectrum(sample_rate, Fft::new(WINDOW))
    }
}

impl<S: Spectrum> Analyzer<S> {
    /// Analyzer for a stream at `sample_rate` Hz whose spectrum is computed by `fft`.
    pub fn with_spectrum(sample_rate: u32, fft: S) -> Self {
        let sample_rate = sample_rate.max(1) as f32;
        let bin_count = WINDOW / 2 + 1;
        let hz_per_bin = sample_rate / WINDOW as f32;
        let bins = BANDS_HZ.map(|(low, high)| {
            let start = ((low / hz_per_bin).round() as usize).clamp(1, bin_count - 1);
            let end = ((high / hz_per_bin).round() as usize).clamp(start + 1, bin_count);
            (start, end)
        });
        let step_s = STEP as f32 / sample_rate;
        Self {
            fft,
            pending: Vec::with_capacity(STEP),
            signal: vec![0.0; WINDOW],
            hann: (0..WINDOW)
                .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / WINDOW as f32).cos())
                .collect(),
            input: vec![0.0; WINDOW],
            mags: vec![0.0; bin_count],
            prev_mags: vec![0.0; bin_count],
            bins,
            peak: [0.0; 3],
            mean: [0.0; 3],
            variance: [0.0; 3],
            since_attack: [REFRACTORY_S; 3],
            attacks: [0.0; 3],
            gain_decay: (-step_s / GAIN_RELEASE_S).exp(),
            attack_decay: (-step_s / ATTACK_DECAY_S).exp(),
            step_s,
            last: Measure::default(),
        }
    }

    /// Adds mono samples. Returns the last measure produced by this call, if any.
    pub fn push(&mut self, samples: &[f32]) -> Option<Measure> {
        let mut produced = None;
        for &e in samples {
            if let Some(m) = self.push_sample(e) {
                produced = Some(m);
            }
        }
        produced
    }

    /// Adds one mono sample. Returns the measure it completes, every [`STEP`] samples.
    #[inline]
    pub fn push_sample(&mut self, sample: f32) -> Option<Measure> {
        // `pending` was created with a capacity of STEP and is cleared at STEP: no allocation.
        self.pending.push(sample);
        if self.pending.len() < STEP {
            return None;
        }
        let m = self.process_step();
        self.pending.clear();
        Some(m)
    }

    /// Last measure produced (zero values before the first step).
    pub fn measure(&self) -> Measure {
        self.last
    }

    fn process_step(&mut self) -> Measure {
        // Sliding window: shift by one step and append the new samples.
        self.signal.copy_within(STEP.., 0);
        self.signal[WINDOW - STEP..].copy_from_slice(&self.pending);
        let level = (self.pending.iter().map(|x| x * x).sum::<f32>() / STEP as f32)
            .sqrt()
            .min(1.0);

        for ((e, s), w) in self.input.iter_mut().zip(&self.signal).zip(&self.hann) {
            *e = s * w;
        }
        self.fft.magnitudes(&self.input, &mut self.mags);
        // Scale: a sine of amplitude A gives a peak magnitude of about A / 2.
        let scale = 2.0 / WINDOW as f32;
        for m in &mut self.mags {
            *m *= scale;
        }

        let mut levels = [0.0f32; 3];
        let mut flux = [0.0f32; 3];
        for (b, &(start, end)) in self.bins.iter().enumerate() {
            let mut energy = 0.0;
            for k in start..end {
                energy += self.mags[k] * self.mags[k];
                let before = (LOG_COMPRESSION * self.prev_mags[k]).ln_1p();
                let after = (LOG_COMPRESSION * self.mags[k]).ln_1p();
                flux[b] += (after - before).max(0.0);
            }
            levels[b] = energy.sqrt();
        }
        std::mem::swap(&mut self.mags, &mut self.prev_mags);

        let mut bands = [0.0f32; 3];
        for b in 0..3 {
            // Smooth automatic gain: the peak decays slowly, then the value is brought back to 1.
            self.peak[b] = levels[b].max(self.peak[b] * self.gain_decay);
            bands[b] = (levels[b] / self.peak[b].max(GAIN_FLOOR)).clamp(0.0, 1.0);
        }

        let mut attacks = [0.0f32; 3];
        for b in 0..3 {
            self.since_attack[b] += self.step_s;
            self.attacks[b] *= self.attack_decay;
            let spread = self.variance[b].sqrt();
            let threshold = self.mean[b] + THRESHOLD_K * spread + FLUX_MIN;
            if flux[b] > threshold && self.since_attack[b] >= REFRACTORY_S {
                // 0.5 at the threshold, 1 at twice the threshold and above.
                let strength = ((flux[b] - threshold) / threshold + 0.5).clamp(0.0, 1.0);
                self.attacks[b] = self.attacks[b].max(strength);
                self.since_attack[b] = 0.0;
            }
            let flux_delta = flux[b] - self.mean[b];
            self.mean[b] += FLUX_ALPHA * flux_delta;
            self.variance[b] =
                (1.0 - FLUX_ALPHA) * (self.variance[b] + FLUX_ALPHA * flux_delta * flux_delta);
            attacks[b] = self.attacks[b];
        }

        self.last = Measure {
            bands,
            level,
            attacks,
        };
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const SR: u32 = 48_000;

    /// Spectrum of the analysis before its extraction from `projekt-audio`: `realfft`.
    struct RealFftReference {
        fft: std::sync::Arc<dyn realfft::RealToComplex<f32>>,
        input: Vec<f32>,
        spectrum: Vec<realfft::num_complex::Complex<f32>>,
    }

    impl RealFftReference {
        fn new() -> Self {
            let fft = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
            Self { input: fft.make_input_vec(), spectrum: fft.make_output_vec(), fft }
        }
    }

    impl Spectrum for RealFftReference {
        fn magnitudes(&mut self, input: &[f32], out: &mut [f32]) {
            self.input.copy_from_slice(input);
            self.fft.process(&mut self.input, &mut self.spectrum).unwrap();
            for (m, c) in out.iter_mut().zip(&self.spectrum) {
                *m = c.norm();
            }
        }
    }

    /// Known music-like signal: a bass line with a kick every 0.5 s, a chord in the mids, a
    /// hi-hat burst every 0.25 s and silences in between.
    fn known_signal(seconds: f32) -> Vec<f32> {
        let mut seed = 7u32;
        (0..(seconds * SR as f32) as usize)
            .map(|i| {
                let t = i as f32 / SR as f32;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                let beat = t % 0.5;
                let kick = 0.6 * (-beat * 20.0).exp() * (2.0 * PI * 55.0 * t).sin();
                let chord = if (1.0..2.5).contains(&t) {
                    0.15 * ((2.0 * PI * 440.0 * t).sin() + (2.0 * PI * 554.0 * t).sin())
                } else {
                    0.0
                };
                let hat = if t % 0.25 < 0.01 { 0.3 * noise } else { 0.0 };
                kick + chord + hat
            })
            .collect()
    }

    #[test]
    fn same_measures_as_the_former_realfft_analysis() {
        let signal = known_signal(3.0);
        let mut computed = Analyzer::new(SR);
        let mut reference = Analyzer::with_spectrum(SR, RealFftReference::new());
        let mut steps = 0;
        let mut attacks = 0;
        for block in signal.chunks(STEP) {
            let (Some(a), Some(b)) = (computed.push(block), reference.push(block)) else { continue };
            steps += 1;
            for (k, (x, y)) in a.values().iter().zip(b.values()).enumerate() {
                assert!((x - y).abs() < 1e-4, "step {steps}, value {k}: {x} != {y}");
            }
            attacks += a.attacks.iter().filter(|&&v| v > 0.99).count();
        }
        assert!(steps > 500, "steps {steps}");
        assert!(attacks > 5, "the known signal must trigger attacks ({attacks})");
    }

    #[test]
    fn values_and_from_values_round_trip() {
        let m = Measure { bands: [0.1, 0.2, 0.3], level: 0.4, attacks: [0.5, 0.6, 0.7] };
        assert_eq!(m.values(), [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]);
        assert_eq!(Measure::from_values(m.values()), m);
    }

    #[test]
    fn sample_by_sample_equals_block_push() {
        let signal = known_signal(0.5);
        let mut by_block = Analyzer::new(SR);
        let mut by_sample = Analyzer::new(SR);
        for block in signal.chunks(STEP) {
            let a = by_block.push(block);
            let mut b = None;
            for &x in block {
                b = by_sample.push_sample(x).or(b);
            }
            assert_eq!(a, b);
        }
    }

    /// `seconds` of sine at `hz` and amplitude `amp`, analyzed step by step; returns the last measure.
    fn sine(a: &mut Analyzer, hz: f32, amp: f32, seconds: f32, offset: usize) -> Measure {
        let n = (seconds * SR as f32) as usize;
        let signal: Vec<f32> = (0..n)
            .map(|i| amp * (2.0 * PI * hz * (offset + i) as f32 / SR as f32).sin())
            .collect();
        a.push(&signal).unwrap_or_else(|| a.measure())
    }

    #[test]
    fn low_sine_fills_bass() {
        let mut a = Analyzer::new(SR);
        let m = sine(&mut a, 60.0, 0.5, 1.0, 0);
        assert!(m.bands[0] > 0.9, "bass {:?}", m.bands);
        assert!(
            m.bands[1] < 0.2 && m.bands[2] < 0.2,
            "mids/treble {:?}",
            m.bands
        );
    }

    #[test]
    fn high_sine_fills_treble() {
        let mut a = Analyzer::new(SR);
        let m = sine(&mut a, 8000.0, 0.5, 1.0, 0);
        assert!(m.bands[2] > 0.9, "treble {:?}", m.bands);
        assert!(m.bands[0] < 0.2, "bass {:?}", m.bands);
    }

    #[test]
    fn automatic_gain_lifts_a_weak_signal() {
        let mut a = Analyzer::new(SR);
        let m = sine(&mut a, 60.0, 0.03, 1.0, 0);
        // A sine 30 times weaker than the previous one stays at a high level. The threshold is
        // a little below 1 because the magnitude of a band fluctuates slightly from step to step.
        assert!(
            m.bands[0] > 0.8,
            "a weak sine must be lifted: {:?}",
            m.bands
        );
    }

    #[test]
    fn rms_level_of_a_sine() {
        let mut a = Analyzer::new(SR);
        // RMS of a sine of amplitude 0.5: 0.5 / sqrt(2).
        let m = sine(&mut a, 1000.0, 0.5, 0.5, 0);
        assert!((m.level - 0.3536).abs() < 0.02, "level {}", m.level);
    }

    #[test]
    fn silence_gives_zeros() {
        let mut a = Analyzer::new(SR);
        let m = a.push(&vec![0.0; STEP * 20]).unwrap();
        assert_eq!(m, Measure::default());
    }

    #[test]
    fn steady_sine_triggers_no_attack() {
        let mut a = Analyzer::new(SR);
        // Past the start-up attack (1 s), the attacks fall back to zero.
        sine(&mut a, 60.0, 0.5, 1.0, 0);
        let m = sine(&mut a, 60.0, 0.5, 0.5, SR as usize);
        assert!(
            m.attacks.iter().all(|&x| x < 0.05),
            "attacks {:?}",
            m.attacks
        );
    }

    #[test]
    fn impulse_triggers_all_three_bands() {
        let mut a = Analyzer::new(SR);
        a.push(&vec![0.0; SR as usize / 2]).unwrap();
        let mut impulse = vec![0.0; STEP];
        impulse[0] = 1.0;
        let mut max = [0.0f32; 3];
        let mut signal = impulse;
        signal.extend(vec![0.0; SR as usize / 10]);
        for block in signal.chunks(STEP) {
            let m = a.push(block).unwrap();
            for (b, level) in max.iter_mut().enumerate() {
                *level = level.max(m.attacks[b]);
            }
        }
        assert!(max.iter().all(|&x| x > 0.5), "max attacks {max:?}");
    }

    #[test]
    fn low_sine_onset_triggers_bass_only() {
        let mut a = Analyzer::new(SR);
        a.push(&vec![0.0; SR as usize / 2]).unwrap();
        let mut max = [0.0f32; 3];
        // 50 ms fade-in: a sine that starts abruptly contains real treble (transient), which
        // would also trigger the treble.
        let fade = 0.05 * SR as f32;
        let signal: Vec<f32> = (0..SR as usize / 4)
            .map(|i| {
                let t = i as f32;
                let envelope = if t < fade {
                    0.5 - 0.5 * (PI * t / fade).cos()
                } else {
                    1.0
                };
                0.5 * envelope * (2.0 * PI * 60.0 * t / SR as f32).sin()
            })
            .collect();
        for block in signal.chunks(STEP) {
            let m = a.push(block).unwrap();
            for (b, level) in max.iter_mut().enumerate() {
                *level = level.max(m.attacks[b]);
            }
        }
        assert!(max[0] > 0.5, "bass attack expected: {max:?}");
        assert!(max[2] < 0.05, "no treble attack: {max:?}");
    }
}
