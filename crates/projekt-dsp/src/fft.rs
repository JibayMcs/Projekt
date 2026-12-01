//! Forward FFT of a real signal, radix 2, written by hand (no dependency). Every table is built
//! by [`Fft::new`]; [`Fft::magnitudes`] then works in place, without allocation.

/// Forward FFT of a power-of-two size `n` on real samples. The transform is not normalized:
/// `X[k] = sum x[t] * exp(-2 i pi k t / n)`, like `realfft` and `rustfft`.
pub struct Fft {
    n: usize,
    /// `bit_reversed[t]`: index where sample `t` goes before the butterflies.
    bit_reversed: Vec<usize>,
    /// `exp(-2 i pi k / n)` for `k` in `0..n / 2`, as (re, im).
    twiddles: Vec<(f32, f32)>,
    /// Work buffer, (re, im) per bin.
    work: Vec<(f32, f32)>,
}

impl Fft {
    /// FFT of `n` samples. Panics if `n` is not a power of two (at least 2).
    pub fn new(n: usize) -> Self {
        assert!(n >= 2 && n.is_power_of_two(), "FFT size must be a power of two");
        let bits = n.trailing_zeros();
        let bit_reversed = (0..n).map(|t| t.reverse_bits() >> (usize::BITS - bits)).collect();
        let twiddles = (0..n / 2)
            .map(|k| {
                let angle = -2.0 * std::f64::consts::PI * k as f64 / n as f64;
                (angle.cos() as f32, angle.sin() as f32)
            })
            .collect();
        Self { n, bit_reversed, twiddles, work: vec![(0.0, 0.0); n] }
    }

    /// Size of the transform.
    pub fn len(&self) -> usize {
        self.n
    }

    /// Always false: the size is at least 2.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Magnitudes `|X[k]|` of the bins `0..=n / 2` of `input` (`n` samples) into `out`
    /// (`n / 2 + 1` values). Panics on other lengths.
    pub fn magnitudes(&mut self, input: &[f32], out: &mut [f32]) {
        assert_eq!(input.len(), self.n, "FFT input length");
        assert_eq!(out.len(), self.n / 2 + 1, "FFT output length");
        for (t, &x) in input.iter().enumerate() {
            self.work[self.bit_reversed[t]] = (x, 0.0);
        }
        let mut half = 1;
        while half < self.n {
            let stride = self.n / (2 * half);
            for start in (0..self.n).step_by(2 * half) {
                for j in 0..half {
                    let (wr, wi) = self.twiddles[j * stride];
                    let (br, bi) = self.work[start + j + half];
                    let (tr, ti) = (br * wr - bi * wi, br * wi + bi * wr);
                    let (ar, ai) = self.work[start + j];
                    self.work[start + j] = (ar + tr, ai + ti);
                    self.work[start + j + half] = (ar - tr, ai - ti);
                }
            }
            half *= 2;
        }
        for (m, &(re, im)) in out.iter_mut().zip(&self.work) {
            *m = (re * re + im * im).sqrt();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use realfft::RealFftPlanner;

    /// Known signal: two sines, a step and a deterministic noise.
    fn known_signal(n: usize) -> Vec<f32> {
        let mut seed = 12345u32;
        (0..n)
            .map(|t| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                let t = t as f32;
                0.5 * (t * 0.05).sin() + 0.2 * (t * 1.3).cos() + if t > 300.0 { 0.1 } else { 0.0 } + 0.05 * noise
            })
            .collect()
    }

    #[test]
    fn matches_realfft_on_a_known_signal() {
        for n in [2usize, 8, 256, 1024] {
            let signal = known_signal(n);
            let mut computed = vec![0.0; n / 2 + 1];
            Fft::new(n).magnitudes(&signal, &mut computed);

            let reference = RealFftPlanner::<f32>::new().plan_fft_forward(n);
            let mut input = signal.clone();
            let mut spectrum = reference.make_output_vec();
            reference.process(&mut input, &mut spectrum).unwrap();
            let peak = spectrum.iter().map(|c| c.norm()).fold(0.0f32, f32::max);
            for (k, (a, b)) in computed.iter().zip(&spectrum).enumerate() {
                assert!((a - b.norm()).abs() <= 1e-5 * peak.max(1.0), "n {n}, bin {k}: {a} != {}", b.norm());
            }
        }
    }

    #[test]
    fn a_pure_bin_sine_lands_in_its_bin() {
        let n = 64;
        let signal: Vec<f32> = (0..n).map(|t| (2.0 * std::f32::consts::PI * 5.0 * t as f32 / n as f32).sin()).collect();
        let mut out = vec![0.0; n / 2 + 1];
        Fft::new(n).magnitudes(&signal, &mut out);
        assert!((out[5] - n as f32 / 2.0).abs() < 1e-3, "{}", out[5]);
        assert!(out.iter().enumerate().filter(|(k, _)| *k != 5).all(|(_, m)| *m < 1e-3));
    }
}
